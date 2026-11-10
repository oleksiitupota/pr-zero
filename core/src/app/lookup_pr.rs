//! Resolves a pasted pull request link into what the start dialog needs.

use serde::Serialize;

use super::runs::{self, StateError};
use super::{settings, Deps};
use crate::domain::pr::{PrRef, PrUrlError, PullRequest};
use crate::domain::roles;
use crate::domain::run::Run;
use crate::ports::git_host::GitHostError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RoleInfo {
    pub id: String,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PrLookup {
    pub pull_request: PullRequest,
    /// The remembered local clone of the repository, if any.
    pub clone_path: Option<String>,
    /// A run that must be opened or abandoned before another one can start.
    pub active_run: Option<Run>,
    pub roles: Vec<RoleInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LookupError {
    #[error(transparent)]
    Url(#[from] PrUrlError),
    #[error(transparent)]
    GitHost(#[from] GitHostError),
    #[error(transparent)]
    State(#[from] StateError),
    #[error("review roles cannot be loaded: {0}")]
    RolesUnavailable(String),
}

pub async fn lookup_pr(deps: &Deps, url: &str) -> Result<PrLookup, LookupError> {
    let pr = PrRef::parse_url(url)?;
    let pull_request = deps.git_host.pr(&pr).await?;
    let clone_path = settings::load(deps)?.clones.get(&pr.slug()).cloned();
    let active_run = runs::all(deps)?
        .into_iter()
        .find(|run| run.pr == pr && run.status.is_active());
    let sources = deps
        .roles
        .role_sources()
        .map_err(|error| LookupError::RolesUnavailable(error.to_string()))?;
    let (available, _warnings) =
        roles::resolve(sources.iter().map(|s| (s.name.as_str(), s.text.as_str())));
    let roles = available
        .into_iter()
        .map(|role| RoleInfo {
            id: role.id,
            title: role.title,
            description: role.description,
        })
        .collect();
    Ok(PrLookup {
        pull_request,
        clone_path,
        active_run,
        roles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::start_review::{start_review, StartReviewInput};
    use crate::domain::review::Mode;
    use crate::fakes::{harness, sample_pr};
    use pollster::block_on;

    const URL: &str = "https://github.com/acme/web/pull/42/files";

    #[test]
    fn resolves_a_link_before_and_after_a_run_exists() {
        let h = harness();
        let fresh = block_on(lookup_pr(&h.deps, URL)).expect("lookup");
        assert_eq!(fresh.pull_request.title, "Add user delete");
        assert_eq!((fresh.clone_path, fresh.active_run), (None, None));
        let ids: Vec<_> = fresh.roles.iter().map(|role| role.id.as_str()).collect();
        assert_eq!(ids, vec!["general"]);

        let input = StartReviewInput {
            pr: sample_pr(),
            mode: Mode::Standard,
            role_ids: vec!["general".into()],
            clone_path: Some("/code/web".into()),
        };
        let run = block_on(start_review(&h.deps, input)).expect("started");
        let again = block_on(lookup_pr(&h.deps, URL)).expect("lookup");
        assert_eq!(again.clone_path.as_deref(), Some("/code/web"));
        assert_eq!(again.active_run.map(|active| active.id), Some(run.id));
    }

    #[test]
    fn reports_bad_links_and_host_errors() {
        let h = harness();
        assert_eq!(
            block_on(lookup_pr(&h.deps, "https://example.com/x")),
            Err(LookupError::Url(PrUrlError::NotPullRequestUrl))
        );
        *h.git_host.response.lock().expect("lock") = Err(GitHostError::SsoRequired);
        assert_eq!(
            block_on(lookup_pr(&h.deps, URL)),
            Err(LookupError::GitHost(GitHostError::SsoRequired))
        );
    }
}
