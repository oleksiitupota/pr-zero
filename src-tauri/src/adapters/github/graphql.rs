//! Reads GraphQL answers. Kept apart from the transport so it is tested on recorded responses.

use pr_zero_core::domain::inbox::{ReviewRecord, ReviewState};
use pr_zero_core::domain::pr::{PrRef, PrState, PullRequest, Sha};
use pr_zero_core::domain::rereview::PreviousThread;
use pr_zero_core::ports::git_host::{GitHostError, PostedReview};
use serde::Deserialize;

pub const PULL_REQUEST_QUERY: &str = include_str!("queries/pull_request.graphql");
pub const MY_REVIEWS_QUERY: &str = include_str!("queries/my_reviews.graphql");
pub const REVIEW_THREADS_QUERY: &str = include_str!("queries/review_threads.graphql");

#[derive(Deserialize)]
struct Response {
    data: Option<Data>,
    #[serde(default)]
    errors: Vec<GraphError>,
}

#[derive(Deserialize)]
struct GraphError {
    #[serde(rename = "type")]
    kind: Option<String>,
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
    viewer: Option<Actor>,
    repository: Option<Repository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    pull_request: Option<PullRequestNode>,
}

#[derive(Deserialize)]
struct Actor {
    login: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullRequestNode {
    title: String,
    #[serde(default)]
    body: String,
    url: String,
    is_draft: bool,
    state: String,
    /// Missing when the author's account was deleted.
    author: Option<Actor>,
    head_ref_oid: String,
    head_ref_name: String,
    base_ref_name: String,
    additions: u32,
    deletions: u32,
    changed_files: u32,
    /// Only the viewer's own drafts are visible, so any pending review here is theirs.
    reviews: Option<ReviewCount>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReviewCount {
    total_count: u32,
}

#[derive(Deserialize)]
struct ReviewsData {
    viewer: Option<Actor>,
    repository: Option<ReviewsRepository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReviewsRepository {
    pull_request: Option<ReviewsNode>,
}

#[derive(Deserialize)]
struct ReviewsNode {
    reviews: ReviewList,
}

#[derive(Deserialize)]
struct ReviewList {
    nodes: Vec<ReviewNode>,
}

#[derive(Deserialize)]
struct ReviewNode {
    #[serde(default)]
    id: String,
    url: String,
    #[serde(default)]
    body: String,
    state: String,
    #[serde(rename = "submittedAt")]
    submitted_at: Option<String>,
    author: Option<Actor>,
    /// Missing when the commit disappeared after a force-push.
    commit: Option<CommitNode>,
}

#[derive(Deserialize)]
struct CommitNode {
    oid: String,
}

#[derive(Deserialize)]
struct ReviewsResponse {
    data: Option<ReviewsData>,
}

/// All of the viewer's submitted reviews, oldest first, for finding the last one that says something.
pub fn parse_review_records(body: &str) -> Result<Vec<ReviewRecord>, GitHostError> {
    let (viewer, nodes) = my_review_nodes(body)?;
    Ok(nodes
        .into_iter()
        .filter_map(|review| {
            let state = match review.state.as_str() {
                "APPROVED" => ReviewState::Approved,
                "CHANGES_REQUESTED" => ReviewState::ChangesRequested,
                "COMMENTED" => ReviewState::Commented,
                "DISMISSED" => ReviewState::Dismissed,
                _ => return None,
            };
            Some(ReviewRecord {
                id: review.id,
                author: viewer.clone(),
                state,
                has_body: !review.body.trim().is_empty(),
                commit: review.commit.map(|commit| Sha::new(commit.oid)),
                submitted_at: review.submitted_at,
            })
        })
        .collect())
}

/// The viewer's own review nodes, without unsubmitted drafts.
fn my_review_nodes(body: &str) -> Result<(String, Vec<ReviewNode>), GitHostError> {
    let response: ReviewsResponse = serde_json::from_str(body)
        .map_err(|_| GitHostError::Failed("unreadable answer from the git host".into()))?;
    let data = response.data.ok_or(GitHostError::NotFound)?;
    let viewer = data
        .viewer
        .map(|actor| actor.login)
        .ok_or(GitHostError::Unauthorized)?;
    let nodes = data
        .repository
        .and_then(|repository| repository.pull_request)
        .map(|node| node.reviews.nodes)
        .ok_or(GitHostError::NotFound)?;
    let mine = nodes
        .into_iter()
        .filter(|review| review.state != "PENDING")
        .filter(|review| {
            review
                .author
                .as_ref()
                .is_some_and(|author| author.login == viewer)
        })
        .collect();
    Ok((viewer, mine))
}

#[derive(Deserialize)]
struct ThreadsResponse {
    data: Option<ThreadsData>,
}

#[derive(Deserialize)]
struct ThreadsData {
    viewer: Option<Actor>,
    repository: Option<ThreadsRepository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadsRepository {
    pull_request: Option<ThreadsNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadsNode {
    review_threads: ThreadList,
}

#[derive(Deserialize)]
struct ThreadList {
    nodes: Vec<ThreadNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadNode {
    id: String,
    #[serde(default)]
    is_resolved: bool,
    #[serde(default)]
    is_outdated: bool,
    #[serde(default)]
    path: String,
    line: Option<u32>,
    comments: ThreadComments,
}

#[derive(Deserialize)]
struct ThreadComments {
    nodes: Vec<ThreadComment>,
}

#[derive(Deserialize)]
struct ThreadComment {
    #[serde(default)]
    body: String,
    author: Option<Actor>,
}

/// Review threads the viewer started: the first comment of each is theirs.
pub fn parse_review_threads(body: &str) -> Result<Vec<PreviousThread>, GitHostError> {
    let response: ThreadsResponse = serde_json::from_str(body)
        .map_err(|_| GitHostError::Failed("unreadable answer from the git host".into()))?;
    let data = response.data.ok_or(GitHostError::NotFound)?;
    let viewer = data
        .viewer
        .map(|actor| actor.login)
        .ok_or(GitHostError::Unauthorized)?;
    let threads = data
        .repository
        .and_then(|repository| repository.pull_request)
        .map(|node| node.review_threads.nodes)
        .ok_or(GitHostError::NotFound)?;
    Ok(threads
        .into_iter()
        .filter_map(|thread| {
            let first = thread.comments.nodes.into_iter().next()?;
            (first.author?.login == viewer).then_some(PreviousThread {
                id: thread.id,
                path: thread.path,
                line: thread.line,
                body: first.body,
                resolved: thread.is_resolved,
                outdated: thread.is_outdated,
            })
        })
        .collect())
}

/// The viewer's submitted reviews on one commit.
pub fn parse_my_reviews(body: &str, commit: &Sha) -> Result<Vec<PostedReview>, GitHostError> {
    let (_viewer, nodes) = my_review_nodes(body)?;
    Ok(nodes
        .into_iter()
        .filter(|review| {
            review
                .commit
                .as_ref()
                .is_some_and(|node| node.oid == commit.as_str())
        })
        .map(|review| PostedReview {
            url: review.url,
            body: review.body,
        })
        .collect())
}

pub fn parse_pull_request(body: &str, pr: &PrRef) -> Result<PullRequest, GitHostError> {
    let response: Response = serde_json::from_str(body)
        .map_err(|_| GitHostError::Failed("unreadable answer from the git host".into()))?;
    // An organization that enforces single sign-on hides its data instead of failing the request.
    if response
        .errors
        .iter()
        .any(|error| error.extensions.saml_failure || error.message.contains("SAML"))
    {
        return Err(GitHostError::SsoRequired {
            organization: Some(pr.owner.clone()),
        });
    }
    let viewer = response
        .data
        .as_ref()
        .and_then(|data| data.viewer.as_ref())
        .map(|actor| actor.login.clone());
    let node = response
        .data
        .and_then(|data| data.repository)
        .and_then(|repository| repository.pull_request);
    let Some(node) = node else {
        return Err(match response.errors.first() {
            Some(error) if error.kind.as_deref() != Some("NOT_FOUND") => {
                GitHostError::Failed(error.message.clone())
            }
            _ => GitHostError::NotFound,
        });
    };
    let author = node.author.map(|actor| actor.login).unwrap_or_default();
    Ok(PullRequest {
        pr: pr.clone(),
        title: node.title,
        description: node.body,
        url: node.url,
        viewer_is_author: viewer.is_some_and(|login| login == author),
        author,
        head_sha: Sha::new(node.head_ref_oid),
        head_ref: node.head_ref_name,
        base_ref: node.base_ref_name,
        state: match node.state.as_str() {
            "MERGED" => PrState::Merged,
            "CLOSED" => PrState::Closed,
            _ => PrState::Open,
        },
        is_draft: node.is_draft,
        additions: node.additions,
        deletions: node.deletions,
        changed_files: node.changed_files,
        has_pending_review: node.reviews.is_some_and(|reviews| reviews.total_count > 0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pr() -> PrRef {
        PrRef {
            owner: "tauri-apps".into(),
            repo: "tauri".into(),
            number: 1,
        }
    }

    #[test]
    fn reads_a_recorded_pull_request() {
        let parsed =
            parse_pull_request(include_str!("fixtures/pull_request.json"), &pr()).expect("parsed");
        assert_eq!(parsed.title, "feat(readme) init");
        assert_eq!(parsed.author, "nothingismagick");
        assert_eq!(
            parsed.head_sha.as_str(),
            "8540f28b82cf2e6d3b0d17f7df8d955dc50f2517"
        );
        assert_eq!(
            (parsed.head_ref.as_str(), parsed.base_ref.as_str()),
            ("readme-init", "master")
        );
        assert_eq!(parsed.state, PrState::Merged);
        assert_eq!(
            (parsed.additions, parsed.deletions, parsed.changed_files),
            (78, 0, 1)
        );
        assert!(!parsed.is_draft && !parsed.viewer_is_author && !parsed.has_pending_review);
    }

    #[test]
    fn knows_when_the_viewer_is_the_author() {
        let own = include_str!("fixtures/pull_request.json").replace("octocat", "nothingismagick");
        assert!(
            parse_pull_request(&own, &pr())
                .expect("parsed")
                .viewer_is_author
        );
    }

    #[test]
    fn sees_a_pending_review_draft() {
        let with_draft = include_str!("fixtures/pull_request.json")
            .replace("\"totalCount\": 0", "\"totalCount\": 1");
        assert!(
            parse_pull_request(&with_draft, &pr())
                .expect("parsed")
                .has_pending_review
        );
    }

    #[test]
    fn keeps_only_my_submitted_reviews_on_the_commit() {
        let body = include_str!("fixtures/my_reviews.json");
        let on_second =
            parse_my_reviews(body, &Sha::new("2222222222222222222222222222222222222222"))
                .expect("parsed");
        let bodies: Vec<_> = on_second
            .iter()
            .map(|review| review.body.as_str())
            .collect();
        assert_eq!(
            bodies,
            vec!["Two blocking problems."],
            "not another author's, not a draft"
        );
        assert!(on_second[0].url.ends_with("#pullrequestreview-3"));
        let none = parse_my_reviews(body, &Sha::new("3333333333333333333333333333333333333333"))
            .expect("parsed");
        assert!(none.is_empty());
        assert_eq!(
            parse_my_reviews(
                r#"{"data":{"viewer":{"login":"octocat"},"repository":null}}"#,
                &Sha::new("x")
            ),
            Err(GitHostError::NotFound)
        );
    }

    #[test]
    fn reads_a_recorded_review_list() {
        let body = include_str!("fixtures/my_reviews_recorded.json");
        let commit = Sha::new("1c2d64c3e5be5a14a5836c3f9b09d9c6ac05441a");
        let reviews = parse_my_reviews(body, &commit).expect("parsed");
        assert_eq!(reviews.len(), 1);
        assert!(reviews[0].body.starts_with("PR Zero publishing test."));
        assert!(reviews[0].url.ends_with("#pullrequestreview-5847306912"));
    }

    #[test]
    fn reads_recorded_review_records_and_threads() {
        let records = parse_review_records(include_str!("fixtures/my_reviews_recorded.json"))
            .expect("parsed");
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(
            (record.state, record.has_body),
            (ReviewState::Commented, true)
        );
        assert_eq!(
            record.commit.as_ref().map(Sha::as_str),
            Some("1c2d64c3e5be5a14a5836c3f9b09d9c6ac05441a")
        );
        assert!(!record.id.is_empty() && record.submitted_at.is_some());

        let threads = parse_review_threads(include_str!("fixtures/review_threads_recorded.json"))
            .expect("parsed");
        assert_eq!(threads.len(), 1);
        let thread = &threads[0];
        assert_eq!(
            (thread.path.as_str(), thread.line),
            (".claude/agents/brainstorm.md", Some(5))
        );
        assert!(thread
            .body
            .starts_with("**Suggestion: Test comment from PR Zero**"));
        assert!(!thread.resolved && !thread.outdated);

        // A thread someone else started is not mine to judge.
        let other = include_str!("fixtures/review_threads_recorded.json").replace(
            "\"login\": \"octocat\"\n                    }\n                  }",
            "\"login\": \"hubot\"\n                    }\n                  }",
        );
        assert!(parse_review_threads(&other).expect("parsed").is_empty());
    }

    #[test]
    fn maps_recorded_errors() {
        let cases = [
            (
                include_str!("fixtures/pull_request_not_found.json"),
                GitHostError::NotFound,
            ),
            (
                include_str!("fixtures/pull_request_saml.json"),
                GitHostError::SsoRequired {
                    organization: Some(pr().owner),
                },
            ),
            (r#"{"data":{"repository":null}}"#, GitHostError::NotFound),
            (
                r#"{"data":null,"errors":[{"type":"RATE_LIMITED","message":"API rate limit exceeded"}]}"#,
                GitHostError::Failed("API rate limit exceeded".into()),
            ),
            (
                "<html>502</html>",
                GitHostError::Failed("unreadable answer from the git host".into()),
            ),
        ];
        for (body, expected) in cases {
            assert_eq!(parse_pull_request(body, &pr()), Err(expected), "{body}");
        }
    }
}
