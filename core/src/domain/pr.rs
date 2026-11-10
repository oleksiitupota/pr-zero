//! Identifiers of pull requests, commits and runs.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(transparent)]
pub struct Sha(String);

impl Sha {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(transparent)]
pub struct RunId(String);

impl RunId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PrRef {
    pub owner: String,
    pub repo: String,
    pub number: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PrUrlError {
    #[error("not a github.com pull request URL")]
    NotPullRequestUrl,
    #[error("owner or repository name has unsupported characters")]
    UnsafeName,
}

impl PrRef {
    /// Accepts a pull request page URL, with or without a trailing tab, query or fragment.
    pub fn parse_url(url: &str) -> Result<Self, PrUrlError> {
        let rest = url
            .trim()
            .strip_prefix("https://github.com/")
            .ok_or(PrUrlError::NotPullRequestUrl)?;
        let path = rest.split(['?', '#']).next().unwrap_or(rest);
        let mut parts = path.split('/');
        let (Some(owner), Some(repo), Some("pull"), Some(number)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(PrUrlError::NotPullRequestUrl);
        };
        let number: u32 = number.parse().map_err(|_| PrUrlError::NotPullRequestUrl)?;
        if number == 0 {
            return Err(PrUrlError::NotPullRequestUrl);
        }
        if !is_safe_name(owner) || !is_safe_name(repo) {
            return Err(PrUrlError::UnsafeName);
        }
        Ok(Self {
            owner: owner.to_owned(),
            repo: repo.to_owned(),
            number,
        })
    }

    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }
}

/// These names end up in git URLs and paths, so only the GitHub alphabet is allowed.
fn is_safe_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pull_request_urls() {
        let expected = PrRef {
            owner: "acme".into(),
            repo: "web.app".into(),
            number: 42,
        };
        for url in [
            "https://github.com/acme/web.app/pull/42",
            "https://github.com/acme/web.app/pull/42/",
            "https://github.com/acme/web.app/pull/42/files",
            "  https://github.com/acme/web.app/pull/42?diff=split#discussion_r1 ",
        ] {
            assert_eq!(PrRef::parse_url(url), Ok(expected.clone()), "{url}");
        }
    }

    #[test]
    fn rejects_other_urls() {
        let cases = [
            (
                "http://github.com/acme/web/pull/1",
                PrUrlError::NotPullRequestUrl,
            ),
            (
                "https://github.com/acme/web/issues/1",
                PrUrlError::NotPullRequestUrl,
            ),
            (
                "https://github.com/acme/web/pull/abc",
                PrUrlError::NotPullRequestUrl,
            ),
            (
                "https://github.com/acme/web/pull/0",
                PrUrlError::NotPullRequestUrl,
            ),
            (
                "https://gitlab.com/acme/web/pull/1",
                PrUrlError::NotPullRequestUrl,
            ),
            (
                "https://github.com/acme/we b/pull/1",
                PrUrlError::UnsafeName,
            ),
            (
                "https://github.com/-acme/web/pull/1",
                PrUrlError::UnsafeName,
            ),
            ("https://github.com/acme/../pull/1", PrUrlError::UnsafeName),
            (
                "https://github.com/acme/web;rm/pull/1",
                PrUrlError::UnsafeName,
            ),
        ];
        for (url, error) in cases {
            assert_eq!(PrRef::parse_url(url), Err(error), "{url}");
        }
    }
}
