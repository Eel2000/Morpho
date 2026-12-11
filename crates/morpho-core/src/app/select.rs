//! Selecting text by touch (text-ime.md §10): long press, dragging after
//! it, and the selection handles at the ends of a selection.

use std::ops::Range;
use std::rc::Rc;

use super::App;
use crate::edit::{ChangeOrigin, CharIdx, Command, Selection};
use crate::tree::NodeId;
use crate::view::Field;
use crate::{DisplayList, DrawCmd, Rect};

/// How long a finger rests before a press becomes a long press, seconds
/// (iOS's `UILongPressGestureRecognizer` default; Android's is 0.4 to 0.5).
pub(super) const LONG_PRESS: f64 = 0.5;
/// Material's text selection handle: a 22 dp drop.
const DROP_RADIUS: f32 = 11.0;
/// Radius of the knob on an iOS selection handle.
const KNOB_RADIUS: f32 = 5.0;
const BAR_WIDTH: f32 = 2.0;
/// How far from a handle a finger still grabs it (half of a 44-48 point
/// touch target).
const HANDLE_REACH: f32 = 22.0;

/// Which platform's text gestures a field follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextGestures {
    /// A tap puts the caret where it lands; a long press selects the word
    /// and dragging extends it word by word. Drop-shaped handles below the
    /// text.
    #[default]
    Android,
    /// A tap puts the caret at the nearer edge of the word; a long press
    /// moves the caret with the finger. Bar handles with a knob.
    Ios,
}

/// A finger on a field, past a plain tap.
pub(super) enum FieldTouch {
    /// Down on a field, waiting out the long press.
    Pending {
        node: NodeId,
        at: (f32, f32),
        since: f64,
    },
    /// A long press fired. On Android the selection grows from `word`; on
    /// iOS the caret follows the finger, which is at `at`.
    LongPress {
        node: NodeId,
        word: Range<CharIdx>,
        at: (f32, f32),
    },
    /// Dragging the handle at one end; `other` end stays. `grab` is the
    /// finger's offset from the point in the text the handle marks, and
    /// `at` that point.
    Handle {
        other: CharIdx,
        grab: (f32, f32),
        at: (f32, f32),
    },
}

/// A selection end as drawn: the caret rectangle at it, in window
/// coordinates.
struct End {
    caret: Rect,
}

impl App {
    /// The pointer went down at (x, y). True if it grabbed a selection
    /// handle; otherwise a press on a field starts waiting for a long press.
    pub(super) fn touch_field(&mut self, x: f32, y: f32) -> bool {
        self.ime.touch = None;
        if let Some((grabbed, other)) = self.handle_at(x, y) {
            let tip = (
                grabbed.caret.x,
                grabbed.caret.y + grabbed.caret.height / 2.0,
            );
            self.ime.touch = Some(FieldTouch::Handle {
                other,
                grab: (x - tip.0, y - tip.1),
                at: tip,
            });
            // The magnifier shows from the grab.
            self.repaint();
            return true;
        }
        if let Some(node) = self.ime.pressed {
            self.ime.touch = Some(FieldTouch::Pending {
                node,
                at: (x, y),
                since: (self.clock)(),
            });
            // A frame, so the host sets its timer from `wake_in`.
            self.repaint();
        }
        false
    }

    /// The pointer moved. True if a long press or a handle drag took it
    /// (no scrolling then).
    pub(super) fn drag_field(&mut self, x: f32, y: f32) -> bool {
        self.fire_long_press();
        match &mut self.ime.touch {
            None => false,
            Some(FieldTouch::Pending { at, .. }) => {
                if (x - at.0).hypot(y - at.1) >= super::TOUCH_SLOP {
                    self.ime.touch = None;
                }
                false
            }
            Some(FieldTouch::LongPress { node, word, at }) => {
                *at = (x, y);
                let (node, word) = (*node, word.clone());
                if let Some(field) = self.cx.fields.get(&node).cloned() {
                    let pos = self.text_position(&field, x, y);
                    let selection = match self.ime.gestures {
                        super::TextGestures::Ios => Selection::caret(pos),
                        super::TextGestures::Android => extend_by_word(&field, &word, pos),
                    };
                    self.select(&field, selection);
                }
                // The magnifier follows the finger even when the
                // selection stays.
                self.repaint();
                true
            }
            Some(FieldTouch::Handle { other, grab, at }) => {
                *at = (x - grab.0, y - grab.1);
                let (other, grab) = (*other, *grab);
                if let Some(field) = self.ime.focus.clone() {
                    let pos = self.text_position(&field, x - grab.0, y - grab.1);
                    // A handle never closes the selection.
                    if pos != other {
                        self.select(&field, Selection::new(other, pos));
                    }
                }
                self.repaint();
                true
            }
        }
    }

    /// The pointer went up or was cancelled. True if a long press or handle
    /// drag ends here, so the release is not a tap.
    pub(super) fn release_field(&mut self) -> bool {
        self.fire_long_press();
        match self.ime.touch.take() {
            None | Some(FieldTouch::Pending { .. }) => false,
            Some(_) => {
                self.restart_blink();
                self.show_menu();
                self.repaint();
                true
            }
        }
    }

    /// When the waiting long press fires, app clock seconds.
    pub(super) fn long_press_at(&self) -> Option<f64> {
        match self.ime.touch {
            Some(FieldTouch::Pending { since, .. }) => Some(since + LONG_PRESS),
            _ => None,
        }
    }

    /// Turns a press held long enough into a long press: Android selects
    /// the word under it, iOS moves the caret there. Before paint.
    pub(super) fn fire_long_press(&mut self) {
        let Some(FieldTouch::Pending { node, at, since }) = self.ime.touch else {
            return;
        };
        if (self.clock)() - since < LONG_PRESS {
            return;
        }
        self.ime.touch = None;
        let Some(field) = self.cx.fields.get(&node).cloned() else {
            return;
        };
        if !self.cx.tree.contains(node) {
            return;
        }
        // The finger is no longer a tap on anything.
        self.pressed = None;
        self.ime.pressed = None;
        self.ime.last_tap = None;
        self.release_press(false);
        self.focus(&field);
        let pos = self.text_position(&field, at.0, at.1);
        let word = match self.ime.gestures {
            super::TextGestures::Ios => {
                self.select(&field, Selection::caret(pos));
                pos..pos
            }
            super::TextGestures::Android => {
                if field.select_word(pos).changed {
                    self.field_changed(&field);
                }
                self.ime.handles = true;
                let s = field.editor.borrow().selection();
                s.start()..s.end()
            }
        };
        self.ime.touch = Some(FieldTouch::LongPress { node, word, at });
    }

    /// Draws the focused field's selection handles over everything else.
    pub(super) fn paint_handles(&mut self, list: &mut DisplayList) {
        if !self.ime.handles {
            return;
        }
        let Some([start, end]) = self.handle_ends() else {
            self.ime.handles = false;
            return;
        };
        let color = crate::theme::app_colors().primary;
        for (end, is_start) in [(start, true), (end, false)] {
            let Some(end) = end else { continue };
            let c = end.caret;
            match self.ime.gestures {
                super::TextGestures::Android => {
                    // A circle with the corner at the text squared off.
                    let r = DROP_RADIUS;
                    let cx = if is_start { c.x - r } else { c.x + r };
                    let bottom = c.y + c.height;
                    list.push(DrawCmd::FillCircle {
                        x: cx,
                        y: bottom + r,
                        radius: r,
                        color,
                    });
                    let corner_x = if is_start { c.x - r } else { c.x };
                    list.push(DrawCmd::FillRect {
                        rect: Rect::new(corner_x, bottom, r, r),
                        color,
                    });
                }
                super::TextGestures::Ios => {
                    list.push(DrawCmd::FillRect {
                        rect: Rect::new(c.x - BAR_WIDTH / 2.0, c.y, BAR_WIDTH, c.height),
                        color,
                    });
                    let y = if is_start {
                        c.y - KNOB_RADIUS + 1.0
                    } else {
                        c.y + c.height + KNOB_RADIUS - 1.0
                    };
                    list.push(DrawCmd::FillCircle {
                        x: c.x,
                        y,
                        radius: KNOB_RADIUS,
                        color,
                    });
                }
            }
        }
    }

    /// The handle under (x, y), with the selection's other end.
    fn handle_at(&self, x: f32, y: f32) -> Option<(End, CharIdx)> {
        if !self.ime.handles {
            return None;
        }
        let [start, end] = self.handle_ends()?;
        let selection = self.ime.focus.as_ref()?.editor.borrow().selection();
        let (first, last) = (selection.start(), selection.end());
        let mut best: Option<(f32, End, CharIdx)> = None;
        for (end, is_start, other) in [(start, true, last), (end, false, first)] {
            let Some(end) = end else { continue };
            let center = self.handle_center(&end, is_start);
            let d = (x - center.0).hypot(y - center.1);
            if d <= HANDLE_REACH && best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, end, other));
            }
        }
        best.map(|(_, end, other)| (end, other))
    }

    /// Where a finger aims to grab a handle.
    fn handle_center(&self, end: &End, is_start: bool) -> (f32, f32) {
        let c = &end.caret;
        match self.ime.gestures {
            super::TextGestures::Android => {
                let dx = if is_start { -DROP_RADIUS } else { DROP_RADIUS };
                (c.x + dx, c.y + c.height + DROP_RADIUS)
            }
            super::TextGestures::Ios => {
                // The bar's middle, nudged towards the knob.
                let dy = if is_start { -KNOB_RADIUS } else { KNOB_RADIUS };
                (c.x, c.y + c.height / 2.0 + dy)
            }
        }
    }

    /// The focused field's selection ends, start first, while it has a
    /// selection. An end scrolled out of the field is `None`.
    fn handle_ends(&self) -> Option<[Option<End>; 2]> {
        let field = self.ime.focus.as_ref()?;
        let node = field.node.get();
        if !self.cx.tree.contains(node) {
            return None;
        }
        let selection = field.editor.borrow().selection();
        if selection.is_collapsed() {
            return None;
        }
        let content = self.cx.tree.content_box(node);
        let end = |pos: CharIdx| {
            let r = field.caret_rect(content, pos);
            let caret = Rect::new(content.x + r.x, content.y + r.y, r.width, r.height);
            let shown = caret.x >= content.x - 1.0 && caret.x <= content.x + content.width + 1.0;
            shown.then_some(End { caret })
        };
        Some([end(selection.start()), end(selection.end())])
    }

    /// The caret position in `field` nearest to a window point.
    pub(super) fn text_position(&self, field: &Rc<Field>, x: f32, y: f32) -> CharIdx {
        let content = self.cx.tree.content_box(field.node.get());
        field.position_at(content, x - content.x, y - content.y)
    }

    fn select(&mut self, field: &Rc<Field>, selection: Selection) {
        if field
            .apply(Command::SetSelection(selection), ChangeOrigin::Gesture)
            .changed
        {
            self.field_changed(field);
        }
    }
}

/// The selection from a long-pressed `word` out to the word at `pos`, whole
/// words, anchored at the side of `word` away from the finger.
fn extend_by_word(field: &Field, word: &Range<CharIdx>, pos: CharIdx) -> Selection {
    if field.is_secure() {
        return Selection::new(word.start, word.end);
    }
    let editor = field.editor.borrow();
    let at = editor.word_at(pos);
    // A gap between words (spaces, punctuation) is not a word: the selection
    // stops at the edge of the word before it, as Android's does.
    let gap = !editor.slice(at.clone()).chars().any(char::is_alphanumeric);
    if at.start < word.start {
        Selection::new(word.end, if gap { at.end } else { at.start })
    } else {
        let end = if gap { at.start } else { at.end };
        Selection::new(word.start, end.max(word.end))
    }
}
