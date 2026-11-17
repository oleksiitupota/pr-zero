//! Pull requests of the same ticket: the search and its answer. Tested on recorded responses.

use pr_zero_core::domain::pr::{PrRef, PrState};
use pr_zero_core::domain::related::{SiblingPr, TicketKey};
use pr_zero_core::ports::git_host::GitHostError;
use serde::Deserialize;
use serde_json::{json, Value};

pub const SEARCH_QUERY: &str = include_str!("queries/search_prs.graphql");

/// The key is quoted so its hyphen is not read as a search operator.
pub fn variables(owner: &str, key: &TicketKey) -> Value {
    json!({ "query": format!("\"{}\" user:{owner} is:pr", key.as_str()) })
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
    search: Search,
}

#[derive(Deserialize)]
struct Search {
    /// Search results may hold empty objects for things that are not pull requests.
    nodes: Vec<Option<Node>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    number: Option<u32>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    head_ref_name: String,
    state: Option<String>,
    #[serde(default)]
    url: String,
    body: Option<String>,
    repository: Option<Repository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    name_with_owner: String,
}

pub fn parse_search(body: &str, owner: &str) -> Result<Vec<SiblingPr>, GitHostError> {
    let response: Response = serde_json::from_str(body)
        .map_err(|_| GitHostError::Failed("unreadable answer from the git host".into()))?;
    if response
        .errors
        .iter()
        .any(|error| error.extensions.saml_failure || error.message.contains("SAML"))
    {
        return Err(GitHostError::SsoRequired {
            organization: Some(owner.to_owned()),
        });
    }
    // The host's message may repeat the query, so it is not passed on.
    let data = response
        .data
        .ok_or_else(|| GitHostError::Failed("the search was refused".into()))?;
    Ok(data
        .search
        .nodes
        .into_iter()
        .flatten()
        .filter_map(sibling)
        .collect())
}

/// None for a node that is not a readable pull request.
fn sibling(node: Node) -> Option<SiblingPr> {
    let state = match node.state?.as_str() {
        "OPEN" => PrState::Open,
        "MERGED" => PrState::Merged,
        "CLOSED" => PrState::Closed,
        _ => return None,
    };
    let (owner, repo) = node
        .repository?
        .name_with_owner
        .split_once('/')
        .map(|(owner, repo)| (owner.to_owned(), repo.to_owned()))?;
    Some(SiblingPr {
        pr: PrRef {
            owner,
            repo,
            number: node.number?,
        },
        title: node.title,
        head_ref: node.head_ref_name,
        state,
        url: node.url,
        body: node.body.unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pr_zero_core::domain::related::ticket_key;

    #[test]
    fn quotes_the_key_and_limits_the_owner() {
        let key = ticket_key("PROJ-12 Add delete", "").expect("key");
        assert_eq!(
            variables("acme", &key),
            json!({ "query": "\"PROJ-12\" user:acme is:pr" })
        );
    }

    #[test]
    fn reads_pull_requests_and_skips_what_is_not_one() {
        let found = parse_search(include_str!("fixtures/search_prs.json"), "acme").expect("parsed");
        let summary: Vec<(String, u32, PrState)> = found
            .iter()
            .map(|s| (s.pr.slug(), s.pr.number, s.state))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("acme/web".into(), 42, PrState::Open),
                ("acme/api".into(), 7, PrState::Merged),
                ("acme/jobs".into(), 3, PrState::Closed),
            ]
        );
        assert_eq!(found[1].head_ref, "proj-12-delete-endpoint");
        assert!(found[1].body.contains("shared enum"));
        assert_eq!(found[1].url, "https://github.com/acme/api/pull/7");
        assert_eq!(found[2].body, "", "a missing body is empty");
    }

    #[test]
    fn errors_say_nothing_of_the_query() {
        let refused = parse_search(include_str!("fixtures/search_prs_error.json"), "acme");
        assert_eq!(
            refused,
            Err(GitHostError::Failed("the search was refused".into()))
        );
        let saml = parse_search(include_str!("fixtures/search_prs_saml.json"), "acme");
        assert_eq!(
            saml,
            Err(GitHostError::SsoRequired {
                organization: Some("acme".into())
            })
        );
        assert!(parse_search("<html>", "acme").is_err());
    }
}
