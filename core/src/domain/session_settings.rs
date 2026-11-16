//! Renders the per-run session settings file from a JSON template.

use serde_json::Value;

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
        let allow = value.pointer_mut("/permissions/allow");
        if let Some(Value::Array(rules)) = allow {
            rules.push(Value::String(STEP_NOTES_RULE.to_owned()));
        }
    }
    serde_json::to_string_pretty(&value).map_err(|_| TemplateError::NotJson)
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
        let text = render(TEMPLATE, run_dir, worktree, None, Effort::Auto, false).expect("renders");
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
        let text =
            render(TEMPLATE, "/r", "/w", Some("{runDir}"), Effort::High, true).expect("renders");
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
    fn rejects_a_broken_template() {
        assert_eq!(
            render("{ not json", "/r", "/w", None, Effort::Auto, false),
            Err(TemplateError::NotJson)
        );
    }
}
