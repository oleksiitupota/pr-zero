//! User settings: plain data with defaults.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::config::Config;
use super::run::{self, AgentSpec};

/// Version 2 added the inbox options, version 3 tool paths, the clone folder and the repository
/// filter, version 4 the muted repositories, version 5 the approved-updates option, version 6
/// the model; older documents get the defaults.
pub const SETTINGS_SCHEMA_VERSION: u32 = 6;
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
    /// The folder local clones are looked for in.
    #[serde(default)]
    pub clones_root: Option<String>,
    /// Only these owners or "owner/repo" are polled; empty means everything.
    #[serde(default)]
    pub repo_filter: Vec<String>,
    /// Where git and the host's command line tool are, when not on the search path.
    #[serde(default)]
    pub git_path: Option<String>,
    #[serde(default)]
    pub gh_path: Option<String>,
    /// Repositories put aside for now: polled, but not shown, counted or announced.
    #[serde(default)]
    pub muted_repos: Vec<String>,
    /// Also list pull requests that changed after I approved them.
    #[serde(default)]
    pub show_approved_updates: bool,
    /// The model new reviews start with; none leaves it to the agent.
    #[serde(default)]
    pub model: Option<String>,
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
            clones_root: None,
            repo_filter: Vec::new(),
            git_path: None,
            gh_path: None,
            muted_repos: Vec::new(),
            show_approved_updates: false,
            model: None,
        }
    }
}

/// Changes from the settings screen; an absent field stays as it is.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub show_drafts: Option<bool>,
    pub show_approved_updates: Option<bool>,
    pub include_team_requests: Option<bool>,
    pub poll_interval_secs: Option<u32>,
    pub review_language: Option<String>,
    /// Forget the local clone of this "owner/repo".
    pub forget_clone: Option<String>,
    pub repo_filter: Option<Vec<String>>,
    /// Tool locations; an empty text goes back to looking on the search path.
    pub git_path: Option<String>,
    pub gh_path: Option<String>,
    pub agent_path: Option<String>,
    /// An empty text goes back to the agent's own default model.
    pub model: Option<String>,
}

/// A text field where empty means "not set".
fn optional(text: String) -> Option<String> {
    Some(text.trim().to_owned()).filter(|text| !text.is_empty())
}

/// Keeps well-formed owners and "owner/repo" entries, each once.
pub fn normalize_filter(entries: Vec<String>) -> Vec<String> {
    let name = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    let mut kept: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.trim();
        let valid = match entry.split_once('/') {
            Some((owner, repo)) => name(owner) && name(repo),
            None => name(entry),
        };
        if valid && !kept.iter().any(|known| known == entry) {
            kept.push(entry.to_owned());
        }
    }
    kept
}

/// Whether a filter entry (an owner or one repository) covers this "owner/repo".
fn covers(entry: &str, repo: &str) -> bool {
    entry == repo
        || repo
            .split_once('/')
            .is_some_and(|(owner, _)| owner == entry)
}

/// The list after adding an entry. An empty list means "everything", so the first entry
/// also brings in what is visible now: nothing disappears by surprise.
pub fn with_repo(filter: &[String], seen: &[String], entry: &str) -> Vec<String> {
    let mut entries = match filter.is_empty() {
        true => seen.to_vec(),
        false => filter.to_vec(),
    };
    if !entries.iter().any(|known| covers(known, entry)) {
        entries.push(entry.to_owned());
    }
    normalize_filter(entries)
}

/// The list after removing a repository. An owner entry that covered it is spelled out
/// as the owner's other visible repositories.
pub fn without_repo(filter: &[String], seen: &[String], repo: &str) -> Vec<String> {
    let entries = match filter.is_empty() {
        true => seen.to_vec(),
        false => filter.to_vec(),
    };
    let mut kept = Vec::new();
    for entry in entries {
        if entry == repo {
            continue;
        }
        if covers(&entry, repo) {
            kept.extend(
                seen.iter()
                    .filter(|other| covers(&entry, other) && *other != repo)
                    .cloned(),
            );
        } else {
            kept.push(entry);
        }
    }
    normalize_filter(kept)
}

impl Settings {
    /// Shows a repository in the inbox again, or puts it aside.
    pub fn show_repo(&mut self, repo: &str, shown: bool) {
        self.muted_repos.retain(|muted| muted != repo);
        if !shown {
            self.muted_repos.push(repo.to_owned());
            self.muted_repos.sort();
        }
    }

    /// Applies a change, keeping values inside what the app can work with.
    pub fn apply(&mut self, patch: SettingsPatch, config: &Config) {
        if let Some(show_drafts) = patch.show_drafts {
            self.show_drafts = show_drafts;
        }
        if let Some(show) = patch.show_approved_updates {
            self.show_approved_updates = show;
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
        if let Some(entries) = patch.repo_filter {
            self.repo_filter = normalize_filter(entries);
        }
        if let Some(path) = patch.git_path {
            self.git_path = optional(path);
        }
        if let Some(path) = patch.gh_path {
            self.gh_path = optional(path);
        }
        if let Some(model) = patch.model {
            // An implausible name keeps the previous choice rather than silently clearing it.
            if model.trim().is_empty() {
                self.model = None;
            } else if let Some(name) = run::model_name(&model) {
                self.model = Some(name);
            }
        }
        if let (Some(path), Some(agent)) = (patch.agent_path, self.agents.first_mut()) {
            agent.bin = optional(path).unwrap_or_else(|| AgentSpec::claude().bin);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repository_list_grows_and_shrinks_without_surprises() {
        let list = |items: &[&str]| {
            items
                .iter()
                .map(|item| (*item).to_owned())
                .collect::<Vec<_>>()
        };
        let seen = list(&["acme/api", "acme/web", "octo/cat"]);

        // From "everything": what is visible stays, the new one joins.
        assert_eq!(
            with_repo(&[], &seen, "new/repo"),
            list(&["acme/api", "acme/web", "octo/cat", "new/repo"])
        );
        assert_eq!(
            with_repo(&list(&["acme/web"]), &seen, "octo/cat"),
            list(&["acme/web", "octo/cat"])
        );
        assert_eq!(
            with_repo(&list(&["acme"]), &seen, "acme/web"),
            list(&["acme"]),
            "already covered"
        );

        assert_eq!(
            without_repo(&[], &seen, "octo/cat"),
            list(&["acme/api", "acme/web"])
        );
        assert_eq!(
            without_repo(&list(&["acme/web", "octo/cat"]), &seen, "acme/web"),
            list(&["octo/cat"])
        );
        assert_eq!(
            without_repo(&list(&["acme", "octo/cat"]), &seen, "acme/web"),
            list(&["acme/api", "octo/cat"]),
            "the owner entry is spelled out"
        );
        assert!(without_repo(&list(&["acme/web"]), &seen, "acme/web").is_empty());
    }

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
                show_approved_updates: Some(true),
                include_team_requests: Some(true),
                poll_interval_secs: Some(5),
                review_language: Some("  Ukrainian ".into()),
                forget_clone: Some("acme/web".into()),
                repo_filter: Some(vec![
                    " acme ".into(),
                    "acme/web".into(),
                    "acme".into(),
                    "bad name".into(),
                    "a/b/c".into(),
                ]),
                git_path: Some(" /opt/git ".into()),
                gh_path: Some(String::new()),
                agent_path: Some("/opt/claude".into()),
                model: Some(" opus ".into()),
            },
            &config,
        );
        assert!(settings.show_drafts && settings.include_team_requests);
        assert!(settings.show_approved_updates);
        assert_eq!(
            settings.poll_interval_secs, 60,
            "never faster than the minimum"
        );
        assert_eq!(settings.review_language, "Ukrainian");
        assert_eq!(settings.clones.keys().collect::<Vec<_>>(), vec!["acme/api"]);
        assert_eq!(settings.repo_filter, vec!["acme", "acme/web"]);
        assert_eq!(
            (settings.git_path.as_deref(), settings.gh_path.as_deref()),
            (Some("/opt/git"), None)
        );
        assert_eq!(settings.agents[0].bin, "/opt/claude");
        assert_eq!(settings.model.as_deref(), Some("opus"));

        settings.apply(
            SettingsPatch {
                poll_interval_secs: Some(300),
                review_language: Some("   ".into()),
                agent_path: Some(" ".into()),
                model: Some("opus; rm".into()),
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
        assert_eq!(
            settings.model.as_deref(),
            Some("opus"),
            "a bad name is ignored"
        );
        settings.apply(
            SettingsPatch {
                model: Some(String::new()),
                ..SettingsPatch::default()
            },
            &config,
        );
        assert_eq!(settings.model, None, "empty means the agent's default");

        settings.show_repo("b/two", false);
        settings.show_repo("a/one", false);
        settings.show_repo("b/two", false);
        assert_eq!(settings.muted_repos, vec!["a/one", "b/two"]);
        settings.show_repo("a/one", true);
        assert_eq!(settings.muted_repos, vec!["b/two"]);
        assert_eq!(settings.agents[0].bin, AgentSpec::claude().bin);
        assert_eq!(settings.git_path.as_deref(), Some("/opt/git"));
    }
}
