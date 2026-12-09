//! Keyboard moves that need the field's layout (text-ime.md §10): to the
//! start or end of a soft-wrapped line, and up or down a line keeping the
//! caret's x.

use std::rc::Rc;

use super::App;
use crate::edit::{CharIdx, Direction, MoveUnit, Selection};
use crate::view::Field;
use crate::Rect;

impl App {
    /// The UTF-16 offset `rows` lines above (negative) or below `pos` in
    /// the focused field, keeping its x (iOS `positionFromPosition:
    /// inDirection:offset:` for up and down).
    pub fn ime_position_by_rows(&self, session: u64, pos: usize, rows: isize) -> Option<usize> {
        if self.ime_session() != Some(session) {
            return None;
        }
        let field = self.ime.focus.as_ref()?;
        let mut at = field.editor.borrow().from_utf16(crate::edit::Utf16Idx(pos));
        let x = self.caret_in(field, at)?.x;
        let direction = if rows < 0 {
            Direction::Backward
        } else {
            Direction::Forward
        };
        for _ in 0..rows.unsigned_abs() {
            at = self.row_target(field, at, direction, x)?;
        }
        Some(field.editor.borrow().to_utf16(at).0)
    }

    /// A `Line` or `Row` move of the focused field, resolved against its
    /// layout; `None` for other moves (or no layout), which the editor
    /// makes itself.
    pub(super) fn layout_move(
        &mut self,
        unit: MoveUnit,
        direction: Direction,
        extend: bool,
    ) -> Option<Selection> {
        let field = self.ime.focus.clone()?;
        let selection = field.editor.borrow().selection();
        let from = if extend || selection.is_collapsed() {
            selection.focus
        } else if direction == Direction::Backward {
            selection.start()
        } else {
            selection.end()
        };
        let target = match unit {
            MoveUnit::Line => self.line_edge(&field, from, direction)?,
            MoveUnit::Row => {
                // Repeated moves keep the x they started from, across
                // shorter lines.
                let x = match self.ime.goal_x {
                    Some((pos, x)) if pos == from => x,
                    _ => self.caret_in(&field, from)?.x,
                };
                let target = self.row_target(&field, from, direction, x)?;
                self.ime.goal_x = Some((target, x));
                target
            }
            _ => return None,
        };
        Some(if extend {
            Selection::new(selection.anchor, target)
        } else {
            Selection::caret(target)
        })
    }

    /// The caret at `pos`, relative to the field's content box.
    fn caret_in(&self, field: &Rc<Field>, pos: CharIdx) -> Option<Rect> {
        let node = field.node.get();
        if !self.cx.tree.contains(node) {
            return None;
        }
        let content = self.cx.tree.content_box(node);
        Some(field.caret_rect(content, pos))
    }

    fn position_in(&self, field: &Rc<Field>, x: f32, y: f32) -> CharIdx {
        let content = self.cx.tree.content_box(field.node.get());
        field.position_at(content, x, y)
    }

    /// The start or end of the laid-out line holding `pos`.
    fn line_edge(&self, field: &Rc<Field>, pos: CharIdx, direction: Direction) -> Option<CharIdx> {
        let r = self.caret_in(field, pos)?;
        let y = r.y + r.height / 2.0;
        if direction == Direction::Backward {
            return Some(self.position_in(field, -1.0e6, y));
        }
        let end = self.position_in(field, 1.0e6, y);
        // At a soft wrap the line's end is also the next line's start,
        // where the caret would show: stay before the wrap instead.
        if self.caret_in(field, end)?.y > r.y + r.height / 2.0 {
            let before = field.editor.borrow().prev_grapheme(end);
            return Some(before.max(pos));
        }
        Some(end)
    }

    /// One laid-out line up or down from `pos`, at `x`; the start or end
    /// of the text from the first or last line.
    fn row_target(
        &self,
        field: &Rc<Field>,
        pos: CharIdx,
        direction: Direction,
        x: f32,
    ) -> Option<CharIdx> {
        let r = self.caret_in(field, pos)?;
        let y = match direction {
            Direction::Backward => r.y - r.height / 2.0,
            Direction::Forward => r.y + r.height * 1.5,
        };
        let target = self.position_in(field, x, y);
        let moved = (self.caret_in(field, target)?.y - r.y).abs() >= r.height / 2.0;
        Some(match (moved, direction) {
            (true, _) => target,
            (false, Direction::Backward) => CharIdx(0),
            (false, Direction::Forward) => CharIdx(field.editor.borrow().len_chars()),
        })
    }
}
