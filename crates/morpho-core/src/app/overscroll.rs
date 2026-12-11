//! Overscroll (polish.md §15): a scroll dragged past an edge stretches
//! (Material, as Android 12 and later do) or bounces (Cupertino, as iOS
//! does), and springs back when the finger lets go. A fling that reaches an
//! edge hands its speed to the same spring.
//!
//! The offset never leaves `0..=max_scroll`: the finger's distance past the
//! edge is a *pull*, kept here, and what shows of it is the scroll node's
//! `overscroll`, which only painting and hit testing read.

use super::App;
use crate::env::Look;
use crate::tree::{Axis, NodeId};
use crate::view::Overscroll;

/// Cupertino's rubber band: the share of the finger's pull that shows at
/// first, `UIScrollView`'s constant.
const RUBBER_BAND: f32 = 0.55;
/// The bounce's spring, radians per second, critically damped: back at the
/// edge in about 0.4 s.
const BOUNCE_SPRING: f32 = 14.0;
/// Material's spring, radians per second: Android's `EdgeEffect`.
const STRETCH_SPRING: f32 = 24.657;
/// A fling's speed becomes this many times as much pull (Android's
/// `EdgeEffect.onAbsorb`).
const ABSORB: f32 = 13.0;
/// Material's stretch for a pull of `x` viewport lengths: a linear part and
/// one that rises quickly and flattens (Android's `dampStretchVector`).
const STRETCH_LINEAR: f32 = 0.016;
const STRETCH_EXP: f32 = 0.016;
const STRETCH_EXP_REACH: f32 = 0.33;
/// What the stretch's share of the viewport becomes in our axis scale:
/// Android warps the content, more near the pulled edge.
const STRETCH_INTENSITY: f32 = 1.0;

/// A scroll pulled past an edge, or springing back.
pub(super) struct Pull {
    node: NodeId,
    look: Look,
    /// The finger's distance past the edge, logical pixels, below zero past
    /// the start.
    pull: f32,
    /// Moving since the finger let go or a fling reached the edge.
    spring: Option<Spring>,
}

/// A critically damped spring. Its values are what shows for the bounce
/// (iOS springs the content itself) and the pull for the stretch (as
/// Android's `EdgeEffect` does).
#[derive(Clone, Copy, Debug)]
struct Spring {
    from: f32,
    to: f32,
    velocity: f32,
    omega: f32,
    start: f64,
}

impl Spring {
    /// The value and its speed at `now`.
    fn at(&self, now: f64) -> (f32, f32) {
        let t = (now - self.start).max(0.0) as f32;
        let a = self.from - self.to;
        let b = self.velocity + self.omega * a;
        let e = (-self.omega * t).exp();
        (
            self.to + (a + b * t) * e,
            (self.velocity - self.omega * b * t) * e,
        )
    }
}

/// What shows of a pull: logical pixels past the edge, with its sign.
/// `length` is the viewport's along the axis.
fn shown(look: Look, pull: f32, length: f32) -> f32 {
    let d = length.max(1.0);
    let x = pull.abs();
    let s = match look {
        // Follows the finger at about half speed, never past `d`.
        Look::Cupertino => d * (1.0 - 1.0 / (x * RUBBER_BAND / d + 1.0)),
        Look::Material => d * stretch(x / d),
    };
    if pull < 0.0 {
        -s
    } else {
        s
    }
}

/// Material's stretch for a pull of `x` viewport lengths, as a share of
/// the viewport.
fn stretch(x: f32) -> f32 {
    let exp = 1.0 - (-x * std::f32::consts::E / STRETCH_EXP_REACH).exp();
    STRETCH_INTENSITY * (STRETCH_LINEAR * x + STRETCH_EXP * exp)
}

/// The pull that shows `shown` on the rubber band (its inverse).
fn rubber_band_pull(shown: f32, length: f32) -> f32 {
    let d = length.max(1.0);
    let s = shown.abs().min(d * 0.99);
    let pull = d / RUBBER_BAND * (s / (d - s));
    if shown < 0.0 {
        -pull
    } else {
        pull
    }
}

impl Pull {
    /// The spring's value for the pull: what shows for the bounce, the
    /// pull for the stretch.
    fn spring_value(&self, length: f32) -> f32 {
        match self.look {
            Look::Cupertino => shown(self.look, self.pull, length),
            Look::Material => self.pull,
        }
    }

    fn set_spring_value(&mut self, value: f32, length: f32) {
        self.pull = match self.look {
            Look::Cupertino => rubber_band_pull(value, length),
            Look::Material => value,
        };
    }

    fn omega(&self) -> f32 {
        match self.look {
            Look::Cupertino => BOUNCE_SPRING,
            Look::Material => STRETCH_SPRING,
        }
    }
}

impl App {
    /// True if `node` is a scroll that can be pulled past its start edge
    /// (`start`) or its end. Text areas scroll themselves but never
    /// overscroll.
    pub(super) fn can_overscroll(&self, node: NodeId, start: bool) -> bool {
        let tree = &self.cx.tree;
        let Some((mode, look)) = tree.overscroll_style(node) else {
            return false;
        };
        let axis = tree.scroll_axis(node);
        let scrolls = tree.max_scroll(node) > 0.0;
        // Cupertino's pull to refresh is the bounce at the top.
        let refresh = start
            && axis == Some(Axis::Vertical)
            && look == Look::Cupertino
            && self.refreshable_scrolls().contains(&node);
        refresh
            || match mode {
                Overscroll::Never => false,
                Overscroll::Always => true,
                Overscroll::WhenScrollable => scrolls,
                Overscroll::Automatic => {
                    scrolls || (look == Look::Cupertino && axis == Some(Axis::Vertical))
                }
            }
    }

    /// True if `node` is pulled past an edge (or held at the refresh's
    /// resting place).
    pub(super) fn pulled(&self, node: NodeId) -> bool {
        self.overscrolls.iter().any(|p| p.node == node)
    }

    /// The finger drags `node` by `delta` along its axis (positive moves the
    /// content back, as for `Tree::scroll_by`). Moving back first undoes the
    /// pull, then scrolls; what the offset cannot take past an edge pulls.
    pub(super) fn overscroll_drag(&mut self, node: NodeId, delta: f32) {
        let length = self.cx.tree.viewport_length(node);
        let mut pull = self.take_pull(node, length);
        let before = pull;
        let mut delta = delta;
        if pull != 0.0 && (pull < 0.0) != (delta < 0.0) {
            let undo = delta.abs().min(pull.abs()).copysign(delta);
            pull += undo;
            delta -= undo;
        }
        let mut moved = 0.0;
        if delta != 0.0 {
            moved = self.cx.tree.scroll_by(node, delta);
            let left = delta - moved;
            if left.abs() > 0.01 && self.can_overscroll(node, left < 0.0) {
                pull += left;
            }
        }
        self.put_pull(node, pull, None, length);
        if pull != before || moved != 0.0 {
            self.repaint();
        }
    }

    /// The finger let go: every pull it held springs back to its edge, or
    /// to the refresh's resting place. True if `dragged` was pulled, so it
    /// does not fling.
    pub(super) fn overscroll_release(&mut self, dragged: Option<NodeId>) -> bool {
        let held: Vec<NodeId> = self
            .overscrolls
            .iter()
            .filter(|p| p.spring.is_none())
            .map(|p| p.node)
            .collect();
        let mut pulled = false;
        for node in held {
            pulled |= Some(node) == dragged;
            let shown = self.cx.tree.overscroll(node);
            let rest = self.refresh_rest(node, shown < 0.0, shown, true);
            self.spring_to(node, rest, 0.0, (self.clock)());
            self.repaint();
        }
        pulled
    }

    /// A refresh ended: a pull held at its resting place goes back. (It
    /// runs after this frame's springs moved: another frame moves it.)
    pub(super) fn overscroll_settle(&mut self, node: NodeId) {
        if self.overscrolls.iter().any(|p| p.node == node) {
            let rest = self.refresh_rest(node, true, 0.0, false);
            self.spring_to(node, rest, 0.0, (self.clock)());
            self.repaint();
        }
    }

    /// A fling reached `node`'s edge at `velocity` (offset terms) at time
    /// `since`: if the scroll can overscroll there, the speed carries it
    /// past the edge and back. Runs in a frame, before the springs move.
    pub(super) fn overscroll_absorb(&mut self, node: NodeId, velocity: f32, since: f64) {
        if velocity == 0.0 || !self.can_overscroll(node, velocity < 0.0) {
            return;
        }
        let Some((_, look)) = self.cx.tree.overscroll_style(node) else {
            return;
        };
        self.overscrolls.retain(|p| p.node != node);
        self.overscrolls.push(Pull {
            node,
            look,
            pull: 0.0,
            spring: None,
        });
        let rest = self.refresh_rest(node, velocity < 0.0, 0.0, false);
        let speed = match look {
            Look::Cupertino => velocity,
            Look::Material => velocity * ABSORB,
        };
        self.spring_to(node, rest, speed, since);
    }

    /// A finger landed at (x, y): scrolls under it that spring back stop
    /// where they are. True if one did; that touch taps nothing.
    pub(super) fn catch_overscroll(&mut self, x: f32, y: f32) -> bool {
        let under = self.scrolls_at(x, y);
        let now = (self.clock)();
        let mut caught = false;
        for i in 0..self.overscrolls.len() {
            let node = self.overscrolls[i].node;
            if !under.contains(&node) {
                continue;
            }
            let Some(spring) = self.overscrolls[i].spring.take() else {
                continue;
            };
            let length = self.cx.tree.viewport_length(node);
            let (value, _) = spring.at(now);
            self.overscrolls[i].set_spring_value(value, length);
            caught = true;
        }
        caught
    }

    /// Moves the springs and shows each pull. True while one moves.
    pub(super) fn step_overscroll(&mut self) -> bool {
        for node in self.cx.tree.take_dropped_overscrolls() {
            self.overscrolls.retain(|p| p.node != node);
        }
        let tree = &self.cx.tree;
        self.overscrolls.retain(|p| tree.contains(p.node));
        let now = (self.clock)();
        let mut moving = false;
        for p in &mut self.overscrolls {
            let length = self.cx.tree.viewport_length(p.node);
            if let Some(spring) = p.spring {
                let (value, speed) = spring.at(now);
                if (value - spring.to).abs() < 0.5 && speed.abs() < 20.0 {
                    p.spring = None;
                    p.set_spring_value(spring.to, length);
                } else {
                    p.set_spring_value(value, length);
                    moving = true;
                }
            }
            let amount = shown(p.look, p.pull, length);
            self.cx.tree.set_overscroll(p.node, amount);
        }
        let tree = &mut self.cx.tree;
        self.overscrolls.retain(|p| {
            let keep = p.pull != 0.0 || p.spring.is_some();
            if !keep {
                tree.set_overscroll(p.node, 0.0);
            }
            keep
        });
        moving
    }

    /// Removes `node`'s pull and returns it, stopping its spring where it
    /// is. 0 if it has none.
    fn take_pull(&mut self, node: NodeId, length: f32) -> f32 {
        let now = (self.clock)();
        let Some(i) = self.overscrolls.iter().position(|p| p.node == node) else {
            return 0.0;
        };
        let mut p = self.overscrolls.swap_remove(i);
        if let Some(spring) = p.spring.take() {
            p.set_spring_value(spring.at(now).0, length);
        }
        p.pull
    }

    /// Keeps `node`'s pull (none when it is 0 and still) and shows it.
    fn put_pull(&mut self, node: NodeId, pull: f32, spring: Option<Spring>, length: f32) {
        let Some((_, look)) = self.cx.tree.overscroll_style(node) else {
            return;
        };
        self.overscrolls.retain(|p| p.node != node);
        if pull != 0.0 || spring.is_some() {
            self.overscrolls.push(Pull {
                node,
                look,
                pull,
                spring,
            });
        }
        self.cx.tree.set_overscroll(node, shown(look, pull, length));
    }

    /// Springs `node`'s pull to `rest` (what shows there, below zero past
    /// the start), starting at `velocity` in the spring's terms at `start`
    /// (the app's clock).
    fn spring_to(&mut self, node: NodeId, rest: f32, velocity: f32, start: f64) {
        let length = self.cx.tree.viewport_length(node);
        let Some(p) = self.overscrolls.iter_mut().find(|p| p.node == node) else {
            return;
        };
        let to = match p.look {
            Look::Cupertino => rest,
            Look::Material => 0.0,
        };
        p.spring = Some(Spring {
            from: p.spring_value(length),
            to,
            velocity,
            omega: p.omega(),
            start,
        });
    }
}
