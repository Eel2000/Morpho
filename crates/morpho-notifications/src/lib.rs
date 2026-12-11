//! Local notifications for Morpho apps (docs/polish.md §13): shown now or
//! after a delay, kept by the system while the app is closed, opening the
//! app when tapped. No server, no push.
//!
//! ```ignore
//! use std::time::Duration;
//! use morpho_notifications::Notification;
//!
//! if morpho_notifications::request_permission().await.allowed() {
//!     Notification::new(1, "Tea is ready", "Your timer ended.")
//!         .after(Duration::from_secs(180))
//!         .schedule();
//! }
//! ```
//!
//! Android 13 and later, and iOS, show nothing until the user allows
//! notifications ([`request_permission`]). `morpho` adds the Android
//! permission and the receiver that shows scheduled notifications to the
//! manifest when the app depends on this crate.
//!
//! On iOS a notification also shows while the app is open. Call these on
//! the UI thread. The desktop preview logs them.

use std::time::Duration;

pub use morpho_permissions::{Pending, Status};

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod ios;

/// Asks the user to allow notifications, if they have not answered yet.
pub fn request_permission() -> Pending<Status> {
    morpho_permissions::Permission::Notifications.request()
}

/// A local notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    /// The app's number for it: a new one with the same id replaces it,
    /// and [`cancel`] removes it.
    pub id: i32,
    /// The first line, in bold.
    pub title: String,
    /// The text under the title.
    pub body: String,
    /// How long after [`Notification::schedule`] it shows.
    pub delay: Duration,
}

impl Notification {
    /// A notification shown as soon as it is scheduled.
    pub fn new(id: i32, title: impl Into<String>, body: impl Into<String>) -> Self {
        Notification {
            id,
            title: title.into(),
            body: body.into(),
            delay: Duration::ZERO,
        }
    }

    /// Shows it `delay` from now instead, even if the app has closed by
    /// then. Android may deliver it some minutes late to save battery.
    pub fn after(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Hands it to the system.
    pub fn schedule(&self) {
        #[cfg(target_os = "android")]
        android::schedule(self);
        #[cfg(target_os = "ios")]
        ios::schedule(self);
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        log::info!(
            "morpho-notifications: would show #{} {:?} in {:?}",
            self.id,
            self.title,
            self.delay
        );
    }
}

/// Removes notification `id`: from the screen if shown, from the schedule
/// if not yet.
pub fn cancel(id: i32) {
    #[cfg(target_os = "android")]
    android::cancel(id);
    #[cfg(target_os = "ios")]
    ios::cancel(id);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _ = id;
}

/// The identifier iOS keeps notification `id` under.
#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
fn identifier(id: i32) -> String {
    format!("morpho-{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_shows_now_unless_delayed() {
        let n = Notification::new(3, "Title", "Body");
        assert_eq!(n.delay, Duration::ZERO);
        let later = n.clone().after(Duration::from_secs(60));
        assert_eq!(later.delay, Duration::from_secs(60));
        assert_eq!((later.id, later.title.as_str()), (3, "Title"));
        later.schedule();
        cancel(3);
        assert_eq!(identifier(3), "morpho-3");
    }
}
