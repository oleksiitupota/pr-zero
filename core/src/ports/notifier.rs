use crate::domain::notify_diff::Notification;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("notification failed: {0}")]
pub struct NotifierError(pub String);

/// Shows a system notification; the wording belongs to the adapter.
pub trait Notifier: Send + Sync {
    fn notify(&self, notification: &Notification) -> Result<(), NotifierError>;
}
