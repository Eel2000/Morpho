//! Colours shared by every screen.

use morpho_core::prelude::*;

pub const ACCENT: Color = Color::rgb(0x51, 0x2B, 0xD4);
pub const ACCENT_LIGHT: Color = Color::rgb(0xEE, 0xE8, 0xFB);
/// Behind rows and cards, on the white page.
pub const CARD: Color = Color::rgb(0xF6, 0xF5, 0xF8);
pub const MUTED: Color = Color::rgb(0x79, 0x74, 0x7E);
pub const INK: Color = Color::rgb(0x1C, 0x1B, 0x1F);
pub const DANGER: Color = Color::rgb(0xC6, 0x28, 0x28);
pub const DANGER_LIGHT: Color = Color::rgb(0xFB, 0xE9, 0xE9);

/// Bright fills for tiles and labels, used in turn.
pub const TILES: [Color; 6] = [
    Color::rgb(0x51, 0x2B, 0xD4),
    Color::rgb(0x0B, 0x57, 0xD0),
    Color::rgb(0x00, 0x7A, 0x6E),
    Color::rgb(0x1B, 0x7F, 0x3A),
    Color::rgb(0x9A, 0x5B, 0x00),
    Color::rgb(0xB3, 0x26, 0x1E),
];
