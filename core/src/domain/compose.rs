//! The human's side of a review: decisions on findings, edits, and what finally goes to the host.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::diff_parser::ParsedDiff;
use super::grounding::clamp_lines;
use super::inbox::{commits_after, CommitsAfter, PrDetails};
use super::ingest::ProcessedReview;
use super::pr::Sha;
use super::rereview::{self, PreviousView};
use super::review::{Finding, FindingId};
use super::severity::{PostedAs, SeverityLevels};
use super::verdict::{self, Verdict};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    #[default]
    Pending,
    Accepted,
    Dismissed,
}

/// Stored with the run, keyed by finding id; everything else is recomputed from the output file.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ComposeState {
    pub decisions: BTreeMap<String, Decision>,
    /// Finding texts the user rewrote.
    pub bodies: BTreeMap<String, String>,
    pub summary: Option<String>,
    /// Set only by an explicit choice; otherwise the suggestion applies.
    pub verdict: Option<Verdict>,
    /// The version of the agent's output the decisions were made on; none before the first one.
    #[serde(default)]
    pub based_on: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ComposeChange {
    Decide {
        finding: FindingId,
        decision: Decision,
    },
    /// One decision for several findings at once, e.g. every critical one.
    DecideMany {
        findings: Vec<FindingId>,
        decision: Decision,
    },
    EditBody {
        finding: FindingId,
        body: String,
    },
    EditSummary {
        summary: String,
    },
    ChooseVerdict {
        verdict: Option<Verdict>,
    },
    /// The agent rewrote its output: carry the decisions over to the new version.
    KeepDecisions,
    /// The agent rewrote its output: forget every decision and edit.
    StartOver,
}

impl ComposeState {
    /// The agent's output is no longer the one the decisions were made on.
    pub fn output_changed(&self, fingerprint: &str) -> bool {
        self.based_on
            .as_deref()
            .is_some_and(|based_on| based_on != fingerprint)
    }

    /// Applies a change made while looking at the given version of the output.
    pub fn apply_on(
        &mut self,
        change: ComposeChange,
        fingerprint: &str,
    ) -> Result<(), ComposeError> {
        match change {
            ComposeChange::KeepDecisions => self.based_on = Some(fingerprint.to_owned()),
            ComposeChange::StartOver => *self = Self::default(),
            edit => {
                // An edit on a screen that shows an older version would be a blind one.
                if self.output_changed(fingerprint) {
                    return Err(ComposeError::OutputChanged);
                }
                self.based_on = Some(fingerprint.to_owned());
                self.apply(edit);
            }
        }
        Ok(())
    }

    fn apply(&mut self, change: ComposeChange) {
        match change {
            ComposeChange::KeepDecisions | ComposeChange::StartOver => {}
            ComposeChange::Decide { finding, decision } => {
                self.decisions.insert(finding.as_str().to_owned(), decision);
            }
            ComposeChange::DecideMany { findings, decision } => {
                for finding in findings {
                    self.decisions.insert(finding.as_str().to_owned(), decision);
                }
            }
            ComposeChange::EditBody { finding, body } => {
                self.bodies.insert(finding.as_str().to_owned(), body);
            }
            ComposeChange::EditSummary { summary } => self.summary = Some(summary),
            ComposeChange::ChooseVerdict { verdict } => self.verdict = verdict,
        }
    }

    pub fn decision(&self, finding: &FindingId) -> Decision {
        self.decisions
            .get(finding.as_str())
            .copied()
            .unwrap_or_default()
    }

    pub fn body<'a>(&'a self, finding: &'a Finding) -> &'a str {
        self.bodies
            .get(finding.id.as_str())
            .map_or(&finding.body, String::as_str)
    }

    pub fn summary<'a>(&'a self, review: &'a ProcessedReview) -> &'a str {
        self.summary.as_deref().unwrap_or(&review.summary)
    }
}

/// How the pull request moved after the run started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Drift {
    #[default]
    Current,
    /// The reviewed commit is still there, with newer ones on top.
    #[serde(rename_all = "camelCase")]
    CommitsAdded {
        count: u32,
        /// The reviewed commit is older than the loaded ones: the real number is higher.
        or_more: bool,
    },
    /// The reviewed commit is gone: nothing can be attached to its lines any more.
    Rewritten,
}

impl Drift {
    pub fn is_current(self) -> bool {
        self == Self::Current
    }

    /// The same kind of situation; a changed commit count does not make it a different one.
    pub fn same_situation(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

/// Compares the reviewed commit with the head on the host; details are needed once they differ.
pub fn drift(reviewed: &Sha, head: &Sha, details: Option<&PrDetails>) -> Drift {
    if reviewed == head {
        return Drift::Current;
    }
    let unknown = Drift::CommitsAdded {
        count: 1,
        or_more: true,
    };
    let Some(details) = details.filter(|details| &details.head_sha == head) else {
        return unknown;
    };
    match commits_after(details, Some(reviewed)) {
        CommitsAfter::Exactly(0) => unknown,
        CommitsAfter::Exactly(count) => Drift::CommitsAdded {
            count,
            or_more: false,
        },
        CommitsAfter::AtLeast(count) => Drift::CommitsAdded {
            count,
            or_more: true,
        },
        CommitsAfter::Rewritten => Drift::Rewritten,
    }
}

/// Facts about the pull request that limit which verdicts make sense.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The host does not let authors approve or block their own pull request.
    pub own_pr: bool,
    /// The head moved after the run: an approval would cover code nobody reviewed.
    pub stale: bool,
}

pub fn allowed_verdicts(limits: Limits) -> Vec<Verdict> {
    if limits.own_pr {
        return vec![Verdict::Comment];
    }
    if limits.stale {
        return vec![Verdict::Comment, Verdict::RequestChanges];
    }
    vec![Verdict::Approve, Verdict::Comment, Verdict::RequestChanges]
}

/// Suggested from the accepted findings; falls back to a plain comment when that is not allowed.
pub fn suggested_verdict(
    review: &ProcessedReview,
    state: &ComposeState,
    limits: Limits,
) -> Verdict {
    let accepted = accepted(review, state).map(|finding| &finding.severity);
    let suggestion = verdict::suggest(accepted, &review.levels);
    if allowed_verdicts(limits).contains(&suggestion) {
        suggestion
    } else {
        Verdict::Comment
    }
}

/// What would be published right now: the explicit choice while it is allowed, else the suggestion.
pub fn effective_verdict(
    review: &ProcessedReview,
    state: &ComposeState,
    limits: Limits,
) -> Verdict {
    state
        .verdict
        .filter(|chosen| allowed_verdicts(limits).contains(chosen))
        .unwrap_or_else(|| suggested_verdict(review, state, limits))
}

pub fn accepted_count(review: &ProcessedReview, state: &ComposeState) -> u32 {
    u32::try_from(accepted(review, state).count()).unwrap_or(u32::MAX)
}

fn accepted<'a>(
    review: &'a ProcessedReview,
    state: &'a ComposeState,
) -> impl Iterator<Item = &'a Finding> {
    review
        .findings
        .iter()
        .filter(|finding| state.decision(&finding.id) == Decision::Accepted)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingComment {
    pub path: String,
    pub line: u32,
    pub start_line: Option<u32>,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingReview {
    /// The commit the agent reviewed; line numbers are only right for it.
    pub commit: Sha,
    pub verdict: Verdict,
    pub body: String,
    pub comments: Vec<OutgoingComment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ComposeError {
    #[error("this verdict is not available for this pull request")]
    VerdictNotAllowed,
    #[error("a comment or a change request needs a summary")]
    EmptySummary,
    #[error("the agent rewrote the review after the decisions were made")]
    OutputChanged,
}

/// Builds the review from accepted findings only; the explicit verdict wins over the suggestion.
pub fn outgoing(
    review: &ProcessedReview,
    state: &ComposeState,
    diff: &ParsedDiff,
    commit: &Sha,
    limits: Limits,
) -> Result<OutgoingReview, ComposeError> {
    let verdict = state
        .verdict
        .unwrap_or_else(|| suggested_verdict(review, state, limits));
    if !allowed_verdicts(limits).contains(&verdict) {
        return Err(ComposeError::VerdictNotAllowed);
    }
    let mut body = state.summary(review).trim().to_owned();
    let mut comments = Vec::new();
    for finding in accepted(review, state) {
        let text = comment_text(finding, state.body(finding), &review.levels);
        let anchor = diff
            .files
            .iter()
            .find(|file| file.path == finding.file)
            .and_then(|file| clamp_lines(finding.start_line, finding.end_line, file));
        match (anchor, review.levels.posted_as(&finding.severity)) {
            (Some(anchor), PostedAs::Thread) => comments.push(OutgoingComment {
                path: finding.file.clone(),
                line: anchor.line,
                start_line: anchor.start_line,
                body: text,
            }),
            // Levels posted in the summary, and notes with nothing to attach to, reach the author
            // through the body, so threads are opened only for what matters.
            (anchor, _) => {
                let line = anchor.map_or(finding.end_line, |anchor| anchor.line);
                append_note(&mut body, &finding.file, line, &text);
            }
        }
    }
    if body.is_empty() && verdict != Verdict::Approve {
        return Err(ComposeError::EmptySummary);
    }
    Ok(OutgoingReview {
        commit: commit.clone(),
        verdict,
        body,
        comments,
    })
}

/// A re-review also tells the author what became of the earlier comments.
pub fn with_previous(mut review: OutgoingReview, previous: &[PreviousView]) -> OutgoingReview {
    if let Some(summary) = rereview::summary(previous) {
        if !review.body.is_empty() {
            review.body.push_str("\n\n");
        }
        review.body.push_str(&summary);
    }
    review
}

/// When the host rejects the inline comments, everything goes into the body instead.
pub fn without_inline_comments(review: &OutgoingReview) -> OutgoingReview {
    let mut body = review.body.clone();
    for comment in &review.comments {
        append_note(&mut body, &comment.path, comment.line, &comment.body);
    }
    OutgoingReview {
        body,
        comments: Vec::new(),
        ..review.clone()
    }
}

/// After a history rewrite the reviewed lines are gone: one plain comment on the current head.
pub fn for_rewritten_history(
    review: &OutgoingReview,
    head: &Sha,
    reviewed: &Sha,
) -> OutgoingReview {
    let flat = without_inline_comments(review);
    let short: String = reviewed.as_str().chars().take(7).collect();
    let note = format!(
        "_Reviewed at commit `{short}`, which is no longer part of this pull request; \
         the notes below are not attached to lines._"
    );
    let body = if flat.body.is_empty() {
        note
    } else {
        format!("{note}\n\n{}", flat.body)
    };
    OutgoingReview {
        commit: head.clone(),
        body,
        ..flat
    }
}

fn comment_text(finding: &Finding, body: &str, levels: &SeverityLevels) -> String {
    let severity = levels.label(&finding.severity);
    let mut text = format!("**{severity}: {}**\n\n{}", finding.title, body.trim());
    if let Some(fix) = &finding.suggested_fix {
        text.push_str(&format!("\n\n**Suggested fix**\n\n{}", fix.trim()));
    }
    text
}

fn append_note(body: &mut String, path: &str, line: u32, text: &str) {
    if !body.is_empty() {
        body.push_str("\n\n---\n\n");
    }
    body.push_str(&format!("`{path}:{line}`\n\n{text}"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::config::Config;
    use crate::domain::diff_parser::parse;
    use crate::domain::ingest::process;
    use crate::domain::pr::RunId;
    use crate::domain::review::Expected;

    const PATCH: &str = include_str!("../../tests/fixtures/pr-basic.patch");
    const REVIEW: &str = include_str!("../../tests/fixtures/review-basic.json");
    const OPEN: Limits = Limits {
        own_pr: false,
        stale: false,
    };

    /// The fixture against the levels runs had before levels became settings.
    fn processed() -> (ProcessedReview, ParsedDiff) {
        processed_with(&SeverityLevels::legacy())
    }

    fn processed_with(levels: &SeverityLevels) -> (ProcessedReview, ParsedDiff) {
        let (run_id, head_sha) = (RunId::new("ab12cd34"), Sha::new("a7a304b0c1"));
        let expected = Expected {
            run_id: &run_id,
            head_sha: &head_sha,
            levels,
        };
        let diff = parse(PATCH);
        (
            process(REVIEW, expected, &diff, &Config::default()).expect("valid"),
            diff,
        )
    }

    fn decide(
        state: &mut ComposeState,
        review: &ProcessedReview,
        index: usize,
        decision: Decision,
    ) {
        state.apply(ComposeChange::Decide {
            finding: review.findings[index].id.clone(),
            decision,
        });
    }

    #[test]
    fn verdict_follows_accepted_findings_and_limits() {
        let (review, _) = processed();
        let mut state = ComposeState::default();
        assert_eq!(
            suggested_verdict(&review, &state, OPEN),
            Verdict::Approve,
            "nothing accepted yet"
        );

        decide(&mut state, &review, 0, Decision::Accepted);
        assert_eq!(
            suggested_verdict(&review, &state, OPEN),
            Verdict::Comment,
            "a warning"
        );
        decide(&mut state, &review, 1, Decision::Accepted);
        assert_eq!(
            suggested_verdict(&review, &state, OPEN),
            Verdict::RequestChanges,
            "a critical"
        );
        decide(&mut state, &review, 1, Decision::Dismissed);
        assert_eq!(
            suggested_verdict(&review, &state, OPEN),
            Verdict::Comment,
            "dismissed again"
        );

        let own = Limits {
            own_pr: true,
            stale: false,
        };
        let stale = Limits {
            own_pr: false,
            stale: true,
        };
        decide(&mut state, &review, 1, Decision::Accepted);
        assert_eq!(suggested_verdict(&review, &state, own), Verdict::Comment);
        assert_eq!(allowed_verdicts(own), vec![Verdict::Comment]);
        assert_eq!(
            allowed_verdicts(stale),
            vec![Verdict::Comment, Verdict::RequestChanges]
        );
        assert_eq!(
            suggested_verdict(&review, &ComposeState::default(), stale),
            Verdict::Comment
        );

        assert_eq!(accepted_count(&review, &state), 2);
        state.apply(ComposeChange::ChooseVerdict {
            verdict: Some(Verdict::Approve),
        });
        assert_eq!(effective_verdict(&review, &state, OPEN), Verdict::Approve);
        assert_eq!(effective_verdict(&review, &state, own), Verdict::Comment);
    }

    #[test]
    fn publishes_only_accepted_findings_with_clamped_lines() {
        let (review, diff) = processed();
        let mut state = ComposeState::default();
        decide(&mut state, &review, 1, Decision::Accepted);
        decide(&mut state, &review, 2, Decision::Accepted);
        decide(&mut state, &review, 3, Decision::Dismissed);
        state.apply(ComposeChange::EditBody {
            finding: review.findings[2].id.clone(),
            body: "  Rewritten by the human.  ".into(),
        });

        let out =
            outgoing(&review, &state, &diff, &Sha::new("a7a304b0c1"), OPEN).expect("outgoing");
        assert_eq!(out.verdict, Verdict::RequestChanges);
        assert_eq!(out.commit.as_str(), "a7a304b0c1");
        // The suggestion is a nit: it goes into the body at its clamped line, not into a thread.
        assert_eq!(
            out.body,
            "Two blocking problems in the user service.\n\n---\n\n`src/users/service.ts:16`\n\n\
             **Suggestion: The rows check is dead code**\n\nRewritten by the human."
        );
        let anchors: Vec<_> = out
            .comments
            .iter()
            .map(|c| (c.path.as_str(), c.start_line, c.line))
            .collect();
        assert_eq!(anchors, vec![("src/users/service.ts", None, 13)]);
        assert_eq!(
            out.comments[0].body,
            "**Critical: SQL injection in findUser**\n\n`id` is interpolated into the query text.\n\n\
             **Suggested fix**\n\nUse a parameter."
        );
    }

    #[test]
    fn the_level_decides_thread_or_body_and_the_verdict() {
        use crate::domain::severity::{SeverityId, SeverityLevel};
        let quiet_minor = SeverityLevels::new(
            SeverityLevels::default()
                .levels()
                .iter()
                .map(|level| SeverityLevel {
                    posted_as: match level.id.as_str() {
                        "minor" => PostedAs::Summary,
                        _ => level.posted_as,
                    },
                    ..level.clone()
                })
                .collect(),
            &Config::default(),
        )
        .expect("valid");
        let cases = [
            (
                SeverityLevels::default(),
                "critical",
                true,
                Verdict::RequestChanges,
            ),
            (SeverityLevels::default(), "minor", true, Verdict::Comment),
            (SeverityLevels::default(), "nit", false, Verdict::Comment),
            (quiet_minor, "minor", false, Verdict::Comment),
            (SeverityLevels::legacy(), "warning", true, Verdict::Comment),
            (
                SeverityLevels::legacy(),
                "suggestion",
                false,
                Verdict::Comment,
            ),
        ];
        for (levels, id, threaded, verdict) in cases {
            let (review, diff) = processed_with(&levels);
            let mut state = ComposeState::default();
            let index = review
                .findings
                .iter()
                .position(|finding| finding.severity == SeverityId::new(id))
                .expect("a finding of the level");
            decide(&mut state, &review, index, Decision::Accepted);
            let out =
                outgoing(&review, &state, &diff, &Sha::new("a7a304b0c1"), OPEN).expect("outgoing");
            assert_eq!(out.comments.len() == 1, threaded, "{id}");
            assert_eq!(out.verdict, verdict, "{id}");
        }
    }

    #[test]
    fn explicit_verdict_and_summary_win_but_limits_hold() {
        let (review, diff) = processed();
        let commit = Sha::new("a7a304b0c1");
        let mut state = ComposeState::default();
        decide(&mut state, &review, 1, Decision::Accepted);
        state.apply(ComposeChange::ChooseVerdict {
            verdict: Some(Verdict::Comment),
        });
        state.apply(ComposeChange::EditSummary {
            summary: "My own words.".into(),
        });
        let out = outgoing(&review, &state, &diff, &commit, OPEN).expect("outgoing");
        assert_eq!(
            (out.verdict, out.body.as_str()),
            (Verdict::Comment, "My own words.")
        );

        state.apply(ComposeChange::ChooseVerdict {
            verdict: Some(Verdict::Approve),
        });
        for limits in [
            Limits {
                own_pr: true,
                stale: false,
            },
            Limits {
                own_pr: false,
                stale: true,
            },
        ] {
            assert_eq!(
                outgoing(&review, &state, &diff, &commit, limits),
                Err(ComposeError::VerdictNotAllowed)
            );
        }

        state.apply(ComposeChange::ChooseVerdict { verdict: None });
        state.apply(ComposeChange::EditSummary {
            summary: "   ".into(),
        });
        assert_eq!(
            outgoing(&review, &state, &diff, &commit, OPEN),
            Err(ComposeError::EmptySummary)
        );

        let nothing_accepted = ComposeState {
            summary: Some(String::new()),
            ..ComposeState::default()
        };
        let approve = outgoing(&review, &nothing_accepted, &diff, &commit, OPEN)
            .expect("approve needs no text");
        assert_eq!(
            (approve.verdict, approve.comments.len()),
            (Verdict::Approve, 0)
        );
    }

    #[test]
    fn fallback_moves_inline_comments_into_the_body() {
        let (review, diff) = processed();
        let mut state = ComposeState::default();
        decide(&mut state, &review, 0, Decision::Accepted);
        let out =
            outgoing(&review, &state, &diff, &Sha::new("a7a304b0c1"), OPEN).expect("outgoing");
        let flat = without_inline_comments(&out);
        assert!(flat.comments.is_empty());
        assert_eq!(flat.verdict, out.verdict);
        assert_eq!(
            flat.body,
            "Two blocking problems in the user service.\n\n---\n\n`src/users/routes handler.ts:4`\n\n\
             **Warning: limit 0 becomes 50**\n\n`||` treats 0 as absent."
        );
    }

    #[test]
    fn one_decision_covers_several_findings() {
        let id =
            |text: &str| -> FindingId { serde_json::from_str(&format!("\"{text}\"")).expect("id") };
        let mut state = ComposeState::default();
        let ids = [id("a"), id("b")];
        state
            .apply_on(
                ComposeChange::DecideMany {
                    findings: ids.to_vec(),
                    decision: Decision::Accepted,
                },
                "v1",
            )
            .expect("applied");
        assert!(ids
            .iter()
            .all(|id| state.decision(id) == Decision::Accepted));
        assert_eq!(state.decision(&id("c")), Decision::Pending);

        let blind = state.apply_on(
            ComposeChange::DecideMany {
                findings: vec![id("a")],
                decision: Decision::Dismissed,
            },
            "v2",
        );
        assert_eq!(
            blind,
            Err(ComposeError::OutputChanged),
            "never on an unseen version"
        );
    }

    #[test]
    fn decisions_belong_to_one_version_of_the_output() {
        let (review, _) = processed();
        let accept = || ComposeChange::Decide {
            finding: review.findings[0].id.clone(),
            decision: Decision::Accepted,
        };
        let mut state = ComposeState::default();
        assert!(!state.output_changed("v1"), "nothing decided yet");
        state.apply_on(accept(), "v1").expect("first decision");
        assert!(!state.output_changed("v1") && state.output_changed("v2"));

        assert_eq!(
            state.apply_on(accept(), "v2"),
            Err(ComposeError::OutputChanged)
        );
        state
            .apply_on(ComposeChange::KeepDecisions, "v2")
            .expect("kept");
        assert!(!state.output_changed("v2"));
        assert_eq!(state.decision(&review.findings[0].id), Decision::Accepted);

        state
            .apply_on(ComposeChange::StartOver, "v3")
            .expect("reset");
        assert_eq!(state, ComposeState::default());
    }

    #[test]
    fn drift_tells_added_commits_from_rewritten_history() {
        use crate::domain::inbox::tests::details;
        let added = |count, or_more| Drift::CommitsAdded { count, or_more };
        let full = details("h4", &["h1", "h2", "h3", "h4"], true);
        let partial = details("h4", &["h3", "h4"], false);
        let cases = [
            ("h4", "h4", None, Drift::Current),
            ("h2", "h4", Some(&full), added(2, false)),
            ("gone", "h4", Some(&full), Drift::Rewritten),
            ("h1", "h4", Some(&partial), added(2, true)),
            ("h2", "h4", None, added(1, true)),
            // Details of another head say nothing about this one.
            ("h2", "h5", Some(&full), added(1, true)),
        ];
        for (reviewed, head, details, expected) in cases {
            let found = drift(&Sha::new(reviewed), &Sha::new(head), details);
            assert_eq!(found, expected, "{reviewed} -> {head}");
        }
        assert!(added(1, false).same_situation(added(3, true)));
        assert!(!added(1, false).same_situation(Drift::Rewritten));
        assert!(Drift::Current.is_current() && !Drift::Rewritten.is_current());
    }

    #[test]
    fn rewritten_history_gets_one_plain_comment_on_the_current_head() {
        let (review, diff) = processed();
        let mut state = ComposeState::default();
        decide(&mut state, &review, 1, Decision::Accepted);
        let reviewed = Sha::new("a7a304b0c1");
        let stale = Limits {
            own_pr: false,
            stale: true,
        };
        let inline = outgoing(&review, &state, &diff, &reviewed, stale).expect("outgoing");
        let plain = for_rewritten_history(&inline, &Sha::new("newhead"), &reviewed);
        assert_eq!(plain.commit.as_str(), "newhead");
        assert!(plain.comments.is_empty());
        assert!(plain
            .body
            .starts_with("_Reviewed at commit `a7a304b`, which is no longer part"));
        assert!(plain.body.contains("`src/users/service.ts:13`"));
        assert!(plain.body.contains("SQL injection in findUser"));
    }

    #[test]
    fn a_re_review_reports_on_earlier_comments() {
        use crate::domain::rereview::{PreviousStatusKind, PreviousThread};
        let (review, diff) = processed();
        let out = outgoing(
            &review,
            &ComposeState::default(),
            &diff,
            &Sha::new("a7a304b0c1"),
            OPEN,
        )
        .expect("outgoing");
        let view = |status| PreviousView {
            thread: PreviousThread {
                id: "t1".into(),
                path: "src/users/service.ts".into(),
                line: Some(13),
                body: "Use a parameter.".into(),
                resolved: false,
                outdated: false,
            },
            status,
            note: None,
        };
        let with = with_previous(out.clone(), &[view(Some(PreviousStatusKind::NotFixed))]);
        assert_eq!(
            with.body,
            "Two blocking problems in the user service.\n\n\
             **Previous comments:** 0 fixed, 1 not fixed, 0 obsolete.\n- `src/users/service.ts:13` — still open"
        );
        assert_eq!(
            with_previous(out.clone(), &[view(None)]),
            out,
            "nothing judged, nothing added"
        );
    }
}
