//! The inbox query: the open and the recently closed searches in one request, read into plain inbox data.

use pr_zero_core::domain::inbox::{
    ChecksState, InboxPr, InboxSnapshot, PrHealth, ReviewRecord, ReviewState,
};
use pr_zero_core::domain::pr::{PrRef, PrState, Sha};
use pr_zero_core::ports::git_host::{GitHostError, InboxScope};
use serde::Deserialize;
use serde_json::{json, Value};

pub const INBOX_QUERY: &str = include_str!("queries/inbox.graphql");
pub const VIEWER_QUERY: &str = "query Viewer { viewer { login } }";

const BASE: &str = "is:pr is:open archived:false";
const CLOSED: &str = "is:pr is:closed archived:false";

pub fn variables(login: &str, scope: &InboxScope) -> Value {
    // The personal qualifier leaves out requests that only went to one of my teams.
    let requested = if scope.include_team_requests {
        "review-requested:@me"
    } else {
        "user-review-requested:@me"
    };
    // Several owner and repository qualifiers in one search add up.
    let only: String = scope
        .only
        .iter()
        .map(|entry| match entry.contains('/') {
            true => format!(" repo:{entry}"),
            false => format!(" user:{entry}"),
        })
        .collect();
    let since = &scope.closed_since;
    json!({
        "requested": format!("{BASE} {requested}{only}"),
        "reviewed": format!("{BASE} reviewed-by:@me -author:@me{only}"),
        "mine": format!("{BASE} author:@me{only}"),
        "closedReviewed": format!("{CLOSED} reviewed-by:@me -author:@me closed:>={since}{only}"),
        "closedMine": format!("{CLOSED} author:@me closed:>={since}{only}"),
        "login": login,
    })
}

#[derive(Deserialize)]
struct Response {
    data: Option<Data>,
    #[serde(default)]
    errors: Vec<GraphError>,
}

#[derive(Deserialize)]
struct GraphError {
    #[serde(default)]
    message: String,
    #[serde(default)]
    extensions: Extensions,
}

#[derive(Deserialize, Default)]
struct Extensions {
    #[serde(default)]
    saml_failure: bool,
}

#[derive(Deserialize)]
struct Data {
    requested: Search,
    reviewed: Search,
    mine: Search,
    #[serde(rename = "closedReviewed")]
    closed_reviewed: Search,
    #[serde(rename = "closedMine")]
    closed_mine: Search,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Search {
    /// The closed searches do not ask for it.
    #[serde(default)]
    issue_count: u32,
    /// Search results may hold empty objects for things that are not pull requests.
    nodes: Vec<Option<Node>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    id: Option<String>,
    number: Option<u32>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    state: Option<String>,
    #[serde(default)]
    is_draft: bool,
    author: Option<Actor>,
    repository: Option<Repository>,
    head_ref_oid: Option<String>,
    #[serde(default)]
    additions: u32,
    #[serde(default)]
    deletions: u32,
    #[serde(default)]
    changed_files: u32,
    #[serde(default)]
    updated_at: String,
    review_decision: Option<String>,
    labels: Option<Labels>,
    my_reviews: Option<Reviews>,
    reviews: Option<Reviews>,
    latest_opinionated_reviews: Option<Opinions>,
    mergeable: Option<String>,
    commits: Option<HeadCommits>,
}

#[derive(Deserialize)]
struct Labels {
    nodes: Vec<Label>,
}

#[derive(Deserialize)]
struct Label {
    name: String,
}

#[derive(Deserialize)]
struct HeadCommits {
    nodes: Vec<HeadCommitNode>,
}

#[derive(Deserialize)]
struct HeadCommitNode {
    commit: HeadCommit,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeadCommit {
    status_check_rollup: Option<Rollup>,
}

#[derive(Deserialize)]
struct Rollup {
    state: String,
}

#[derive(Deserialize)]
struct Actor {
    login: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    name_with_owner: String,
}

#[derive(Deserialize)]
struct Reviews {
    nodes: Vec<ReviewNode>,
}

#[derive(Deserialize)]
struct Opinions {
    nodes: Vec<OpinionNode>,
}

#[derive(Deserialize)]
struct OpinionNode {
    state: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReviewNode {
    id: String,
    state: String,
    #[serde(default)]
    body: String,
    submitted_at: Option<String>,
    author: Option<Actor>,
    commit: Option<Commit>,
}

#[derive(Deserialize)]
struct Commit {
    oid: String,
}

pub fn parse_viewer(body: &str) -> Result<String, GitHostError> {
    let value: Value = serde_json::from_str(body).map_err(|_| unreadable())?;
    value["data"]["viewer"]["login"]
        .as_str()
        .map(str::to_owned)
        .ok_or(GitHostError::Unauthorized)
}

/// Counts the organizations a partial answer left out, from the host's single sign-on header.
pub fn sso_hidden_orgs(header: &str) -> u32 {
    let Some((kind, rest)) = header.split_once(';') else {
        return 0;
    };
    if kind.trim() != "partial-results" {
        return 0;
    }
    let ids = rest
        .trim()
        .strip_prefix("organizations=")
        .unwrap_or_default();
    let count = ids.split(',').filter(|id| !id.trim().is_empty()).count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

pub fn parse_inbox(body: &str, viewer: &str) -> Result<InboxSnapshot, GitHostError> {
    let response: Response = serde_json::from_str(body).map_err(|_| unreadable())?;
    // Without single sign-on authorization the organization's pull requests are silently missing.
    if response
        .errors
        .iter()
        .any(|error| error.extensions.saml_failure || error.message.contains("SAML"))
    {
        return Err(GitHostError::SsoRequired { organization: None });
    }
    let Some(data) = response.data else {
        let message = response
            .errors
            .first()
            .map(|error| error.message.clone())
            .unwrap_or_default();
        return Err(GitHostError::Failed(message));
    };
    let mut not_shown = 0;
    let mut read = |search: Search| {
        let count = search.issue_count;
        let nodes = pull_requests(search);
        not_shown += count.saturating_sub(u32::try_from(nodes.len()).unwrap_or(u32::MAX));
        nodes
    };
    let (requested, reviewed, mine) = (read(data.requested), read(data.reviewed), read(data.mine));
    // Closed ones beyond the page are old news; they are not reported as missing.
    let closed_reviewed = pull_requests(data.closed_reviewed);
    let closed_mine = pull_requests(data.closed_mine);
    Ok(InboxSnapshot {
        viewer: viewer.to_owned(),
        requested,
        reviewed,
        mine,
        closed_reviewed,
        closed_mine,
        not_shown,
        sso_hidden_orgs: 0,
    })
}

fn pull_requests(search: Search) -> Vec<InboxPr> {
    search
        .nodes
        .into_iter()
        .flatten()
        .filter_map(pull_request)
        .collect()
}

fn pull_request(node: Node) -> Option<InboxPr> {
    let (owner, repo) = node
        .repository?
        .name_with_owner
        .split_once('/')
        .map(|(o, r)| (o.to_owned(), r.to_owned()))?;
    Some(InboxPr {
        id: node.id?,
        pr: PrRef {
            owner,
            repo,
            number: node.number?,
        },
        title: node.title,
        url: node.url,
        author: node.author.map(|actor| actor.login).unwrap_or_default(),
        state: match node.state.as_deref() {
            Some("MERGED") => PrState::Merged,
            Some("CLOSED") => PrState::Closed,
            _ => PrState::Open,
        },
        is_draft: node.is_draft,
        head_sha: Sha::new(node.head_ref_oid?),
        additions: node.additions,
        deletions: node.deletions,
        changed_files: node.changed_files,
        updated_at: node.updated_at,
        labels: node
            .labels
            .map(|labels| labels.nodes.into_iter().map(|label| label.name).collect())
            .unwrap_or_default(),
        decision: node.review_decision.as_deref().and_then(review_state),
        opinions: node
            .latest_opinionated_reviews
            .map(|opinions| {
                opinions
                    .nodes
                    .iter()
                    .filter_map(|node| review_state(&node.state))
                    .collect()
            })
            .unwrap_or_default(),
        my_reviews: reviews(node.my_reviews),
        recent_reviews: reviews(node.reviews),
        health: PrHealth {
            checks: node
                .commits
                .and_then(|commits| commits.nodes.into_iter().last())
                .and_then(|head| head.commit.status_check_rollup)
                .and_then(|rollup| checks_state(&rollup.state)),
            conflicts: node.mergeable.as_deref() == Some("CONFLICTING"),
        },
    })
}

fn checks_state(state: &str) -> Option<ChecksState> {
    match state {
        "SUCCESS" => Some(ChecksState::Passing),
        "FAILURE" | "ERROR" => Some(ChecksState::Failing),
        "PENDING" | "EXPECTED" => Some(ChecksState::Running),
        _ => None,
    }
}

fn reviews(list: Option<Reviews>) -> Vec<ReviewRecord> {
    list.map(|reviews| reviews.nodes)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|node| {
            Some(ReviewRecord {
                state: review_state(&node.state)?,
                id: node.id,
                author: node.author.map(|actor| actor.login).unwrap_or_default(),
                has_body: !node.body.trim().is_empty(),
                commit: node.commit.map(|commit| Sha::new(commit.oid)),
                submitted_at: node.submitted_at,
            })
        })
        .collect()
}

/// Also reads the overall decision, where "review required" means there is no opinion yet.
fn review_state(state: &str) -> Option<ReviewState> {
    match state {
        "APPROVED" => Some(ReviewState::Approved),
        "CHANGES_REQUESTED" => Some(ReviewState::ChangesRequested),
        "COMMENTED" => Some(ReviewState::Commented),
        "DISMISSED" => Some(ReviewState::Dismissed),
        "PENDING" => Some(ReviewState::Pending),
        _ => None,
    }
}

fn unreadable() -> GitHostError {
    GitHostError::Failed("unreadable answer from the git host".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pr_zero_core::domain::inbox::{classify, InboxList, InboxOptions};
    use pr_zero_core::domain::pr::Timestamp;
    use std::collections::BTreeMap;

    const RECORDED: &str = include_str!("fixtures/inbox.json");
    const OPTIONS_ALL: InboxOptions = InboxOptions {
        show_drafts: true,
        show_approved_updates: true,
        now: Timestamp(1_794_312_000_000),
        stale_after_days: 2,
    };

    #[test]
    fn counts_organizations_hidden_by_single_sign_on() {
        let cases = [
            ("partial-results; organizations=21955151,20582480", 2),
            ("partial-results; organizations=7", 1),
            ("partial-results; organizations=", 0),
            (
                "required; url=https://github.com/orgs/acme/sso?authorization_request=x",
                0,
            ),
            ("", 0),
        ];
        for (header, expected) in cases {
            assert_eq!(sso_hidden_orgs(header), expected, "{header}");
        }
    }

    #[test]
    fn builds_the_search_queries() {
        let personal = variables(
            "octocat",
            &InboxScope {
                include_team_requests: false,
                only: Vec::new(),
                closed_since: "2026-11-25".into(),
            },
        );
        assert_eq!(
            personal["requested"],
            "is:pr is:open archived:false user-review-requested:@me"
        );
        assert_eq!(
            personal["reviewed"],
            "is:pr is:open archived:false reviewed-by:@me -author:@me"
        );
        assert_eq!(personal["mine"], "is:pr is:open archived:false author:@me");
        assert_eq!(
            personal["closedReviewed"],
            "is:pr is:closed archived:false reviewed-by:@me -author:@me closed:>=2026-11-25"
        );
        assert_eq!(
            personal["closedMine"],
            "is:pr is:closed archived:false author:@me closed:>=2026-11-25"
        );
        assert_eq!(personal["login"], "octocat");
        let with_teams = variables(
            "octocat",
            &InboxScope {
                include_team_requests: true,
                only: vec!["acme".into(), "octo/cat".into()],
                closed_since: "2026-11-25".into(),
            },
        );
        assert_eq!(
            with_teams["requested"],
            "is:pr is:open archived:false review-requested:@me user:acme repo:octo/cat"
        );
        assert_eq!(
            with_teams["mine"],
            "is:pr is:open archived:false author:@me user:acme repo:octo/cat"
        );
        assert_eq!(
            with_teams["closedMine"],
            "is:pr is:closed archived:false author:@me closed:>=2026-11-25 user:acme repo:octo/cat"
        );
    }

    #[test]
    fn reads_a_recorded_inbox() {
        let snapshot = parse_inbox(RECORDED, "octocat").expect("parsed");
        assert_eq!(
            (
                snapshot.requested.len(),
                snapshot.reviewed.len(),
                snapshot.mine.len(),
                snapshot.not_shown
            ),
            (0, 4, 5, 0)
        );
        let first = &snapshot.reviewed[0];
        assert_eq!(
            (
                first.pr.owner.as_str(),
                first.pr.repo.as_str(),
                first.pr.number
            ),
            ("acme", "repo1", 101)
        );
        assert_eq!(first.my_reviews.len(), 1);
        assert!(
            first.my_reviews[0].has_body
                && first.my_reviews[0].commit.as_ref() == Some(&first.head_sha)
        );
        let thread_reply = &snapshot.reviewed[3].my_reviews[0];
        assert!(!thread_reply.has_body && thread_reply.state == ReviewState::Commented);
        assert_eq!(snapshot.mine[1].opinions, vec![ReviewState::Approved]);
        assert_eq!(snapshot.mine[1].recent_reviews.len(), 9);
    }

    #[test]
    fn reads_recently_closed_pull_requests_with_their_state() {
        let snapshot = parse_inbox(RECORDED, "octocat").expect("parsed");
        let states = |prs: &[InboxPr]| -> Vec<(u32, PrState)> {
            prs.iter().map(|pr| (pr.pr.number, pr.state)).collect()
        };
        assert_eq!(
            states(&snapshot.closed_reviewed),
            vec![(201, PrState::Merged), (202, PrState::Closed)]
        );
        assert_eq!(states(&snapshot.closed_mine), vec![(203, PrState::Merged)]);
        assert_eq!(snapshot.closed_mine[0].labels, vec!["bug", "backend"]);
        assert!(
            snapshot.mine[0].labels.is_empty(),
            "a node without labels reads as none"
        );
        assert!(snapshot.mine.iter().all(|pr| pr.state == PrState::Open));

        let inbox = classify(&snapshot, &BTreeMap::new(), &[], OPTIONS_ALL);
        let closed: Vec<_> = inbox
            .items
            .iter()
            .filter(|item| item.pr.number > 200)
            .map(|item| (item.pr.number, item.list, item.reviewable))
            .collect();
        assert_eq!(
            closed,
            vec![(203, None, false), (201, None, false), (202, None, false)]
        );
    }

    #[test]
    fn reads_checks_and_conflicts_of_my_pull_requests() {
        let mut body: Value = serde_json::from_str(RECORDED).expect("json");
        let mine = &mut body["data"]["mine"]["nodes"];
        let rollup = |state: &str| json!({ "nodes": [{ "commit": { "statusCheckRollup": { "state": state } } }] });
        mine[0]["mergeable"] = json!("CONFLICTING");
        mine[0]["commits"] = rollup("FAILURE");
        mine[1]["mergeable"] = json!("MERGEABLE");
        mine[1]["commits"] = rollup("PENDING");
        mine[2]["commits"] = json!({ "nodes": [{ "commit": { "statusCheckRollup": null } }] });
        let snapshot = parse_inbox(&body.to_string(), "octocat").expect("parsed");
        let health: Vec<_> = snapshot.mine.iter().take(3).map(|pr| pr.health).collect();
        assert_eq!(
            health,
            vec![
                PrHealth {
                    checks: Some(ChecksState::Failing),
                    conflicts: true
                },
                PrHealth {
                    checks: Some(ChecksState::Running),
                    conflicts: false
                },
                PrHealth::default(),
            ]
        );
        assert!(snapshot
            .reviewed
            .iter()
            .all(|pr| pr.health == PrHealth::default()));
    }

    #[test]
    fn the_recorded_inbox_classifies_as_expected() {
        let snapshot = parse_inbox(RECORDED, "octocat").expect("parsed");
        let inbox = classify(
            &snapshot,
            &BTreeMap::new(),
            &[],
            InboxOptions {
                show_drafts: false,
                ..OPTIONS_ALL
            },
        );
        let view: Vec<_> = inbox
            .items
            .iter()
            .filter_map(|item| Some((item.pr.number, item.list?)))
            .collect();
        assert_eq!(
            view,
            vec![
                (102, InboxList::UpdatedAfterMyReview),
                (103, InboxList::UpdatedAfterMyReview),
                (104, InboxList::UpdatedAfterMyReview),
                (106, InboxList::ReadyToMerge),
            ],
            "101 is reviewed at its current head; the other own pull requests have no decision"
        );
        assert_eq!(inbox.badge, 3);
    }

    #[test]
    fn counts_results_beyond_the_page_and_skips_foreign_nodes() {
        let body = r#"{"data":{
            "requested":{"issueCount":140,"nodes":[{}, null]},
            "reviewed":{"issueCount":0,"nodes":[]},
            "mine":{"issueCount":0,"nodes":[]},
            "closedReviewed":{"issueCount":300,"nodes":[{}]},
            "closedMine":{"nodes":[]}}}"#;
        let snapshot = parse_inbox(body, "octocat").expect("parsed");
        assert!(snapshot.requested.is_empty());
        assert_eq!(
            snapshot.not_shown, 140,
            "closed ones beyond the page are not counted"
        );
    }

    #[test]
    fn reports_single_sign_on_and_broken_answers() {
        let saml = r#"{"data":{"requested":{"issueCount":0,"nodes":[]},"reviewed":{"issueCount":0,"nodes":[]},"mine":{"issueCount":0,"nodes":[]},"closedReviewed":{"nodes":[]},"closedMine":{"nodes":[]}},
            "errors":[{"type":"FORBIDDEN","extensions":{"saml_failure":true},"message":"Resource protected by organization SAML enforcement."}]}"#;
        assert_eq!(
            parse_inbox(saml, "octocat"),
            Err(GitHostError::SsoRequired { organization: None })
        );
        assert!(matches!(
            parse_inbox("<html>", "octocat"),
            Err(GitHostError::Failed(_))
        ));
        assert_eq!(
            parse_inbox(
                r#"{"data":null,"errors":[{"message":"API rate limit exceeded"}]}"#,
                "octocat"
            ),
            Err(GitHostError::Failed("API rate limit exceeded".into()))
        );
        assert_eq!(
            parse_viewer(r#"{"data":{"viewer":{"login":"octocat"}}}"#),
            Ok("octocat".to_owned())
        );
        assert_eq!(
            parse_viewer(r#"{"data":null}"#),
            Err(GitHostError::Unauthorized)
        );
    }
}
