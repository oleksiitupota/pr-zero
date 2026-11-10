//! User settings: plain data with defaults.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::config::Config;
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

/// Changes from the settings screen; an absent field stays as it is.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub show_drafts: Option<bool>,
    pub include_team_requests: Option<bool>,
    pub poll_interval_secs: Option<u32>,
    pub review_language: Option<String>,
    /// Forget the local clone of this "owner/repo".
    pub forget_clone: Option<String>,
}

impl Settings {
    /// Applies a change, keeping values inside what the app can work with.
    pub fn apply(&mut self, patch: SettingsPatch, config: &Config) {
        if let Some(show_drafts) = patch.show_drafts {
            self.show_drafts = show_drafts;
        }
        if let Some(include) = patch.include_team_requests {
            self.include_team_requests = include;
        }
        if let Some(seconds) = patch.poll_interval_secs {
            self.poll_interval_secs = u64::from(seconds).max(config.min_poll_interval_secs);
        }
        if let Some(language) = patch.review_language.map(|text| text.trim().to_owned()) {
            if !language.is_empty() {
                self.review_language = language;
            }
        }
        if let Some(repo) = patch.forget_clone {
            self.clones.remove(&repo);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_changes_within_limits() {
        let config = Config::default();
        let mut settings = Settings::default();
        settings
            .clones
            .insert("acme/web".into(), "/code/web".into());
        settings
            .clones
            .insert("acme/api".into(), "/code/api".into());

        settings.apply(
            SettingsPatch {
                show_drafts: Some(true),
                include_team_requests: Some(true),
                poll_interval_secs: Some(5),
                review_language: Some("  Ukrainian ".into()),
                forget_clone: Some("acme/web".into()),
            },
            &config,
        );
        assert!(settings.show_drafts && settings.include_team_requests);
        assert_eq!(
            settings.poll_interval_secs, 60,
            "never faster than the minimum"
        );
        assert_eq!(settings.review_language, "Ukrainian");
        assert_eq!(settings.clones.keys().collect::<Vec<_>>(), vec!["acme/api"]);

        settings.apply(
            SettingsPatch {
                poll_interval_secs: Some(300),
                review_language: Some("   ".into()),
                ..SettingsPatch::default()
            },
            &config,
        );
        assert_eq!(settings.poll_interval_secs, 300);
        assert_eq!(
            settings.review_language, "Ukrainian",
            "an empty language is ignored"
        );
        assert!(settings.show_drafts, "absent fields stay");
    }
}
