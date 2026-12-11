//! What the system sets and the app follows: the screen, the app's
//! folders, light or dark, the text size, reduced motion, the safe area and
//! the keyboard.

use morpho_core::layout::Insets;
use objc2::MainThreadMarker;
use objc2_core_foundation::CGRect;
use objc2_ui_kit::UIScreen;

use super::{invalidate, request_frame, with_host};

pub(crate) fn screen_bounds(mtm: MainThreadMarker) -> CGRect {
    #[allow(deprecated)]
    UIScreen::mainScreen(mtm).bounds()
}

/// The app's folders (docs/app-basics.md §8). iOS gives every app its
/// sandbox container as `HOME` (what `NSHomeDirectory` reads) and its own
/// temp folder as `TMPDIR`.
pub(super) fn set_paths() {
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    morpho_core::paths::set(morpho_core::paths::Dirs {
        data: home.join("Library/Application Support"),
        cache: home.join("Library/Caches"),
        temp: std::env::temp_dir(),
    });
}

/// Light or dark, as the system is set.
pub(crate) fn appearance(dark: bool) {
    use morpho_core::theme::Appearance;
    with_host(|h| {
        h.ui.set_appearance(if dark {
            Appearance::Dark
        } else {
            Appearance::Light
        })
    });
    invalidate();
}

/// The text size the user chose (Dynamic Type), as a factor.
pub(crate) fn font_scale(scale: f32) {
    with_host(|h| h.ui.set_font_scale(scale));
    invalidate();
}

#[link(name = "UIKit", kind = "framework")]
extern "C" {
    fn UIAccessibilityIsReduceMotionEnabled() -> objc2::runtime::Bool;
}

/// Reads Settings > Accessibility > Motion > Reduce Motion and passes it to
/// the app (it changes no trait, so it is read again when the scene
/// becomes active).
pub(crate) fn report_reduce_motion() {
    // SAFETY: a plain UIKit query without arguments, on the main thread.
    let reduce = unsafe { UIAccessibilityIsReduceMotionEnabled() }.as_bool();
    if reduce != morpho_core::animation::reduce_motion() {
        with_host(|h| h.ui.set_reduce_motion(reduce));
        invalidate();
    }
}

/// Whether the app is dark: the system's appearance unless the app's theme
/// forces one.
pub(crate) fn dark() -> bool {
    morpho_core::theme::appearance() == morpho_core::theme::Appearance::Dark
}

/// Status bar, home indicator and cutouts, in points.
pub(crate) fn safe_area(left: f32, top: f32, right: f32, bottom: f32) {
    with_host(|h| h.ui.set_safe_area(Insets::new(left, top, right, bottom)));
    invalidate();
}

/// The height of the keyboard over the bottom of the view, in points.
pub(crate) fn keyboard_inset(bottom: f32) {
    with_host(|h| h.ui.set_keyboard_inset(bottom));
    request_frame();
}
