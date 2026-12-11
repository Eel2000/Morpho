//! Runtime permissions for Morpho apps (docs/polish.md §13).
//!
//! ```ignore
//! use morpho_permissions::Permission;
//!
//! // In a `.task` or `spawn`: shows the system's dialog if needed.
//! if Permission::Camera.request().await.allowed() {
//!     // open the camera
//! }
//! ```
//!
//! Every permission must also be declared in the app's `Cargo.toml`, with
//! the sentence iOS shows in its dialog; `morpho` writes the Android
//! manifest and the iOS Info.plist from it:
//!
//! ```toml
//! [package.metadata.morpho.permissions]
//! camera = "Scan receipts with the camera."
//! ```
//!
//! Without it Android denies the permission at once, and iOS ends the app
//! when it asks.
//!
//! Call these on the UI thread (in a `.task`, a `spawn` or an event
//! handler). On the desktop preview every permission is granted.

mod pending;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
use android as imp;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
use ios as imp;

/// The desktop preview: every permission granted.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod imp {
    use crate::{ready, Pending, Permission, Status};

    pub(crate) fn status(_: Permission) -> Pending<Status> {
        ready(Status::Granted)
    }

    pub(crate) fn request(_: Permission) -> Pending<Status> {
        ready(Status::Granted)
    }

    pub(crate) fn open_settings() {}
}

/// For `morpho-notifications`: a framework class, and the notification
/// centre.
#[cfg(target_os = "ios")]
#[doc(hidden)]
pub use ios::{class as ios_class, notification_center as ios_notification_center};
#[doc(hidden)]
pub use pending::{pending, ready, Answer, Pending};

/// Something the user must allow before the app uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Permission {
    /// Taking photos and video.
    Camera,
    /// Recording sound.
    Microphone,
    /// The device's location while the app is in use.
    Location,
    /// Showing notifications (Android 13 and later, and iOS; earlier
    /// Android versions allow them without asking).
    Notifications,
    /// Reading the photo library.
    Photos,
    /// Reading the contacts.
    Contacts,
}

impl Permission {
    /// Every permission.
    pub const ALL: [Permission; 6] = [
        Permission::Camera,
        Permission::Microphone,
        Permission::Location,
        Permission::Notifications,
        Permission::Photos,
        Permission::Contacts,
    ];

    /// Its name in `[package.metadata.morpho.permissions]`.
    pub fn key(self) -> &'static str {
        match self {
            Permission::Camera => "camera",
            Permission::Microphone => "microphone",
            Permission::Location => "location",
            Permission::Notifications => "notifications",
            Permission::Photos => "photos",
            Permission::Contacts => "contacts",
        }
    }

    /// The Android permissions behind it. Several when Android splits it
    /// (precise and approximate location; photos before and after
    /// Android 13): it is allowed when one of them is.
    pub fn android_names(self) -> &'static [&'static str] {
        match self {
            Permission::Camera => &["android.permission.CAMERA"],
            Permission::Microphone => &["android.permission.RECORD_AUDIO"],
            Permission::Location => &[
                "android.permission.ACCESS_FINE_LOCATION",
                "android.permission.ACCESS_COARSE_LOCATION",
            ],
            Permission::Notifications => &["android.permission.POST_NOTIFICATIONS"],
            Permission::Photos => &[
                "android.permission.READ_MEDIA_IMAGES",
                "android.permission.READ_EXTERNAL_STORAGE",
            ],
            Permission::Contacts => &["android.permission.READ_CONTACTS"],
        }
    }

    /// Where it stands now, without asking. On Android, [`Status::Denied`]
    /// also means "not asked yet": Android does not tell them apart.
    pub fn status(self) -> Pending<Status> {
        imp::status(self)
    }

    /// Asks the user, with the system's dialog, unless they already
    /// answered: then it is the answer they gave. The system shows the
    /// dialog once (iOS) or twice (Android); after that, only the app's
    /// page in Settings changes it ([`open_settings`]).
    pub fn request(self) -> Pending<Status> {
        imp::request(self)
    }
}

/// Where a permission stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    /// The user allowed it.
    Granted,
    /// The user allowed part of it: approximate location, or some photos
    /// or contacts.
    Limited,
    /// The user has not been asked yet (iOS).
    NotDetermined,
    /// The user refused, or (Android) has not been asked yet.
    Denied,
    /// Parental controls or a device policy forbid it (iOS).
    Restricted,
}

impl Status {
    /// Whether the app may use it, fully or in part.
    pub fn allowed(self) -> bool {
        matches!(self, Status::Granted | Status::Limited)
    }
}

/// Opens the app's page in the system Settings, where the user can change
/// a permission they refused.
pub fn open_settings() {
    imp::open_settings();
}

/// The status of a permission backed by several Android permissions, from
/// whether each is granted: limited when only approximate location is.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn android_status(permission: Permission, granted: &[bool]) -> Status {
    match (permission, granted) {
        (_, g) if g.first() == Some(&true) => Status::Granted,
        (Permission::Location, [_, true]) => Status::Limited,
        (_, g) if g.contains(&true) => Status::Granted,
        _ => Status::Denied,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approximate_location_alone_is_limited() {
        let l = Permission::Location;
        assert_eq!(android_status(l, &[true, true]), Status::Granted);
        assert_eq!(android_status(l, &[false, true]), Status::Limited);
        assert_eq!(android_status(l, &[false, false]), Status::Denied);
    }

    #[test]
    fn photos_are_allowed_by_either_permission() {
        let p = Permission::Photos;
        assert_eq!(android_status(p, &[false, true]), Status::Granted);
        assert_eq!(android_status(p, &[true, false]), Status::Granted);
        assert_eq!(android_status(Permission::Camera, &[]), Status::Denied);
    }

    #[test]
    fn keys_are_distinct() {
        let mut keys: Vec<_> = Permission::ALL.iter().map(|p| p.key()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), Permission::ALL.len());
        assert!(Status::Limited.allowed() && !Status::NotDetermined.allowed());
    }

    #[test]
    fn the_desktop_grants_everything() {
        use std::future::Future;
        let waker = std::task::Waker::noop();
        let mut cx = std::task::Context::from_waker(waker);
        let mut status = Permission::Camera.request();
        assert_eq!(
            std::pin::Pin::new(&mut status).poll(&mut cx),
            std::task::Poll::Ready(Status::Granted)
        );
    }
}
