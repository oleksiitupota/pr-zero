//! Which inbox changes deserve a notification, each with an id so it is announced only once.

use serde::Serialize;

use super::inbox::{significant_review, Inbox, InboxList, InboxSnapshot, ReviewState};
use super::pr::PrRef;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum NotifyKind {
    ReviewRequested,
    UpdatedAfterMyReview,
    Approved,
    ChangesRequested,
    Commented,
    AgentReviewReady,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Stable for the same event across polls.
    pub id: String,
    pub kind: NotifyKind,
    pub pr: PrRef,
    pub title: String,
}

/// Every event the current inbox contains, already seen or not.
pub fn events(snapshot: &InboxSnapshot, inbox: &Inbox) -> Vec<Notification> {
    let mut events = Vec::new();
    let all = snapshot.reviewed.iter().chain(&snapshot.requested);
    for item in inbox.items.iter().filter(|item| !item.hidden) {
        // The review search carries my reviews, so it is looked up first.
        let Some(pr) = all.clone().find(|pr| pr.id == item.id) else {
            continue;
        };
        let Some(list) = item.list else {
            continue;
        };
        let (id, kind) = match list {
            // A repeated request after my review is a new event: the review id changes the key.
            InboxList::NeedsMyReview => {
                let last =
                    significant_review(&pr.my_reviews).map_or("none", |review| review.id.as_str());
                (
                    format!("request:{}:{last}", pr.id),
                    NotifyKind::ReviewRequested,
                )
            }
            InboxList::UpdatedAfterMyReview => (
                format!("updated:{}:{}", pr.id, pr.head_sha.as_str()),
                NotifyKind::UpdatedAfterMyReview,
            ),
            InboxList::ChangesRequested | InboxList::ReadyToMerge => continue,
        };
        events.push(Notification {
            id,
            kind,
            pr: item.pr.clone(),
            title: item.title.clone(),
        });
    }
    for pr in &snapshot.mine {
        for review in pr
            .recent_reviews
            .iter()
            .filter(|review| review.author != snapshot.viewer)
        {
            let kind = match review.state {
                ReviewState::Approved => NotifyKind::Approved,
                ReviewState::ChangesRequested => NotifyKind::ChangesRequested,
                ReviewState::Commented if review.has_body => NotifyKind::Commented,
                _ => continue,
            };
            events.push(Notification {
                id: format!("review:{}", review.id),
                kind,
                pr: pr.pr.clone(),
                title: pr.title.clone(),
            });
        }
    }
    events
}

/// Keeps the newest ids only, so the list cannot grow without bound.
pub fn remember(notified: &mut Vec<String>, ids: impl IntoIterator<Item = String>, limit: usize) {
    for id in ids {
        if !notified.contains(&id) {
            notified.push(id);
        }
    }
    if notified.len() > limit {
        notified.drain(..notified.len() - limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::inbox::tests::{pr, review};
    use crate::domain::inbox::{classify, hidden_mark, InboxOptions};
    use std::collections::BTreeMap;

    const OPTIONS: InboxOptions = InboxOptions {
        show_drafts: false,
        show_approved_updates: true,
        now: crate::domain::inbox::tests::NOON,
        stale_after_days: 2,
    };

    fn snapshot() -> InboxSnapshot {
        let mut reviewed = pr("updated", 4, "h2");
        reviewed.my_reviews = vec![review("r1", ReviewState::Approved, false, Some("h1"))];
        let mut mine = pr("mine", 10, "h1");
        mine.decision = Some(ReviewState::Approved);
        let mut by_bob = review("b1", ReviewState::Approved, false, Some("h1"));
        by_bob.author = "bob".into();
        let mut reply = review("b2", ReviewState::Commented, false, Some("h1"));
        reply.author = "bob".into();
        let mut note = review("c1", ReviewState::Commented, true, Some("h1"));
        note.author = "carol".into();
        mine.recent_reviews = vec![
            by_bob,
            reply,
            note,
            review("m1", ReviewState::Commented, true, Some("h1")),
        ];
        InboxSnapshot {
            viewer: "me".into(),
            requested: vec![pr("new", 1, "h1")],
            reviewed: vec![reviewed],
            mine: vec![mine],
            closed_reviewed: Vec::new(),
            closed_mine: Vec::new(),
            not_shown: 0,
            sso_hidden_orgs: 0,
        }
    }

    fn ids(
        snapshot: &InboxSnapshot,
        hidden: &BTreeMap<String, crate::domain::inbox::HiddenMark>,
    ) -> Vec<String> {
        let inbox = classify(snapshot, hidden, &[], OPTIONS);
        events(snapshot, &inbox)
            .into_iter()
            .map(|event| event.id)
            .collect()
    }

    #[test]
    fn lists_events_with_stable_ids() {
        let snapshot = snapshot();
        assert_eq!(
            ids(&snapshot, &BTreeMap::new()),
            vec![
                "request:new:none",
                "updated:updated:h2",
                "review:b1",
                "review:c1"
            ],
            "thread replies and my own reviews are not events"
        );
        let inbox = classify(&snapshot, &BTreeMap::new(), &[], OPTIONS);
        let kinds: Vec<_> = events(&snapshot, &inbox)
            .into_iter()
            .map(|event| event.kind)
            .collect();
        assert_eq!(
            kinds,
            vec![
                NotifyKind::ReviewRequested,
                NotifyKind::UpdatedAfterMyReview,
                NotifyKind::Approved,
                NotifyKind::Commented
            ]
        );
    }

    #[test]
    fn new_commits_and_repeated_requests_are_new_events() {
        let mut snapshot = snapshot();
        snapshot.reviewed[0].head_sha = crate::domain::pr::Sha::new("h3");
        let again = snapshot.reviewed[0].clone();
        assert!(ids(&snapshot, &BTreeMap::new()).contains(&"updated:updated:h3".to_owned()));
        snapshot.requested.push(again);
        assert!(ids(&snapshot, &BTreeMap::new()).contains(&"request:updated:r1".to_owned()));
    }

    #[test]
    fn hidden_pull_requests_stay_quiet() {
        let snapshot = snapshot();
        let mut hidden = BTreeMap::new();
        hidden.insert("new".to_owned(), hidden_mark(&snapshot.requested[0], true));
        assert!(!ids(&snapshot, &hidden).contains(&"request:new:none".to_owned()));
    }

    #[test]
    fn remembers_a_bounded_number_of_ids() {
        let mut notified = vec!["a".to_owned(), "b".to_owned()];
        remember(
            &mut notified,
            ["b".to_owned(), "c".to_owned(), "d".to_owned()],
            3,
        );
        assert_eq!(notified, vec!["b", "c", "d"]);
    }
}
