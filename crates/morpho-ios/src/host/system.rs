//! What the system sets and the app follows: the screen, the app's
//! folders, light or dark, the text size, reduced motion, the language and
//! time zone, the safe area and the keyboard.

use morpho_core::layout::Insets;
use objc2::MainThreadMarker;
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSArray, NSCalendar, NSDateFormatter, NSLocale, NSString, NSTimeZone};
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

/// How the user writes dates and times, and the time zone (Settings >
/// General > Language & Region, and Date & Time). None of it is a trait, so
/// it is read again when the scene becomes active.
pub(crate) fn report_locale() {
    let locale = date_formats();
    NSTimeZone::resetSystemTimeZone();
    let offset = NSTimeZone::localTimeZone().secondsFromGMT() as i32;
    with_host(|h| {
        h.ui.set_utc_offset(offset);
        if let Some(locale) = locale {
            h.ui.set_locale(locale);
        }
    });
    invalidate();
}

/// The current locale's names and patterns, from `NSDateFormatter`.
fn date_formats() -> Option<morpho_core::env::Locale> {
    fn names<const N: usize>(list: &NSArray<NSString>) -> Option<[String; N]> {
        let names: Vec<String> = list.iter().map(|name| name.to_string()).collect();
        names.try_into().ok()
    }
    // UIKit's weeks start on Sunday, Morpho's lists on Monday.
    fn monday_first(mut days: [String; 7]) -> [String; 7] {
        days.rotate_left(1);
        days
    }
    let locale = NSLocale::currentLocale();
    let format = NSDateFormatter::new();
    format.setLocale(Some(&locale));
    let pattern = |template: &str| {
        NSDateFormatter::dateFormatFromTemplate_options_locale(
            &NSString::from_str(template),
            0,
            Some(&locale),
        )
        .map(|pattern| pattern.to_string())
    };
    let calendar = NSCalendar::currentCalendar();
    Some(morpho_core::env::Locale {
        tag: locale.localeIdentifier().to_string().replace('_', "-"),
        months: names(&format.standaloneMonthSymbols())?,
        months_short: names(&format.shortMonthSymbols())?,
        weekdays_short: monday_first(names(&format.shortWeekdaySymbols())?),
        weekdays_narrow: monday_first(names(&format.veryShortStandaloneWeekdaySymbols())?),
        // `firstWeekday` counts from Sunday (1).
        first_weekday: ((calendar.firstWeekday() + 5) % 7) as u8,
        am: format.AMSymbol().to_string(),
        pm: format.PMSymbol().to_string(),
        date_pattern: pattern("yMMMd")?,
        month_pattern: pattern("yMMMM")?,
        day_pattern: pattern("EEEMMMd")?,
        numeric_pattern: pattern("yMMdd")?,
        // `j` is the user's own clock, 12 or 24 hours.
        time_pattern: pattern("jmm")?,
        ..morpho_core::env::Locale::default()
    })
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
