//! macOS notifications through the current system API. The older one no longer shows banners.
//! This is the only file where `unsafe` is allowed: the click delegate is an Objective-C class.

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass};
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use pr_zero_core::domain::notify_diff::Notification;
use pr_zero_core::ports::notifier::{Notifier, NotifierError};

use super::notifier::text;
use crate::focus::FocusTarget;

/// None outside an app bundle (a development run): the system API aborts the process there.
fn center() -> Option<Retained<UNUserNotificationCenter>> {
    NSBundle::mainBundle().bundleIdentifier()?;
    Some(UNUserNotificationCenter::currentNotificationCenter())
}

pub struct MacNotifier;

impl MacNotifier {
    pub fn new() -> Option<Self> {
        // The first call makes the system ask the user; later calls are silent.
        let options = UNAuthorizationOptions::Alert
            | UNAuthorizationOptions::Sound
            | UNAuthorizationOptions::Badge;
        let answered = RcBlock::new(|_granted: Bool, _error: *mut NSError| {});
        center()?.requestAuthorizationWithOptions_completionHandler(options, &answered);
        Some(Self)
    }
}

impl Notifier for MacNotifier {
    fn notify(&self, notification: &Notification) -> Result<(), NotifierError> {
        let Some(center) = center() else {
            return Err(NotifierError("not running from an app bundle".into()));
        };
        let (title, body) = text(notification);
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(&body));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        // Groups banners by subject, and tells a later click where to go, even after a restart.
        content.setThreadIdentifier(&NSString::from_str(&FocusTarget::of(notification).encode()));
        // The event id replaces an earlier banner for the same event instead of stacking.
        let identifier = NSString::from_str(&notification.id);
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &identifier,
            &content,
            None,
        );
        let delivered = RcBlock::new(|error: *mut NSError| {
            if !error.is_null() {
                tracing::warn!("the system refused a notification");
            }
        });
        center.addNotificationRequest_withCompletionHandler(&request, Some(&delivered));
        Ok(())
    }
}

/// What the delegate keeps: the code to run with the subject of a clicked notification.
struct ClickHandler {
    on_click: Box<dyn Fn(String)>,
}

define_class!(
    // SAFETY: the superclass has no subclassing requirements, and this class has no Drop.
    #[unsafe(super(NSObject))]
    #[name = "PRZeroNotificationDelegate"]
    #[ivars = ClickHandler]
    struct ClickDelegate;

    // SAFETY: the protocol has no requirements beyond those of the superclass.
    unsafe impl NSObjectProtocol for ClickDelegate {}

    // SAFETY: selectors and argument types follow the system's declaration of this protocol.
    unsafe impl UNUserNotificationCenterDelegate for ClickDelegate {
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            let subject = response
                .notification()
                .request()
                .content()
                .threadIdentifier()
                .to_string();
            (self.ivars().on_click)(subject);
            done.call(());
        }

        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            show: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            // Without this the system stays silent while the app itself is in front.
            show.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::Sound
                | UNNotificationPresentationOptions::List,));
        }
    }
);

/// Calls `on_click` with the notification's subject when the user clicks one. Call once, at startup.
pub fn on_notification_click(on_click: impl Fn(String) + 'static) {
    let Some(center) = center() else {
        return;
    };
    let delegate = ClickDelegate::alloc().set_ivars(ClickHandler {
        on_click: Box::new(on_click),
    });
    // SAFETY: plain initialization of a new object through the superclass initializer.
    let delegate: Retained<ClickDelegate> = unsafe { msg_send![super(delegate), init] };
    center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // The center keeps only a weak reference; the delegate has to live as long as the app.
    std::mem::forget(delegate);
}
