//! A review run: one agent session for one commit of one pull request.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::compose::ComposeState;
use super::pr::{PrRef, RunId, Sha, Timestamp};
use super::review::Mode;
use super::run_folder::{MCP_FILE, PROMPT_FILE, SETTINGS_FILE};
use super::run_state::RunStatus;
use super::severity::SeverityLevels;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: RunId,
    pub pr: PrRef,
    pub title: String,
    /// The commit the agent reviews; line numbers of findings refer to it.
    pub head_sha: Sha,
    /// Where the PR diff starts; known once the PR is fetched.
    pub merge_base: Option<Sha>,
    pub mode: Mode,
    pub role_ids: Vec<String>,
    pub status: RunStatus,
    pub started_at: Timestamp,
    /// Why preparation failed, for a run abandoned before launch.
    pub error: Option<String>,
    /// The viewer wrote this pull request; the host then allows comments only.
    #[serde(default)]
    pub own_pr: bool,
    /// The human's decisions and edits on the findings.
    #[serde(default)]
    pub compose: ComposeState,
    /// Where the published review can be seen.
    #[serde(default)]
    pub posted_url: Option<String>,
    /// The model the session was started with; none means the agent's own default.
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Effort,
    /// The user's preset the review was started from, by name.
    #[serde(default)]
    pub preset: Option<String>,
    /// The levels as they were at the start; runs from before levels were settings get the old ones.
    #[serde(default = "SeverityLevels::legacy")]
    pub severity_levels: SeverityLevels,
}

/// Folder paths are derived from the run id and never stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataLayout {
    root: PathBuf,
}

impl DataLayout {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The constant, empty folder every agent session starts in.
    pub fn workspace(&self) -> PathBuf {
        self.root.join("workspace")
    }

    pub fn run_dir(&self, run: &RunId) -> PathBuf {
        self.root.join("runs").join(run.as_str())
    }

    /// Never under the workspace: the agent loads instruction files from below its start folder.
    pub fn worktree(&self, run: &RunId) -> PathBuf {
        self.root.join("wt").join(run.as_str())
    }
}

/// How to start an agent: static data, with placeholders in the arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentSpec {
    pub id: String,
    pub bin: String,
    pub args: Vec<String>,
}

const SETTINGS_PLACEHOLDER: &str = "{settings}";
const BOOTSTRAP_PLACEHOLDER: &str = "{bootstrap}";
const STRICT_MCP_FLAG: &str = "--strict-mcp-config";
const MCP_CONFIG_FLAG: &str = "--mcp-config";

impl AgentSpec {
    pub fn claude() -> Self {
        let args = [
            "--setting-sources",
            "user",
            STRICT_MCP_FLAG,
            "--permission-mode",
            "dontAsk",
            "--settings",
            SETTINGS_PLACEHOLDER,
            BOOTSTRAP_PLACEHOLDER,
        ];
        Self {
            id: "claude".to_owned(),
            bin: "claude".to_owned(),
            args: args.map(str::to_owned).to_vec(),
        }
    }
}

/// Names the agent resolves to its newest model of that kind, so the list rarely changes.
pub const MODEL_ALIASES: [&str; 4] = ["opus", "sonnet", "fable", "haiku"];
const MAX_MODEL_NAME_LEN: usize = 120;

/// A model alias or full name as typed; `None` for an empty or implausible one.
pub fn model_name(text: &str) -> Option<String> {
    let name = text.trim();
    let plausible = !name.is_empty()
        && name.len() <= MAX_MODEL_NAME_LEN
        && name.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '@' | '/' | '[' | ']')
        });
    plausible.then(|| name.to_owned())
}

/// How hard the agent thinks; the level names are the agent's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    /// Left to the agent's own default.
    #[default]
    Auto,
    Low,
    Medium,
    High,
    Xhigh,
}

impl Effort {
    pub const ALL: [Effort; 5] = [
        Effort::Auto,
        Effort::Low,
        Effort::Medium,
        Effort::High,
        Effort::Xhigh,
    ];

    /// The value for the agent's settings; none when the agent decides.
    pub fn level(self) -> Option<&'static str> {
        match self {
            Effort::Auto => None,
            Effort::Low => Some("low"),
            Effort::Medium => Some("medium"),
            Effort::High => Some("high"),
            Effort::Xhigh => Some("xhigh"),
        }
    }
}

/// A structured command: quoting happens only where the launch script is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub cwd: PathBuf,
    pub program: String,
    pub args: Vec<String>,
    /// Where the launch script may be written.
    pub run_dir: PathBuf,
}

/// With the run's MCP file, the session also gets the one server the user configured for tickets.
pub fn launch(spec: &AgentSpec, layout: &DataLayout, run: &RunId, mcp_file: bool) -> Launch {
    let run_dir = layout.run_dir(run);
    let settings = run_dir.join(SETTINGS_FILE).to_string_lossy().into_owned();
    let prompt = run_dir.join(PROMPT_FILE).to_string_lossy().into_owned();
    let bootstrap = format!("Read {prompt} and follow it exactly.");
    let mut args: Vec<String> = spec
        .args
        .iter()
        .map(|arg| {
            arg.replace(SETTINGS_PLACEHOLDER, &settings)
                .replace(BOOTSTRAP_PLACEHOLDER, &bootstrap)
        })
        .collect();
    if mcp_file {
        // The flag takes several values, so another flag must follow it, never the prompt.
        let at = args
            .iter()
            .position(|arg| arg == STRICT_MCP_FLAG)
            .map_or(0, |index| index + 1);
        let path = run_dir.join(MCP_FILE).to_string_lossy().into_owned();
        args.splice(at..at, [MCP_CONFIG_FLAG.to_owned(), path]);
    }
    Launch {
        cwd: layout.workspace(),
        program: spec.bin.clone(),
        args,
        run_dir,
    }
}

/// The run id of the setup check; its folder only holds the launch script.
pub const TRIAL_RUN: &str = "setup-check";
const TRIAL_PROMPT: &str = "This is a setup check of PR Zero. Reply with the single word: ready";

/// The same command as a review, without session settings: it shows that the agent starts
/// in the session folder, and lets the user accept the folder trust question once.
pub fn trial_launch(spec: &AgentSpec, layout: &DataLayout) -> Launch {
    let mut args = Vec::new();
    let mut skip_next = false;
    for (index, arg) in spec.args.iter().enumerate() {
        if skip_next {
            skip_next = false;
        } else if spec
            .args
            .get(index + 1)
            .is_some_and(|next| next == SETTINGS_PLACEHOLDER)
        {
            // The flag that introduces the settings file goes together with the file.
            skip_next = true;
        } else if arg == BOOTSTRAP_PLACEHOLDER {
            args.push(TRIAL_PROMPT.to_owned());
        } else {
            args.push(arg.clone());
        }
    }
    Launch {
        cwd: layout.workspace(),
        program: spec.bin.clone(),
        args,
        run_dir: layout.run_dir(&RunId::new(TRIAL_RUN)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effort_levels_use_the_agents_names() {
        let levels: Vec<Option<&str>> = Effort::ALL.iter().map(|effort| effort.level()).collect();
        assert_eq!(
            levels,
            vec![
                None,
                Some("low"),
                Some("medium"),
                Some("high"),
                Some("xhigh")
            ]
        );
        assert_eq!(Effort::default(), Effort::Auto);
        let stored = serde_json::to_string(&Effort::Xhigh).expect("serializes");
        assert_eq!(stored, "\"xhigh\"");
    }

    #[test]
    fn accepts_aliases_and_full_model_names_only() {
        let cases = [
            (" opus ", Some("opus")),
            ("claude-opus-5-5", Some("claude-opus-5-5")),
            ("sonnet[1m]", Some("sonnet[1m]")),
            (
                "us.anthropic.claude-sonnet-5-5-v1:0",
                Some("us.anthropic.claude-sonnet-5-5-v1:0"),
            ),
            ("", None),
            ("   ", None),
            ("opus --print", None),
            ("opus;rm", None),
            ("модель", None),
        ];
        for (text, expected) in cases {
            assert_eq!(model_name(text).as_deref(), expected, "{text:?}");
        }
        assert_eq!(model_name(&"a".repeat(MAX_MODEL_NAME_LEN + 1)), None);
        assert!(MODEL_ALIASES
            .iter()
            .all(|alias| model_name(alias).is_some()));
    }

    #[test]
    fn layout_keeps_worktrees_outside_the_workspace() {
        let layout = DataLayout::new("/data/.pr-zero");
        let run = RunId::new("ab12cd34");
        assert_eq!(
            layout.workspace(),
            PathBuf::from("/data/.pr-zero/workspace")
        );
        assert_eq!(
            layout.run_dir(&run),
            PathBuf::from("/data/.pr-zero/runs/ab12cd34")
        );
        assert_eq!(
            layout.worktree(&run),
            PathBuf::from("/data/.pr-zero/wt/ab12cd34")
        );
        assert!(!layout.worktree(&run).starts_with(layout.workspace()));
        assert!(!layout.run_dir(&run).starts_with(layout.workspace()));
    }

    #[test]
    fn builds_the_interactive_launch_command() {
        let layout = DataLayout::new("/data/my dir/.pr-zero");
        let command = launch(
            &AgentSpec::claude(),
            &layout,
            &RunId::new("ab12cd34"),
            false,
        );
        assert_eq!(
            command.cwd,
            PathBuf::from("/data/my dir/.pr-zero/workspace")
        );
        assert_eq!(command.program, "claude");
        assert_eq!(
            command.args,
            vec![
                "--setting-sources",
                "user",
                "--strict-mcp-config",
                "--permission-mode",
                "dontAsk",
                "--settings",
                "/data/my dir/.pr-zero/runs/ab12cd34/session-settings.json",
                "Read /data/my dir/.pr-zero/runs/ab12cd34/prompt.md and follow it exactly.",
            ]
        );
    }

    #[test]
    fn the_ticket_server_comes_right_after_the_strict_flag_which_stays() {
        let layout = DataLayout::new("/data/my dir/.pr-zero");
        let run = RunId::new("ab12cd34");
        let command = launch(&AgentSpec::claude(), &layout, &run, true);
        assert_eq!(
            command.args,
            vec![
                "--setting-sources",
                "user",
                "--strict-mcp-config",
                "--mcp-config",
                "/data/my dir/.pr-zero/runs/ab12cd34/mcp.json",
                "--permission-mode",
                "dontAsk",
                "--settings",
                "/data/my dir/.pr-zero/runs/ab12cd34/session-settings.json",
                "Read /data/my dir/.pr-zero/runs/ab12cd34/prompt.md and follow it exactly.",
            ]
        );
        let mut without_strict = AgentSpec::claude();
        without_strict.args.retain(|arg| arg != STRICT_MCP_FLAG);
        let command = launch(&without_strict, &layout, &run, true);
        assert_eq!(
            command.args[0], "--mcp-config",
            "never just before the prompt"
        );
    }

    #[test]
    fn never_launches_headless_or_with_extra_directories() {
        let args = AgentSpec::claude().args;
        for forbidden in ["-p", "--print", "--bare", "--add-dir"] {
            assert!(!args.iter().any(|arg| arg == forbidden), "{forbidden}");
        }
    }

    #[test]
    fn trial_launch_starts_the_agent_without_review_settings() {
        let layout = DataLayout::new("/data/.pr-zero");
        let command = trial_launch(&AgentSpec::claude(), &layout);
        assert_eq!(command.cwd, PathBuf::from("/data/.pr-zero/workspace"));
        assert_eq!(
            command.run_dir,
            PathBuf::from("/data/.pr-zero/runs/setup-check")
        );
        assert_eq!(
            command.args,
            vec![
                "--setting-sources",
                "user",
                "--strict-mcp-config",
                "--permission-mode",
                "dontAsk",
                "This is a setup check of PR Zero. Reply with the single word: ready",
            ]
        );
    }
}
