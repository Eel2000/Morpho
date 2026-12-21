//! Morpho, a Rust UI framework for Android and iOS: the one crate an app
//! depends on. It re-exports the core (views, state, layout), the platform
//! hosts and, by feature, the optional crates.
//!
//! ```ignore
//! use morpho_ui::prelude::*;
//!
//! #[component]
//! pub fn counter() -> impl View {
//!     let count = state(0);
//!     vstack((
//!         text(rx!("Count: {}", count.get())),
//!         button("Add", move || count.update(|n| *n += 1)),
//!     ))
//! }
//!
//! // lib.rs: the phones' entry points.
//! morpho_ui::main!(counter);
//!
//! // main.rs: the desktop preview.
//! fn main() {
//!     morpho_ui::preview(my_app::counter);
//! }
//! ```
//!
//! Features: `io` (on by default) re-exports `morpho-io` as [`io`], `http`
//! re-exports `morpho-http` as `http`, `sqlite` re-exports `morpho-sqlite`
//! as `sqlite`, `permissions` re-exports `morpho-permissions` as
//! `permissions`, `notifications` re-exports `morpho-notifications` as
//! `notifications`, `files` re-exports `morpho-files` as `files`, `chrono`
//! converts [`pickers::Date`] and [`pickers::Time`] to and from chrono's
//! types.

pub use morpho_core::*;
pub use morpho_pickers as pickers;

/// Everything an app needs: `use morpho_ui::prelude::*;`
pub mod prelude {
    pub use morpho_core::prelude::*;
    pub use morpho_pickers::{date_picker, time_picker, Date, DatePickerStyle, Time};
}

#[cfg(feature = "io")]
pub use morpho_io as io;

#[cfg(feature = "http")]
pub use morpho_http as http;

#[cfg(feature = "sqlite")]
pub use morpho_sqlite as sqlite;

#[cfg(feature = "permissions")]
pub use morpho_permissions as permissions;

#[cfg(feature = "notifications")]
pub use morpho_notifications as notifications;

#[cfg(feature = "files")]
pub use morpho_files as files;

#[doc(hidden)]
#[cfg(target_os = "android")]
pub use morpho_android as __android;

#[doc(hidden)]
#[cfg(target_os = "ios")]
pub use morpho_ios as __ios;

/// Opens the app in a desktop window, to preview it while developing:
/// call it from `main.rs`. The phones start the app through [`main!`].
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn preview(app: impl morpho_core::view::IntoRoot) {
    morpho_desktop::run(app);
}

/// The app's entry points on Android and iOS, from its root view or
/// [`app(..)`](morpho_core::view::app): `morpho_ui::main!(my_app);` in
/// `lib.rs`. On other targets it expands to nothing.
#[macro_export]
macro_rules! main {
    ($root:expr) => {
        #[cfg(target_os = "android")]
        $crate::__android::main!($root);
        #[cfg(target_os = "ios")]
        $crate::__ios::main!($root);
    };
}
