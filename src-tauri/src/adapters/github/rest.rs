//! The review endpoint: request body and answer. Tested without the network.

use pr_zero_core::domain::compose::OutgoingReview;
use pr_zero_core::domain::verdict::Verdict;
use pr_zero_core::ports::git_host::{GitHostError, PostedReview};
use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::{json, Value};

/// Comments go on lines of the new version only.
const SIDE: &str = "RIGHT";

pub fn review_payload(review: &OutgoingReview) -> Value {
    let comments: Vec<Value> = review
        .comments
        .iter()
        .map(|comment| {
            let mut entry = json!({ "path": comment.path, "line": comment.line, "side": SIDE, "body": comment.body });
            if let Some(start_line) = comment.start_line {
                entry["start_line"] = json!(start_line);
                entry["start_side"] = json!(SIDE);
            }
            entry
        })
        .collect();
    json!({
        "commit_id": review.commit.as_str(),
        "event": match review.verdict {
            Verdict::Approve => "APPROVE",
            Verdict::Comment => "COMMENT",
            Verdict::RequestChanges => "REQUEST_CHANGES",
        },
        "body": review.body,
        "comments": comments,
    })
}

#[derive(Deserialize)]
struct Created {
    html_url: String,
    #[serde(default)]
    body: Option<String>,
}

pub fn parse_created(body: &str) -> Result<PostedReview, GitHostError> {
    let created: Created = serde_json::from_str(body)
        .map_err(|_| GitHostError::Failed("unreadable answer to the published review".into()))?;
    Ok(PostedReview {
        url: created.html_url,
        body: created.body.unwrap_or_default(),
    })
}

/// The text of a refusal, without anything else the host sent along.
pub fn rejection_message(body: &str) -> String {
    #[derive(Deserialize)]
    struct Refusal {
        #[serde(default)]
        message: String,
        #[serde(default)]
        errors: Vec<Value>,
    }
    let Ok(refusal) = serde_json::from_str::<Refusal>(body) else {
        return "validation failed".to_owned();
    };
    let details: Vec<String> = refusal
        .errors
        .iter()
        .map(|error| {
            error
                .as_str()
                .map_or_else(|| error.to_string(), str::to_owned)
        })
        .collect();
    if details.is_empty() {
        refusal.message
    } else {
        format!("{}: {}", refusal.message, details.join("; "))
    }
}

/// Asks for the diff text instead of the pull request's JSON.
pub const DIFF_ACCEPT: &str = "application/vnd.github.diff";

/// The diff of a pull request from the answer to a diff request.
pub fn diff_outcome(status: StatusCode, body: String) -> Result<String, GitHostError> {
    match status {
        status if status.is_success() => Ok(body),
        StatusCode::UNAUTHORIZED => Err(GitHostError::Unauthorized),
        StatusCode::NOT_FOUND => Err(GitHostError::NotFound),
        // The host refuses to render diffs above its own size limit.
        status => Err(GitHostError::Failed(format!(
            "the git host answered {status}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pr_zero_core::domain::compose::OutgoingComment;
    use pr_zero_core::domain::pr::Sha;

    #[test]
    fn builds_the_request_body() {
        let review = OutgoingReview {
            commit: Sha::new("ecdd80bb57125d7ba9641ffaa4d7d2c19d3f3091"),
            verdict: Verdict::RequestChanges,
            body: "Two problems.".into(),
            comments: vec![
                OutgoingComment {
                    path: "src/a b.ts".into(),
                    line: 16,
                    start_line: Some(13),
                    body: "**Critical: x**".into(),
                },
                OutgoingComment {
                    path: "src/c.ts".into(),
                    line: 4,
                    start_line: None,
                    body: "one line".into(),
                },
            ],
        };
        assert_eq!(
            review_payload(&review),
            json!({
                "commit_id": "ecdd80bb57125d7ba9641ffaa4d7d2c19d3f3091",
                "event": "REQUEST_CHANGES",
                "body": "Two problems.",
                "comments": [
                    { "path": "src/a b.ts", "line": 16, "side": "RIGHT", "start_line": 13, "start_side": "RIGHT", "body": "**Critical: x**" },
                    { "path": "src/c.ts", "line": 4, "side": "RIGHT", "body": "one line" },
                ],
            })
        );
    }

    #[test]
    fn maps_every_verdict() {
        for (verdict, event) in [(Verdict::Approve, "APPROVE"), (Verdict::Comment, "COMMENT")] {
            let review = OutgoingReview {
                commit: Sha::new("abc"),
                verdict,
                body: String::new(),
                comments: Vec::new(),
            };
            assert_eq!(review_payload(&review)["event"], event);
        }
    }

    #[test]
    fn reads_the_created_review_and_refusals() {
        let created = parse_created(include_str!("fixtures/review_created.json")).expect("parsed");
        assert_eq!(
            created.url,
            "https://github.com/acme/web/pull/3#pullrequestreview-5847306912"
        );
        assert!(created.body.starts_with("PR Zero publishing test."));
        assert!(parse_created("<html>").is_err());

        let refusal = r#"{"message":"Unprocessable Entity","errors":["Line could not be resolved"],"documentation_url":"https://docs.github.com/rest"}"#;
        assert_eq!(
            rejection_message(refusal),
            "Unprocessable Entity: Line could not be resolved"
        );
        assert_eq!(
            rejection_message(r#"{"message":"Validation Failed"}"#),
            "Validation Failed"
        );
        assert_eq!(rejection_message("not json"), "validation failed");
    }

    #[test]
    fn reads_the_diff_answer() {
        let diff = "diff --git a/x b/x\n".to_owned();
        assert_eq!(diff_outcome(StatusCode::OK, diff.clone()), Ok(diff));
        let missing = include_str!("fixtures/pr_diff_not_found.json").to_owned();
        assert_eq!(
            diff_outcome(StatusCode::NOT_FOUND, missing),
            Err(GitHostError::NotFound)
        );
        assert_eq!(
            diff_outcome(StatusCode::UNAUTHORIZED, String::new()),
            Err(GitHostError::Unauthorized)
        );
        assert!(matches!(
            diff_outcome(StatusCode::NOT_ACCEPTABLE, "too large".into()),
            Err(GitHostError::Failed(message)) if message.contains("406")
        ));
    }
}
