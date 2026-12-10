//! Colours shared by every screen, light or dark as the system is. They are
//! functions, not constants: a screen reads them while it is built, and the
//! system switching light and dark builds every screen again.

use morpho_core::prelude::*;
use morpho_core::theme::light_dark;

pub fn accent() -> Color {
    light_dark(Color::rgb(0x51, 0x2B, 0xD4), Color::rgb(0x8B, 0x6C, 0xF6))
}

pub fn accent_light() -> Color {
    light_dark(Color::rgb(0xEE, 0xE8, 0xFB), Color::rgb(0x2D, 0x25, 0x4A))
}

/// Behind rows and cards, on the page.
pub fn card() -> Color {
    light_dark(Color::rgb(0xF6, 0xF5, 0xF8), Color::rgb(0x1F, 0x1E, 0x23))
}

pub fn muted() -> Color {
    light_dark(Color::rgb(0x79, 0x74, 0x7E), Color::rgb(0x9C, 0x97, 0xA3))
}

pub fn ink() -> Color {
    light_dark(Color::rgb(0x1C, 0x1B, 0x1F), Color::rgb(0xE6, 0xE1, 0xE5))
}

/// Text on an `ink()` fill. Not 0x1C1B1F, which is `Color::TEXT`: text
/// in that colour follows the theme and would turn white in dark mode.
pub fn on_ink() -> Color {
    light_dark(Color::WHITE, Color::rgb(0x14, 0x12, 0x18))
}

pub fn danger() -> Color {
    light_dark(Color::rgb(0xC6, 0x28, 0x28), Color::rgb(0xFF, 0x6B, 0x6B))
}

pub fn danger_light() -> Color {
    light_dark(Color::rgb(0xFB, 0xE9, 0xE9), Color::rgb(0x4A, 0x1F, 0x1F))
}

/// Bright fills for tiles and labels, used in turn: white text reads on
/// them, light or dark.
pub const TILES: [Color; 6] = [
    Color::rgb(0x51, 0x2B, 0xD4),
    Color::rgb(0x0B, 0x57, 0xD0),
    Color::rgb(0x00, 0x7A, 0x6E),
    Color::rgb(0x1B, 0x7F, 0x3A),
    Color::rgb(0x9A, 0x5B, 0x00),
    Color::rgb(0xB3, 0x26, 0x1E),
];
