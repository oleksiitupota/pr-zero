//! Renders the per-run session settings file from a JSON template.

use serde_json::Value;

use super::jira::TicketAccess;
use super::run::Effort;

const RUN_DIR: &str = "{runDir}";
const WORKTREE: &str = "{worktree}";
const WORKTREE_RULE: &str = "{worktreeRule}";
const MODEL_KEY: &str = "model";
const EFFORT_KEY: &str = "effortLevel";
/// Lets the agent keep its step notes; like the output files, relative to the run folder.
const STEP_NOTES_RULE: &str = "Edit(/steps/**)";

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TemplateError {
    #[error("the session settings template is not valid JSON")]
    NotJson,
}

/// Placeholders are replaced inside JSON strings, so paths never need manual escaping.
pub fn render(
    template: &str,
    run_dir: &str,
    worktree: &str,
    model: Option<&str>,
    effort: Effort,
    step_notes: bool,
    ticket: Option<&TicketAccess>,
) -> Result<String, TemplateError> {
    let mut value: Value = serde_json::from_str(template).map_err(|_| TemplateError::NotJson)?;
    let worktree_rule = permission_rule_path(worktree);
    fill(
        &mut value,
        &[
            (RUN_DIR, run_dir),
            (WORKTREE, worktree),
            (WORKTREE_RULE, &worktree_rule),
        ],
    );
    // The model is added after filling, so a placeholder-like name stays as typed.
    if let (Some(model), Value::Object(fields)) = (model, &mut value) {
        fields.insert(MODEL_KEY.to_owned(), Value::String(model.to_owned()));
    }
    if let (Some(level), Value::Object(fields)) = (effort.level(), &mut value) {
        fields.insert(EFFORT_KEY.to_owned(), Value::String(level.to_owned()));
    }
    if step_notes {
        push_rules(&mut value, "allow", [STEP_NOTES_RULE.to_owned()]);
    }
    if let Some(ticket) = ticket {
        push_rules(
            &mut value,
            "allow",
            [ticket.read_tool(), ticket.comments_tool()],
        );
        push_rules(&mut value, "deny", ticket.denied_tools());
    }
    serde_json::to_string_pretty(&value).map_err(|_| TemplateError::NotJson)
}

/// A personal template may leave a list out; it is created, so no deny rule is ever dropped.
fn push_rules(value: &mut Value, list: &str, rules: impl IntoIterator<Item = String>) {
    let Value::Object(fields) = value else {
        return;
    };
    let permissions = fields
        .entry("permissions")
        .or_insert_with(|| Value::Object(Default::default()));
    let Value::Object(permissions) = permissions else {
        return;
    };
    let existing = permissions
        .entry(list)
        .or_insert_with(|| Value::Array(Vec::new()));
    if let Value::Array(existing) = existing {
        existing.extend(rules.into_iter().map(Value::String));
    }
}

fn fill(value: &mut Value, replacements: &[(&str, &str)]) {
    match value {
        Value::String(text) => {
            for (placeholder, replacement) in replacements {
                if text.contains(placeholder) {
                    *text = text.replace(placeholder, replacement);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| fill(item, replacements)),
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|field| fill(field, replacements)),
        _ => {}
    }
}

/// Permission rules take absolute paths with a double slash, in POSIX form on Windows too.
fn permission_rule_path(path: &str) -> String {
    let bytes = path.as_bytes();
    let has_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    if has_drive {
        let drive = char::from(bytes[0]).to_ascii_lowercase();
        return format!("//{drive}{}", path[2..].replace('\\', "/"));
    }
    format!("/{path}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = include_str!("../../../assets/session-settings.template.json");

    fn rendered(run_dir: &str, worktree: &str) -> Value {
        let text =
            render(TEMPLATE, run_dir, worktree, None, Effort::Auto, false, None).expect("renders");
        serde_json::from_str(&text).expect("output is JSON")
    }

    #[test]
    fn renders_the_built_in_template() {
        let value = rendered(
            "/Users/me/.pr-zero/runs/ab12cd34",
            "/Users/me/.pr-zero/wt/ab12cd34",
        );
        let permissions = &value["permissions"];
        assert_eq!(
            permissions["additionalDirectories"],
            serde_json::json!([
                "/Users/me/.pr-zero/runs/ab12cd34",
                "/Users/me/.pr-zero/wt/ab12cd34"
            ])
        );
        assert_eq!(
            permissions["allow"],
            serde_json::json!(["Edit(/review.json)", "Edit(/progress.json)", "Edit(/DONE)"])
        );
        assert_eq!(
            permissions["deny"],
            serde_json::json!([
                "Edit(//Users/me/.pr-zero/wt/ab12cd34/**)",
                "Bash",
                "WebFetch",
                "WebSearch"
            ])
        );
        assert_eq!(value["autoMemoryEnabled"], Value::Bool(false));
        assert!(value.get("model").is_none(), "the agent's own default");
        assert!(
            value.get("effortLevel").is_none(),
            "the agent's own default"
        );
    }

    #[test]
    fn sets_the_chosen_model() {
        let text = render(
            TEMPLATE,
            "/r",
            "/w",
            Some("{runDir}"),
            Effort::High,
            true,
            None,
        )
        .expect("renders");
        let value: Value = serde_json::from_str(&text).expect("output is JSON");
        assert_eq!(value["model"], "{runDir}");
        assert_eq!(value["effortLevel"], "high");
        assert_eq!(
            value["permissions"]["allow"][3], "Edit(/steps/**)",
            "step notes may be written"
        );
        assert_eq!(
            value["permissions"]["deny"][1], "Bash",
            "permissions untouched"
        );
    }

    #[test]
    fn keeps_awkward_paths_intact() {
        let cases = [
            (
                "/Users/o'neil/My Runs/r1",
                "/Users/o'neil/wt \"x\"/r1",
                "//Users/o'neil/wt \"x\"/r1",
            ),
            (
                "/home/мій/runs/r1",
                "/home/мій/wt/$HOME;r1",
                "//home/мій/wt/$HOME;r1",
            ),
            (
                r"C:\Users\me\.pr-zero\runs\r1",
                r"C:\Users\me\.pr-zero\wt\r1",
                "//c/Users/me/.pr-zero/wt/r1",
            ),
            ("d:/data/runs/r1", "d:/data/wt/r1", "//d/data/wt/r1"),
        ];
        for (run_dir, worktree, rule) in cases {
            let value = rendered(run_dir, worktree);
            let permissions = &value["permissions"];
            assert_eq!(permissions["additionalDirectories"][0], run_dir);
            assert_eq!(permissions["additionalDirectories"][1], worktree);
            assert_eq!(permissions["deny"][0], format!("Edit({rule}/**)"));
        }
    }

    #[test]
    fn the_ticket_adds_the_read_tools_and_denies_the_servers_write_tools() {
        use crate::domain::config::Config;
        use crate::domain::jira::{ticket_access, JiraSettings, WRITE_TOOLS};
        use crate::domain::related::ticket_key;
        let jira = JiraSettings {
            enabled: true,
            site: "acme.atlassian.net".into(),
            ..JiraSettings::default()
        };
        let access = ticket_access(&jira, ticket_key("PROJ-45", ""), &Config::default());
        let text = render(
            TEMPLATE,
            "/r",
            "/w",
            None,
            Effort::Auto,
            true,
            access.as_ref(),
        )
        .expect("renders");
        let value: Value = serde_json::from_str(&text).expect("output is JSON");
        let permissions = &value["permissions"];
        assert_eq!(
            permissions["allow"],
            serde_json::json!([
                "Edit(/review.json)",
                "Edit(/progress.json)",
                "Edit(/DONE)",
                "Edit(/steps/**)",
                "mcp__atlassian__getJiraIssue",
                "mcp__atlassian__listJiraIssueComments"
            ])
        );
        let deny = permissions["deny"].as_array().expect("a list");
        assert_eq!(deny.len(), 4 + WRITE_TOOLS.len());
        assert_eq!(
            deny[1..4],
            ["Bash", "WebFetch", "WebSearch"],
            "still denied"
        );
        assert_eq!(deny[4], "mcp__atlassian__addCommentToJiraIssue");
        assert_eq!(deny[13], "mcp__atlassian__updateConfluencePage");

        let off = render(TEMPLATE, "/r", "/w", None, Effort::Auto, true, None).expect("renders");
        assert!(
            !off.contains("mcp__"),
            "nothing of the server without the ticket"
        );

        let bare =
            render("{}", "/r", "/w", None, Effort::Auto, false, access.as_ref()).expect("renders");
        let value: Value = serde_json::from_str(&bare).expect("output is JSON");
        let deny = value["permissions"]["deny"].as_array().expect("created");
        assert_eq!(deny.len(), WRITE_TOOLS.len(), "a template without lists");
        assert_eq!(
            value["permissions"]["allow"][0],
            "mcp__atlassian__getJiraIssue"
        );
    }

    #[test]
    fn rejects_a_broken_template() {
        assert_eq!(
            render("{ not json", "/r", "/w", None, Effort::Auto, false, None),
            Err(TemplateError::NotJson)
        );
    }
}
