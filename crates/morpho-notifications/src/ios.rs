//! iOS: UNUserNotificationCenter, through the Objective-C runtime.

use std::cell::OnceCell;

use block2::Block;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, msg_send, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{NSArray, NSString, NSUInteger};

use morpho_permissions::{ios_class, ios_notification_center};

use crate::{identifier, Notification};

pub(crate) fn schedule(n: &Notification) {
    let Some(center) = ios_notification_center() else {
        return;
    };
    show_while_open(&center);
    let (Some(content_class), Some(sound_class), Some(request_class)) = (
        ios_class("UserNotifications", c"UNMutableNotificationContent"),
        ios_class("UserNotifications", c"UNNotificationSound"),
        ios_class("UserNotifications", c"UNNotificationRequest"),
    ) else {
        return;
    };
    // SAFETY: Apple's UserNotifications API with its documented argument
    // types; a nil trigger delivers at once, a nil completion handler is
    // allowed.
    unsafe {
        let content: Retained<AnyObject> = msg_send![content_class, new];
        let _: () = msg_send![&*content, setTitle: &*NSString::from_str(&n.title)];
        let _: () = msg_send![&*content, setBody: &*NSString::from_str(&n.body)];
        let sound: Retained<AnyObject> = msg_send![sound_class, defaultSound];
        let _: () = msg_send![&*content, setSound: &*sound];
        let trigger: Option<Retained<AnyObject>> = if n.delay.is_zero() {
            None
        } else {
            let class = ios_class("UserNotifications", c"UNTimeIntervalNotificationTrigger");
            class.and_then(|class| {
                msg_send![class, triggerWithTimeInterval: n.delay.as_secs_f64(), repeats: false]
            })
        };
        let id = NSString::from_str(&identifier(n.id));
        let request: Retained<AnyObject> = msg_send![
            request_class,
            requestWithIdentifier: &*id,
            content: &*content,
            trigger: trigger.as_deref()
        ];
        let none: Option<&Block<dyn Fn(*mut AnyObject)>> = None;
        let _: () =
            msg_send![&*center, addNotificationRequest: &*request, withCompletionHandler: none];
    }
}

pub(crate) fn cancel(id: i32) {
    let Some(center) = ios_notification_center() else {
        return;
    };
    let ids = NSArray::from_retained_slice(&[NSString::from_str(&identifier(id))]);
    // SAFETY: both take an NSArray of identifiers.
    unsafe {
        let _: () = msg_send![&*center, removePendingNotificationRequestsWithIdentifiers: &*ids];
        let _: () = msg_send![&*center, removeDeliveredNotificationsWithIdentifiers: &*ids];
    }
}

thread_local! {
    /// The centre's delegate; the centre does not retain it.
    static DELEGATE: OnceCell<Retained<PresentDelegate>> = const { OnceCell::new() };
}

/// Without a delegate, iOS drops notifications that arrive while the app
/// is in front.
fn show_while_open(center: &AnyObject) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    DELEGATE.with(|cell| {
        if cell.get().is_some() {
            return;
        }
        let delegate = PresentDelegate::new(mtm);
        // SAFETY: the delegate answers the one method iOS calls here.
        let _: () = unsafe { msg_send![center, setDelegate: &*delegate] };
        let _ = cell.set(delegate);
    });
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct PresentDelegate;

    impl PresentDelegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &AnyObject,
            _notification: &AnyObject,
            completion: &Block<dyn Fn(NSUInteger)>,
        ) {
            // Banner, list and sound.
            completion.call(((1 << 4) | (1 << 3) | (1 << 1),));
        }
    }
);

impl PresentDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: NSObject's `init`.
        unsafe { msg_send![super(this), init] }
    }
}
