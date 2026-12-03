//! Text styling and measurement. Core only describes text; a backend (Skia in
//! V1) measures and draws it through [`TextSystem`], so this crate stays free of
//! any font engine.

use crate::{Color, Size};

/// How a run of text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    /// Font size in logical pixels.
    pub size: f32,
    pub color: Color,
    pub bold: bool,
    /// Where lines sit in the width the text is given (a centred heading, a
    /// button label).
    pub align: TextAlign,
}

/// Horizontal alignment of lines inside the text's box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: 16.0,
            color: Color::TEXT,
            bold: false,
            align: TextAlign::Start,
        }
    }
}

/// Measures text for layout. Implemented by the rendering backend.
pub trait TextSystem {
    /// Size of `text` laid out in `style`, wrapping at `max_width`
    /// (which may be `f32::INFINITY`).
    fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> Size;
}

/// A predictable stand-in for tests and headless use: every character is
/// half the font size wide, and a line is 1.25 font sizes tall. No wrapping.
#[derive(Clone, Copy, Debug, Default)]
pub struct FixedWidthText;

impl TextSystem for FixedWidthText {
    fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> Size {
        let width = text.chars().count() as f32 * style.size * 0.5;
        Size::new(width.min(max_width), style.size * 1.25)
    }
}
