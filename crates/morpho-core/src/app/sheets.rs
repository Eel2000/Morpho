//! Sheets on the window: their detent heights, and the finger dragging
//! them between detents or down to close them (docs/app-basics.md §4).
//!
//! A sheet's position is its visible height. At or above its lowest detent
//! the sheet is that tall; below it, it keeps the lowest detent's height
//! and slides down, its layer's transition following the finger, so the
//! scrim fades and a release that closes it carries on from there.

use std::rc::Rc;

use super::{App, TOUCH_SLOP, VELOCITY_WINDOW};
use crate::env::{look, Look};
use crate::layer::{Curve, LayerId, Timing, Transition};
use crate::tree::Axis;
use crate::view::SheetCtl;

/// Released moving faster than this (points per second), the sheet goes to
/// the next detent in that direction (or closes) wherever it is.
const FLICK_SPEED: f32 = 800.0;

/// How much a drag past the end it cannot go moves the sheet.
const RESISTANCE: f32 = 0.2;

/// A finger dragging a sheet.
pub(super) struct SheetDrag {
    ctl: Rc<SheetCtl>,
    layer: LayerId,
    /// The visible height when the finger took the sheet, and where the
    /// finger went down (the sheet follows it from there, slop included).
    from: f32,
    finger: f32,
    /// The heights it rests at, lowest first (its content's height when
    /// it has no detents).
    heights: Vec<f32>,
    /// The visible height now.
    position: f32,
    /// (time, y), for the release speed.
    samples: Vec<(f64, f32)>,
}

impl App {
    /// The live sheets whose node is still in the tree.
    fn sheets(&self) -> Vec<Rc<SheetCtl>> {
        self.cx
            .sheets
            .iter()
            .filter_map(|s| s.upgrade())
            .filter(|s| self.cx.tree.contains(s.node))
            .collect()
    }

    /// The height a sheet has: the window inside the safe area, above the
    /// keyboard.
    fn sheet_room(&self) -> f32 {
        let insets = self.root_insets(false);
        (self.size.height - insets.top - insets.bottom).max(0.0)
    }

    /// Sets each sheet with detents to its height: where the finger holds
    /// it, where it is settling, or its resting detent. Before layout. True
    /// while one settles.
    pub(super) fn step_sheets(&mut self) -> bool {
        self.cx.sheets.retain(|s| s.strong_count() > 0);
        let now = (self.clock)();
        let room = self.sheet_room();
        let mut moving = false;
        for sheet in self.sheets() {
            if sheet.fits() {
                continue;
            }
            let heights = sheet.heights(room);
            let Some(&last) = heights.last() else {
                continue;
            };
            if sheet.resting.get() >= heights.len() {
                sheet.resting.set(heights.len() - 1);
            }
            let height = if sheet.dragging.get() {
                sheet.height.get().unwrap_or(last)
            } else if let Some(settle) = sheet.settle.get() {
                if settle.done(now) {
                    sheet.settle.set(None);
                } else {
                    moving = true;
                }
                settle.value(now)
            } else {
                heights[sheet.resting.get()]
            };
            self.set_sheet_height(&sheet, height);
        }
        moving
    }

    fn set_sheet_height(&mut self, sheet: &SheetCtl, height: f32) {
        sheet.height.set(Some(height));
        let modifiers = SheetCtl::modifiers(Some(height));
        if self.cx.tree.modifiers(sheet.node) != modifiers.as_slice() {
            self.cx.tree.set_modifiers(sheet.node, modifiers);
        }
    }

    /// The finger moved. A vertical drag that starts on the top layer's
    /// sheet moves the sheet, unless a scroll under the finger takes it: a
    /// downward drag goes to a scroll that is not at its top, an upward one
    /// to a scroll once the sheet is at its highest detent. True if the
    /// sheet has the finger.
    pub(super) fn sheet_drag_move(&mut self, x: f32, y: f32) -> bool {
        if self.sheet_drag.is_none() && !self.start_sheet_drag(x, y) {
            return false;
        }
        let now = (self.clock)();
        let Some(drag) = self.sheet_drag.as_mut() else {
            return false;
        };
        drag.samples.push((now, y));
        drag.samples.retain(|(t, _)| now - t <= VELOCITY_WINDOW);
        let lowest = drag.heights[0];
        let highest = *drag.heights.last().unwrap_or(&lowest);
        let mut position = drag.from + (drag.finger - y);
        if position > highest {
            position = highest + (position - highest) * RESISTANCE;
        }
        if position < lowest && !drag.ctl.interactive_dismiss.get() {
            position = lowest - (lowest - position) * RESISTANCE;
        }
        drag.position = position.max(0.0);
        let (ctl, layer, position) = (Rc::clone(&drag.ctl), drag.layer, drag.position);
        self.place_sheet(&ctl, layer, position, lowest);
        self.repaint();
        true
    }

    /// Shows the sheet `position` tall: that height at or above its lowest
    /// detent, else the lowest detent's height slid down.
    fn place_sheet(&mut self, sheet: &SheetCtl, layer: LayerId, position: f32, lowest: f32) {
        if !sheet.fits() {
            self.set_sheet_height(sheet, position.max(lowest));
        }
        let progress = if lowest > 0.0 {
            (position / lowest).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let now = (self.clock)();
        if let Some(entry) = self.cx.layers.iter_mut().find(|l| l.id == layer) {
            entry.transition = Some(Transition::new(progress, progress, now, Timing::INSTANT));
        }
    }

    /// Decides, when the finger first passes the slop, whether the sheet
    /// takes it. True if it did.
    fn start_sheet_drag(&mut self, x: f32, y: f32) -> bool {
        let Some(p) = &self.pointer else {
            return false;
        };
        if p.drag.is_some() || p.slid {
            return false;
        }
        let (dx, dy) = (x - p.start.0, y - p.start.1);
        if dx.hypot(dy) < TOUCH_SLOP || dy.abs() < dx.abs() {
            return false;
        }
        let Some(&(root, Some(layer))) = self.input_roots().first() else {
            return false;
        };
        let tree = &self.cx.tree;
        let start = p.start;
        let Some(sheet) = self.sheets().into_iter().find(|s| {
            tree.is_attached(s.node, root) && tree.frame(s.node).contains(start.0, start.1)
        }) else {
            return false;
        };
        let size = tree.size(sheet.node).height;
        let heights = if sheet.fits() {
            vec![size]
        } else {
            sheet.heights(self.sheet_room())
        };
        let Some(&highest) = heights.last() else {
            return false;
        };
        let progress = self
            .cx
            .layers
            .iter()
            .find(|l| l.id == layer)
            .and_then(|l| l.transition)
            .map_or(1.0, |t| t.value((self.clock)()));
        let from = sheet.height.get().unwrap_or(size) * progress;
        let scroll = p
            .scrolls
            .iter()
            .copied()
            .find(|&s| tree.scroll_axis(s) == Some(Axis::Vertical) && tree.max_scroll(s) > 0.0);
        let takes = match scroll {
            None => true,
            Some(s) if dy > 0.0 => tree.scroll_offset(s) <= 0.0,
            Some(_) => from < highest - 0.5,
        };
        if !takes {
            return false;
        }
        // The sheet has the finger: no tap, no scroll.
        self.pressed = None;
        self.ime.pressed = None;
        self.pending_press = None;
        self.release_press(false);
        if let Some(p) = &mut self.pointer {
            p.slid = true;
            p.drag = None;
        }
        sheet.dragging.set(true);
        sheet.settle.set(None);
        self.sheet_drag = Some(SheetDrag {
            ctl: sheet,
            layer,
            from,
            finger: start.1,
            heights,
            position: from,
            samples: Vec::new(),
        });
        true
    }

    /// The finger lifted. After a sheet drag: the sheet settles at a
    /// detent, or closes. True if it was a sheet drag.
    pub(super) fn sheet_drag_up(&mut self) -> bool {
        let Some(drag) = self.sheet_drag.take() else {
            return false;
        };
        // Positive: the finger was moving down.
        let speed = match (drag.samples.first(), drag.samples.last()) {
            (Some(a), Some(b)) if b.0 > a.0 => (b.1 - a.1) / (b.0 - a.0) as f32,
            _ => 0.0,
        };
        let at = drag.position;
        let heights = &drag.heights;
        let lowest = heights[0];
        let dismissable = drag.ctl.interactive_dismiss.get();
        let target = if speed > FLICK_SPEED {
            heights.iter().rposition(|&h| h < at - 1.0)
        } else if speed < -FLICK_SPEED {
            heights
                .iter()
                .position(|&h| h > at + 1.0)
                .or(Some(heights.len() - 1))
        } else if at < lowest * 0.5 {
            None
        } else {
            heights
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 - at).abs().total_cmp(&(b.1 - at).abs()))
                .map(|(i, _)| i)
        };
        match target {
            None if dismissable => {
                drag.ctl.dragging.set(false);
                self.dismiss_layer(drag.layer);
            }
            target => self.settle_sheet(&drag, target.unwrap_or(0)),
        }
        self.pointer = None;
        self.pressed = None;
        self.ime.pressed = None;
        self.release_press(false);
        self.repaint();
        true
    }

    /// Moves a released sheet to detent `index`, from where the finger left
    /// it.
    fn settle_sheet(&mut self, drag: &SheetDrag, index: usize) {
        let sheet = &drag.ctl;
        sheet.dragging.set(false);
        let now = (self.clock)();
        let timing = match look() {
            Look::Material => Timing::new(0.3, Curve::EMPHASIZED_DECELERATE),
            Look::Cupertino => Timing::new(0.35, Curve::IOS_EASE_OUT),
        };
        if !sheet.fits() {
            let lowest = drag.heights[0];
            let target = drag.heights[index];
            let from = drag.position.max(lowest);
            sheet.resting.set(index);
            let span = (drag.heights.last().copied().unwrap_or(target) - lowest).max(1.0);
            let share = ((target - from).abs() / span).clamp(0.3, 1.0) as f64;
            sheet.settle.set(Some(Transition::new(
                from,
                target,
                now,
                Timing::new(timing.duration * share, timing.curve),
            )));
        }
        // Slid down past the lowest detent: back up.
        if let Some(entry) = self.cx.layers.iter_mut().find(|l| l.id == drag.layer) {
            if let Some(t) = &mut entry.transition {
                if t.value(now) < 1.0 {
                    t.retarget(now, 1.0, timing);
                }
            }
        }
    }

    /// The system took the pointer, or a new touch began: a dragged sheet
    /// settles where it rests.
    pub(super) fn sheet_drag_cancel(&mut self) {
        if let Some(drag) = self.sheet_drag.take() {
            let resting = drag.ctl.resting.get().min(drag.heights.len() - 1);
            self.settle_sheet(&drag, resting);
            self.repaint();
        }
    }
}
