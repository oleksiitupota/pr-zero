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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum PrState {
    Open,
    Closed,
    Merged,
}

/// What the host knows about a pull request at the moment it was asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub pr: PrRef,
    pub title: String,
    pub description: String,
    pub url: String,
    pub author: String,
    pub head_sha: Sha,
    pub head_ref: String,
    pub base_ref: String,
    pub state: PrState,
    pub is_draft: bool,
    pub additions: u32,
    pub deletions: u32,
    pub changed_files: u32,
    pub viewer_is_author: bool,
    /// The viewer has an unsubmitted review draft; the host refuses a second review until it is gone.
    pub has_pending_review: bool,
}

/// Milliseconds since the Unix epoch.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(transparent)]
pub struct Timestamp(#[specta(type = f64)] pub i64);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PrUrlError {
    #[error("not a github.com pull request URL")]
    NotPullRequestUrl,
    #[error("owner or repository name has unsupported characters")]
    UnsafeName,
}

/// The "owner/repo" a git remote on the host points to, in any of the usual spellings.
pub fn remote_slug(remote: &str) -> Option<String> {
    let remote = remote.trim();
    let path = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .iter()
    .find_map(|prefix| remote.strip_prefix(prefix))?;
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, repo) = path.split_once('/')?;
    (is_safe_name(owner) && is_safe_name(repo)).then(|| format!("{owner}/{repo}"))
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

/// Branch names come from the pull request and are passed to git, so they must not look like options.
pub fn is_safe_branch_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.contains("..")
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\'))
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
    fn checks_branch_names() {
        for name in [
            "main",
            "feature/delete-user",
            "release-1.2",
            "user@host",
            "фіча/один",
        ] {
            assert!(is_safe_branch_name(name), "{name}");
        }
        for name in [
            "",
            "-upload-pack=x",
            "a..b",
            "a b",
            "a:b",
            "a\\b",
            "x~1",
            "a\nb",
            "re[f]",
            "a*",
        ] {
            assert!(!is_safe_branch_name(name), "{name:?}");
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

    #[test]
    fn reads_the_repository_from_a_remote() {
        let cases = [
            ("https://github.com/acme/web.git", Some("acme/web")),
            ("https://github.com/acme/web", Some("acme/web")),
            ("git@github.com:acme/web.git\n", Some("acme/web")),
            (
                "ssh://git@github.com/acme/web.app.git",
                Some("acme/web.app"),
            ),
            ("https://gitlab.com/acme/web.git", None),
            ("https://github.com/acme", None),
            ("https://github.com/acme/web/extra", None),
            ("", None),
        ];
        for (remote, expected) in cases {
            assert_eq!(remote_slug(remote).as_deref(), expected, "{remote}");
        }
    }
}
