//! User settings: plain data with defaults.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::config::Config;
use super::jira::{self, JiraSettings, JiraSettingsError};
use super::run::{self, AgentSpec, Effort};
use super::severity::{SeverityLevel, SeverityLevels, SeverityLevelsError};

/// Version 2 added the inbox options, 3 tool paths, the clone folder and the repository filter, 4 muted
/// repositories, 5 approved updates, 6 the model, 7 effort, instructions, presets and the reading
/// language, 8 the editor, 9 the severity levels, 10 the Jira ticket; older documents get the defaults.
pub const SETTINGS_SCHEMA_VERSION: u32 = 10;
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
    /// The effort new reviews start with.
    #[serde(default)]
    pub effort: Effort,
    /// The user's own instructions, added to every review; empty when there are none.
    #[serde(default)]
    pub instructions: String,
    /// Named starting points for a review, offered next to the built-in modes.
    #[serde(default)]
    pub presets: Vec<ReviewPreset>,
    /// The language findings are also translated into for reading; none when they need no translation.
    #[serde(default)]
    pub reading_language: Option<String>,
    /// The command or path of the editor a review's code opens in; none takes the first one found.
    #[serde(default)]
    pub editor: Option<String>,
    /// The levels new reviews start with, from the most severe.
    #[serde(default)]
    pub severity_levels: SeverityLevels,
    /// Whether and how the review session may read the pull request's ticket; off when absent.
    #[serde(default)]
    pub jira: JiraSettings,
}

/// Why a change from the settings screen was refused as a whole.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    #[error(transparent)]
    SeverityLevels(#[from] SeverityLevelsError),
    #[error(transparent)]
    Jira(#[from] JiraSettingsError),
}

/// An editor found on this machine: the name for the list, and what starts it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct EditorChoice {
    pub name: String,
    pub command: String,
}

/// A starting point of the user's own: which roles, which model and effort, and what else to tell the agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPreset {
    pub name: String,
    pub role_ids: Vec<String>,
    /// None leaves the model to the agent's own default.
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Effort,
    /// Added to the user's general instructions for reviews started from this preset.
    #[serde(default)]
    pub instructions: String,
    /// The roles are steps done in this order, each building on the earlier ones.
    #[serde(default)]
    pub sequential: bool,
}

/// Keeps presets the app can work with: named, each name once, within the limits.
pub fn normalize_presets(presets: Vec<ReviewPreset>, config: &Config) -> Vec<ReviewPreset> {
    let mut kept: Vec<ReviewPreset> = Vec::new();
    for preset in presets {
        let name: String = preset
            .name
            .trim()
            .chars()
            .take(config.max_preset_name_chars)
            .collect();
        if name.is_empty() || kept.iter().any(|known| known.name == name) {
            continue;
        }
        let mut role_ids: Vec<String> = Vec::new();
        for id in preset.role_ids {
            if !role_ids.contains(&id) {
                role_ids.push(id);
            }
        }
        let instructions = preset.instructions.trim().chars();
        kept.push(ReviewPreset {
            name,
            role_ids,
            model: preset.model.as_deref().and_then(run::model_name),
            effort: preset.effort,
            instructions: instructions.take(config.max_instructions_chars).collect(),
            sequential: preset.sequential,
        });
        if kept.len() == config.max_presets {
            break;
        }
    }
    kept
}

/// A language findings can be written in: the name the agent is told, and its own name for the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
pub struct ReviewLanguage {
    pub name: &'static str,
    pub native: &'static str,
}

const fn language(name: &'static str, native: &'static str) -> ReviewLanguage {
    ReviewLanguage { name, native }
}

/// The languages the settings offer; any other can still be typed.
pub const REVIEW_LANGUAGES: [ReviewLanguage; 15] = [
    language("English", "English"),
    language("Ukrainian", "Українська"),
    language("Spanish", "Español"),
    language("Portuguese", "Português"),
    language("French", "Français"),
    language("German", "Deutsch"),
    language("Italian", "Italiano"),
    language("Polish", "Polski"),
    language("Dutch", "Nederlands"),
    language("Turkish", "Türkçe"),
    language("Chinese (Simplified)", "简体中文"),
    language("Japanese", "日本語"),
    language("Korean", "한국어"),
    language("Hindi", "हिन्दी"),
    language("Arabic", "العربية"),
];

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
            effort: Default::default(),
            instructions: String::new(),
            presets: Vec::new(),
            reading_language: None,
            editor: None,
            severity_levels: SeverityLevels::default(),
            jira: JiraSettings::default(),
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
    pub effort: Option<Effort>,
    pub instructions: Option<String>,
    /// The whole list of presets, replacing the stored one.
    pub presets: Option<Vec<ReviewPreset>>,
    /// An empty text means findings need no translation.
    pub reading_language: Option<String>,
    /// An empty text goes back to the first editor found.
    pub editor: Option<String>,
    /// The whole list of severity levels, replacing the stored one; refused when unusable.
    pub severity_levels: Option<Vec<SeverityLevel>>,
    /// Back to the built-in severity levels.
    pub reset_severity_levels: Option<bool>,
    /// The whole Jira block, replacing the stored one; refused when a value is unusable.
    pub jira: Option<JiraSettings>,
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
    /// The language to translate findings into; none when it is the one they are written in.
    pub fn translation_language(&self) -> Option<&str> {
        let reading = self.reading_language.as_deref()?;
        (!reading.eq_ignore_ascii_case(&self.review_language)).then_some(reading)
    }

    pub fn preset(&self, name: &str) -> Option<&ReviewPreset> {
        self.presets.iter().find(|preset| preset.name == name)
    }

    /// What the user wants every review told, plus what the chosen preset adds; none when both are empty.
    pub fn review_instructions(&self, preset: Option<&str>) -> Option<String> {
        let added = preset
            .and_then(|name| self.preset(name))
            .map_or("", |preset| preset.instructions.as_str());
        let parts: Vec<&str> = [self.instructions.as_str(), added]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    }

    /// Shows a repository in the inbox again, or puts it aside.
    pub fn show_repo(&mut self, repo: &str, shown: bool) {
        self.muted_repos.retain(|muted| muted != repo);
        if !shown {
            self.muted_repos.push(repo.to_owned());
            self.muted_repos.sort();
        }
    }

    /// Applies a change, keeping values inside what the app can work with; unusable levels or
    /// Jira values refuse the whole change.
    pub fn apply(&mut self, patch: SettingsPatch, config: &Config) -> Result<(), SettingsError> {
        let levels = match (patch.reset_severity_levels, patch.severity_levels) {
            (Some(true), _) => Some(SeverityLevels::default()),
            (_, Some(levels)) => Some(SeverityLevels::new(levels, config)?),
            _ => None,
        };
        let jira = match patch.jira {
            Some(typed) => Some(jira::validate(typed, config)?),
            None => None,
        };
        if let Some(levels) = levels {
            self.severity_levels = levels;
        }
        if let Some(jira) = jira {
            self.jira = jira;
        }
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
        if let Some(effort) = patch.effort {
            self.effort = effort;
        }
        if let Some(language) = patch.reading_language {
            self.reading_language = optional(language);
        }
        if let Some(presets) = patch.presets {
            self.presets = normalize_presets(presets, config);
        }
        if let Some(editor) = patch.editor {
            self.editor = optional(editor);
        }
        if let Some(text) = patch.instructions {
            let kept = text.trim().chars().take(config.max_instructions_chars);
            self.instructions = kept.collect();
        }
        if let (Some(path), Some(agent)) = (patch.agent_path, self.agents.first_mut()) {
            agent.bin = optional(path).unwrap_or_else(|| AgentSpec::claude().bin);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_cleaned_up_and_add_their_instructions() {
        let config = Config::default();
        let preset = |name: &str, model: Option<&str>, note: &str| ReviewPreset {
            name: name.into(),
            role_ids: vec!["general".into(), "general".into(), "security".into()],
            model: model.map(str::to_owned),
            effort: Effort::Low,
            instructions: note.into(),
            sequential: true,
        };
        let mut settings = Settings::default();
        settings
            .apply(
                SettingsPatch {
                    presets: Some(vec![
                        preset("  Ultra fast ", Some("haiku"), " Only blockers. "),
                        preset("Ultra fast", None, "a duplicate name"),
                        preset("   ", None, "no name"),
                        preset("Odd model", Some("haiku; rm"), ""),
                    ]),
                    ..SettingsPatch::default()
                },
                &config,
            )
            .expect("applied");
        let names: Vec<&str> = settings.presets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Ultra fast", "Odd model"]);
        let fast = settings.preset("Ultra fast").expect("kept");
        assert_eq!(fast.role_ids, vec!["general", "security"]);
        assert_eq!(
            (fast.model.as_deref(), fast.effort),
            (Some("haiku"), Effort::Low)
        );
        assert!(fast.sequential);
        assert_eq!(
            settings.presets[1].model, None,
            "an implausible model is dropped"
        );

        assert_eq!(settings.review_instructions(None), None);
        assert_eq!(
            settings.review_instructions(Some("Ultra fast")).as_deref(),
            Some("Only blockers.")
        );
        settings.instructions = "Be brief.".into();
        assert_eq!(
            settings.review_instructions(Some("Ultra fast")).as_deref(),
            Some("Be brief.\n\nOnly blockers.")
        );
        assert_eq!(
            settings.review_instructions(Some("Gone")).as_deref(),
            Some("Be brief."),
            "a removed preset adds nothing"
        );

        let many = (0..20)
            .map(|n| preset(&format!("p{n}"), None, ""))
            .collect();
        assert_eq!(normalize_presets(many, &config).len(), 12);
    }

    #[test]
    fn the_editor_is_kept_trimmed_and_cleared_by_an_empty_text() {
        let config = Config::default();
        let mut settings = Settings::default();
        let cases = [
            (Some("  cursor "), Some("cursor")),
            (None, Some("cursor")),
            (
                Some("/Applications/My Editor.app/bin/edit"),
                Some("/Applications/My Editor.app/bin/edit"),
            ),
            (Some("   "), None),
        ];
        for (typed, expected) in cases {
            let patch = SettingsPatch {
                editor: typed.map(str::to_owned),
                ..SettingsPatch::default()
            };
            settings.apply(patch, &config).expect("applied");
            assert_eq!(settings.editor.as_deref(), expected, "typed {typed:?}");
        }
    }

    #[test]
    fn the_offered_languages_start_with_the_default_and_are_distinct() {
        assert_eq!(
            REVIEW_LANGUAGES[0].name,
            Settings::default().review_language
        );
        let mut names: Vec<&str> = REVIEW_LANGUAGES.iter().map(|l| l.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), REVIEW_LANGUAGES.len());
        assert!(REVIEW_LANGUAGES.iter().all(|l| !l.native.is_empty()));
    }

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

        settings
            .apply(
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
                    effort: Some(Effort::High),
                    instructions: Some(format!("  Be brief. {}", "x".repeat(5000))),
                    presets: None,
                    reading_language: Some(" Ukrainian ".into()),
                    editor: None,
                    severity_levels: None,
                    reset_severity_levels: None,
                    jira: None,
                },
                &config,
            )
            .expect("applied");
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
        assert_eq!(settings.effort, Effort::High);
        assert_eq!(settings.reading_language.as_deref(), Some("Ukrainian"));
        assert_eq!(settings.translation_language(), None, "the same language");
        settings.review_language = "English".into();
        assert_eq!(settings.translation_language(), Some("Ukrainian"));
        settings.review_language = "Ukrainian".into();
        assert!(settings.instructions.starts_with("Be brief. x"));
        assert_eq!(
            settings.instructions.chars().count(),
            4000,
            "cut to the limit"
        );

        settings
            .apply(
                SettingsPatch {
                    poll_interval_secs: Some(300),
                    review_language: Some("   ".into()),
                    agent_path: Some(" ".into()),
                    model: Some("opus; rm".into()),
                    ..SettingsPatch::default()
                },
                &config,
            )
            .expect("applied");
        assert_eq!(settings.poll_interval_secs, 300);
        assert_eq!(
            settings.review_language, "Ukrainian",
            "an empty language is ignored"
        );
        assert!(settings.show_drafts, "absent fields stay");
        assert_eq!(settings.effort, Effort::High, "absent fields stay");
        assert_eq!(
            settings.model.as_deref(),
            Some("opus"),
            "a bad name is ignored"
        );
        settings
            .apply(
                SettingsPatch {
                    model: Some(String::new()),
                    ..SettingsPatch::default()
                },
                &config,
            )
            .expect("applied");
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

    #[test]
    fn the_jira_block_is_off_by_default_replaced_whole_and_refused_when_unusable() {
        let config = Config::default();
        let mut settings = Settings::default();
        assert!(!settings.jira.enabled);
        let old: Settings = serde_json::from_str(
            r#"{"schemaVersion":9,"clones":{},"agents":[],"reviewLanguage":"English"}"#,
        )
        .expect("reads");
        assert_eq!(old.jira, JiraSettings::default(), "absent means off");

        let on = JiraSettings {
            enabled: true,
            site: " acme.atlassian.net ".into(),
            ..JiraSettings::default()
        };
        let patch = |jira: JiraSettings| SettingsPatch {
            jira: Some(jira),
            show_drafts: Some(true),
            ..SettingsPatch::default()
        };
        settings.apply(patch(on.clone()), &config).expect("applied");
        assert!(settings.jira.enabled);
        assert_eq!(settings.jira.site, "acme.atlassian.net");

        let before = settings.clone();
        let mut changed = settings.clone();
        let no_site = JiraSettings {
            site: String::new(),
            ..on
        };
        changed.show_drafts = false;
        assert_eq!(
            changed.apply(patch(no_site), &config),
            Err(JiraSettingsError::NoSite.into())
        );
        assert!(!changed.show_drafts, "a refused change applies nothing");
        assert_eq!(changed.jira, before.jira);
    }

    #[test]
    fn severity_levels_are_replaced_whole_refused_when_unusable_or_reset() {
        use crate::domain::severity::{PostedAs, SeverityId};
        let config = Config::default();
        let level = |id: &str, blocks_merge| SeverityLevel {
            id: SeverityId::new(id),
            name: None,
            description: String::new(),
            blocks_merge,
            posted_as: PostedAs::Thread,
            checked: true,
        };
        let mut settings = Settings::default();
        let ids = |settings: &Settings| -> Vec<String> {
            let levels = settings.severity_levels.levels().iter();
            levels.map(|level| level.id.as_str().to_owned()).collect()
        };
        assert_eq!(ids(&settings), vec!["critical", "major", "minor", "nit"]);
        let cases = [
            (
                Some(vec![level(" Blocker", true), level("note", false)]),
                None,
                Ok(()),
                vec!["blocker", "note"],
            ),
            (
                Some(vec![level("a", true), level("b", true)]),
                None,
                Err(SeverityLevelsError::AllBlocking.into()),
                vec!["blocker", "note"],
            ),
            (
                Some(vec![level("a", true), level("b", true)]),
                Some(true),
                Ok(()),
                vec!["critical", "major", "minor", "nit"],
            ),
        ];
        for (n, (levels, reset, result, expected)) in cases.into_iter().enumerate() {
            let patch = SettingsPatch {
                severity_levels: levels,
                reset_severity_levels: reset,
                instructions: Some(format!("case {n}")),
                ..SettingsPatch::default()
            };
            let mut changed = settings.clone();
            assert_eq!(changed.apply(patch, &config), result);
            if result.is_ok() {
                settings = changed;
            } else {
                assert_eq!(changed, settings, "a refused change applies nothing");
            }
            assert_eq!(ids(&settings), expected);
        }
    }
}
