//! Views that follow the finger themselves (`.on_touch(..)`): one takes a
//! touch as it goes down and keeps it until it lifts, so nothing scrolls,
//! presses or swipes meanwhile.

use std::rc::Rc;

use super::{App, TOUCH_SLOP};
use crate::view::{TouchCtl, TouchEvent, TouchPhase};
use crate::Size;

/// The touch a view has.
pub(super) struct ViewTouch {
    ctl: Rc<TouchCtl>,
    /// Where the finger went down and was last, in the window.
    start: (f32, f32),
    last: (f32, f32),
    dragged: bool,
}

impl App {
    /// A finger went down. True if a view takes it.
    pub(super) fn view_touch_down(&mut self, x: f32, y: f32) -> bool {
        // A missed release.
        self.view_touch_end(None);
        self.cx.touches.retain(|t| t.strong_count() > 0);
        let ctls: Vec<Rc<TouchCtl>> = self.cx.touches.iter().filter_map(|t| t.upgrade()).collect();
        let tree = &self.cx.tree;
        // A node's outermost one, as for taps.
        let taker = |id| {
            tree.segments(id).rev().find_map(|segment| {
                ctls.iter()
                    .find(|t| t.segment == segment)
                    .filter(|_| tree.segment_area(id, segment).contains(x, y))
            })
        };
        let hit = self.hit(x, y, |id| taker(id).is_some());
        let Some(ctl) = hit.and_then(taker).cloned() else {
            return false;
        };
        self.view_touch = Some(ViewTouch {
            ctl,
            start: (x, y),
            last: (x, y),
            dragged: false,
        });
        self.send_touch(TouchPhase::Down);
        true
    }

    /// The finger moved. True if a view has it.
    pub(super) fn view_touch_move(&mut self, x: f32, y: f32) -> bool {
        let Some(touch) = &mut self.view_touch else {
            return false;
        };
        touch.last = (x, y);
        touch.dragged |= (x - touch.start.0).hypot(y - touch.start.1) >= TOUCH_SLOP;
        self.send_touch(TouchPhase::Move);
        true
    }

    /// The finger lifted at `at`, or the system took it (`None`). True if a
    /// view had it.
    pub(super) fn view_touch_end(&mut self, at: Option<(f32, f32)>) -> bool {
        let Some(touch) = &mut self.view_touch else {
            return false;
        };
        if let Some(at) = at {
            touch.last = at;
        }
        self.send_touch(if at.is_some() {
            TouchPhase::Up
        } else {
            TouchPhase::Cancel
        });
        self.view_touch = None;
        true
    }

    fn send_touch(&self, phase: TouchPhase) {
        let Some(touch) = &self.view_touch else {
            return;
        };
        // The view may have gone while the finger was down.
        let Some(node) = self.cx.tree.segment_node(touch.ctl.segment) else {
            return;
        };
        let frame = self.cx.tree.segment_area(node, touch.ctl.segment);
        let local = |(x, y): (f32, f32)| (x - frame.x, y - frame.y);
        let event = TouchEvent {
            phase,
            position: local(touch.last),
            start: local(touch.start),
            size: Size::new(frame.width, frame.height),
            dragged: touch.dragged,
        };
        (touch.ctl.on_touch.borrow_mut())(event);
    }
}
