use pr_zero_core::domain::pr::RunId;
use serde::{Deserialize, Serialize};

/// A run changed in the background (the agent finished, or its output was rewritten).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[serde(rename_all = "camelCase")]
pub struct RunUpdated {
    pub run_id: RunId,
}
