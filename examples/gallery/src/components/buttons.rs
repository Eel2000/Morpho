use morpho_core::prelude::*;
use morpho_core::view::Button;

use crate::theme::{ACCENT, ACCENT_LIGHT};

/// The main action of a screen: filled with the accent colour.
pub fn primary_button(label: impl Into<String>, on_tap: impl FnMut() + 'static) -> Button {
    button(label, on_tap).background(ACCENT).corner_radius(8.0)
}

/// A secondary action: a light tint with accent text.
pub fn tonal_button(label: impl Into<String>, on_tap: impl FnMut() + 'static) -> Button {
    button(label, on_tap)
        .background(ACCENT_LIGHT)
        .color(ACCENT)
        .corner_radius(8.0)
}

/// The two buttons, as the VS Code preview shows them: Material, dark, and
/// on an iPhone.
#[preview]
#[preview(name = "Dark", dark)]
#[preview(name = "iPhone", device = "iphone-15")]
fn buttons_preview() -> impl View {
    vstack((
        primary_button("Save", || {}).fill_max_width(),
        tonal_button("Cancel", || {}).fill_max_width(),
    ))
    .spacing(8.0)
    .padding(16.0)
}
