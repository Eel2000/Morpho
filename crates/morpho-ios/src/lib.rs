//! iOS host (docs/hosts.md §3, §4). The UIKit side is written in Rust with
//! `objc2`: a `MorphoView` backed by a `CAMetalLayer`, a
//! `MorphoViewController` and the window. The app's Swift template only
//! calls `morpho_start(windowScene)` from its scene delegate (`ios/main.swift`
//! in this crate), so apps can still add SDKs in Swift.
//!
//! Rust runs the app on the main thread. Skia draws on the CPU straight into
//! a shared Metal buffer, which a blit copies into the layer's drawable; the
//! Ganesh Metal backend replaces the CPU raster later.
//!
//! An app crate declares its root view with:
//!
//! ```ignore
//! morpho_ios::main!(my_app);   // fn my_app() -> impl View
//! ```
//!
//! which defines `morpho_start`, declared in `ios/Morpho.h`.
//! `cargo xtask ios run --app NAME` builds the crate as a static library and
//! links it with the Swift template.
//!
//! The app is a plain Rust crate, so existing crates work as they do anywhere.
//! `log` records go to the unified log (subsystem: the bundle ID, category:
//! the record's target), and so do stdout and stderr (category `stdout`) and
//! panics (category `Morpho`); `run --debug` attaches LLDB (docs/debugging.md).

#[cfg(target_os = "ios")]
mod a11y;
#[cfg(target_os = "ios")]
mod gpu;
#[cfg(target_os = "ios")]
#[doc(hidden)]
pub mod host;
#[cfg(target_os = "ios")]
pub use host::with_view_controller;
#[cfg(target_os = "ios")]
mod input;
#[cfg(target_os = "ios")]
mod view;
#[cfg(target_os = "ios")]
pub mod wake;

/// The C protocol spoken with the Swift template. Must equal
/// `protocolVersion` in `ios/main.swift`; bump both when `morpho_start`
/// changes.
pub const PROTOCOL_VERSION: i32 = 2;

/// Defines `morpho_start` (declared in `ios/Morpho.h`) for an app whose root
/// view comes from `root` (a function returning `impl View`). Expands to
/// nothing on other targets.
#[macro_export]
macro_rules! main {
    ($root:expr) => {
        #[cfg(target_os = "ios")]
        const _: () = {
            /// # Safety
            /// `window_scene` must be a `UIWindowScene`; call on the main thread.
            #[unsafe(no_mangle)]
            unsafe extern "C" fn morpho_start(window_scene: *mut ::std::ffi::c_void) -> i32 {
                // SAFETY: forwarded from the caller's contract.
                // `$root` runs inside `start`, after the app's folders are set.
                unsafe { $crate::host::start(window_scene, || $root) }
            }
        };
    };
}
