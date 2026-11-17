//! The agent's output file: its schema, and validation that repairs what it mechanically can.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::config::Config;
use super::pr::{RunId, Sha};
use super::rereview::{PreviousStatus, PreviousStatusKind};
use super::severity::{SeverityId, SeverityLevels};

/// Version 2 added the translation, 3 the refuted reason, 4 made the severity a level id from the
/// prompt; older files read the same way.
pub const SCHEMA_VERSION: u32 = 4;
const DEFAULT_ROLE: &str = "general";

/// Shape the agent is asked to write. Only used to generate the JSON Schema; reading is lenient.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentReview {
    pub schema_version: u32,
    pub run_id: RunId,
    pub pr: AgentPrRef,
    pub mode: Mode,
    pub roles: Vec<String>,
    pub summary: String,
    pub findings: Vec<AgentFinding>,
    /// The summary in the reviewer's reading language, when the prompt asks for one.
    pub summary_translation: Option<String>,
    /// Re-review only: what became of each earlier comment from `previous.json`.
    pub previous: Option<Vec<AgentPreviousStatus>>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentPreviousStatus {
    /// The `id` of the entry in `previous.json`.
    pub thread_id: String,
    pub status: PreviousStatusKind,
    pub note: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentPrRef {
    /// "owner/name"
    pub repo: String,
    pub number: u32,
    pub head_sha: Sha,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentFinding {
    pub role: String,
    /// The id of one of the severity levels listed in the prompt.
    pub severity: String,
    /// Path from the repository root.
    pub file: String,
    /// Lines of the new version of the file.
    pub start_line: u32,
    pub end_line: u32,
    pub title: String,
    /// Markdown: the mechanism of the problem.
    pub body: String,
    pub suggested_fix: Option<String>,
    /// The same finding in the reviewer's reading language, when the prompt asks for one.
    pub translation: Option<AgentTranslation>,
    /// Set when the check disproved the finding: why, with `file:line`. It is then never published.
    pub refuted: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentTranslation {
    pub title: String,
    pub body: String,
    pub suggested_fix: Option<String>,
}

/// A finding's text in the language its reader prefers; shown, never published.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Translation {
    pub title: String,
    pub body: String,
    pub suggested_fix: Option<String>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, specta::Type,
)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Quick,
    Standard,
    Deep,
    ReReview,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quick => "quick",
            Self::Standard => "standard",
            Self::Deep => "deep",
            Self::ReReview => "re-review",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(transparent)]
pub struct FindingId(String);

impl FindingId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A finding that passed validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub id: FindingId,
    pub roles: Vec<String>,
    /// One of the run's levels, repaired if the agent wrote something else.
    pub severity: SeverityId,
    /// What the agent wrote when it named no level of the run; the human sees the change.
    pub severity_written: Option<String>,
    pub file: String,
    pub start_line: u32,
    pub end_line: u32,
    pub title: String,
    pub body: String,
    pub suggested_fix: Option<String>,
    /// Another finding touches the same lines; the human decides whether they overlap.
    pub same_place: bool,
    /// For reading only; what is published is the text above.
    pub translation: Option<Translation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind", content = "field")]
pub enum RejectReason {
    /// The named field is missing or has an unusable value.
    InvalidField(String),
    FileNotInDiff,
    /// The file has no lines of the new version (deleted, binary, renamed without changes).
    NoCommentableLines,
    LinesOutsideDiff,
    /// The agent's own check disproved it; carries the reason it gave.
    Refuted(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RejectedFinding {
    pub title: Option<String>,
    pub file: Option<String>,
    pub reason: RejectReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidReview {
    pub summary: String,
    pub summary_translation: Option<String>,
    pub findings: Vec<Finding>,
    pub rejected: Vec<RejectedFinding>,
    /// Judgements on earlier comments; empty outside a re-review.
    pub previous: Vec<PreviousStatus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub enum InvalidReason {
    #[error("the file is not JSON")]
    NotJson,
    #[error("the top level is not an object")]
    NotAnObject,
    #[error("`findings` is not an array")]
    FindingsNotArray,
    #[error("`runId` does not match this run")]
    RunIdMismatch,
    #[error("`pr.headSha` does not match the reviewed commit")]
    HeadShaMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("review file is invalid")]
pub struct InvalidReview {
    pub reasons: Vec<InvalidReason>,
}

/// Text the user pastes into the agent's terminal; the app itself never types there.
pub fn repair_message(reasons: &[InvalidReason]) -> String {
    let errors = reasons
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ");
    format!("review.json is invalid: {errors}. Fix it, then rewrite DONE.")
}

/// What the output must say about the run it belongs to.
#[derive(Debug, Clone, Copy)]
pub struct Expected<'a> {
    pub run_id: &'a RunId,
    pub head_sha: &'a Sha,
    /// The run's own copy of the levels findings are read against.
    pub levels: &'a SeverityLevels,
}

pub fn schema_json() -> String {
    let schema = schemars::schema_for!(AgentReview);
    // A schema value always serializes.
    serde_json::to_string_pretty(&schema).unwrap_or_default()
}

/// Invalid only for what cannot be repaired; a broken finding is rejected on its own.
pub fn validate(
    raw: &str,
    expected: Expected<'_>,
    config: &Config,
) -> Result<ValidReview, InvalidReview> {
    let invalid = |reason| InvalidReview {
        reasons: vec![reason],
    };
    let value = extract_json(raw).ok_or_else(|| invalid(InvalidReason::NotJson))?;
    let object = value
        .as_object()
        .ok_or_else(|| invalid(InvalidReason::NotAnObject))?;

    let mut reasons = Vec::new();
    if object.get("runId").and_then(Value::as_str) != Some(expected.run_id.as_str()) {
        reasons.push(InvalidReason::RunIdMismatch);
    }
    let head_sha = object
        .get("pr")
        .and_then(|pr| pr.get("headSha"))
        .and_then(Value::as_str);
    if head_sha != Some(expected.head_sha.as_str()) {
        reasons.push(InvalidReason::HeadShaMismatch);
    }
    let items = object.get("findings").and_then(Value::as_array);
    if items.is_none() {
        reasons.push(InvalidReason::FindingsNotArray);
    }
    let Some(items) = items.filter(|_| reasons.is_empty()) else {
        return Err(InvalidReview { reasons });
    };

    let mut findings = Vec::new();
    let mut rejected = Vec::new();
    for item in items {
        if let Some(reason) = text(item, "refuted") {
            rejected.push(RejectedFinding {
                title: text(item, "title"),
                file: text(item, "file"),
                reason: RejectReason::Refuted(truncate(&reason, config.max_refuted_reason_chars)),
            });
            continue;
        }
        match read_finding(item, expected.levels, config) {
            Ok(finding) => findings.push(finding),
            Err(field) => rejected.push(RejectedFinding {
                title: text(item, "title"),
                file: text(item, "file"),
                reason: RejectReason::InvalidField(field.to_owned()),
            }),
        }
    }
    Ok(ValidReview {
        summary: text(&value, "summary").unwrap_or_default(),
        summary_translation: text(&value, "summaryTranslation"),
        findings,
        rejected,
        previous: read_previous(&value),
    })
}

/// Unusable entries are dropped: a missing judgement only shows the comment as not judged.
fn read_previous(value: &Value) -> Vec<PreviousStatus> {
    let Some(items) = value.get("previous").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let status = match text(item, "status")?
                .to_ascii_lowercase()
                .replace(['-', ' '], "_")
                .as_str()
            {
                "fixed" => PreviousStatusKind::Fixed,
                "not_fixed" | "notfixed" => PreviousStatusKind::NotFixed,
                "obsolete" => PreviousStatusKind::Obsolete,
                _ => return None,
            };
            Some(PreviousStatus {
                thread_id: text(item, "threadId")?,
                status,
                note: text(item, "note"),
            })
        })
        .collect()
}

/// Stable across re-reads of the same file, so user decisions stay attached.
pub fn finding_id(file: &str, start_line: u32, end_line: u32, title: &str) -> FindingId {
    let key = format!(
        "{file}\0{start_line}\0{end_line}\0{}",
        normalize_title(title)
    );
    FindingId(stable_hash(&key))
}

/// Tells one version of the agent's output from another.
pub fn output_fingerprint(raw: &str) -> String {
    stable_hash(raw)
}

fn stable_hash(text: &str) -> String {
    // FNV-1a, 64 bit: deterministic across runs and platforms, unlike the std hasher.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Case and spacing do not make two titles different.
pub fn normalize_title(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Agents sometimes wrap the JSON in a code fence or add a sentence around it.
fn extract_json(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if let Ok(value) = serde_json::from_str(trimmed) {
        return Some(value);
    }
    let fenced = trimmed.split_once("```").and_then(|(_, rest)| {
        let body = rest.rsplit_once("```")?.0;
        // Drop the language tag on the opening fence.
        Some(body.split_once('\n').map_or(body, |(_, after)| after))
    });
    if let Some(value) = fenced.and_then(|body| serde_json::from_str(body.trim()).ok()) {
        return Some(value);
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    serde_json::from_str(trimmed.get(start..=end)?).ok()
}

/// Returns the name of the first unusable field.
fn read_finding(
    item: &Value,
    levels: &SeverityLevels,
    config: &Config,
) -> Result<Finding, &'static str> {
    if !item.is_object() {
        return Err("finding");
    }
    // Only a set without levels leaves nothing to repair to.
    let severity = levels
        .resolve(text(item, "severity").as_deref())
        .ok_or("severity")?;
    let file = text(item, "file")
        .map(|raw| clean_path(&raw))
        .filter(|path| !path.is_empty())
        .ok_or("file")?;
    let start = line_number(item.get("startLine")).ok_or("startLine")?;
    let end = match item.get("endLine") {
        None | Some(Value::Null) => start,
        other => line_number(other).ok_or("endLine")?,
    };
    let (start_line, end_line) = (start.min(end), start.max(end));
    let title = text(item, "title")
        .map(|raw| truncate(&raw, config.max_title_chars))
        .ok_or("title")?;
    let body = text(item, "body").ok_or("body")?;
    Ok(Finding {
        id: finding_id(&file, start_line, end_line, &title),
        roles: vec![text(item, "role").unwrap_or_else(|| DEFAULT_ROLE.to_owned())],
        severity: severity.id,
        severity_written: severity.written,
        file,
        start_line,
        end_line,
        title,
        body,
        suggested_fix: text(item, "suggestedFix"),
        same_place: false,
        translation: item.get("translation").and_then(read_translation),
    })
}

/// A translation that lacks its title or body is left out; the finding itself stays.
fn read_translation(item: &Value) -> Option<Translation> {
    Some(Translation {
        title: text(item, "title")?,
        body: text(item, "body")?,
        suggested_fix: text(item, "suggestedFix"),
    })
}

/// A non-empty, trimmed string field.
fn text(item: &Value, field: &str) -> Option<String> {
    let value = item.get(field)?.as_str()?.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// A positive whole number, also when written as a string.
fn line_number(value: Option<&Value>) -> Option<u32> {
    let number = match value? {
        Value::Number(number) => number.as_u64()?,
        Value::String(raw) => raw.trim().parse().ok()?,
        _ => return None,
    };
    u32::try_from(number).ok().filter(|line| *line >= 1)
}

fn clean_path(raw: &str) -> String {
    raw.trim_start_matches("./")
        .trim_start_matches('/')
        .replace('\\', "/")
}

fn truncate(raw: &str, max_chars: usize) -> String {
    if raw.chars().count() <= max_chars {
        return raw.to_owned();
    }
    let mut short: String = raw.chars().take(max_chars.saturating_sub(1)).collect();
    short.push('…');
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(raw: &str) -> Result<ValidReview, InvalidReview> {
        check_with(raw, &SeverityLevels::default())
    }

    fn check_with(raw: &str, levels: &SeverityLevels) -> Result<ValidReview, InvalidReview> {
        let (run_id, head_sha) = (RunId::new("r1"), Sha::new("abc"));
        let expected = Expected {
            run_id: &run_id,
            head_sha: &head_sha,
            levels,
        };
        validate(raw, expected, &Config::default())
    }

    const HEADER: &str = r#""schemaVersion":1,"runId":"r1","pr":{"repo":"a/b","number":1,"headSha":"abc"},"mode":"standard","roles":["general"],"summary":"ok""#;

    fn review(findings: &str) -> String {
        format!("{{{HEADER},\"findings\":[{findings}]}}")
    }

    const GOOD: &str = r#"{"role":"security","severity":"CRITICAL","file":"src/a.ts","startLine":4,"endLine":6,"title":"SQL injection","body":"Mechanism.","suggestedFix":"Use params."}"#;

    #[test]
    fn reads_a_well_formed_review() {
        let valid = check(&review(GOOD)).expect("valid");
        assert_eq!(valid.summary, "ok");
        assert!(valid.rejected.is_empty());
        let finding = &valid.findings[0];
        assert_eq!(finding.roles, vec!["security"]);
        assert_eq!(
            (
                finding.severity.as_str(),
                finding.severity_written.as_deref()
            ),
            ("critical", None)
        );
        assert_eq!((finding.start_line, finding.end_line), (4, 6));
        assert_eq!(finding.suggested_fix.as_deref(), Some("Use params."));
    }

    #[test]
    fn keeps_a_translation_for_reading_and_drops_a_broken_one() {
        let finding = |extra: &str| {
            format!(
                r#"{{"severity":"WARNING","file":"a.ts","startLine":1,"title":"T","body":"B"{extra}}}"#
            )
        };
        let raw = format!(
            "{{{HEADER},\"summaryTranslation\":\"Все гаразд\",\"findings\":[{},{},{}]}}",
            finding(
                r#","translation":{"title":"Заголовок","body":"Текст","suggestedFix":"Виправ"}"#
            ),
            finding(r#","startLine":2,"translation":{"title":"Лише заголовок"}"#),
            finding(r#","startLine":3"#),
        );
        let valid = check(&raw).expect("valid");
        assert_eq!(valid.summary_translation.as_deref(), Some("Все гаразд"));
        assert_eq!(
            valid.findings.len(),
            3,
            "a broken translation never costs a finding"
        );
        let first = valid.findings[0].translation.as_ref().expect("translated");
        assert_eq!(
            (
                first.title.as_str(),
                first.body.as_str(),
                first.suggested_fix.as_deref()
            ),
            ("Заголовок", "Текст", Some("Виправ"))
        );
        assert_eq!(
            valid.findings[0].title, "T",
            "what is published stays as written"
        );
        assert!(valid.findings[1].translation.is_none() && valid.findings[2].translation.is_none());
    }

    #[test]
    fn extracts_json_from_wrappers() {
        let plain = review(GOOD);
        let wrapped = [
            format!("```json\n{plain}\n```"),
            format!("```\n{plain}\n```\n"),
            format!("Here is the review:\n{plain}\nDone."),
            format!("\n\n  {plain}  \n"),
        ];
        for raw in wrapped {
            assert_eq!(check(&raw).expect("valid").findings.len(), 1, "{raw}");
        }
    }

    #[test]
    fn repairs_findings() {
        let long_title = "t".repeat(200);
        let cases = [
            // lower-case severity, string line numbers, swapped range, "./" path, unknown field
            r#"{"severity":"warning","file":"./src/a.ts","startLine":"9","endLine":7,"title":" T ","body":"b","extra":1}"#.to_owned(),
            // no end line, null fix
            r#"{"role":"general","severity":"SUGGESTION","file":"/src/a.ts","startLine":7,"title":"T","body":"b","suggestedFix":null}"#.to_owned(),
            format!(r#"{{"severity":"CRITICAL","file":"src/a.ts","startLine":7,"endLine":9,"title":"{long_title}","body":"b"}}"#),
        ];
        let valid = check(&review(&cases.join(","))).expect("valid");
        assert!(valid.rejected.is_empty(), "{:?}", valid.rejected);
        let [first, second, third] = &valid.findings[..] else {
            panic!("three findings expected");
        };
        assert_eq!(
            (first.severity.as_str(), first.file.as_str()),
            ("minor", "src/a.ts")
        );
        assert_eq!(
            (first.start_line, first.end_line, first.title.as_str()),
            (7, 9, "T")
        );
        assert_eq!(first.roles, vec!["general"]);
        assert_eq!(
            (
                second.start_line,
                second.end_line,
                second.suggested_fix.clone()
            ),
            (7, 7, None)
        );
        assert_eq!(second.file, "src/a.ts");
        assert_eq!(third.title.chars().count(), 120);
        assert!(third.title.ends_with('…'));
    }

    #[test]
    fn rejects_only_the_broken_finding() {
        let broken = [
            (
                r#"{"severity":"WARNING","file":" ","startLine":1,"title":"t","body":"b"}"#,
                "file",
            ),
            (
                r#"{"severity":"WARNING","file":"a","startLine":0,"title":"t","body":"b"}"#,
                "startLine",
            ),
            (
                r#"{"severity":"WARNING","file":"a","startLine":1.5,"title":"t","body":"b"}"#,
                "startLine",
            ),
            (
                r#"{"severity":"WARNING","file":"a","startLine":1,"endLine":"x","title":"t","body":"b"}"#,
                "endLine",
            ),
            (
                r#"{"severity":"WARNING","file":"a","startLine":1,"body":"b"}"#,
                "title",
            ),
            (
                r#"{"severity":"WARNING","file":"a","startLine":1,"title":"t","body":""}"#,
                "body",
            ),
            (r#""not an object""#, "finding"),
        ];
        for (item, field) in broken {
            let valid = check(&review(&format!("{GOOD},{item}"))).expect("valid");
            assert_eq!(valid.findings.len(), 1, "{item}");
            assert_eq!(valid.rejected.len(), 1, "{item}");
            assert_eq!(
                valid.rejected[0].reason,
                RejectReason::InvalidField(field.into()),
                "{item}"
            );
        }
    }

    #[test]
    fn a_finding_is_never_dropped_over_its_level() {
        let item = |severity: &str| {
            format!(r#"{{{severity}"file":"a.ts","startLine":1,"title":"T","body":"B"}}"#)
        };
        let cases = [
            (
                SeverityLevels::default(),
                r#""severity":"BLOCKER","#,
                "minor",
                Some("BLOCKER"),
            ),
            (SeverityLevels::default(), "", "minor", Some("")),
            (
                SeverityLevels::default(),
                r#""severity":7,"#,
                "minor",
                Some(""),
            ),
            (
                SeverityLevels::default(),
                r#""severity":"Nit","#,
                "nit",
                None,
            ),
            (
                SeverityLevels::legacy(),
                r#""severity":"WARNING","#,
                "warning",
                None,
            ),
            (
                SeverityLevels::legacy(),
                r#""severity":"SUGGESTION","#,
                "suggestion",
                None,
            ),
        ];
        for (levels, severity, id, written) in cases {
            let valid = check_with(&review(&item(severity)), &levels).expect("valid");
            assert!(valid.rejected.is_empty(), "{severity}");
            let finding = &valid.findings[0];
            assert_eq!(
                (
                    finding.severity.as_str(),
                    finding.severity_written.as_deref()
                ),
                (id, written),
                "{severity}"
            );
        }
    }

    #[test]
    fn a_refuted_finding_is_set_aside_with_its_reason() {
        let long = "r".repeat(1000);
        let refuted = |reason: &str| {
            format!(
                r#"{{"severity":"WARNING","file":"b.ts","startLine":2,"title":"Race","body":"b","refuted":"{reason}"}}"#
            )
        };
        let raw = review(&format!(
            "{GOOD},{},{},{}",
            refuted("Guarded at b.ts:10"),
            refuted("  "),
            refuted(&long)
        ));
        let valid = check(&raw).expect("valid");
        assert_eq!(valid.findings.len(), 2, "an empty reason refutes nothing");
        let reasons: Vec<_> = valid.rejected.iter().map(|r| r.reason.clone()).collect();
        let cut = Config::default().max_refuted_reason_chars;
        assert_eq!(
            reasons,
            vec![
                RejectReason::Refuted("Guarded at b.ts:10".into()),
                RejectReason::Refuted(truncate(&long, cut)),
            ]
        );
        assert_eq!(valid.rejected[0].title.as_deref(), Some("Race"));
    }

    #[test]
    fn invalid_only_when_unrepairable() {
        let cases = [
            ("not json at all", vec![InvalidReason::NotJson]),
            ("{ \"runId\": ", vec![InvalidReason::NotJson]),
            ("[1,2]", vec![InvalidReason::NotAnObject]),
            (
                r#"{"runId":"other","pr":{"headSha":"abc"},"findings":[]}"#,
                vec![InvalidReason::RunIdMismatch],
            ),
            (
                r#"{"runId":"r1","pr":{"headSha":"zzz"},"findings":[]}"#,
                vec![InvalidReason::HeadShaMismatch],
            ),
            (
                r#"{"runId":"r1","pr":{"headSha":"abc"},"findings":{}}"#,
                vec![InvalidReason::FindingsNotArray],
            ),
            (
                r#"{"findings":"none"}"#,
                vec![
                    InvalidReason::RunIdMismatch,
                    InvalidReason::HeadShaMismatch,
                    InvalidReason::FindingsNotArray,
                ],
            ),
        ];
        for (raw, reasons) in cases {
            assert_eq!(check(raw), Err(InvalidReview { reasons }), "{raw}");
        }
    }

    #[test]
    fn repair_message_lists_the_problems() {
        assert_eq!(
            repair_message(&[
                InvalidReason::RunIdMismatch,
                InvalidReason::FindingsNotArray
            ]),
            "review.json is invalid: `runId` does not match this run; `findings` is not an array. \
             Fix it, then rewrite DONE."
        );
    }

    #[test]
    fn reads_judgements_on_earlier_comments() {
        let raw = r#"{"runId":"r1","pr":{"headSha":"abc"},"findings":[],"previous":[
            {"threadId":"t1","status":"fixed"},
            {"threadId":"t2","status":"Not-Fixed","note":" still there "},
            {"threadId":"t3","status":"obsolete","note":""},
            {"threadId":"t4","status":"maybe"},
            {"status":"fixed"},
            "junk"]}"#;
        let previous = check(raw).expect("valid").previous;
        let view: Vec<_> = previous
            .iter()
            .map(|p| (p.thread_id.as_str(), p.status, p.note.as_deref()))
            .collect();
        assert_eq!(
            view,
            vec![
                ("t1", PreviousStatusKind::Fixed, None),
                ("t2", PreviousStatusKind::NotFixed, Some("still there")),
                ("t3", PreviousStatusKind::Obsolete, None),
            ]
        );
        assert!(check(&review(GOOD)).expect("valid").previous.is_empty());
    }

    #[test]
    fn zero_findings_and_missing_summary_are_valid() {
        let valid = check(r#"{"runId":"r1","pr":{"headSha":"abc"},"findings":[]}"#).expect("valid");
        assert_eq!((valid.summary.as_str(), valid.findings.len()), ("", 0));
    }

    #[test]
    fn finding_id_is_stable_and_ignores_title_spacing() {
        let id = finding_id("src/a.ts", 4, 6, "SQL injection");
        assert_eq!(
            id.as_str(),
            finding_id("src/a.ts", 4, 6, "  sql   INJECTION ").as_str()
        );
        assert_eq!(id.as_str().len(), 16);
        assert_ne!(id, finding_id("src/a.ts", 4, 7, "SQL injection"));
        assert_ne!(id, finding_id("src/b.ts", 4, 6, "SQL injection"));
    }

    #[test]
    fn schema_names_the_required_fields() {
        let schema: Value = serde_json::from_str(&schema_json()).expect("schema is JSON");
        let required = schema["required"].as_array().expect("required list");
        for field in [
            "schemaVersion",
            "runId",
            "pr",
            "mode",
            "roles",
            "summary",
            "findings",
        ] {
            assert!(required.iter().any(|name| name == field), "{field}");
        }
        let text = schema.to_string();
        for needle in [
            "severity",
            "re-review",
            "startLine",
            "suggestedFix",
            "headSha",
        ] {
            assert!(text.contains(needle), "{needle}");
        }
    }
}
