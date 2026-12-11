//! IPC surface: commands, events and DTOs, with TS bindings generated from them.

pub mod commands;
pub mod dto;
pub mod error;
pub mod events;

use tauri_specta::{collect_commands, collect_events, Builder};

pub fn builder() -> Builder<tauri::Wry> {
    Builder::new()
        .commands(collect_commands![
            commands::app_info,
            commands::lookup_pr,
            commands::review_options,
            commands::start_review,
            commands::list_runs,
            commands::load_review,
            commands::abandon_run,
            commands::restart_run,
            commands::update_compose,
            commands::post_review,
            commands::preview_review,
            commands::check_drift,
            commands::get_inbox,
            commands::refresh_inbox,
            commands::inbox_status,
            commands::set_pr_hidden,
            commands::set_pr_queued,
            commands::set_repo_shown,
            commands::change_repo_list,
            commands::open_in_browser,
            commands::open_in_editor,
            commands::open_clone_in_editor,
            commands::installed_editors,
            commands::pick_folder,
            commands::model_aliases,
            commands::effort_levels,
            commands::review_languages,
            commands::preview_prompt,
            commands::mode_settings,
            commands::save_mode_settings,
            commands::list_roles,
            commands::new_role,
            commands::read_role,
            commands::save_role,
            commands::delete_role,
            commands::open_roles_folder,
            commands::take_focus_target,
            commands::get_settings,
            commands::update_settings,
            commands::discover_clones,
            commands::check_environment,
            commands::test_terminal,
            commands::set_autostart,
        ])
        .events(collect_events![
            events::RunUpdated,
            events::RunsChanged,
            events::InboxUpdated,
            events::FocusRequested
        ])
}

/// Writes the generated UI bindings; runs on debug startup and in debug tests.
#[cfg(debug_assertions)]
pub fn export_bindings(builder: &Builder<tauri::Wry>) -> Result<(), BindingsError> {
    const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/src/lib/bindings.ts");
    builder
        .export(specta_typescript::Typescript::default(), PATH)
        .map_err(|error| BindingsError(error.to_string()))
}

#[cfg(debug_assertions)]
#[derive(Debug, thiserror::Error)]
#[error("bindings export failed: {0}")]
pub struct BindingsError(String);

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    #[test]
    fn bindings_export_succeeds() {
        export_bindings(&builder()).expect("bindings should export");
    }
}
