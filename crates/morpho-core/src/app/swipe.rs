//! List rows dragged to the left to reveal their swipe actions
//! (docs/app-basics.md §6).
//!
//! A drag on a row becomes a swipe once it is past the touch slop and more
//! horizontal than vertical; a vertical one scrolls as before. One row is
//! open at a time: a touch anywhere but on its actions closes it, and that
//! touch taps nothing.

use std::rc::Rc;

use super::{App, TOUCH_SLOP, VELOCITY_WINDOW};
use crate::env::Look;
use crate::layer::{Curve, Timing, Transition};
use crate::view::SwipeCtl;

/// Dragged past this share of the row's width, a release runs the first
/// action (when the row has a full swipe).
const FULL_SWIPE: f32 = 0.6;
/// Released faster than this (points per second), the row opens or closes
/// in the direction it moved, wherever it is.
const FLICK_SPEED: f32 = 600.0;
/// How much a drag past the actions moves a row without a full swipe.
const RESISTANCE: f32 = 0.25;

/// A finger moving a row.
pub(super) struct SwipeDrag {
    row: Rc<SwipeCtl>,
    /// The offset when the finger took the row, and where the finger was.
    from: f32,
    finger: f32,
    /// (time, x), for the release speed.
    samples: Vec<(f64, f32)>,
}

/// What the pointer that is down may do to rows.
#[derive(Default)]
pub(super) struct SwipeTouch {
    /// The row under the finger when it went down.
    candidate: Option<Rc<SwipeCtl>>,
    /// The finger moved past the slop and the swipe-or-scroll choice is
    /// made.
    decided: bool,
    pub(super) drag: Option<SwipeDrag>,
}

fn timing(look: Look) -> Timing {
    match look {
        Look::Material => Timing {
            duration: 0.25,
            curve: Curve::STANDARD,
        },
        Look::Cupertino => Timing {
            duration: 0.3,
            curve: Curve::IOS_EASE_OUT,
        },
    }
}

impl App {
    /// The live rows with actions whose node is still in the tree.
    fn swipe_rows(&self) -> Vec<Rc<SwipeCtl>> {
        self.cx
            .swipes
            .iter()
            .filter_map(|s| s.upgrade())
            .filter(|s| s.enabled.get() && self.cx.tree.contains(s.node))
            .collect()
    }

    fn actions_width(&self, row: &SwipeCtl) -> f32 {
        self.cx.tree.frame(row.actions.get()).width
    }

    /// A finger went down. An open row closes unless the touch is on its
    /// actions; true if one closed, so the touch taps nothing.
    pub(super) fn swipe_down(&mut self, x: f32, y: f32) -> bool {
        let rows = self.swipe_rows();
        let hit = self.hit(x, y, |id| rows.iter().any(|r| r.node == id));
        self.swipe = SwipeTouch {
            candidate: rows.iter().find(|r| Some(r.node) == hit).cloned(),
            decided: false,
            drag: None,
        };
        let mut closed = false;
        for row in rows {
            if !self.is_open(&row) {
                continue;
            }
            let actions = row.actions.get();
            if self.cx.tree.is_shown(actions) && self.cx.tree.frame(actions).contains(x, y) {
                continue;
            }
            self.settle_swipe(&row, 0.0);
            closed = true;
        }
        closed
    }

    /// Open, or heading to open.
    fn is_open(&self, row: &SwipeCtl) -> bool {
        match row.settle.get() {
            Some(t) => t.target() != 0.0,
            None => row.offset.get() != 0.0,
        }
    }

    /// The finger moved. True if a row has it.
    pub(super) fn swipe_move(&mut self, x: f32, y: f32) -> bool {
        if self.swipe.drag.is_none() && !self.start_swipe(x, y) {
            return false;
        }
        let now = (self.clock)();
        let Some(drag) = self.swipe.drag.as_mut() else {
            return false;
        };
        drag.samples.push((now, x));
        drag.samples.retain(|(t, _)| now - t <= VELOCITY_WINDOW);
        let row = Rc::clone(&drag.row);
        let mut offset = drag.from + (x - drag.finger);
        let width = self.cx.tree.frame(row.node).width;
        let actions = self.actions_width(&row);
        // Only trailing actions: the row does not move right of its place.
        offset = offset.min(0.0);
        if row.full_swipe.borrow().is_some() {
            offset = offset.max(-width);
        } else if offset < -actions {
            offset = -actions + (offset + actions) * RESISTANCE;
        }
        row.offset.set(offset);
        self.apply_swipe(&row);
        self.repaint();
        true
    }

    /// Past the slop, a clearly horizontal drag on a row takes it; anything
    /// else closes the open row and leaves the finger to scrolls.
    fn start_swipe(&mut self, x: f32, y: f32) -> bool {
        if self.swipe.decided {
            return false;
        }
        let Some(p) = &self.pointer else {
            return false;
        };
        if p.drag.is_some() {
            return false;
        }
        let (dx, dy) = (x - p.start.0, y - p.start.1);
        if dx.hypot(dy) < TOUCH_SLOP {
            return false;
        }
        self.swipe.decided = true;
        let candidate = self.swipe.candidate.take();
        let Some(row) = candidate.filter(|_| dx.abs() > dy.abs()) else {
            self.close_swipes();
            return false;
        };
        for other in self.swipe_rows() {
            if other.node != row.node && self.is_open(&other) {
                self.settle_swipe(&other, 0.0);
            }
        }
        let now = (self.clock)();
        let from = row.settle.take().map_or(row.offset.get(), |t| t.value(now));
        row.offset.set(from);
        if let Some(p) = &mut self.pointer {
            p.slid = true;
        }
        // A swipe is not a press: a waiting press never shows and a shown
        // ripple fades.
        self.pressed = None;
        self.ime.pressed = None;
        self.pending_press = None;
        for r in self.ripples.iter_mut().filter(|r| r.released.is_none()) {
            r.released = Some(now);
        }
        self.swipe.drag = Some(SwipeDrag {
            row,
            from,
            finger: x,
            samples: Vec::new(),
        });
        true
    }

    /// The finger lifted. True if it was moving a row: the row opens,
    /// closes, or runs its first action after a full swipe.
    pub(super) fn swipe_up(&mut self) -> bool {
        self.swipe.candidate = None;
        let Some(drag) = self.swipe.drag.take() else {
            return false;
        };
        let row = drag.row;
        let velocity = match (drag.samples.first(), drag.samples.last()) {
            (Some(a), Some(b)) if b.0 > a.0 => (b.1 - a.1) / (b.0 - a.0) as f32,
            _ => 0.0,
        };
        let offset = row.offset.get();
        let width = self.cx.tree.frame(row.node).width;
        let actions = self.actions_width(&row);
        let full = row.full_swipe.borrow().clone();
        match full {
            Some(run) if offset < -width * FULL_SWIPE => {
                // The row leaves, then comes back unless the action removed
                // it.
                self.settle_swipe(&row, -width);
                row.then_close.set(true);
                (run.borrow_mut())();
            }
            _ if velocity < -FLICK_SPEED || (offset < -actions / 2.0 && velocity < FLICK_SPEED) => {
                self.settle_swipe(&row, -actions);
            }
            _ => self.settle_swipe(&row, 0.0),
        }
        true
    }

    /// The system took the pointer: a moving row closes.
    pub(super) fn swipe_cancel(&mut self) {
        self.swipe.candidate = None;
        if let Some(drag) = self.swipe.drag.take() {
            self.settle_swipe(&drag.row, 0.0);
        }
    }

    /// Every open row closes (a tap ran an action, or a scroll started).
    pub(super) fn close_swipes(&mut self) {
        for row in self.swipe_rows() {
            if self.is_open(&row) {
                self.settle_swipe(&row, 0.0);
            }
        }
    }

    fn settle_swipe(&mut self, row: &SwipeCtl, to: f32) {
        let now = (self.clock)();
        let from = row.settle.get().map_or(row.offset.get(), |t| t.value(now));
        let look = crate::env::look();
        row.settle
            .set(Some(Transition::new(from, to, now, timing(look))));
        self.repaint();
    }

    /// Moves settling rows and places every moved row's content and
    /// actions. After layout, which gives the actions' width. True while
    /// one moves.
    pub(super) fn step_swipes(&mut self) -> bool {
        self.cx.swipes.retain(|s| s.strong_count() > 0);
        let now = (self.clock)();
        let mut moving = false;
        for row in self.swipe_rows() {
            if let Some(settle) = row.settle.get() {
                row.offset.set(settle.value(now));
                if settle.done(now) {
                    row.settle.set(None);
                    if row.then_close.take() {
                        self.settle_swipe(&row, 0.0);
                        moving = true;
                    }
                } else {
                    moving = true;
                }
            }
            self.apply_swipe(&row);
        }
        moving
    }

    /// The content slides by the offset; the actions show only while it is
    /// moved, their leading edge following the content's trailing edge.
    fn apply_swipe(&mut self, row: &SwipeCtl) {
        let offset = row.offset.get();
        let width = self.actions_width(row);
        let tree = &mut self.cx.tree;
        tree.set_translation(row.content, (offset, 0.0));
        let actions = row.actions.get();
        tree.set_hidden(actions, offset == 0.0);
        tree.set_translation(actions, ((offset + width).max(0.0), 0.0));
    }
}
