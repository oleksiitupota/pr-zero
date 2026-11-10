//! Where a click on a notification should take the user.

use std::sync::{Mutex, PoisonError};

use pr_zero_core::domain::notify_diff::{Notification, NotifyKind};
use pr_zero_core::domain::pr::{PrRef, RunId};
use serde::Serialize;

const READY_PREFIX: &str = "ready:";
const RUN_TAG: &str = "run:";
const PR_TAG: &str = "pr:";
const SETTINGS_TAG: &str = "settings";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum FocusTarget {
    /// Open this run's review screen.
    #[serde(rename_all = "camelCase")]
    Run {
        run_id: RunId,
    },
    /// Show this pull request in the inbox.
    PullRequest {
        pr: PrRef,
    },
    Settings,
}

/// Brings the window up on the target; safe to call from any thread.
pub fn go(app: &tauri::AppHandle, target: Option<FocusTarget>) {
    use tauri::Manager;
    use tauri_specta::Event;
    app.state::<crate::bootstrap::AppState>()
        .focus
        .request(target);
    let handle = app.clone();
    // Windows belong to the main thread.
    let scheduled = app.run_on_main_thread(move || {
        crate::window::open_main_or_report(&handle);
        // An already open window learns about the target right away.
        if let Err(error) = crate::ipc::events::FocusRequested.emit(&handle) {
            tracing::warn!("focus request was not delivered: {error}");
        }
    });
    if let Err(error) = scheduled {
        tracing::warn!("the window was not brought up: {error}");
    }
}

impl FocusTarget {
    // Only the macOS notifier builds targets from notifications so far.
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

    /// A short text that travels inside the notification, so the target survives an app restart.
    pub fn encode(&self) -> String {
        match self {
            Self::Run { run_id } => format!("{RUN_TAG}{}", run_id.as_str()),
            Self::PullRequest { pr } => format!("{PR_TAG}{}#{}", pr.slug(), pr.number),
            Self::Settings => SETTINGS_TAG.to_owned(),
        }
    }

    pub fn decode(text: &str) -> Option<Self> {
        if text == SETTINGS_TAG {
            return Some(Self::Settings);
        }
        if let Some(run) = text.strip_prefix(RUN_TAG).filter(|run| !run.is_empty()) {
            return Some(Self::Run {
                run_id: RunId::new(run),
            });
        }
        let (slug, number) = text.strip_prefix(PR_TAG)?.rsplit_once('#')?;
        let (owner, repo) = slug.split_once('/')?;
        Some(Self::PullRequest {
            pr: PrRef {
                owner: owner.to_owned(),
                repo: repo.to_owned(),
                number: number.parse().ok()?,
            },
        })
    }
}

/// Holds the target the window should act on next.
#[derive(Default)]
pub struct PendingFocus(Mutex<Option<FocusTarget>>);

impl PendingFocus {
    pub fn request(&self, target: Option<FocusTarget>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = target;
    }

    /// Hands the pending target to the window, once.
    pub fn take(&self) -> Option<FocusTarget> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification(id: &str, kind: NotifyKind) -> Notification {
        Notification {
            id: id.into(),
            kind,
            pr: PrRef {
                owner: "acme".into(),
                repo: "web.app".into(),
                number: 7,
            },
            title: "t".into(),
        }
    }

    #[test]
    fn targets_travel_as_text_and_come_back() {
        let ready = FocusTarget::of(&notification(
            "ready:ab12cd34",
            NotifyKind::AgentReviewReady,
        ));
        assert_eq!(ready.encode(), "run:ab12cd34");
        assert_eq!(FocusTarget::decode("run:ab12cd34"), Some(ready));

        let updated = FocusTarget::of(&notification(
            "updated:PR_1:h2",
            NotifyKind::UpdatedAfterMyReview,
        ));
        assert_eq!(updated.encode(), "pr:acme/web.app#7");
        assert_eq!(FocusTarget::decode("pr:acme/web.app#7"), Some(updated));
        let settings = FocusTarget::Settings;
        assert_eq!(FocusTarget::decode(&settings.encode()), Some(settings));

        for junk in [
            "",
            "run:",
            "pr:acme#7",
            "pr:acme/web",
            "pr:acme/web#x",
            "something else",
        ] {
            assert_eq!(FocusTarget::decode(junk), None, "{junk}");
        }
    }

    #[test]
    fn a_pending_target_is_handed_over_once() {
        let pending = PendingFocus::default();
        assert_eq!(pending.take(), None);
        pending.request(FocusTarget::decode("run:ab12cd34"));
        assert!(matches!(pending.take(), Some(FocusTarget::Run { .. })));
        assert_eq!(pending.take(), None);
        pending.request(FocusTarget::decode("pr:acme/web#7"));
        pending.request(None);
        assert_eq!(
            pending.take(),
            None,
            "a click without a target clears an older one"
        );
    }
}
