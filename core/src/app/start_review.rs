//! Starts a review: fetch the PR, lay out the run folder, open the agent's terminal.

use std::path::Path;

use super::review_context::{gather, gather_re_review};
use super::runs::{self, StateError};
use super::{settings, Deps};
use crate::domain::pr::{PrRef, PullRequest, RunId, Sha};
use crate::domain::prompt::{Conventions, PromptInput, ReReviewPrompt};
use crate::domain::review::Mode;
use crate::domain::roles::{Role, RULES_COMPLIANCE};
use crate::domain::run::{self, Run};
use crate::domain::run_folder::{self, ReReviewFiles, RunFolderInput};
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
    /// None leaves the model to the agent's own default.
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StartReviewError {
    #[error("this pull request already has an active run")]
    ActiveRunExists(RunId),
    #[error("no local clone is known for this repository")]
    NoClone,
    #[error("no review role selected")]
    NoRoles,
    #[error("no agent is configured")]
    NoAgent,
    #[error("`{0}` is not a model name")]
    BadModel(String),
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
    if input.role_ids.is_empty() {
        return Err(StartReviewError::NoRoles);
    }
    if settings.agents.is_empty() {
        return Err(StartReviewError::NoAgent);
    }
    let model = match input.model.as_deref() {
        Some(text) => {
            Some(run::model_name(text).ok_or_else(|| StartReviewError::BadModel(text.to_owned()))?)
        }
        None => None,
    };

    let pull_request = deps.git_host.pr(&input.pr).await?;
    let run = register(deps, &input, model, &pull_request)?;

    match prepare(deps, &run, &pull_request, &settings, Path::new(&clone)).await {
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

/// Checks "one active run per pull request" and stores the new run in the same write.
fn register(
    deps: &Deps,
    input: &StartReviewInput,
    model: Option<String>,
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
        model,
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
    settings: &Settings,
    clone: &Path,
) -> Result<Prepared, String> {
    let agent = settings.agents.first().ok_or("no agent is configured")?;
    let context = gather(deps, &run.pr, &pull_request.base_ref, clone).await?;
    let roles = select_roles(&context.roles, &run.role_ids)?;
    // The rules role has nothing to check without rule files.
    let wants_rules = run.role_ids.iter().any(|id| id == RULES_COMPLIANCE);
    if wants_rules && context.rules.is_empty() {
        return Err("the base branch has no rule files for the rules role".to_owned());
    }
    let re_review = match run.mode {
        Mode::ReReview => Some(
            gather_re_review(deps, &run.pr, clone, &context)
                .await?
                .ok_or(
                    "nothing to re-review: no earlier review of yours, or nothing changed since",
                )?,
        ),
        _ => None,
    };

    let worktree = deps.layout.worktree(&run.id);
    deps.vcs
        .add_worktree(clone, &context.fetched.head, &worktree)
        .await
        .map_err(|error| error.to_string())?;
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
                head_sha: &context.fetched.head,
                mode: run.mode,
                role_ids: &run.role_ids,
                run_id: &run.id,
                run_dir: &run_dir_text,
                worktree: &worktree_text,
                review_language: &settings.review_language,
                conventions: Conventions {
                    notes: context.project_notes.is_some(),
                    rules: !context.rules.is_empty(),
                },
                re_review: re_review.as_ref().map(|data| ReReviewPrompt {
                    changes_known: data.changed.is_some(),
                }),
            },
            roles: &roles,
            // Every role gets the project's conventions; the rules role is the one that checks them.
            rules: &context.rules,
            re_review: re_review.as_ref().map(|data| ReReviewFiles {
                threads: &data.threads,
                changed: data.changed.as_deref(),
            }),
            diff: &context.diff,
            settings_template: &template,
            model: run.model.as_deref(),
            project_notes: context.project_notes.as_deref(),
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
        head_sha: context.fetched.head,
        merge_base: context.fetched.merge_base,
    })
}

fn select_roles(available: &[Role], role_ids: &[String]) -> Result<Vec<Role>, String> {
    role_ids
        .iter()
        .map(|id| {
            available
                .iter()
                .find(|role| role.id == *id)
                .cloned()
                .ok_or_else(|| format!("unknown review role `{id}`"))
        })
        .collect()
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
            model: None,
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
                format!("diff {MERGE_BASE}..{FETCHED_HEAD}"),
                "read-dir base-tip .review/roles".to_owned(),
                "read-dir base-tip .claude/rules".to_owned(),
                "read-dir base-tip .review/rules".to_owned(),
                "read-file base-tip .review/modes.yaml".to_owned(),
                "read-file base-tip CLAUDE.md".to_owned(),
                format!("worktree {FETCHED_HEAD} /data/.pr-zero/wt/run00001"),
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
    fn the_chosen_model_reaches_the_session_settings() {
        let h = harness();
        let run = block_on(start_review(
            &h.deps,
            StartReviewInput {
                model: Some(" sonnet ".into()),
                ..input(Some("/code/web"))
            },
        ))
        .expect("started");
        assert_eq!(run.model.as_deref(), Some("sonnet"));
        let written = h.run_files.written.lock().expect("lock");
        let settings = &written["run00001"]
            .iter()
            .find(|f| f.path == "session-settings.json")
            .expect("session settings")
            .content;
        assert!(settings.contains("\"model\": \"sonnet\""), "{settings}");
        drop(written);

        let bad = block_on(start_review(
            &h.deps,
            StartReviewInput {
                model: Some("sonnet --print".into()),
                ..input(None)
            },
        ));
        assert_eq!(
            bad,
            Err(StartReviewError::BadModel("sonnet --print".into()))
        );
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

    #[test]
    fn roles_and_rules_come_from_the_base_branch() {
        use crate::ports::vcs::RepoFile;
        let file = |name: &str, text: &str| RepoFile {
            name: name.into(),
            text: text.into(),
        };
        let h = harness();
        h.vcs.put_dir(
            ".review/roles",
            vec![file("general.md", "---\nid: general\n---\nTEAM GENERAL")],
        );
        h.vcs
            .put_dir(".claude/rules", vec![file("style.md", "# Style rule")]);
        h.vcs
            .put_dir(".review/rules", vec![file("style.md", "# Review rule")]);

        let mut with_rules = input(Some("/code/web"));
        with_rules.role_ids = vec!["general".into(), "rules-compliance".into()];
        let run = block_on(start_review(&h.deps, with_rules)).expect("started");

        let written = h.run_files.written.lock().expect("lock");
        let files = written.get(run.id.as_str()).expect("run files");
        let content = |path: &str| {
            files
                .iter()
                .find(|f| f.path == path)
                .map(|f| f.content.as_str())
        };
        assert_eq!(
            content("roles/general.md"),
            Some("TEAM GENERAL"),
            "the team's role overrides the built-in"
        );
        assert!(content("roles/rules-compliance.md").is_some());
        assert_eq!(content("rules/claude-rules/style.md"), Some("# Style rule"));
        assert_eq!(
            content("rules/review-rules/style.md"),
            Some("# Review rule")
        );
    }

    #[test]
    fn every_role_gets_the_conventions_of_the_base_branch() {
        use crate::ports::vcs::RepoFile;
        let h = harness();
        h.vcs.put_dir(
            ".claude/rules",
            vec![RepoFile {
                name: "style.md".into(),
                text: "# Style".into(),
            }],
        );
        h.vcs
            .files
            .lock()
            .expect("lock")
            .insert("CLAUDE.md".into(), "# Project notes".into());
        let run = start(&h).expect("started without the rules role");
        let written = h.run_files.written.lock().expect("lock");
        let files = written.get(run.id.as_str()).expect("run files");
        let content = |path: &str| {
            files
                .iter()
                .find(|f| f.path == path)
                .map(|f| f.content.as_str())
        };
        assert_eq!(content("rules/claude-rules/style.md"), Some("# Style"));
        assert_eq!(content("context/CLAUDE.md"), Some("# Project notes"));
        let prompt = content("prompt.md").expect("prompt");
        assert!(prompt.contains("`context/CLAUDE.md` and the files in `rules/`"));
    }

    #[test]
    fn without_conventions_the_prompt_does_not_mention_them() {
        let h = harness();
        let run = start(&h).expect("started");
        let written = h.run_files.written.lock().expect("lock");
        let files = written.get(run.id.as_str()).expect("run files");
        assert!(files
            .iter()
            .all(|f| !f.path.starts_with("rules/") && !f.path.starts_with("context/")));
        let prompt = files
            .iter()
            .find(|f| f.path == "prompt.md")
            .expect("prompt");
        assert!(!prompt.content.contains("# Project conventions"));
    }

    #[test]
    fn unusable_role_choices_abandon_the_run() {
        let cases = [
            ("astrology", "unknown review role"),
            ("rules-compliance", "no rule files"),
        ];
        for (role, reason) in cases {
            let h = harness();
            let mut bad = input(Some("/code/web"));
            bad.role_ids = vec!["general".into(), role.into()];
            let Err(StartReviewError::PrepareFailed { run, message }) =
                block_on(start_review(&h.deps, bad))
            else {
                panic!("{role}: expected a preparation failure");
            };
            assert!(message.contains(reason), "{role}: {message}");
            assert_eq!(
                runs::get(&h.deps, &run).expect("stored").status,
                RunStatus::Abandoned
            );
            assert!(
                h.terminal.launches.lock().expect("lock").is_empty(),
                "{role}"
            );
        }
    }

    fn re_review_input() -> StartReviewInput {
        StartReviewInput {
            mode: Mode::ReReview,
            ..input(Some("/code/web"))
        }
    }

    fn reviewed_before(h: &Harness) {
        use crate::domain::inbox::tests::review;
        use crate::domain::inbox::ReviewState;
        use crate::domain::rereview::PreviousThread;
        *h.git_host.my_reviews.lock().expect("lock") = vec![review(
            "r1",
            ReviewState::ChangesRequested,
            true,
            Some(crate::fakes::REVIEWED),
        )];
        *h.git_host.threads.lock().expect("lock") = vec![PreviousThread {
            id: "t1".into(),
            path: "src/users/service.ts".into(),
            line: Some(13),
            body: "Use a parameter.".into(),
            resolved: false,
            outdated: false,
        }];
    }

    #[test]
    fn a_re_review_hands_over_earlier_comments_and_what_changed() {
        let h = harness();
        reviewed_before(&h);
        let run = block_on(start_review(&h.deps, re_review_input())).expect("started");
        assert_eq!(run.mode, Mode::ReReview);

        let written = h.run_files.written.lock().expect("lock");
        let files = written.get(run.id.as_str()).expect("run files");
        let content = |path: &str| {
            files
                .iter()
                .find(|f| f.path == path)
                .map(|f| f.content.as_str())
                .unwrap_or("")
        };
        assert!(content("previous.json").contains("Use a parameter."));
        assert!(content("diff/index.md").contains("- src/users/service.ts: 23-27"));
        assert!(content("prompt.md").contains("# Re-review"));
        assert!(content("prompt.md").contains("Mode: re-review"));
        let calls = h.vcs.calls.lock().expect("lock");
        assert!(
            calls.contains(&format!("diff reviewed-sha..{FETCHED_HEAD}")),
            "{calls:?}"
        );
    }

    #[test]
    fn a_rewritten_history_turns_the_re_review_into_a_full_one() {
        let h = harness();
        reviewed_before(&h);
        h.vcs.fail_at.set("commit-gone");
        let run = block_on(start_review(&h.deps, re_review_input())).expect("started");
        let written = h.run_files.written.lock().expect("lock");
        let files = written.get(run.id.as_str()).expect("run files");
        let content = |path: &str| {
            files
                .iter()
                .find(|f| f.path == path)
                .map(|f| f.content.as_str())
                .unwrap_or("")
        };
        assert!(content("prompt.md").contains("review the whole diff again"));
        assert!(!content("diff/index.md").contains("Changed since the last review"));
        assert!(
            content("previous.json").contains("t1"),
            "earlier comments are still judged"
        );
    }

    #[test]
    fn a_re_review_needs_an_earlier_review() {
        let h = harness();
        let Err(StartReviewError::PrepareFailed { message, .. }) =
            block_on(start_review(&h.deps, re_review_input()))
        else {
            panic!("expected a preparation failure");
        };
        assert!(message.contains("nothing to re-review"), "{message}");
    }
}
