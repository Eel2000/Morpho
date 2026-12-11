use morpho_core::prelude::*;
use morpho_core::theme::light_dark;

use crate::theme::{accent, accent_light};

/// A choice that is on or off: filled when on. Off is white on a light
/// page, and the tonal fill on a dark one, where white would glare.
pub fn chip(label: &'static str, on: bool, on_tap: impl Fn() + 'static) -> impl View {
    let (fill, ink) = if on {
        (accent(), Color::WHITE)
    } else {
        (light_dark(Color::WHITE, accent_light()), accent())
    };
    button(label, on_tap)
        .background(fill)
        .color(ink)
        .corner_radius(16.0)
}

/// On and off, in a strip the size of a row.
#[preview(width = 360, height = 64)]
#[preview(name = "Large text", width = 360, height = 64, font_scale = 1.6)]
fn chip_preview() -> impl View {
    hstack((chip("On", true, || {}), chip("Off", false, || {})))
        .spacing(8.0)
        .padding(12.0)
}
