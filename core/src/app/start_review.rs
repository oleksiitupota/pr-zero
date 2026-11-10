//! Starts a review: fetch the PR, lay out the run folder, open the agent's terminal.

use std::path::Path;

use super::runs::{self, StateError};
use super::{settings, Deps};
use crate::domain::diff_parser;
use crate::domain::pr::{PrRef, PullRequest, RunId, Sha};
use crate::domain::prompt::PromptInput;
use crate::domain::review::Mode;
use crate::domain::roles::{self, Role};
use crate::domain::run::{self, Run};
use crate::domain::run_folder::{self, RunFolderInput};
use crate::domain::run_state::{RunEvent, RunStatus};
use crate::domain::settings::Settings;
use crate::ports::git_host::GitHostError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartReviewInput {
    pub pr: PrRef,
    pub mode: Mode,
    pub role_ids: Vec<String>,
    /// A clone path given now; it is remembered for the repository.
    pub clone_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StartReviewError {
    #[error("this pull request already has an active run")]
    ActiveRunExists(RunId),
    #[error("no local clone is known for this repository")]
    NoClone,
    #[error("no review role selected")]
    NoRoles,
    #[error("unknown review role `{0}`")]
    UnknownRole(String),
    #[error("no agent is configured")]
    NoAgent,
    #[error("review roles cannot be loaded: {0}")]
    RolesUnavailable(String),
    #[error(transparent)]
    GitHost(#[from] GitHostError),
    #[error("preparing the review failed: {message}")]
    PrepareFailed { run: RunId, message: String },
    #[error(transparent)]
    State(#[from] StateError),
}

pub async fn start_review(deps: &Deps, input: StartReviewInput) -> Result<Run, StartReviewError> {
    if let Some(path) = input
        .clone_path
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
    {
        settings::set_clone(deps, &input.pr, path)?;
    }
    let settings = settings::load(deps)?;
    let clone = settings
        .clones
        .get(&input.pr.slug())
        .cloned()
        .ok_or(StartReviewError::NoClone)?;
    let roles = select_roles(deps, &input.role_ids)?;
    if settings.agents.is_empty() {
        return Err(StartReviewError::NoAgent);
    }

    let pull_request = deps.git_host.pr(&input.pr).await?;
    let run = register(deps, &input, &pull_request)?;

    match prepare(
        deps,
        &run,
        &pull_request,
        &roles,
        &settings,
        Path::new(&clone),
    )
    .await
    {
        Ok(prepared) => Ok(runs::apply_event(
            deps,
            &run.id,
            RunEvent::Launched,
            |stored| {
                stored.head_sha = prepared.head_sha;
                stored.merge_base = Some(prepared.merge_base);
            },
        )?),
        Err(message) => {
            runs::apply_event(deps, &run.id, RunEvent::PrepareFailed, |stored| {
                stored.error = Some(message.clone());
            })?;
            Err(StartReviewError::PrepareFailed {
                run: run.id,
                message,
            })
        }
    }
}

fn select_roles(deps: &Deps, role_ids: &[String]) -> Result<Vec<Role>, StartReviewError> {
    if role_ids.is_empty() {
        return Err(StartReviewError::NoRoles);
    }
    let sources = deps
        .roles
        .role_sources()
        .map_err(|error| StartReviewError::RolesUnavailable(error.to_string()))?;
    let (available, _warnings) =
        roles::resolve(sources.iter().map(|s| (s.name.as_str(), s.text.as_str())));
    role_ids
        .iter()
        .map(|id| {
            available
                .iter()
                .find(|role| role.id == *id)
                .cloned()
                .ok_or_else(|| StartReviewError::UnknownRole(id.clone()))
        })
        .collect()
}

/// Checks "one active run per pull request" and stores the new run in the same write.
fn register(
    deps: &Deps,
    input: &StartReviewInput,
    pull_request: &PullRequest,
) -> Result<Run, StartReviewError> {
    let run = Run {
        id: deps.run_ids.next(),
        pr: input.pr.clone(),
        title: pull_request.title.clone(),
        head_sha: pull_request.head_sha.clone(),
        merge_base: None,
        mode: input.mode,
        role_ids: input.role_ids.clone(),
        status: RunStatus::Preparing,
        started_at: deps.clock.now(),
        error: None,
        own_pr: pull_request.viewer_is_author,
        compose: Default::default(),
        posted_url: None,
    };
    runs::update(deps, |stored| {
        if let Some(active) = stored
            .values()
            .find(|other| other.pr == input.pr && other.status.is_active())
        {
            return Err(StartReviewError::ActiveRunExists(active.id.clone()));
        }
        stored.insert(run.id.as_str().to_owned(), run.clone());
        Ok(run.clone())
    })
}

struct Prepared {
    head_sha: Sha,
    merge_base: Sha,
}

/// Everything between a registered run and an open terminal; any failure abandons the run.
async fn prepare(
    deps: &Deps,
    run: &Run,
    pull_request: &PullRequest,
    roles: &[Role],
    settings: &Settings,
    clone: &Path,
) -> Result<Prepared, String> {
    let agent = settings.agents.first().ok_or("no agent is configured")?;
    let fetched = deps
        .vcs
        .fetch_pr(clone, &run.pr, &pull_request.base_ref)
        .await
        .map_err(|error| error.to_string())?;
    let worktree = deps.layout.worktree(&run.id);
    deps.vcs
        .add_worktree(clone, &fetched.head, &worktree)
        .await
        .map_err(|error| error.to_string())?;
    let diff_text = deps
        .vcs
        .diff(clone, &fetched.merge_base, &fetched.head)
        .await
        .map_err(|error| error.to_string())?;
    let diff = diff_parser::parse(&diff_text);
    let template = deps
        .roles
        .session_settings_template()
        .map_err(|error| error.to_string())?;

    let run_dir = deps.layout.run_dir(&run.id);
    let (run_dir_text, worktree_text) = (run_dir.to_string_lossy(), worktree.to_string_lossy());
    let files = run_folder::plan(
        &RunFolderInput {
            prompt: PromptInput {
                pr: &run.pr,
                title: &pull_request.title,
                description: &pull_request.description,
                head_ref: &pull_request.head_ref,
                base_ref: &pull_request.base_ref,
                head_sha: &fetched.head,
                mode: run.mode,
                role_ids: &run.role_ids,
                run_id: &run.id,
                run_dir: &run_dir_text,
                worktree: &worktree_text,
                review_language: &settings.review_language,
            },
            roles,
            diff: &diff,
            settings_template: &template,
        },
        &deps.config,
    )
    .map_err(|error| error.to_string())?;
    deps.run_files
        .write(&run.id, &files)
        .map_err(|error| error.to_string())?;
    deps.terminal
        .open(&run::launch(agent, &deps.layout, &run.id))
        .map_err(|error| error.to_string())?;
    Ok(Prepared {
        head_sha: fetched.head,
        merge_base: fetched.merge_base,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::abandon_run::abandon_run;
    use crate::fakes::{harness, sample_pr, Harness, FETCHED_HEAD, MERGE_BASE};
    use pollster::block_on;

    fn input(clone_path: Option<&str>) -> StartReviewInput {
        StartReviewInput {
            pr: sample_pr(),
            mode: Mode::Standard,
            role_ids: vec!["general".into()],
            clone_path: clone_path.map(str::to_owned),
        }
    }

    fn start(h: &Harness) -> Result<Run, StartReviewError> {
        block_on(start_review(&h.deps, input(Some("/code/web"))))
    }

    #[test]
    fn prepares_the_run_folder_and_opens_the_terminal() {
        let h = harness();
        let run = start(&h).expect("started");

        assert_eq!(run.status, RunStatus::Running);
        assert_eq!(run.id.as_str(), "run00001");
        assert_eq!(
            run.head_sha.as_str(),
            FETCHED_HEAD,
            "the fetched commit wins over the API answer"
        );
        assert_eq!(
            run.merge_base.as_ref().map(|sha| sha.as_str()),
            Some(MERGE_BASE)
        );
        assert_eq!(runs::get(&h.deps, &run.id).expect("stored"), run);

        let calls = h.vcs.calls.lock().expect("lock").clone();
        assert_eq!(
            calls,
            vec![
                "fetch /code/web #42 main".to_owned(),
                format!("worktree {FETCHED_HEAD} /data/.pr-zero/wt/run00001"),
                format!("diff {MERGE_BASE}..{FETCHED_HEAD}"),
            ]
        );

        let written = h.run_files.written.lock().expect("lock");
        let files = written.get("run00001").expect("run files");
        let prompt = &files
            .iter()
            .find(|f| f.path == "prompt.md")
            .expect("prompt")
            .content;
        assert!(prompt.contains("Run folder: /data/.pr-zero/runs/run00001"));
        assert!(prompt.contains(&format!("\"headSha\": \"{FETCHED_HEAD}\"")));
        assert!(files.iter().any(|f| f.path == "roles/general.md"));
        assert!(files.iter().any(|f| f.path == "diff/007.patch"));

        let launches = h.terminal.launches.lock().expect("lock");
        assert_eq!(launches.len(), 1);
        assert_eq!(
            launches[0].cwd,
            std::path::PathBuf::from("/data/.pr-zero/workspace")
        );
        assert_eq!(launches[0].program, "claude");
    }

    #[test]
    fn remembers_the_clone_for_the_next_review() {
        let h = harness();
        let first = start(&h).expect("started");
        abandon_run(&h.deps, &first.id).expect("abandoned");
        let second =
            block_on(start_review(&h.deps, input(None))).expect("clone path is remembered");
        assert_eq!(second.id.as_str(), "run00002");
    }

    #[test]
    fn allows_one_active_run_per_pull_request() {
        let h = harness();
        let first = start(&h).expect("started");
        assert_eq!(
            start(&h),
            Err(StartReviewError::ActiveRunExists(first.id.clone()))
        );
        assert_eq!(h.terminal.launches.lock().expect("lock").len(), 1);

        let mut other = input(Some("/code/web"));
        other.pr.number = 43;
        block_on(start_review(&h.deps, other)).expect("another pull request is independent");
    }

    #[test]
    fn refuses_to_start_without_prerequisites() {
        let h = harness();
        assert_eq!(
            block_on(start_review(&h.deps, input(None))),
            Err(StartReviewError::NoClone)
        );

        let mut no_roles = input(Some("/code/web"));
        no_roles.role_ids.clear();
        assert_eq!(
            block_on(start_review(&h.deps, no_roles)),
            Err(StartReviewError::NoRoles)
        );

        let mut unknown = input(Some("/code/web"));
        unknown.role_ids = vec!["general".into(), "astrology".into()];
        assert_eq!(
            block_on(start_review(&h.deps, unknown)),
            Err(StartReviewError::UnknownRole("astrology".into()))
        );

        *h.git_host.response.lock().expect("lock") = Err(GitHostError::NotFound);
        assert_eq!(
            start(&h),
            Err(StartReviewError::GitHost(GitHostError::NotFound))
        );

        assert!(
            runs::all(&h.deps).expect("runs").is_empty(),
            "nothing is registered"
        );
        assert!(h.terminal.launches.lock().expect("lock").is_empty());
    }

    #[test]
    fn a_failed_preparation_abandons_the_run_with_the_reason() {
        for step in ["fetch", "worktree", "diff", "write", "open"] {
            let h = harness();
            match step {
                "write" => h.run_files.fail_at.set(step),
                "open" => h.terminal.fail_at.set(step),
                _ => h.vcs.fail_at.set(step),
            }
            let Err(StartReviewError::PrepareFailed { run, message }) = start(&h) else {
                panic!("{step}: expected a preparation failure");
            };
            assert!(message.contains("broke"), "{step}: {message}");
            let stored = runs::get(&h.deps, &run).expect("stored");
            assert_eq!(stored.status, RunStatus::Abandoned, "{step}");
            assert_eq!(stored.error.as_deref(), Some(message.as_str()), "{step}");
            assert!(
                h.terminal.launches.lock().expect("lock").is_empty(),
                "{step}"
            );
            start(&h).expect_err("the failure repeats");
            assert_eq!(
                runs::all(&h.deps).expect("runs").len(),
                2,
                "{step}: a failed run does not block a retry"
            );
        }
    }
}
