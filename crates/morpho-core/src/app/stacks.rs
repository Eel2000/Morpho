//! Navigation stacks on the window: their transitions, back, and the iOS
//! edge swipe (docs/app-basics.md §3.4, §5).

use std::rc::Rc;

use super::{App, TOUCH_SLOP, VELOCITY_WINDOW};
use crate::env::{look, Look};
use crate::tree::NodeId;
use crate::view::{NavHost, EDGE_SWIPE_WIDTH};

/// Released moving right faster than this (points per second), the edge
/// swipe pops even if the screen is less than half off.
const SWIPE_POP_SPEED: f32 = 500.0;

/// A finger that went down at the left edge over a stack that can pop.
pub(super) struct EdgeSwipe {
    host: Rc<dyn NavHost>,
    start: (f32, f32),
    /// It moved right past the slop: the finger drags the screen.
    active: bool,
    width: f32,
    /// (time, x), for the release speed.
    samples: Vec<(f64, f32)>,
}

impl App {
    /// The live stacks whose node is still in the tree.
    fn stacks(&self) -> Vec<Rc<dyn NavHost>> {
        self.cx
            .navs
            .iter()
            .filter_map(|n| n.upgrade())
            .filter(|h| self.cx.tree.contains(h.node()))
            .collect()
    }

    /// Steps every stack's transition. Before layout: a page whose exit
    /// ended is removed. True while one moves.
    pub(super) fn step_navs(&mut self) -> bool {
        self.cx.navs.retain(|n| n.strong_count() > 0);
        let now = (self.clock)();
        let mut moving = false;
        for host in self.stacks() {
            moving |= host.step(now, &mut self.cx);
        }
        moving
    }

    fn ancestors(&self, node: NodeId) -> usize {
        let mut n = 0;
        let mut at = self.cx.tree.parent(node);
        while let Some(p) = at {
            n += 1;
            at = self.cx.tree.parent(p);
        }
        n
    }

    /// The innermost shown stack inside `root` that `accept` takes.
    fn stack_in(
        &self,
        root: NodeId,
        accept: impl Fn(&Rc<dyn NavHost>) -> bool,
    ) -> Option<Rc<dyn NavHost>> {
        self.stacks()
            .into_iter()
            .filter(|h| {
                let node = h.node();
                self.cx.tree.is_attached(node, root) && self.cx.tree.is_shown(node) && accept(h)
            })
            .max_by_key(|h| self.ancestors(h.node()))
    }

    /// The stack back pops in `root`: the innermost shown one with a
    /// screen pushed.
    pub(super) fn back_stack(&self, root: NodeId) -> Option<Rc<dyn NavHost>> {
        self.stack_in(root, |h| h.depth() > 0)
    }

    /// A finger went down: on iOS, at the left edge over a stack that can
    /// pop, it may become the edge swipe.
    pub(super) fn edge_swipe_down(&mut self, x: f32, y: f32) {
        self.edge = None;
        if look() != Look::Cupertino || x > EDGE_SWIPE_WIDTH {
            return;
        }
        let Some(&(root, _)) = self.input_roots().first() else {
            return;
        };
        let tree = &self.cx.tree;
        let host = self.stack_in(root, |h| {
            h.depth() > 0 && !h.moving() && tree.frame(h.node()).contains(x, y)
        });
        if let Some(host) = host {
            let width = tree.size(host.node()).width;
            self.edge = Some(EdgeSwipe {
                host,
                start: (x, y),
                active: false,
                width,
                samples: Vec::new(),
            });
        }
    }

    /// The finger moved. Rightwards past the slop the edge swipe takes it
    /// (no tap, no scroll) and drags the top screen. True if it did.
    pub(super) fn edge_swipe_move(&mut self, x: f32, y: f32) -> bool {
        let Some(mut edge) = self.edge.take() else {
            return false;
        };
        let (dx, dy) = (x - edge.start.0, y - edge.start.1);
        if !edge.active {
            if dx.hypot(dy) < TOUCH_SLOP {
                self.edge = Some(edge);
                return false;
            }
            if dx <= dy.abs() {
                // Up, down or left: an ordinary touch.
                return false;
            }
            edge.active = true;
            self.pressed = None;
            self.ime.pressed = None;
            self.release_press(false);
            if let Some(p) = &mut self.pointer {
                p.slid = true;
                p.drag = None;
            }
        }
        let now = (self.clock)();
        edge.samples.push((now, x));
        edge.samples.retain(|(t, _)| now - t <= VELOCITY_WINDOW);
        let width = edge.width.max(1.0);
        edge.host.swipe_to(1.0 - (dx / width).clamp(0.0, 1.0));
        self.edge = Some(edge);
        self.repaint();
        true
    }

    /// The finger lifted. After an edge swipe: pops if the screen is more
    /// than half off or the finger moved right fast, else slides it back.
    /// True if it was an edge swipe.
    pub(super) fn edge_swipe_up(&mut self, x: f32) -> bool {
        let Some(edge) = self.edge.take() else {
            return false;
        };
        if !edge.active {
            return false;
        }
        let speed = match (edge.samples.first(), edge.samples.last()) {
            (Some(a), Some(b)) if b.0 > a.0 => (b.1 - a.1) / (b.0 - a.0) as f32,
            _ => 0.0,
        };
        let off = x - edge.start.0;
        edge.host
            .swipe_end(off > edge.width / 2.0 || speed > SWIPE_POP_SPEED);
        self.pointer = None;
        self.pressed = None;
        self.ime.pressed = None;
        self.release_press(false);
        self.repaint();
        true
    }

    /// The system took the pointer: an edge swipe slides back.
    pub(super) fn edge_swipe_cancel(&mut self) {
        if let Some(edge) = self.edge.take() {
            if edge.active {
                edge.host.swipe_end(false);
            }
        }
    }
}
