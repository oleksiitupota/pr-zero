//! System notifications through the plugin, and the wording for all platforms.
//! The core only says what happened.

use pr_zero_core::domain::notify_diff::{Notification, NotifyKind};
use pr_zero_core::ports::notifier::{Notifier, NotifierError};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

pub struct SystemNotifier {
    app: AppHandle,
}

impl SystemNotifier {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl Notifier for SystemNotifier {
    fn notify(&self, notification: &Notification) -> Result<(), NotifierError> {
        let (title, body) = text(notification);
        // The click handler has only this to go by.
        if let Some(state) = self.app.try_state::<crate::bootstrap::AppState>() {
            *state
                .last_notified
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                Some(crate::focus::FocusTarget::of(notification));
        }
        self.app
            .notification()
            .builder()
            .title(title)
            .body(body)
            .show()
            .map_err(|error| NotifierError(error.to_string()))
    }
}

/// The pull request title is untrusted text; the system shows it as plain text only.
pub fn text(notification: &Notification) -> (&'static str, String) {
    let title = match notification.kind {
        NotifyKind::ReviewRequested => "Review requested",
        NotifyKind::UpdatedAfterMyReview => "Updated after your review",
        NotifyKind::Approved => "Your pull request was approved",
        NotifyKind::ChangesRequested => "Changes requested on your pull request",
        NotifyKind::Commented => "New review on your pull request",
        NotifyKind::AgentReviewReady => "Agent review is ready",
    };
    let pr = &notification.pr;
    (
        title,
        format!(
            "{}/{} #{}: {}",
            pr.owner, pr.repo, pr.number, notification.title
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use pr_zero_core::domain::pr::PrRef;

    #[test]
    fn words_every_kind() {
        let kinds = [
            NotifyKind::ReviewRequested,
            NotifyKind::UpdatedAfterMyReview,
            NotifyKind::Approved,
            NotifyKind::ChangesRequested,
            NotifyKind::Commented,
            NotifyKind::AgentReviewReady,
        ];
        let mut titles = std::collections::BTreeSet::new();
        for kind in kinds {
            let notification = Notification {
                id: "x".into(),
                kind,
                pr: PrRef {
                    owner: "acme".into(),
                    repo: "web".into(),
                    number: 42,
                },
                title: "Add user delete".into(),
            };
            let (title, body) = text(&notification);
            assert_eq!(body, "acme/web #42: Add user delete");
            titles.insert(title);
        }
        assert_eq!(titles.len(), kinds.len(), "each kind has its own title");
    }
}
