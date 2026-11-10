//! Where a click on a notification should take the user.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use pr_zero_core::domain::notify_diff::{Notification, NotifyKind};
use pr_zero_core::domain::pr::{PrRef, RunId};
use serde::Serialize;

/// Enough clicks' worth: older notifications just open the window.
const REMEMBERED: usize = 200;
const READY_PREFIX: &str = "ready:";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum FocusTarget {
    /// Open this run's review screen.
    #[serde(rename_all = "camelCase")]
    Run { run_id: RunId },
    /// Show this pull request in the inbox.
    PullRequest { pr: PrRef },
}

impl FocusTarget {
    // Only the macOS notifier links notifications to their targets so far.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn of(notification: &Notification) -> Self {
        match (
            notification.kind,
            notification.id.strip_prefix(READY_PREFIX),
        ) {
            (NotifyKind::AgentReviewReady, Some(run)) => Self::Run {
                run_id: RunId::new(run),
            },
            _ => Self::PullRequest {
                pr: notification.pr.clone(),
            },
        }
    }
}

/// Links shown notifications to their targets, and holds the one the window should act on next.
#[derive(Default)]
pub struct FocusTargets {
    shown: Mutex<VecDeque<(String, FocusTarget)>>,
    pending: Mutex<Option<FocusTarget>>,
}

impl FocusTargets {
    // Only the macOS notifier links notifications to their targets so far.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn remember(&self, notification: &Notification) {
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        shown.retain(|(id, _)| *id != notification.id);
        shown.push_back((notification.id.clone(), FocusTarget::of(notification)));
        while shown.len() > REMEMBERED {
            shown.pop_front();
        }
    }

    /// Marks the clicked notification's target as the next thing to show; false if it is not known.
    // Only the macOS notifier links notifications to their targets so far.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn request(&self, notification_id: &str) -> bool {
        let shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        let target = shown
            .iter()
            .find(|(id, _)| id == notification_id)
            .map(|(_, target)| target.clone());
        let known = target.is_some();
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = target;
        known
    }

    /// Hands the pending target to the window, once.
    pub fn take(&self) -> Option<FocusTarget> {
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification(id: &str, kind: NotifyKind, number: u32) -> Notification {
        Notification {
            id: id.into(),
            kind,
            pr: PrRef {
                owner: "acme".into(),
                repo: "web".into(),
                number,
            },
            title: "t".into(),
        }
    }

    #[test]
    fn a_click_leads_to_the_run_or_the_pull_request() {
        let targets = FocusTargets::default();
        targets.remember(&notification(
            "ready:ab12cd34",
            NotifyKind::AgentReviewReady,
            1,
        ));
        targets.remember(&notification(
            "updated:PR_1:h2",
            NotifyKind::UpdatedAfterMyReview,
            7,
        ));

        assert!(targets.request("ready:ab12cd34"));
        assert_eq!(
            targets.take(),
            Some(FocusTarget::Run {
                run_id: RunId::new("ab12cd34")
            })
        );
        assert_eq!(targets.take(), None, "handed over once");

        assert!(targets.request("updated:PR_1:h2"));
        assert!(matches!(targets.take(), Some(FocusTarget::PullRequest { pr }) if pr.number == 7));

        assert!(!targets.request("from-before-a-restart"));
        assert_eq!(targets.take(), None);
    }

    #[test]
    fn remembers_a_bounded_number_of_notifications() {
        let targets = FocusTargets::default();
        for index in 0..(REMEMBERED + 5) {
            targets.remember(&notification(
                &format!("updated:{index}"),
                NotifyKind::UpdatedAfterMyReview,
                1,
            ));
        }
        assert!(!targets.request("updated:0"));
        assert!(targets.request(&format!("updated:{}", REMEMBERED + 4)));
    }
}
