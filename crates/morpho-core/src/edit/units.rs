//! Text positions in explicit units (text-ime.md §3), and the conversions
//! between them. Every conversion needs the text, so a raw count can never be
//! passed in the wrong unit by accident.

use std::ops::Range;

use ropey::{Rope, RopeSlice};
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

/// A position counted in Unicode scalar values (Rust `char`s): the editor's
/// own unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CharIdx(pub usize);

/// A position counted in UTF-16 code units: what Android and iOS keyboards and
/// Skia's paragraph API use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Utf16Idx(pub usize);

/// A position counted in UTF-8 bytes: only for slicing a Rust `&str`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteIdx(pub usize);

/// Which side of a line wrap a caret sits on. The editor keeps it with the
/// selection; text layout uses it to draw the caret at the end of one line or
/// the start of the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Affinity {
    /// With the text before it: the end of the previous line.
    Upstream,
    /// With the text after it: the start of the next line.
    #[default]
    Downstream,
}

/// A caret (collapsed) or a selection. `anchor` stays put while the user
/// extends the selection; `focus` moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Selection {
    /// The end that stays put while the selection grows.
    pub anchor: CharIdx,
    /// The end that moves (the caret).
    pub focus: CharIdx,
    /// Which line the caret belongs to at a soft line break.
    pub affinity: Affinity,
}

impl Selection {
    /// A caret at `pos`.
    pub fn caret(pos: CharIdx) -> Self {
        Self {
            anchor: pos,
            focus: pos,
            affinity: Affinity::Downstream,
        }
    }

    /// A selection from `anchor` to `focus` (either order).
    pub fn new(anchor: CharIdx, focus: CharIdx) -> Self {
        Self {
            anchor,
            focus,
            affinity: Affinity::Downstream,
        }
    }

    /// Whether it is a caret: an empty selection.
    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.focus
    }

    /// The selection's first position.
    pub fn start(&self) -> CharIdx {
        self.anchor.min(self.focus)
    }

    /// The selection's position past its last char.
    pub fn end(&self) -> CharIdx {
        self.anchor.max(self.focus)
    }

    /// The selected range, start first.
    pub fn range(&self) -> Range<CharIdx> {
        self.start()..self.end()
    }
}

/// Unit conversions on a rope. Positions past the end clamp to the end.
pub(crate) fn char_to_utf16(text: &Rope, pos: CharIdx) -> Utf16Idx {
    Utf16Idx(text.char_to_utf16_cu(pos.0.min(text.len_chars())))
}

/// A position in the middle of a surrogate pair snaps to the start of that
/// character (logged in debug builds).
pub(crate) fn utf16_to_char(text: &Rope, pos: Utf16Idx) -> CharIdx {
    let pos = pos.0.min(text.len_utf16_cu());
    let char_idx = text.utf16_cu_to_char(pos);
    if cfg!(debug_assertions) && text.char_to_utf16_cu(char_idx) != pos {
        eprintln!(
            "morpho: UTF-16 position {pos} splits a surrogate pair; snapped to char {char_idx}"
        );
    }
    CharIdx(char_idx)
}

pub(crate) fn char_to_byte(text: &Rope, pos: CharIdx) -> ByteIdx {
    ByteIdx(text.char_to_byte(pos.0.min(text.len_chars())))
}

/// A byte position inside a character snaps to the start of that character.
pub(crate) fn byte_to_char(text: &Rope, pos: ByteIdx) -> CharIdx {
    CharIdx(text.byte_to_char(pos.0.min(text.len_bytes())))
}

/// The grapheme boundary before `pos` (or 0). `pos` may sit inside a cluster;
/// then the cluster's start is returned.
pub(crate) fn prev_grapheme(text: RopeSlice<'_>, pos: usize) -> usize {
    let pos = pos.min(text.len_chars());
    if pos == 0 {
        return 0;
    }
    let byte = text.char_to_byte(pos);
    let (mut chunk, mut chunk_byte, mut chunk_char, _) = text.chunk_at_byte(byte);
    let mut cursor = GraphemeCursor::new(byte, text.len_bytes(), true);
    loop {
        match cursor.prev_boundary(chunk, chunk_byte) {
            Ok(None) => return 0,
            Ok(Some(b)) => return chunk_char + chunk[..b - chunk_byte].chars().count(),
            Err(GraphemeIncomplete::PrevChunk) => {
                (chunk, chunk_byte, chunk_char, _) = text.chunk_at_byte(chunk_byte - 1);
            }
            Err(GraphemeIncomplete::PreContext(n)) => {
                let ctx = text.chunk_at_byte(n - 1).0;
                cursor.provide_context(ctx, n - ctx.len());
            }
            // Not produced by `prev_boundary`; fall back to one char.
            Err(_) => return pos - 1,
        }
    }
}

/// The grapheme boundary after `pos` (or the end).
pub(crate) fn next_grapheme(text: RopeSlice<'_>, pos: usize) -> usize {
    let len = text.len_chars();
    if pos >= len {
        return len;
    }
    let byte = text.char_to_byte(pos);
    let (mut chunk, mut chunk_byte, mut chunk_char, _) = text.chunk_at_byte(byte);
    let mut cursor = GraphemeCursor::new(byte, text.len_bytes(), true);
    loop {
        match cursor.next_boundary(chunk, chunk_byte) {
            Ok(None) => return len,
            Ok(Some(b)) => return chunk_char + chunk[..b - chunk_byte].chars().count(),
            Err(GraphemeIncomplete::NextChunk) => {
                chunk_byte += chunk.len();
                chunk_char += chunk.chars().count();
                (chunk, _, _, _) = text.chunk_at_byte(chunk_byte);
            }
            Err(GraphemeIncomplete::PreContext(n)) => {
                let ctx = text.chunk_at_byte(n - 1).0;
                cursor.provide_context(ctx, n - ctx.len());
            }
            Err(_) => return pos + 1,
        }
    }
}

/// Whether `pos` sits on a grapheme boundary.
pub(crate) fn is_grapheme_boundary(text: RopeSlice<'_>, pos: usize) -> bool {
    pos == 0 || pos >= text.len_chars() || next_grapheme(text, prev_grapheme(text, pos)) == pos
}
