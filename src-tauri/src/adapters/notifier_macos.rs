//! macOS notifications through the current system API. The older one no longer shows banners.

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest,
    UNNotificationSound, UNUserNotificationCenter,
};
use pr_zero_core::domain::notify_diff::Notification;
use pr_zero_core::ports::notifier::{Notifier, NotifierError};

use super::notifier::text;

pub struct MacNotifier;

impl MacNotifier {
    /// None outside an app bundle (a development run): the system API aborts the process there.
    pub fn new() -> Option<Self> {
        NSBundle::mainBundle().bundleIdentifier()?;
        // The first call makes the system ask the user; later calls are silent.
        let options = UNAuthorizationOptions::Alert
            | UNAuthorizationOptions::Sound
            | UNAuthorizationOptions::Badge;
        let answered = RcBlock::new(|_granted: Bool, _error: *mut NSError| {});
        UNUserNotificationCenter::currentNotificationCenter()
            .requestAuthorizationWithOptions_completionHandler(options, &answered);
        Some(Self)
    }
}

impl Notifier for MacNotifier {
    /// A click on the banner activates the app, which reopens its window.
    fn notify(&self, notification: &Notification) -> Result<(), NotifierError> {
        let (title, body) = text(notification);
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(&body));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        // The event id replaces an earlier banner for the same event instead of stacking.
        let identifier = NSString::from_str(&notification.id);
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &identifier,
            &content,
            None,
        );
        let delivered = RcBlock::new(|error: *mut NSError| {
            if !error.is_null() {
                eprintln!("the system refused a notification");
            }
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, Some(&delivered));
        Ok(())
    }
}
