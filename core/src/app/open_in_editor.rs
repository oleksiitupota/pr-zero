//! Opens code in the user's editor: what a run reviewed, or the user's own clone of a repository.

use super::runs::{self, StateError};
use super::{settings, Deps};
use std::path::Path;

use crate::domain::pr::{PrRef, RunId};
use crate::ports::editor::EditorError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OpenInEditorError {
    #[error(transparent)]
    State(#[from] StateError),
    #[error("no code editor was found")]
    NoEditor,
    #[error("the code of this run is no longer on disk")]
    CodeGone,
    #[error("no local clone is known for this repository")]
    NoClone,
    #[error("the editor could not be started: {0}")]
    Failed(String),
}

impl From<EditorError> for OpenInEditorError {
    fn from(error: EditorError) -> Self {
        match error {
            EditorError::FolderMissing => Self::CodeGone,
            EditorError::NotFound => Self::NoEditor,
            EditorError::Failed(reason) => Self::Failed(reason),
        }
    }
}

pub async fn open_in_editor(deps: &Deps, run_id: &RunId) -> Result<(), OpenInEditorError> {
    let run = runs::get(deps, run_id)?;
    let code = deps.layout.worktree(&run.id);
    open(deps, settings::load(deps)?.editor, &code).await
}

/// The clone is opened as it is, on whatever branch the user has checked out.
pub async fn open_clone_in_editor(deps: &Deps, pr: &PrRef) -> Result<(), OpenInEditorError> {
    let settings = settings::load(deps)?;
    let clone = settings
        .clones
        .get(&pr.slug())
        .cloned()
        .ok_or(OpenInEditorError::NoClone)?;
    open(deps, settings.editor, Path::new(&clone)).await
}

async fn open(deps: &Deps, chosen: Option<String>, folder: &Path) -> Result<(), OpenInEditorError> {
    let command = match chosen {
        Some(chosen) => chosen,
        // Nothing chosen: the first well-known editor on this machine will do.
        None => {
            let found = deps.editor.installed().await.into_iter().next();
            found.ok_or(OpenInEditorError::NoEditor)?.command
        }
    };
    Ok(deps.editor.open(&command, folder).await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::start_review::{start_review, StartReviewInput};
    use crate::domain::review::Mode;
    use crate::domain::settings::EditorChoice;
    use crate::fakes::{harness, sample_pr, Harness};
    use pollster::block_on;
    use std::path::PathBuf;

    fn started(h: &Harness) -> RunId {
        let input = StartReviewInput {
            pr: sample_pr(),
            mode: Mode::Standard,
            role_ids: vec!["general".into()],
            clone_path: Some("/code/web".into()),
            model: None,
            effort: Default::default(),
            preset: None,
        };
        block_on(start_review(&h.deps, input)).expect("started").id
    }

    fn found(h: &Harness, commands: &[&str]) {
        *h.editor.installed.lock().expect("lock") = commands
            .iter()
            .map(|command| EditorChoice {
                name: command.to_uppercase(),
                command: (*command).to_owned(),
            })
            .collect();
    }

    #[test]
    fn opens_the_code_of_the_run_in_the_chosen_or_the_first_found_editor() {
        let h = harness();
        let run = started(&h);
        let code = PathBuf::from(format!("/data/.pr-zero/wt/{}", run.as_str()));
        found(&h, &["code", "zed"]);

        block_on(open_in_editor(&h.deps, &run)).expect("opened");
        settings::update(&h.deps, |settings| settings.editor = Some("cursor".into()))
            .expect("saved");
        block_on(open_in_editor(&h.deps, &run)).expect("opened");

        let opened = h.editor.opened.lock().expect("lock");
        assert_eq!(
            *opened,
            vec![
                ("code".to_owned(), code.clone()),
                ("cursor".to_owned(), code)
            ]
        );
    }

    #[test]
    fn says_what_is_missing_instead_of_doing_nothing() {
        let h = harness();
        let run = started(&h);
        assert_eq!(
            block_on(open_in_editor(&h.deps, &run)),
            Err(OpenInEditorError::NoEditor),
            "nothing chosen and nothing found"
        );
        assert_eq!(
            block_on(open_in_editor(&h.deps, &RunId::new("no-such-run"))),
            Err(OpenInEditorError::State(StateError::UnknownRun))
        );
        found(&h, &["code"]);
        let code = h.deps.layout.worktree(&run);
        h.editor.missing.lock().expect("lock").push(code);
        assert_eq!(
            block_on(open_in_editor(&h.deps, &run)),
            Err(OpenInEditorError::CodeGone)
        );
        assert!(h.editor.opened.lock().expect("lock").is_empty());
    }

    #[test]
    fn opens_the_users_own_clone_of_a_repository() {
        let h = harness();
        found(&h, &["code"]);
        assert_eq!(
            block_on(open_clone_in_editor(&h.deps, &sample_pr())),
            Err(OpenInEditorError::NoClone)
        );
        settings::set_clone(&h.deps, &sample_pr(), "/code/web").expect("saved");
        block_on(open_clone_in_editor(&h.deps, &sample_pr())).expect("opened");
        assert_eq!(
            *h.editor.opened.lock().expect("lock"),
            vec![("code".to_owned(), PathBuf::from("/code/web"))]
        );
    }
}
