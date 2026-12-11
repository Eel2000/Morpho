//! Text styling and measurement. Core only describes text; a backend (Skia in
//! V1) measures and draws it through [`TextSystem`], so this crate stays free of
//! any font engine.

use std::ops::Range;

use crate::{Color, Rect, Size};

/// How a run of text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    /// Font size in logical pixels.
    pub size: f32,
    /// The text's colour.
    pub color: Color,
    /// Bold, whatever `weight` says (a shortcut for weight 700).
    pub bold: bool,
    /// 100 (thin) to 900 (black); see [`crate::font::FontWeight`].
    pub weight: u16,
    /// Italic.
    pub italic: bool,
    /// A bundled family ([`crate::font`]); `None`: the theme's, else the
    /// system's.
    pub family: Option<crate::font::FontFamilyId>,
    /// Where lines sit in the width the text is given (a centred heading, a
    /// button label).
    pub align: TextAlign,
    /// Lines shown at most, the last one ending in "…" when the text is cut;
    /// 0 shows every line.
    pub max_lines: u16,
}

/// Horizontal alignment of lines inside the text's box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TextAlign {
    /// At the start of the line: the left, in left-to-right text.
    #[default]
    Start,
    /// Centred.
    Center,
    /// At the end of the line.
    End,
}

impl TextStyle {
    /// 16 px, the theme's text colour, regular, the default family.
    pub const DEFAULT: TextStyle = TextStyle {
        size: 16.0,
        color: Color::TEXT,
        bold: false,
        weight: 400,
        italic: false,
        family: None,
        align: TextAlign::Start,
        max_lines: 0,
    };

    /// The weight to draw with: `weight`, at least 700 when `bold`.
    pub fn font_weight(&self) -> u16 {
        if self.bold {
            self.weight.max(700)
        } else {
            self.weight
        }
    }
}

impl Default for TextStyle {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Measures text for layout, and answers the geometry questions an editable
/// field asks (text-ime.md §6). Implemented by the rendering backend.
///
/// Offsets are UTF-16 code units, the unit of Skia's paragraph API and of
/// the platform keyboards. Geometry is relative to the text's top-left
/// corner, with the text laid out exactly as [`TextSystem::measure`] does.
pub trait TextSystem {
    /// Size of `text` laid out in `style`, wrapping at `max_width`
    /// (which may be `f32::INFINITY`).
    fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> Size;

    /// The offset of the caret position nearest to (`x`, `y`).
    fn hit_test(&self, text: &str, style: &TextStyle, max_width: f32, x: f32, y: f32) -> usize;

    /// Where a caret at `offset` goes: a zero-width rectangle as tall as
    /// the line.
    fn caret_rect(&self, text: &str, style: &TextStyle, max_width: f32, offset: usize) -> Rect;

    /// Rectangles covering `range`, one or more per line.
    fn selection_rects(
        &self,
        text: &str,
        style: &TextStyle,
        max_width: f32,
        range: Range<usize>,
    ) -> Vec<Rect>;
}

/// A predictable stand-in for tests and headless use: every character is
/// half the font size wide, and a line is 1.25 font sizes tall. Lines break
/// at newlines only (no wrapping).
#[derive(Clone, Copy, Debug, Default)]
pub struct FixedWidthText;

impl FixedWidthText {
    /// (UTF-16 offset, line, column) of every caret position.
    fn positions(text: &str) -> Vec<(usize, usize, usize)> {
        let mut out = vec![(0, 0, 0)];
        let (mut offset, mut line, mut column) = (0, 0, 0);
        for c in text.chars() {
            offset += c.len_utf16();
            if c == '\n' {
                line += 1;
                column = 0;
            } else {
                column += 1;
            }
            out.push((offset, line, column));
        }
        out
    }

    fn position(text: &str, offset: usize) -> (usize, usize) {
        let positions = Self::positions(text);
        let found = positions
            .iter()
            .rev()
            .find(|p| p.0 <= offset)
            .unwrap_or(&positions[0]);
        (found.1, found.2)
    }
}

impl TextSystem for FixedWidthText {
    fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> Size {
        let columns = text
            .split('\n')
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0);
        let lines = text.split('\n').count();
        let lines = match style.max_lines {
            0 => lines,
            max => lines.min(max as usize),
        };
        let width = columns as f32 * style.size * 0.5;
        Size::new(width.min(max_width), lines as f32 * style.size * 1.25)
    }

    fn hit_test(&self, text: &str, style: &TextStyle, _max_width: f32, x: f32, y: f32) -> usize {
        let positions = Self::positions(text);
        let last_line = positions.last().map_or(0, |p| p.1);
        let line = ((y / (style.size * 1.25)).floor().max(0.0) as usize).min(last_line);
        let column = (x / (style.size * 0.5)).round().max(0.0) as usize;
        positions
            .iter()
            .filter(|p| p.1 == line)
            .take_while(|p| p.2 <= column)
            .last()
            .map_or(0, |p| p.0)
    }

    fn caret_rect(&self, text: &str, style: &TextStyle, _max_width: f32, offset: usize) -> Rect {
        let (line, column) = Self::position(text, offset);
        let h = style.size * 1.25;
        Rect::new(column as f32 * style.size * 0.5, line as f32 * h, 0.0, h)
    }

    fn selection_rects(
        &self,
        text: &str,
        style: &TextStyle,
        max_width: f32,
        range: Range<usize>,
    ) -> Vec<Rect> {
        let a = self.caret_rect(text, style, max_width, range.start);
        let b = self.caret_rect(text, style, max_width, range.end);
        if a.y == b.y {
            return vec![Rect::new(a.x, a.y, b.x - a.x, a.height)];
        }
        let full = self.measure(text, style, max_width).width;
        let mut rects = vec![Rect::new(a.x, a.y, (full - a.x).max(0.0), a.height)];
        let mut y = a.y + a.height;
        while y < b.y {
            rects.push(Rect::new(0.0, y, full, a.height));
            y += a.height;
        }
        rects.push(Rect::new(0.0, b.y, b.x, b.height));
        rects
    }
}
