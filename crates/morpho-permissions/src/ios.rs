//! iOS: each framework's authorization API, reached through the
//! Objective-C runtime after loading the framework (so an app links none
//! of them until it asks).

use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void, CStr};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{define_class, msg_send, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{NSInteger, NSString, NSUInteger};

use crate::{pending, ready, Answer, Pending, Permission, Status};

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
}

const RTLD_NOW: c_int = 2;

/// Class `name` of the system framework `framework`, loaded if needed.
pub fn class(framework: &str, name: &CStr) -> Option<&'static AnyClass> {
    if let Some(class) = AnyClass::get(name) {
        return Some(class);
    }
    let path = format!("/System/Library/Frameworks/{framework}.framework/{framework}\0");
    // SAFETY: a NUL-terminated path; loading a system framework runs only
    // Apple's initialisers.
    unsafe { dlopen(path.as_ptr().cast(), RTLD_NOW) };
    let class = AnyClass::get(name);
    if class.is_none() {
        log::warn!("morpho-permissions: {name:?} not found in {framework}");
    }
    class
}

/// AVFoundation's media types: `AVMediaTypeVideo`, `AVMediaTypeAudio`.
fn media_type(permission: Permission) -> Retained<NSString> {
    NSString::from_str(if permission == Permission::Camera {
        "vide"
    } else {
        "soun"
    })
}

/// AVAuthorizationStatus, PHAuthorizationStatus, CNAuthorizationStatus:
/// not determined, restricted, denied, authorized, limited.
fn common(status: NSInteger) -> Status {
    match status {
        0 => Status::NotDetermined,
        1 => Status::Restricted,
        2 => Status::Denied,
        4 => Status::Limited,
        _ => Status::Granted,
    }
}

/// UNAuthorizationStatus: not determined, denied, authorized,
/// provisional, ephemeral.
fn notifications(status: NSInteger) -> Status {
    match status {
        0 => Status::NotDetermined,
        1 => Status::Denied,
        _ => Status::Granted,
    }
}

/// CLAuthorizationStatus: not determined, restricted, denied, always,
/// when in use.
fn location(status: i32) -> Status {
    match status {
        0 => Status::NotDetermined,
        1 => Status::Restricted,
        2 => Status::Denied,
        _ => Status::Granted,
    }
}

pub(crate) fn status(permission: Permission) -> Pending<Status> {
    match permission {
        Permission::Camera | Permission::Microphone => {
            let Some(cls) = class("AVFoundation", c"AVCaptureDevice") else {
                return ready(Status::Denied);
            };
            let media = media_type(permission);
            // SAFETY: AVCaptureDevice's class method: an AVMediaType in, an AVAuthorizationStatus
            // (NSInteger) out.
            let s: NSInteger = unsafe { msg_send![cls, authorizationStatusForMediaType: &*media] };
            ready(common(s))
        }
        Permission::Photos => {
            let Some(cls) = class("Photos", c"PHPhotoLibrary") else {
                return ready(Status::Denied);
            };
            // PHAccessLevelReadWrite.
            let s: NSInteger =
                // SAFETY: PHPhotoLibrary's class method: a PHAccessLevel (NSInteger) in, a
                // PHAuthorizationStatus out.
                unsafe { msg_send![cls, authorizationStatusForAccessLevel: 2 as NSInteger] };
            ready(common(s))
        }
        Permission::Contacts => {
            let Some(cls) = class("Contacts", c"CNContactStore") else {
                return ready(Status::Denied);
            };
            // CNEntityTypeContacts.
            let s: NSInteger =
                // SAFETY: CNContactStore's class method: a CNEntityType (NSInteger) in, a
                // CNAuthorizationStatus out.
                unsafe { msg_send![cls, authorizationStatusForEntityType: 0 as NSInteger] };
            ready(common(s))
        }
        Permission::Location => match location_manager() {
            Some(manager) => {
                // SAFETY: CLLocationManager's authorizationStatus, a CLAuthorizationStatus (int).
                let s: i32 = unsafe { msg_send![&*manager, authorizationStatus] };
                ready(location(s))
            }
            None => ready(Status::Denied),
        },
        Permission::Notifications => {
            let Some(center) = notification_center() else {
                return ready(Status::Denied);
            };
            let (answer, pending) = pending();
            let block = RcBlock::new(move |settings: *mut AnyObject| {
                // SAFETY: the UNNotificationSettings the centre passes, alive
                // during the call, or null.
                let settings = unsafe { settings.as_ref() };
                let s: NSInteger = match settings {
                    // SAFETY: UNNotificationSettings' authorizationStatus, an NSInteger.
                    Some(settings) => unsafe { msg_send![settings, authorizationStatus] },
                    None => 1,
                };
                answer.send(notifications(s));
            });
            // SAFETY: the block takes the UNNotificationSettings the centre calls it with; the
            // centre copies it.
            let _: () = unsafe {
                msg_send![&*center, getNotificationSettingsWithCompletionHandler: &*block]
            };
            pending
        }
    }
}

pub(crate) fn request(permission: Permission) -> Pending<Status> {
    let (answer, pending) = pending::<Status>();
    match permission {
        Permission::Camera | Permission::Microphone => {
            let Some(cls) = class("AVFoundation", c"AVCaptureDevice") else {
                return ready(Status::Denied);
            };
            let media = media_type(permission);
            let block = RcBlock::new(move |granted: Bool| {
                answer.send(if granted.as_bool() {
                    Status::Granted
                } else {
                    Status::Denied
                });
            });
            // SAFETY: an AVMediaType and a block taking a BOOL, which AVFoundation copies.
            let _: () = unsafe {
                msg_send![cls, requestAccessForMediaType: &*media, completionHandler: &*block]
            };
        }
        Permission::Photos => {
            let Some(cls) = class("Photos", c"PHPhotoLibrary") else {
                return ready(Status::Denied);
            };
            let block = RcBlock::new(move |status: NSInteger| answer.send(common(status)));
            // SAFETY: a PHAccessLevel and a block taking a PHAuthorizationStatus, which Photos
            // copies.
            let _: () = unsafe {
                msg_send![cls, requestAuthorizationForAccessLevel: 2 as NSInteger, handler: &*block]
            };
        }
        Permission::Contacts => {
            let Some(cls) = class("Contacts", c"CNContactStore") else {
                return ready(Status::Denied);
            };
            // SAFETY: CNContactStore's `new`; the block keeps the store alive until it answers.
            let store: Retained<AnyObject> = unsafe { msg_send![cls, new] };
            let keep = store.clone();
            let block = RcBlock::new(move |granted: Bool, _error: *mut AnyObject| {
                let _ = &keep;
                answer.send(if granted.as_bool() {
                    Status::Granted
                } else {
                    Status::Denied
                });
            });
            // SAFETY: a CNEntityType and a block taking a BOOL and an NSError, which Contacts
            // copies.
            let _: () = unsafe {
                msg_send![&*store, requestAccessForEntityType: 0 as NSInteger, completionHandler: &*block]
            };
        }
        Permission::Notifications => {
            let Some(center) = notification_center() else {
                return ready(Status::Denied);
            };
            let block = RcBlock::new(move |granted: Bool, _error: *mut AnyObject| {
                answer.send(if granted.as_bool() {
                    Status::Granted
                } else {
                    Status::Denied
                });
            });
            // Alert, sound and badge.
            let options: NSUInteger = 0b111;
            // SAFETY: UNAuthorizationOptions (NSUInteger) and a block taking a BOOL and an NSError.
            let _: () = unsafe {
                msg_send![&*center, requestAuthorizationWithOptions: options, completionHandler: &*block]
            };
        }
        Permission::Location => {
            let Some(manager) = location_manager() else {
                return ready(Status::Denied);
            };
            // SAFETY: CLLocationManager's authorizationStatus, a CLAuthorizationStatus (int).
            let s: i32 = unsafe { msg_send![&*manager, authorizationStatus] };
            if s != 0 {
                return ready(location(s));
            }
            WAITING.with_borrow_mut(|w| w.push(answer));
            // SAFETY: CLLocationManager's requestWhenInUseAuthorization, on the main thread; the
            // answer comes to its delegate.
            let _: () = unsafe { msg_send![&*manager, requestWhenInUseAuthorization] };
        }
    }
    pending
}

pub(crate) fn open_settings() {
    let Some(app) = AnyClass::get(c"UIApplication") else {
        return;
    };
    // SAFETY: UIApplicationOpenSettingsURLString's value; the URL and the
    // options dictionary are valid; a nil completion handler is allowed.
    unsafe {
        let shared: Retained<AnyObject> = msg_send![app, sharedApplication];
        let string = NSString::from_str("app-settings:");
        let Some(url_class) = AnyClass::get(c"NSURL") else {
            return;
        };
        let url: Option<Retained<AnyObject>> = msg_send![url_class, URLWithString: &*string];
        let Some(url) = url else { return };
        let Some(dict) = AnyClass::get(c"NSDictionary") else {
            return;
        };
        let options: Retained<AnyObject> = msg_send![dict, dictionary];
        let none: Option<&block2::Block<dyn Fn(Bool)>> = None;
        let _: () =
            msg_send![&*shared, openURL: &*url, options: &*options, completionHandler: none];
    }
}

/// The notification centre, if the app can have one.
pub fn notification_center() -> Option<Retained<AnyObject>> {
    let cls = class("UserNotifications", c"UNUserNotificationCenter")?;
    // SAFETY: a class method returning the shared centre.
    unsafe { msg_send![cls, currentNotificationCenter] }
}

thread_local! {
    /// The location manager and its delegate, kept for the app's life.
    static LOCATION: RefCell<Option<(Retained<AnyObject>, Retained<LocationDelegate>)>> =
        const { RefCell::new(None) };
    /// Location requests waiting for the user's answer.
    static WAITING: RefCell<Vec<Answer<Status>>> = const { RefCell::new(Vec::new()) };
}

fn location_manager() -> Option<Retained<AnyObject>> {
    let mtm = MainThreadMarker::new()?;
    if let Some(manager) = LOCATION.with_borrow(|l| l.as_ref().map(|(m, _)| m.clone())) {
        return Some(manager);
    }
    let cls = class("CoreLocation", c"CLLocationManager")?;
    // SAFETY: CLLocationManager's `new`; its delegate is weak, so both are
    // kept in LOCATION.
    let manager: Retained<AnyObject> = unsafe { msg_send![cls, new] };
    let delegate = LocationDelegate::new(mtm);
    let _: () = unsafe { msg_send![&*manager, setDelegate: &*delegate] };
    LOCATION.with_borrow_mut(|l| *l = Some((manager.clone(), delegate)));
    Some(manager)
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct LocationDelegate;

    impl LocationDelegate {
        /// The user answered (also called once when the delegate is set).
        #[unsafe(method(locationManagerDidChangeAuthorization:))]
        fn did_change_authorization(&self, manager: &AnyObject) {
            // SAFETY: CLLocationManager's `authorizationStatus`.
            // SAFETY: CLLocationManager's authorizationStatus, a CLAuthorizationStatus (int).
            let s: i32 = unsafe { msg_send![manager, authorizationStatus] };
            if s == 0 {
                return;
            }
            for answer in WAITING.with_borrow_mut(std::mem::take) {
                answer.send(location(s));
            }
        }
    }
);

impl LocationDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: NSObject's `init`.
        unsafe { msg_send![super(this), init] }
    }
}
