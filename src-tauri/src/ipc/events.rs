use pr_zero_core::domain::pr::RunId;
use serde::{Deserialize, Serialize};

/// The inbox was polled again; an open window should reload it.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct InboxUpdated;

/// A notification was clicked; the window should fetch the target and show it.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct FocusRequested;

/// Runs were timed out or removed by housekeeping; the list should reload.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct RunsChanged;

/// A run changed in the background (the agent finished, or its output was rewritten).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[serde(rename_all = "camelCase")]
pub struct RunUpdated {
    pub run_id: RunId,
}
