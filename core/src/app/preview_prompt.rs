//! Shows what the agent would be given for a review, without starting one.

use std::path::Path;

use serde::Serialize;

use super::start_review::{check, new_run, plan, StartReviewError, StartReviewInput};
use super::{settings, Deps};
use crate::domain::pr::RunId;
use crate::domain::run_folder::PROMPT_FILE;

/// Stands in for the run id in the paths the preview shows.
const PREVIEW_RUN: &str = "preview";
/// Folders of the run folder that hold instructions; the diff and the machine files are left out.
const SHOWN_DIRS: [&str; 3] = ["roles/", "context/", "rules/"];

/// A text file of the run folder as the agent would read it; untrusted where the PR is quoted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PreviewFile {
    pub path: String,
    pub content: String,
}

/// The prompt first, then roles, the user's and the project's instructions, and rules.
pub async fn preview_prompt(
    deps: &Deps,
    input: StartReviewInput,
) -> Result<Vec<PreviewFile>, StartReviewError> {
    let settings = settings::load(deps)?;
    let (clone, model) = check(&input, &settings)?;
    let pull_request = deps.git_host.pr(&input.pr).await?;
    let run = new_run(
        RunId::new(PREVIEW_RUN),
        deps.clock.now(),
        &input,
        model,
        settings.severity_levels.clone(),
        &pull_request,
    );
    let planned = plan(deps, &run, &pull_request, &settings, Path::new(&clone))
        .await
        .map_err(StartReviewError::PreviewFailed)?;
    let shown =
        |path: &str| path == PROMPT_FILE || SHOWN_DIRS.iter().any(|dir| path.starts_with(dir));
    Ok(planned
        .files
        .into_iter()
        .filter(|file| shown(&file.path))
        .map(|file| PreviewFile {
            path: file.path,
            content: file.content,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::runs;
    use crate::domain::review::Mode;
    use crate::fakes::{harness, sample_pr};
    use pollster::block_on;

    fn input(roles: &[&str]) -> StartReviewInput {
        StartReviewInput {
            pr: sample_pr(),
            mode: Mode::Standard,
            role_ids: roles.iter().map(|id| (*id).to_owned()).collect(),
            clone_path: None,
            model: None,
            effort: Default::default(),
            preset: None,
        }
    }

    #[test]
    fn shows_the_instructions_and_starts_nothing() {
        let h = harness();
        settings::set_clone(&h.deps, &sample_pr(), "/code/web").expect("clone");
        settings::update(&h.deps, |settings| {
            settings.instructions = "Be brief.".into();
        })
        .expect("saved");

        let files =
            block_on(preview_prompt(&h.deps, input(&["general", "security"]))).expect("preview");
        let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "prompt.md",
                "roles/general.md",
                "roles/security.md",
                "context/instructions.md"
            ]
        );
        assert!(files[0].content.contains("# Reviewer's instructions"));
        assert_eq!(files[3].content, "Be brief.");

        assert!(
            runs::all(&h.deps).expect("runs").is_empty(),
            "no run is stored"
        );
        assert!(h.run_files.written.lock().expect("lock").is_empty());
        assert!(h.terminal.launches.lock().expect("lock").is_empty());
    }

    #[test]
    fn needs_what_a_start_needs() {
        let h = harness();
        assert_eq!(
            block_on(preview_prompt(&h.deps, input(&["general"]))),
            Err(StartReviewError::NoClone)
        );
        settings::set_clone(&h.deps, &sample_pr(), "/code/web").expect("clone");
        assert_eq!(
            block_on(preview_prompt(&h.deps, input(&[]))),
            Err(StartReviewError::NoRoles)
        );
        assert!(matches!(
            block_on(preview_prompt(&h.deps, input(&["nope"]))),
            Err(StartReviewError::PreviewFailed(_))
        ));
    }
}
