//! Reads GraphQL answers. Kept apart from the transport so it is tested on recorded responses.

use pr_zero_core::domain::pr::{PrRef, PrState, PullRequest, Sha};
use pr_zero_core::ports::git_host::GitHostError;
use serde::Deserialize;

pub const PULL_REQUEST_QUERY: &str = include_str!("queries/pull_request.graphql");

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
        assert!(!parsed.is_draft && !parsed.viewer_is_author);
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
