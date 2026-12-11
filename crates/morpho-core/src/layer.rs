//! Presented layers: subtrees drawn above the app's root view, such as a
//! sheet, a dialog or a pushed screen (docs/app-basics.md §2.1, §2.2).
//!
//! A view presents a layer ([`crate::view::Present`]); the registry lives in
//! [`Cx`] so views can add and remove layers while they build. The app puts
//! each layer's container above the root view, steps its transition, paints
//! it with its scrim and routes input to the top layers first.

use std::rc::Rc;

use crate::layout::{Alignment, Modifier};
use crate::tree::{Kind, NodeId};
use crate::view::{Cx, TapHandler};
use crate::Color;

/// Identifies a presented layer while it lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayerId(u64);

/// A timing curve: progress in, eased progress out, both 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    /// Constant speed.
    Linear,
    /// A CSS-style `cubic-bezier(x1, y1, x2, y2)`.
    CubicBezier(f32, f32, f32, f32),
}

impl Curve {
    /// Material 3 "emphasized decelerate": things arriving on screen.
    pub const EMPHASIZED_DECELERATE: Curve = Curve::CubicBezier(0.05, 0.7, 0.1, 1.0);
    /// Material 3 "emphasized accelerate": things leaving the screen.
    pub const EMPHASIZED_ACCELERATE: Curve = Curve::CubicBezier(0.3, 0.0, 0.8, 0.15);
    /// Material's standard easing (fast out, slow in).
    pub const STANDARD: Curve = Curve::CubicBezier(0.4, 0.0, 0.2, 1.0);
    /// Close to UIKit's default presentation curve: a fast start that
    /// settles without overshoot.
    pub const IOS_EASE_OUT: Curve = Curve::CubicBezier(0.25, 0.1, 0.25, 1.0);

    /// The eased progress at `t` (0 to 1).
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Curve::Linear => t,
            Curve::CubicBezier(x1, y1, x2, y2) => cubic_bezier(x1, y1, x2, y2, t),
        }
    }
}

/// Solves the curve's x for `x`, then returns its y.
pub(crate) fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let bezier = |t: f32, a: f32, b: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    // x(t) only grows for control points inside [0, 1].
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bezier(mid, x1, x2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bezier((lo + hi) / 2.0, y1, y2)
}

/// How a layer looks while hidden. A transition moves it from this to its
/// resting place, at full size and opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
    /// Offset as fractions of the layer's content size: `(0.0, 1.0)` is one
    /// content height down (a sheet below the screen's edge).
    pub offset_fraction: (f32, f32),
    /// Offset in logical pixels, added to the fraction.
    pub offset: (f32, f32),
    /// Scale around the content's centre. Drawing only: input and frames
    /// ignore it.
    pub scale: f32,
    /// The opacity, 0 to 1.
    pub opacity: f32,
}

impl Appearance {
    /// Hidden looks the same as shown: the layer appears at once.
    pub const SHOWN: Appearance = Appearance {
        offset_fraction: (0.0, 0.0),
        offset: (0.0, 0.0),
        scale: 1.0,
        opacity: 1.0,
    };
}

impl Default for Appearance {
    fn default() -> Self {
        Self::SHOWN
    }
}

/// One direction of a layer's transition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// How long it lasts, in seconds.
    pub duration: f64,
    /// Its easing.
    pub curve: Curve,
}

impl Timing {
    /// No transition.
    pub const INSTANT: Timing = Timing {
        duration: 0.0,
        curve: Curve::Linear,
    };

    /// A transition `duration` seconds long on `curve`.
    pub const fn new(duration: f64, curve: Curve) -> Self {
        Self { duration, curve }
    }
}

/// What a presented layer is and how it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerStyle {
    /// Where the content sits in the window (inside the safe area).
    pub alignment: Alignment,
    /// Input never reaches the layers below while this layer shows.
    pub modal: bool,
    /// Dims what is below, faded in and out with the transition. Drawn
    /// edge to edge, under the system bars.
    pub scrim: Option<Color>,
    /// A tap outside the content dismisses the layer.
    pub dismiss_on_scrim_tap: bool,
    /// Android's back (and the desktop's Escape) dismisses the layer.
    pub dismiss_on_back: bool,
    /// The content is laid out under the system bars.
    pub ignores_safe_area: bool,
    /// How the layer looks while hidden: where it enters from and leaves to.
    pub hidden: Appearance,
    /// How it comes in.
    pub enter: Timing,
    /// How it goes out.
    pub exit: Timing,
}

impl Default for LayerStyle {
    /// A modal layer filling the safe area, no scrim, no transition.
    fn default() -> Self {
        Self {
            alignment: Alignment::TOP_START,
            modal: true,
            scrim: None,
            dismiss_on_scrim_tap: false,
            dismiss_on_back: false,
            ignores_safe_area: false,
            hidden: Appearance::SHOWN,
            enter: Timing::INSTANT,
            exit: Timing::INSTANT,
        }
    }
}

/// A value moving from `from` to `to` over `duration` seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Transition {
    from: f32,
    to: f32,
    start: f64,
    timing: Timing,
}

impl Transition {
    pub(crate) fn new(from: f32, to: f32, now: f64, timing: Timing) -> Self {
        Self {
            from,
            to,
            start: now,
            timing,
        }
    }

    pub(crate) fn value(&self, now: f64) -> f32 {
        if self.done(now) {
            return self.to;
        }
        let t = ((now - self.start) / self.timing.duration) as f32;
        self.from + (self.to - self.from) * self.timing.curve.apply(t)
    }

    pub(crate) fn done(&self, now: f64) -> bool {
        // A clock reading that lands on the end time can fall a rounding
        // error short of it.
        self.timing.duration <= 0.0 || now - self.start >= self.timing.duration - 1e-9
    }

    pub(crate) fn target(&self) -> f32 {
        self.to
    }

    /// Heads for `to` from wherever the value is now, so an interrupted
    /// transition turns around without a jump. The time is shortened in
    /// proportion to the distance left.
    pub(crate) fn retarget(&mut self, now: f64, to: f32, timing: Timing) {
        let from = self.value(now);
        let distance = (to - from).abs().min(1.0) as f64;
        *self = Self::new(
            from,
            to,
            now,
            Timing::new(timing.duration * distance, timing.curve),
        );
    }
}

/// A layer on the window.
pub(crate) struct LayerEntry {
    pub id: LayerId,
    /// A `zstack` filling the window, padded by the safe area, holding the
    /// content's node. Above the root view in the window's stack.
    pub container: NodeId,
    pub style: LayerStyle,
    /// What dismissing the layer runs (sets the presenter's state to
    /// hidden). Swapped by the presenter on every rebuild.
    pub dismiss: TapHandler,
    /// 0 = hidden, 1 = shown. `None` until the app starts it on the next
    /// frame (it owns the clock).
    pub transition: Option<Transition>,
    /// The presenter hid it: its content is torn down already (no handlers,
    /// no tasks) and its nodes stay only while the exit transition plays.
    /// It takes no input.
    pub leaving: bool,
}

impl LayerEntry {
    pub fn content(&self, cx: &Cx) -> Option<NodeId> {
        cx.tree.children(self.container).first().copied()
    }
}

impl Cx {
    /// Puts `content` (a detached node) on a new layer above everything
    /// shown so far.
    pub(crate) fn add_layer(
        &mut self,
        content: NodeId,
        style: LayerStyle,
        dismiss: TapHandler,
    ) -> LayerId {
        let container = self.tree.insert(Kind::ZStack {
            alignment: style.alignment,
        });
        self.tree
            .set_modifiers(container, vec![Modifier::MatchParentSize]);
        self.tree.append_child(container, content);
        self.next_layer += 1;
        let id = LayerId(self.next_layer);
        self.layers.push(LayerEntry {
            id,
            container,
            style,
            dismiss,
            transition: None,
            leaving: false,
        });
        id
    }

    /// The presenter hid the layer and tore its content down: it plays its
    /// exit transition, then the app removes its nodes.
    pub(crate) fn hide_layer(&mut self, id: LayerId) {
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == id) {
            layer.leaving = true;
        }
    }

    /// Removes a layer's nodes at once. Its content is torn down already.
    pub(crate) fn remove_layer(&mut self, id: LayerId) {
        if let Some(i) = self.layers.iter().position(|l| l.id == id) {
            let layer = self.layers.remove(i);
            self.tree.remove(layer.container);
        }
    }

    /// A layer's dismiss handler, if it is there and not leaving.
    pub(crate) fn layer_dismiss(&self, id: LayerId) -> Option<TapHandler> {
        self.layers
            .iter()
            .find(|l| l.id == id && !l.leaving)
            .map(|l| Rc::clone(&l.dismiss))
    }
}
