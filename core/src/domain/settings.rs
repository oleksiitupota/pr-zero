//! User settings: plain data with defaults.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::run::AgentSpec;

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub schema_version: u32,
    /// "owner/repo" to the path of a local clone.
    pub clones: BTreeMap<String, String>,
    pub agents: Vec<AgentSpec>,
    /// The language findings are written in.
    pub review_language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            clones: BTreeMap::new(),
            agents: vec![AgentSpec::claude()],
            review_language: "English".to_owned(),
        }
    }
}
