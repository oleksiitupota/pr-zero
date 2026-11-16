//! Publishes the accepted findings as a review, from the human's account and on their click.

use super::check_drift;
use super::load_review::{load_output, LoadReviewError, Loaded};
use super::runs::{self, StateError};
use super::Deps;
use crate::domain::compose::{self, ComposeError, Drift, Limits, OutgoingReview};
use crate::domain::pr::RunId;
use crate::domain::run::Run;
use crate::domain::run_state::{RunEvent, RunStatus};
use crate::ports::git_host::{GitHostError, PostedReview};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PostReviewError {
    #[error(transparent)]
    State(#[from] StateError),
    #[error(transparent)]
    Load(#[from] LoadReviewError),
    #[error(transparent)]
    Compose(#[from] ComposeError),
    #[error("an unsubmitted review draft exists on the host; submit or delete it first")]
    PendingReviewExists,
    #[error(
        "the pull request changed since this screen was loaded; look at it again before publishing"
    )]
    PrChanged,
    #[error(transparent)]
    GitHost(#[from] GitHostError),
}

/// `seen` is the state of the pull request the human was shown when they clicked.
pub async fn post_review(deps: &Deps, run_id: &RunId, seen: Drift) -> Result<Run, PostReviewError> {
    let outgoing = outgoing_for(deps, run_id, seen).await?;
    let pr = runs::get(deps, run_id)?.pr;

    // An earlier attempt may have reached the host without its answer reaching us.
    let already_there = deps
        .git_host
        .my_reviews_on(&pr, &outgoing.commit)
        .await?
        .into_iter()
        .find(|existing| !outgoing.body.is_empty() && existing.body == outgoing.body);
    let posted: PostedReview = match already_there {
        Some(existing) => existing,
        None => match deps.git_host.post_review(&pr, &outgoing).await {
            // The host does not say which comment it could not place: move them all into the text.
            Err(GitHostError::Rejected(_)) if !outgoing.comments.is_empty() => {
                let flat = compose::without_inline_comments(&outgoing);
                deps.git_host.post_review(&pr, &flat).await?
            }
            other => other?,
        },
    };
    Ok(runs::apply_event(
        deps,
        run_id,
        RunEvent::ReviewPosted,
        |stored| {
            stored.posted_url = Some(posted.url);
        },
    )?)
}

/// Everything publishing checks and the exact review it would send; also what the preview shows.
pub(super) async fn outgoing_for(
    deps: &Deps,
    run_id: &RunId,
    seen: Drift,
) -> Result<OutgoingReview, PostReviewError> {
    let run = runs::get(deps, run_id)?;
    if run.status != RunStatus::Ready {
        return Err(StateError::NotReady.into());
    }
    let Loaded::Ready {
        review,
        diff,
        previous,
        fingerprint,
    } = load_output(deps, &run).await?
    else {
        return Err(StateError::NotReady.into());
    };
    // Otherwise text the human never saw could go out under their name.
    if run.compose.output_changed(&fingerprint) {
        return Err(ComposeError::OutputChanged.into());
    }

    let (pull_request, drift) = check_drift::fetch(deps, &run).await?;
    // Publishing into a situation the human has not seen would not be their decision.
    if !drift.same_situation(seen) {
        return Err(PostReviewError::PrChanged);
    }
    if pull_request.has_pending_review {
        return Err(PostReviewError::PendingReviewExists);
    }
    let limits = Limits {
        own_pr: pull_request.viewer_is_author,
        stale: !drift.is_current(),
    };
    let outgoing = compose::outgoing(&review, &run.compose, &diff, &run.head_sha, limits)?;
    let mut outgoing = compose::with_previous(outgoing, &previous);
    if drift == Drift::Rewritten {
        outgoing = compose::for_rewritten_history(&outgoing, &pull_request.head_sha, &run.head_sha);
    }
    Ok(outgoing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ingest_review::ingest_review;
    use crate::app::start_review::{start_review, StartReviewInput};
    use crate::app::update_compose::update_compose;
    use crate::domain::compose::{ComposeChange, Decision};
    use crate::domain::pr::Sha;
    use crate::domain::review::{finding_id, Mode};
    use crate::domain::verdict::Verdict;
    use crate::fakes::{harness, sample_pr, sample_pull_request, Harness, FETCHED_HEAD, REVIEW};
    use pollster::block_on;

    /// A ready run with the injection finding accepted. The host reports the reviewed commit as head.
    fn ready(h: &Harness) -> RunId {
        let mut current = sample_pull_request();
        current.head_sha = Sha::new(FETCHED_HEAD);
        *h.git_host.response.lock().expect("lock") = Ok(current);
        let input = StartReviewInput {
            pr: sample_pr(),
            mode: Mode::Standard,
            role_ids: vec!["general".into()],
            clone_path: Some("/code/web".into()),
            model: None,
            effort: Default::default(),
            preset: None,
        };
        let run = block_on(start_review(&h.deps, input)).expect("started").id;
        h.run_files
            .agent_writes(&run, Some(&REVIEW.replace("ab12cd34", run.as_str())), true);
        ingest_review(&h.deps, &run).expect("ingested");
        let change = ComposeChange::Decide {
            finding: finding_id("src/users/service.ts", 13, 13, "SQL injection in findUser"),
            decision: Decision::Accepted,
        };
        update_compose(&h.deps, &run, change).expect("accepted");
        run
    }

    fn post(h: &Harness, run: &RunId) -> Result<Run, PostReviewError> {
        post_seeing(h, run, Drift::Current)
    }

    fn post_seeing(h: &Harness, run: &RunId, seen: Drift) -> Result<Run, PostReviewError> {
        block_on(post_review(&h.deps, run, seen))
    }

    /// The host now has these commits in the pull request, the last one being its head.
    fn pushed(h: &Harness, run: &RunId, commits: &[&str]) -> Drift {
        use crate::domain::inbox::tests::details;
        let head = commits.last().copied().unwrap_or_default();
        with_pull_request(h, |pr| pr.head_sha = Sha::new(head));
        h.git_host
            .details
            .lock()
            .expect("lock")
            .insert(sample_pr().number, details(head, commits, true));
        block_on(crate::app::check_drift::check_drift(&h.deps, run)).expect("checked")
    }

    fn with_pull_request(h: &Harness, change: impl FnOnce(&mut crate::domain::pr::PullRequest)) {
        let mut guard = h.git_host.response.lock().expect("lock");
        if let Ok(pull_request) = guard.as_mut() {
            change(pull_request);
        }
    }

    #[test]
    fn the_preview_is_what_gets_published_and_sends_nothing() {
        let h = harness();
        let run = ready(&h);
        let preview = block_on(crate::app::preview_review::preview_review(
            &h.deps,
            &run,
            Drift::Current,
        ))
        .expect("previewed");
        assert!(h.git_host.post_attempts.lock().expect("lock").is_empty());
        assert_eq!(
            runs::get(&h.deps, &run).expect("run").status,
            RunStatus::Ready
        );

        post(&h, &run).expect("posted");
        let attempts = h.git_host.post_attempts.lock().expect("lock");
        assert_eq!(attempts.as_slice(), [preview]);
    }

    #[test]
    fn publishes_accepted_findings_on_the_reviewed_commit() {
        let h = harness();
        let run = ready(&h);
        let posted = post(&h, &run).expect("posted");
        assert_eq!(posted.status, RunStatus::Posted);
        assert_eq!(
            posted.posted_url.as_deref(),
            Some("https://github.com/acme/web/pull/42#pullrequestreview-1")
        );

        let attempts = h.git_host.post_attempts.lock().expect("lock");
        assert_eq!(attempts.len(), 1);
        let review = &attempts[0];
        assert_eq!(review.commit.as_str(), FETCHED_HEAD);
        assert_eq!(review.verdict, Verdict::RequestChanges);
        assert_eq!(review.comments.len(), 1);
        assert_eq!(
            (review.comments[0].path.as_str(), review.comments[0].line),
            ("src/users/service.ts", 13)
        );
        drop(attempts);

        assert!(
            matches!(
                post(&h, &run),
                Err(PostReviewError::State(StateError::NotReady))
            ),
            "only once"
        );
    }

    #[test]
    fn falls_back_to_a_plain_review_when_inline_comments_are_rejected() {
        let h = harness();
        let run = ready(&h);
        h.git_host.fail_at.set("inline");
        assert_eq!(post(&h, &run).expect("posted").status, RunStatus::Posted);

        let attempts = h.git_host.post_attempts.lock().expect("lock");
        assert_eq!(attempts.len(), 2);
        assert_eq!(attempts[0].comments.len(), 1);
        assert!(attempts[1].comments.is_empty());
        assert!(attempts[1].body.contains("`src/users/service.ts:13`"));
        assert!(attempts[1].body.contains("SQL injection in findUser"));
    }

    #[test]
    fn a_lost_answer_does_not_publish_twice() {
        let h = harness();
        let run = ready(&h);
        h.git_host.fail_at.set("answer");
        assert!(matches!(
            post(&h, &run),
            Err(PostReviewError::GitHost(GitHostError::Failed(_)))
        ));
        assert_eq!(
            runs::get(&h.deps, &run).expect("stored").status,
            RunStatus::Ready
        );

        h.git_host.fail_at.clear();
        let posted = post(&h, &run).expect("the existing review is recognized");
        assert_eq!(posted.status, RunStatus::Posted);
        assert_eq!(
            h.git_host.post_attempts.lock().expect("lock").len(),
            1,
            "no second publish"
        );
        assert_eq!(h.git_host.reviews.lock().expect("lock").len(), 1);
    }

    #[test]
    fn respects_what_the_host_allows() {
        let h = harness();
        let run = ready(&h);

        with_pull_request(&h, |pr| pr.has_pending_review = true);
        assert_eq!(post(&h, &run), Err(PostReviewError::PendingReviewExists));
        with_pull_request(&h, |pr| pr.has_pending_review = false);

        // Nothing accepted and an explicit approval, but commits were added after the run.
        let approve = ComposeChange::ChooseVerdict {
            verdict: Some(Verdict::Approve),
        };
        update_compose(&h.deps, &run, approve).expect("chosen");
        let drift = pushed(&h, &run, &[FETCHED_HEAD, "newer-commit"]);
        assert_eq!(
            drift,
            Drift::CommitsAdded {
                count: 1,
                or_more: false
            }
        );
        assert_eq!(
            post(&h, &run),
            Err(PostReviewError::PrChanged),
            "the human has not seen the new commit yet"
        );
        assert_eq!(
            post_seeing(&h, &run, drift),
            Err(PostReviewError::Compose(ComposeError::VerdictNotAllowed))
        );

        // On one's own pull request the suggestion is downgraded to a comment.
        let auto = ComposeChange::ChooseVerdict { verdict: None };
        update_compose(&h.deps, &run, auto).expect("back to the suggestion");
        with_pull_request(&h, |pr| pr.viewer_is_author = true);
        post_seeing(&h, &run, drift).expect("posted as a comment");
        let attempts = h.git_host.post_attempts.lock().expect("lock");
        assert_eq!(
            attempts.len(),
            1,
            "the refused attempts never reached the host"
        );
        assert_eq!(attempts[0].verdict, Verdict::Comment);
        assert_eq!(
            attempts[0].commit.as_str(),
            FETCHED_HEAD,
            "still the reviewed commit"
        );
    }

    #[test]
    fn the_screen_learns_about_new_commits_before_publishing() {
        use crate::app::load_review::load_review;
        let h = harness();
        let run = ready(&h);
        let view = block_on(load_review(&h.deps, &run)).expect("view");
        assert!(view.drift.is_current());
        assert!(view.allowed_verdicts.contains(&Verdict::Approve));

        pushed(&h, &run, &[FETCHED_HEAD, "c2", "c3"]);
        let view = block_on(load_review(&h.deps, &run)).expect("view");
        assert_eq!(
            view.drift,
            Drift::CommitsAdded {
                count: 2,
                or_more: false
            }
        );
        assert!(!view.allowed_verdicts.contains(&Verdict::Approve));
    }

    #[test]
    fn rewritten_history_is_published_as_one_plain_comment() {
        let h = harness();
        let run = ready(&h);
        let drift = pushed(&h, &run, &["rebased-1", "rebased-2"]);
        assert_eq!(drift, Drift::Rewritten);
        post_seeing(&h, &run, drift).expect("posted");

        let attempts = h.git_host.post_attempts.lock().expect("lock");
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0].commit.as_str(), "rebased-2");
        assert!(attempts[0].comments.is_empty());
        assert!(attempts[0].body.starts_with("_Reviewed at commit `"));
        assert!(attempts[0].body.contains("`src/users/service.ts:13`"));
    }

    #[test]
    fn needs_a_ready_run_with_usable_output() {
        let h = harness();
        let run = ready(&h);
        h.run_files.agent_writes(&run, Some("{ broken"), true);
        assert!(matches!(
            post(&h, &run),
            Err(PostReviewError::State(StateError::NotReady))
        ));
        assert!(h.git_host.post_attempts.lock().expect("lock").is_empty());
    }

    #[test]
    fn a_re_review_shows_and_publishes_what_became_of_earlier_comments() {
        use crate::app::load_review::load_review;
        use crate::domain::inbox::tests::review;
        use crate::domain::inbox::ReviewState;
        use crate::domain::rereview::{PreviousStatusKind, PreviousThread};
        use crate::fakes::REVIEWED;

        let h = harness();
        let mut current = sample_pull_request();
        current.head_sha = Sha::new(FETCHED_HEAD);
        *h.git_host.response.lock().expect("lock") = Ok(current);
        *h.git_host.my_reviews.lock().expect("lock") = vec![review(
            "r1",
            ReviewState::ChangesRequested,
            true,
            Some(REVIEWED),
        )];
        let thread = |id: &str, line| PreviousThread {
            id: id.into(),
            path: "src/users/service.ts".into(),
            line: Some(line),
            body: format!("comment {id}"),
            resolved: false,
            outdated: false,
        };
        *h.git_host.threads.lock().expect("lock") = vec![thread("t1", 13), thread("t2", 21)];

        let input = StartReviewInput {
            pr: sample_pr(),
            mode: Mode::ReReview,
            role_ids: vec!["general".into()],
            clone_path: Some("/code/web".into()),
            model: None,
            effort: Default::default(),
            preset: None,
        };
        let run = block_on(start_review(&h.deps, input)).expect("started").id;
        let output = format!(
            r#"{{"runId":"{}","pr":{{"headSha":"{FETCHED_HEAD}"}},"summary":"Second round.","findings":[],
               "previous":[{{"threadId":"t1","status":"not_fixed","note":"the query is still built from text"}},
                           {{"threadId":"t2","status":"fixed"}}]}}"#,
            run.as_str()
        );
        h.run_files.agent_writes(&run, Some(&output), true);
        ingest_review(&h.deps, &run).expect("ingested");

        let view = block_on(load_review(&h.deps, &run)).expect("view");
        let statuses: Vec<_> = view
            .previous
            .iter()
            .map(|p| (p.thread.id.as_str(), p.status))
            .collect();
        assert_eq!(
            statuses,
            vec![
                ("t1", Some(PreviousStatusKind::NotFixed)),
                ("t2", Some(PreviousStatusKind::Fixed))
            ]
        );

        post(&h, &run).expect("posted");
        let attempts = h.git_host.post_attempts.lock().expect("lock");
        assert_eq!(
            attempts[0].body,
            "Second round.\n\n**Previous comments:** 1 fixed, 1 not fixed, 0 obsolete.\n\
             - `src/users/service.ts:13` — the query is still built from text"
        );
    }
}
