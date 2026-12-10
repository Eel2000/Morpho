use morpho_core::prelude::*;

use crate::theme::accent;

/// A choice that is on or off: filled when on.
pub fn chip(label: &'static str, on: bool, on_tap: impl Fn() + 'static) -> impl View {
    let (fill, ink) = if on {
        (accent(), Color::WHITE)
    } else {
        (Color::WHITE, accent())
    };
    button(label, on_tap)
        .background(fill)
        .color(ink)
        .corner_radius(16.0)
}
