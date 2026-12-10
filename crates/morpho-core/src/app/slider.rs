//! Sliders moved by a finger (docs/app-basics.md §11).
//!
//! A drag on a slider becomes the slider's once it is past the touch slop
//! and more horizontal than vertical; a vertical one scrolls as before. In
//! the Material look a tap moves the thumb to the finger and a drag keeps it
//! there; in the Cupertino look, as with `UISlider`, a tap does nothing and
//! a drag moves the thumb by as much as the finger moved.

use std::rc::Rc;

use super::{App, TOUCH_SLOP};
use crate::env::{look, Look};
use crate::view::{slider_thumb, SliderCtl};

/// A finger moving a slider.
pub(super) struct SliderDrag {
    ctl: Rc<SliderCtl>,
    /// Where the thumb was, and the finger's x, when it went down.
    from: f32,
    finger: f32,
}

/// What the pointer that is down may do to a slider.
#[derive(Default)]
pub(super) struct SliderTouch {
    /// The slider under the finger when it went down.
    candidate: Option<Rc<SliderCtl>>,
    /// The finger moved past the slop and the slide-or-scroll choice is
    /// made.
    decided: bool,
    drag: Option<SliderDrag>,
}

impl App {
    /// A finger went down. True if it is on a slider.
    pub(super) fn slider_down(&mut self, x: f32, y: f32) -> bool {
        self.cx.sliders.retain(|s| s.strong_count() > 0);
        let tree = &self.cx.tree;
        let sliders: Vec<Rc<SliderCtl>> = self
            .cx
            .sliders
            .iter()
            .filter_map(|s| s.upgrade())
            .filter(|s| tree.contains(s.node.get()))
            .collect();
        let hit = self.hit(x, y, |id| sliders.iter().any(|s| s.node.get() == id));
        let candidate = sliders.into_iter().find(|s| Some(s.node.get()) == hit);
        let found = candidate.is_some();
        self.slider = SliderTouch {
            candidate,
            decided: false,
            drag: None,
        };
        found
    }

    /// The length the thumb's centre travels, and where it starts.
    fn slider_travel(&self, ctl: &SliderCtl) -> (f32, f32) {
        let frame = self.cx.tree.frame(ctl.node.get());
        let thumb = slider_thumb(look());
        ((frame.width - thumb).max(1.0), frame.x + thumb / 2.0)
    }

    /// The finger moved. True if a slider has it.
    pub(super) fn slider_move(&mut self, x: f32, y: f32) -> bool {
        if self.slider.drag.is_none() && !self.start_slide(x, y) {
            return false;
        }
        let Some(drag) = &self.slider.drag else {
            return false;
        };
        let (travel, start) = self.slider_travel(&drag.ctl);
        let fraction = match look() {
            Look::Material => (x - start) / travel,
            Look::Cupertino => drag.from + (x - drag.finger) / travel,
        };
        drag.ctl.set_fraction(fraction);
        true
    }

    /// Past the slop, a clearly horizontal drag that began on a slider takes
    /// it; anything else leaves the finger to scrolls and rows.
    fn start_slide(&mut self, x: f32, y: f32) -> bool {
        if self.slider.decided || self.slider.candidate.is_none() {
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
        let finger = p.start.0;
        self.slider.decided = true;
        let candidate = self.slider.candidate.take();
        let Some(ctl) = candidate.filter(|_| dx.abs() > dy.abs()) else {
            return false;
        };
        if let Some(p) = &mut self.pointer {
            p.slid = true;
        }
        // A slide is not a press: a waiting press never shows and a shown
        // ripple fades.
        let now = (self.clock)();
        self.pressed = None;
        self.ime.pressed = None;
        self.pending_press = None;
        for r in self.ripples.iter_mut().filter(|r| r.released.is_none()) {
            r.released = Some(now);
        }
        ctl.editing(true);
        self.slider.drag = Some(SliderDrag {
            from: ctl.fraction(),
            finger,
            ctl,
        });
        true
    }

    /// The finger lifted. True if it moved a slider, or tapped one in the
    /// Material look (the thumb goes where the finger was).
    pub(super) fn slider_up(&mut self, x: f32, y: f32) -> bool {
        let candidate = self.slider.candidate.take();
        if let Some(drag) = self.slider.drag.take() {
            drag.ctl.editing(false);
            return true;
        }
        let Some(ctl) = candidate else {
            return false;
        };
        let slid = self.pointer.as_ref().is_some_and(|p| p.slid);
        let node = ctl.node.get();
        if slid || look() != Look::Material || self.hit(x, y, |id| id == node).is_none() {
            return false;
        }
        let (travel, start) = self.slider_travel(&ctl);
        ctl.editing(true);
        ctl.set_fraction((x - start) / travel);
        ctl.editing(false);
        true
    }

    /// The system took the pointer: the thumb stays where it is.
    pub(super) fn slider_cancel(&mut self) {
        if let Some(drag) = std::mem::take(&mut self.slider).drag {
            drag.ctl.editing(false);
        }
    }
}
