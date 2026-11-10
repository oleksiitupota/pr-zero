//! Reads GraphQL answers. Kept apart from the transport so it is tested on recorded responses.

use pr_zero_core::domain::pr::{PrRef, PrState, PullRequest, Sha};
use pr_zero_core::ports::git_host::{GitHostError, PostedReview};
use serde::Deserialize;

pub const PULL_REQUEST_QUERY: &str = include_str!("queries/pull_request.graphql");
pub const MY_REVIEWS_QUERY: &str = include_str!("queries/my_reviews.graphql");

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
    url: String,
    #[serde(default)]
    body: String,
    state: String,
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

/// The viewer's submitted reviews on one commit.
pub fn parse_my_reviews(body: &str, commit: &Sha) -> Result<Vec<PostedReview>, GitHostError> {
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
    Ok(nodes
        .into_iter()
        .filter(|review| review.state != "PENDING")
        .filter(|review| {
            review
                .author
                .as_ref()
                .is_some_and(|author| author.login == viewer)
        })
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
        return Err(GitHostError::SsoRequired);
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
    fn maps_recorded_errors() {
        let cases = [
            (
                include_str!("fixtures/pull_request_not_found.json"),
                GitHostError::NotFound,
            ),
            (
                include_str!("fixtures/pull_request_saml.json"),
                GitHostError::SsoRequired,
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
