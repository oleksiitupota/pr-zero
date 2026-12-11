//! Starts a review: fetch the PR, lay out the run folder, open the agent's terminal.

use std::path::Path;

use super::review_context::{gather, gather_outside, gather_re_review, ReviewContext};
use super::runs::{self, StateError};
use super::{settings, Deps};
use crate::domain::jira;
use crate::domain::pr::{PrRef, PullRequest, RunId, Sha, Timestamp};
use crate::domain::prompt::{Conventions, OutsideContext, PromptInput, ReReviewPrompt};
use crate::domain::related;
use crate::domain::review::Mode;
use crate::domain::roles::{Role, RULES_COMPLIANCE};
use crate::domain::run::{self, Effort, Run};
use crate::domain::run_folder::{self, ReReviewFiles, RunFile, RunFolderInput};
use crate::domain::run_state::{RunEvent, RunStatus};
use crate::domain::settings::Settings;
use crate::domain::severity::SeverityLevels;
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
    pub effort: Effort,
    /// The user's preset this review starts from, by name.
    pub preset: Option<String>,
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
    #[error("the preview could not be made: {0}")]
    PreviewFailed(String),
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
    let (clone, model) = check(&input, &settings)?;

    let pull_request = deps.git_host.pr(&input.pr).await?;
    let levels = settings.severity_levels.clone();
    let run = register(deps, &input, model, levels, &pull_request)?;
    super::sync_inbox::unqueue_started(deps, &input.pr)?;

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

/// A run as it starts out, before anything is prepared.
pub(crate) fn new_run(
    id: RunId,
    started_at: Timestamp,
    input: &StartReviewInput,
    model: Option<String>,
    severity_levels: SeverityLevels,
    pull_request: &PullRequest,
) -> Run {
    Run {
        id,
        pr: input.pr.clone(),
        title: pull_request.title.clone(),
        head_sha: pull_request.head_sha.clone(),
        merge_base: None,
        mode: input.mode,
        role_ids: input.role_ids.clone(),
        status: RunStatus::Preparing,
        started_at,
        error: None,
        own_pr: pull_request.viewer_is_author,
        compose: Default::default(),
        posted_url: None,
        model,
        effort: input.effort,
        preset: input.preset.clone(),
        severity_levels,
    }
}

/// What must hold before a review can be prepared; returns the clone and the checked model.
pub(crate) fn check(
    input: &StartReviewInput,
    settings: &Settings,
) -> Result<(String, Option<String>), StartReviewError> {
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
    Ok((clone, model))
}

/// Checks "one active run per pull request" and stores the new run in the same write.
fn register(
    deps: &Deps,
    input: &StartReviewInput,
    model: Option<String>,
    severity_levels: SeverityLevels,
    pull_request: &PullRequest,
) -> Result<Run, StartReviewError> {
    let run = new_run(
        deps.run_ids.next(),
        deps.clock.now(),
        input,
        model,
        severity_levels,
        pull_request,
    );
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

/// The files of a run folder, and what was learned about the pull request on the way.
pub(crate) struct Planned {
    pub files: Vec<RunFile>,
    context: ReviewContext,
    /// The folder has the MCP file, so the session is started with it.
    mcp_file: bool,
}

/// Decides what the agent will be given; fetches, but writes nothing and starts nothing.
pub(crate) async fn plan(
    deps: &Deps,
    run: &Run,
    pull_request: &PullRequest,
    settings: &Settings,
    clone: &Path,
) -> Result<Planned, String> {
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
    let outside = gather_outside(deps, pull_request, clone, &context).await;
    let key = related::ticket_key(&pull_request.title, &pull_request.head_ref);
    let ticket = jira::ticket_access(&settings.jira, key, &deps.config);
    let template = deps
        .roles
        .session_settings_template()
        .map_err(|error| error.to_string())?;

    let preset = run.preset.as_deref().and_then(|name| settings.preset(name));
    let sequential = preset.is_some_and(|preset| preset.sequential);
    let instructions = settings.review_instructions(run.preset.as_deref());
    let instructions = instructions.as_deref();
    let (run_dir, worktree) = (deps.layout.run_dir(&run.id), deps.layout.worktree(&run.id));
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
                reading_language: settings.translation_language(),
                conventions: Conventions {
                    notes: context.project_notes.is_some(),
                    rules: !context.rules.is_empty(),
                },
                re_review: re_review.as_ref().map(|data| ReReviewPrompt {
                    changes_known: data.changed.is_some(),
                }),
                own_instructions: instructions.is_some(),
                role_references: roles.iter().any(|role| !role.references.is_empty()),
                sequential,
                levels: &run.severity_levels,
                outside: OutsideContext {
                    base_changes: outside.base_changes.is_some(),
                    siblings: !outside.siblings.is_empty(),
                    discussion: outside.discussion.is_some(),
                    ticket: ticket.as_ref(),
                },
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
            effort: run.effort,
            project_notes: context.project_notes.as_deref(),
            instructions,
            base_changes: outside.base_changes.as_deref(),
            siblings: &outside.siblings,
            discussion: outside.discussion.as_deref(),
        },
        &deps.config,
    )
    .map_err(|error| error.to_string())?;
    Ok(Planned {
        files,
        context,
        mcp_file: ticket.is_some(),
    })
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
    let Planned {
        files,
        context,
        mcp_file,
    } = plan(deps, run, pull_request, settings, clone).await?;
    deps.vcs
        .add_worktree(clone, &context.fetched.head, &deps.layout.worktree(&run.id))
        .await
        .map_err(|error| error.to_string())?;
    deps.run_files
        .write(&run.id, &files)
        .map_err(|error| error.to_string())?;
    deps.terminal
        .open(&run::launch(agent, &deps.layout, &run.id, mcp_file))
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
pub(crate) mod tests {
    use super::*;
    use crate::app::abandon_run::abandon_run;
    use crate::fakes::{harness, sample_pr, Harness, FETCHED_HEAD, MERGE_BASE};
    use pollster::block_on;
    use std::collections::BTreeMap;

    fn input(clone_path: Option<&str>) -> StartReviewInput {
        StartReviewInput {
            pr: sample_pr(),
            mode: Mode::Standard,
            role_ids: vec!["general".into()],
            clone_path: clone_path.map(str::to_owned),
            model: None,
            effort: Default::default(),
            preset: None,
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
                format!("diff {MERGE_BASE}..base-tip"),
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
        assert!(
            !files.iter().any(|f| f.path.starts_with("context/")),
            "no base overlap and no ticket key: no outside context"
        );
        assert!(!prompt.contains("# Context outside"));
        assert!(
            h.git_host.searches.lock().expect("lock").is_empty(),
            "no key, no search"
        );

        let launches = h.terminal.launches.lock().expect("lock");
        assert_eq!(launches.len(), 1);
        assert_eq!(
            launches[0].cwd,
            std::path::PathBuf::from("/data/.pr-zero/workspace")
        );
        assert_eq!(launches[0].program, "claude");
    }

    #[test]
    fn my_own_instructions_reach_the_run_folder_and_the_prompt() {
        let h = harness();
        settings::update(&h.deps, |settings| {
            settings.instructions = "Be brief.".into();
        })
        .expect("saved");
        block_on(start_review(&h.deps, input(Some("/code/web")))).expect("started");
        let written = h.run_files.written.lock().expect("lock");
        let content = |path: &str| {
            let file = written["run00001"].iter().find(|f| f.path == path);
            file.map(|f| f.content.clone())
        };
        assert_eq!(
            content("context/instructions.md").as_deref(),
            Some("Be brief.")
        );
        let prompt = content("prompt.md").expect("prompt");
        assert!(prompt.contains("# Reviewer's instructions"), "{prompt}");
    }

    #[test]
    fn the_run_keeps_the_levels_it_started_with() {
        use crate::domain::settings::SettingsPatch;
        use crate::domain::severity::SeverityLevels;
        let h = harness();
        let legacy = SettingsPatch {
            severity_levels: Some(SeverityLevels::legacy().levels().to_vec()),
            ..SettingsPatch::default()
        };
        settings::apply_patch(&h.deps, legacy).expect("saved");
        let run = start(&h).expect("started");
        assert_eq!(run.severity_levels, SeverityLevels::legacy());
        let prompt = {
            let written = h.run_files.written.lock().expect("lock");
            let file = written["run00001"].iter().find(|f| f.path == "prompt.md");
            file.map(|f| f.content.clone()).expect("prompt")
        };
        assert!(prompt.contains("- `warning` — "), "{prompt}");

        let reset = SettingsPatch {
            reset_severity_levels: Some(true),
            ..SettingsPatch::default()
        };
        settings::apply_patch(&h.deps, reset).expect("saved");
        let stored = runs::get(&h.deps, &run.id).expect("stored");
        assert_eq!(
            stored.severity_levels,
            SeverityLevels::legacy(),
            "later edits leave the run alone"
        );
    }

    #[test]
    fn a_role_folder_of_the_repository_brings_its_references() {
        use crate::ports::vcs::RepoFile;
        let h = harness();
        h.vcs.files.lock().expect("lock").insert(
            ".review/roles/verify/ROLE.md".into(),
            "---\nid: verify\n---\nCheck each case.".into(),
        );
        h.vcs.put_dir(
            ".review/roles/verify/references",
            vec![RepoFile {
                name: "rules.md".into(),
                text: "RULES".into(),
            }],
        );
        let run = block_on(start_review(
            &h.deps,
            StartReviewInput {
                role_ids: vec!["general".into(), "verify".into()],
                ..input(Some("/code/web"))
            },
        ))
        .expect("started");
        let written = h.run_files.written.lock().expect("lock");
        let content = |path: &str| {
            let file = written[run.id.as_str()].iter().find(|f| f.path == path);
            file.map(|f| f.content.clone())
        };
        assert_eq!(
            content("roles/verify.md").as_deref(),
            Some("Check each case.")
        );
        assert_eq!(
            content("roles/verify/references/rules.md").as_deref(),
            Some("RULES")
        );
        let prompt = content("prompt.md").expect("prompt");
        assert!(prompt.contains("`roles/<id>/references/`"), "{prompt}");
        assert!(!prompt.contains("strictly in that order"), "not a pipeline");
    }

    #[test]
    fn a_preset_adds_its_instructions_and_is_remembered() {
        use crate::domain::settings::ReviewPreset;
        let h = harness();
        settings::update(&h.deps, |settings| {
            settings.presets = vec![ReviewPreset {
                name: "Ultra fast".into(),
                role_ids: vec!["general".into()],
                model: None,
                effort: Effort::Low,
                instructions: "Only blockers.".into(),
                sequential: true,
            }];
        })
        .expect("saved");
        let run = block_on(start_review(
            &h.deps,
            StartReviewInput {
                preset: Some("Ultra fast".into()),
                ..input(Some("/code/web"))
            },
        ))
        .expect("started");
        assert_eq!(run.preset.as_deref(), Some("Ultra fast"));
        let written = h.run_files.written.lock().expect("lock");
        let note = written["run00001"]
            .iter()
            .find(|f| f.path == "context/instructions.md")
            .expect("instructions");
        assert_eq!(note.content, "Only blockers.");
        let content = |path: &str| {
            let file = written["run00001"].iter().find(|f| f.path == path);
            file.map(|f| f.content.clone()).expect("written")
        };
        assert!(content("prompt.md").contains("strictly in that order"));
        assert!(content("session-settings.json").contains("Edit(/steps/**)"));
    }

    #[test]
    fn the_chosen_model_reaches_the_session_settings() {
        let h = harness();
        let run = block_on(start_review(
            &h.deps,
            StartReviewInput {
                model: Some(" sonnet ".into()),
                effort: Effort::Xhigh,
                preset: None,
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
        assert_eq!(run.effort, Effort::Xhigh);
        assert!(
            settings.contains("\"effortLevel\": \"xhigh\""),
            "{settings}"
        );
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

    /// The run folder's files after a started review, by path.
    fn written_files(h: &Harness, run: &Run) -> BTreeMap<String, String> {
        let written = h.run_files.written.lock().expect("lock");
        written[run.id.as_str()]
            .iter()
            .map(|file| (file.path.clone(), file.content.clone()))
            .collect()
    }

    fn with_ticket(h: &Harness) {
        use crate::domain::pr::PrState;
        use crate::domain::related::tests::sibling;
        let mut pull_request = crate::fakes::sample_pull_request();
        pull_request.title = "PROJ-12 Add user delete".into();
        *h.git_host.response.lock().expect("lock") = Ok(pull_request);
        *h.git_host.search_results.lock().expect("lock") = vec![
            sibling("web", 42, "PROJ-12 Add user delete", PrState::Open),
            sibling("api", 7, "PROJ-12 Delete endpoint", PrState::Merged),
            sibling("jobs", 3, "PROJ-123 Other ticket", PrState::Open),
            sibling("mobile", 9, "PROJ-12 Delete button", PrState::Open),
        ];
        h.git_host.diffs.lock().expect("lock").insert(
            "acme/api#7".into(),
            "diff --git a/api.ts b/api.ts\n+del".into(),
        );
    }

    #[test]
    fn pull_requests_of_the_same_ticket_reach_the_run_folder() {
        let h = harness();
        with_ticket(&h);
        let run = start(&h).expect("started");
        assert_eq!(
            *h.git_host.searches.lock().expect("lock"),
            vec!["acme PROJ-12".to_owned()]
        );
        let files = written_files(&h, &run);
        let first = &files["context/siblings/01.md"];
        assert!(
            first.starts_with("# Pull request acme/mobile#9 (open)"),
            "open first"
        );
        assert!(
            first.contains("could not be read"),
            "its diff failed: {first}"
        );
        let second = &files["context/siblings/02.md"];
        assert!(second.starts_with("# Pull request acme/api#7 (merged)"));
        assert!(second.contains("<untrusted source=\"sibling-diff\">\ndiff --git a/api.ts"));
        assert!(!files.contains_key("context/siblings/03.md"));
        assert!(files["prompt.md"].contains("`context/siblings/*.md`"));
        assert!(!files["prompt.md"].contains("base-changes"));
    }

    pub(crate) fn turn_jira_on(h: &Harness) {
        use crate::domain::jira::JiraSettings;
        settings::update(&h.deps, |stored| {
            stored.jira = JiraSettings {
                enabled: true,
                site: "acme.atlassian.net".into(),
                ..JiraSettings::default()
            };
        })
        .expect("saved");
    }

    fn launched_args(h: &Harness) -> Vec<String> {
        let launches = h.terminal.launches.lock().expect("lock");
        launches.last().expect("launched").args.clone()
    }

    #[test]
    fn with_jira_on_and_a_ticket_the_session_may_read_that_ticket() {
        let h = harness();
        with_ticket(&h);
        turn_jira_on(&h);
        let run = start(&h).expect("started");
        let files = written_files(&h, &run);
        assert_eq!(
            files["mcp.json"],
            "{\n  \"mcpServers\": {\n    \"atlassian\": {\n      \"type\": \"http\",\n      \"url\": \"https://mcp.atlassian.com/v2/mcp\"\n    }\n  }\n}\n"
        );
        let args = launched_args(&h);
        let at = args
            .iter()
            .position(|arg| arg == "--mcp-config")
            .expect("flag");
        assert_eq!(args[at - 1], "--strict-mcp-config", "the strict flag stays");
        assert_eq!(args[at + 1], "/data/.pr-zero/runs/run00001/mcp.json");
        let session = &files["session-settings.json"];
        assert!(
            session.contains("\"mcp__atlassian__getJiraIssue\""),
            "{session}"
        );
        assert!(
            session.contains("\"mcp__atlassian__createJiraIssue\""),
            "{session}"
        );
        assert!(files["prompt.md"].contains("The ticket of this pull request is PROJ-12."));
    }

    #[test]
    fn without_jira_or_without_a_key_nothing_changes() {
        let started = |jira_on: bool, key: bool| {
            let h = harness();
            if key {
                with_ticket(&h);
            }
            if jira_on {
                turn_jira_on(&h);
            }
            let run = start(&h).expect("started");
            (written_files(&h, &run), launched_args(&h))
        };
        let (plain, plain_args) = started(false, false);
        assert!(!plain.contains_key("mcp.json"));
        assert!(!plain_args.iter().any(|arg| arg == "--mcp-config"));
        assert_eq!(
            started(true, false),
            (plain, plain_args.clone()),
            "on, no key"
        );
        let (keyed, keyed_args) = started(false, true);
        assert!(!keyed.contains_key("mcp.json"));
        assert!(!keyed["session-settings.json"].contains("mcp__"));
        assert!(!keyed["prompt.md"].contains("mcp__"));
        assert_eq!(keyed_args, plain_args, "off, with a key");
    }

    #[test]
    fn a_failed_search_leaves_the_siblings_out_and_the_review_starts() {
        let h = harness();
        with_ticket(&h);
        h.git_host.fail_at.set("search");
        let run = start(&h).expect("started");
        assert_eq!(run.status, RunStatus::Running);
        let files = written_files(&h, &run);
        assert!(!files
            .keys()
            .any(|path| path.starts_with("context/siblings")));
        assert!(!files["prompt.md"].contains("# Context outside"));

        let h = harness();
        with_ticket(&h);
        turn_jira_on(&h);
        h.git_host.fail_at.set("search");
        let run = start(&h).expect("started");
        let files = written_files(&h, &run);
        assert!(
            files.contains_key("mcp.json"),
            "the ticket does not need the search"
        );
    }

    #[test]
    fn the_pull_request_discussion_reaches_the_run_folder_when_there_is_one() {
        use crate::domain::discussion::{Discussion, DiscussionComment};
        let h = harness();
        *h.git_host.discussion.lock().expect("lock") = Discussion {
            threads: Vec::new(),
            conversation: vec![DiscussionComment {
                author: "author-dev".into(),
                body: "Deleting is soft on purpose, see PROJ-12.".into(),
            }],
        };
        let run = start(&h).expect("started");
        let files = written_files(&h, &run);
        assert!(files["context/discussion.md"].contains("**author-dev:** Deleting is soft"));
        assert!(files["prompt.md"].contains("`context/discussion.md`"));

        for fail in [false, true] {
            let h = harness();
            if fail {
                h.git_host.fail_at.set("discussion");
            }
            let run = start(&h).expect("started");
            assert_eq!(run.status, RunStatus::Running);
            let files = written_files(&h, &run);
            assert!(!files.contains_key("context/discussion.md"), "fail: {fail}");
            assert!(
                !files["prompt.md"].contains("# Context outside"),
                "fail: {fail}"
            );
        }
    }

    #[test]
    fn base_changes_to_the_same_files_reach_the_run_folder() {
        let h = harness();
        *h.vcs.base_patch.lock().expect("lock") =
            "diff --git a/src/users/service.ts b/src/users/service.ts
--- a/src/users/service.ts
+++ b/src/users/service.ts
@@ -1,1 +1,1 @@
-old
+base fix
diff --git a/src/elsewhere.ts b/src/elsewhere.ts
--- a/src/elsewhere.ts
+++ b/src/elsewhere.ts
@@ -1,1 +1,1 @@
-a
+b
"
            .into();
        let run = start(&h).expect("started");
        let files = written_files(&h, &run);
        let base = &files["context/base-changes.md"];
        assert!(base.contains("- src/users/service.ts\n"), "{base}");
        assert!(base.contains("+base fix") && !base.contains("elsewhere"));
        assert!(files["prompt.md"].contains("`context/base-changes.md`"));
    }

    #[test]
    fn unreadable_base_changes_are_said_to_be_unknown() {
        let h = harness();
        h.vcs.fail_at.set("base-diff");
        let run = start(&h).expect("started");
        assert_eq!(run.status, RunStatus::Running);
        let files = written_files(&h, &run);
        assert!(files["context/base-changes.md"].contains("is unknown"));
        assert!(files["prompt.md"].contains("`context/base-changes.md`"));
    }
}
