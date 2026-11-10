//! User settings: plain data with defaults.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::run::AgentSpec;

/// Version 2 added the inbox options; older documents get the defaults.
pub const SETTINGS_SCHEMA_VERSION: u32 = 2;
pub const OLDEST_READABLE_SETTINGS_VERSION: u32 = 1;
const DEFAULT_POLL_INTERVAL_SECS: u64 = 120;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub schema_version: u32,
    /// "owner/repo" to the path of a local clone.
    pub clones: BTreeMap<String, String>,
    pub agents: Vec<AgentSpec>,
    /// The language findings are written in.
    pub review_language: String,
    #[serde(default)]
    pub show_drafts: bool,
    /// Count review requests addressed to my teams, not only to me.
    #[serde(default)]
    pub include_team_requests: bool,
    #[serde(default = "default_poll_interval")]
    #[specta(type = u32)]
    pub poll_interval_secs: u64,
}

fn default_poll_interval() -> u64 {
    DEFAULT_POLL_INTERVAL_SECS
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            clones: BTreeMap::new(),
            agents: vec![AgentSpec::claude()],
            review_language: "English".to_owned(),
            show_drafts: false,
            include_team_requests: false,
            poll_interval_secs: DEFAULT_POLL_INTERVAL_SECS,
        }
    }
}
