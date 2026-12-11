//! `scroll(content)`: a viewport the user drags (or wheels) through
//! (docs/controls.md).

use std::rc::Rc;

use super::{Cx, View};
use crate::env::look;
use crate::runtime::State;
use crate::tree::{Axis, Kind, NodeId};

/// A scroll container. See [`scroll`].
#[derive(Debug)]
pub struct Scroll<V> {
    content: V,
    axis: Axis,
    offset: Option<State<f32>>,
    overscroll: Overscroll,
}

/// When a scroll can be pulled past its edges (polish.md §15): Android's
/// stretch in the Material look, iOS's bounce in the Cupertino look. Set
/// with `.overscroll(..)` on [`scroll`] and `list`. The values follow
/// SwiftUI's `scrollBounceBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overscroll {
    /// What the platform's own toolkit does. Material: when the content is
    /// longer than the scroll. Cupertino: vertical scrolls always, as
    /// SwiftUI's do; horizontal ones when the content is longer.
    #[default]
    Automatic,
    /// Only when the content is longer than the scroll.
    WhenScrollable,
    /// Also when the content fits.
    Always,
    /// Never: the scroll stops dead at its edges. A Cupertino pull to
    /// refresh still moves the content down at the top.
    Never,
}

/// Shows `content` through a viewport that scrolls when it is longer than
/// the space given:
///
/// ```ignore
/// scroll(vstack(for_each(items.get(), |i| i.id, row))).fill_max_size()
/// ```
///
/// - Vertical by default; `.axis(Axis::Horizontal)` for a row.
/// - The content gets unbounded space along the axis, so `fill_max_height()`
///   inside a vertical scroll is an error (reported by layout).
/// - The viewport takes all the space it is given, like SwiftUI's
///   `ScrollView`: in a stack, what the other children leave (or its share,
///   with `weight`). Inside unbounded space it takes its content's size and
///   does not scroll.
/// - Dragging scrolls it and cancels a tap that started on the content;
///   releasing a fast drag flings it. The desktop host scrolls with the
///   mouse wheel. The offset is kept while the view rebuilds.
/// - `.scroll_offset(state)` reads and sets the offset; views inside can
///   follow it while drawing with `.parallax(..)` and `.scroll_effect(..)`.
/// - Dragged past an edge, it stretches (Material) or bounces (Cupertino),
///   and comes back when let go; a fling that reaches an edge does the
///   same. `.overscroll(..)` says when.
pub fn scroll<V: View>(content: V) -> Scroll<V> {
    Scroll {
        content,
        axis: Axis::Vertical,
        offset: None,
        overscroll: Overscroll::Automatic,
    }
}

impl<V> Scroll<V> {
    /// The direction it scrolls in.
    pub fn axis(mut self, axis: Axis) -> Self {
        self.axis = axis;
        self
    }

    /// Keeps `offset` equal to how far the view is scrolled (logical
    /// pixels, 0 at the start), updated after each frame that moved it;
    /// setting `offset` scrolls there (clamped to the content). Reading it
    /// in a body runs the body again as the user scrolls: for what only
    /// changes drawing (fades, parallax), `.scroll_effect(..)` is cheaper.
    pub fn scroll_offset(mut self, offset: State<f32>) -> Self {
        self.offset = Some(offset);
        self
    }

    /// When it can be pulled past its edges; [`Overscroll::Automatic`] by
    /// default. The offset never leaves its range: what shows past the edge
    /// is drawn, not scrolled.
    pub fn overscroll(mut self, overscroll: Overscroll) -> Self {
        self.overscroll = overscroll;
        self
    }
}

/// Where a view sits in the scroll it is in, for [`ScrollEffect`]. Lengths
/// are logical pixels along the scroll's axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollPhase {
    /// The scroll's axis.
    pub axis: Axis,
    /// How far the scroll is scrolled.
    pub scroll: f32,
    /// How far its content is pulled past an edge (below zero: past the
    /// start), 0 when it is not. On Cupertino the content moves by it, so
    /// `position` includes it; Material stretches the content instead.
    /// A header can grow with it.
    pub overscroll: f32,
    /// The view's start from the start of the visible area (negative once
    /// it has moved past it).
    pub position: f32,
    /// The view's length.
    pub size: f32,
    /// The visible area's length.
    pub viewport: f32,
}

impl ScrollPhase {
    /// 0 while the view is wholly visible; towards -1 as it leaves past
    /// the start edge (-1 once it has gone), towards 1 past the end edge.
    /// SwiftUI's `scrollTransition` phase.
    pub fn progress(&self) -> f32 {
        let size = self.size.max(1.0);
        let end = self.position + self.size;
        if self.position < 0.0 {
            (self.position / size).max(-1.0)
        } else if end > self.viewport {
            ((end - self.viewport) / size).min(1.0)
        } else {
            0.0
        }
    }

    /// Where the view's centre is: 0 at the middle of the visible area, -1
    /// at its start edge and 1 at its end edge (beyond them outside).
    pub fn center(&self) -> f32 {
        let half = (self.viewport / 2.0).max(1.0);
        (self.position + self.size / 2.0 - half) / half
    }
}

/// How a view is drawn by [`ScrollEffect`]: changes drawing only, never
/// layout or taps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisualEffect {
    /// The opacity, 0 to 1.
    pub opacity: f32,
    /// The scale, around the view's centre.
    pub scale: f32,
    /// Degrees, clockwise.
    pub rotation: f32,
    /// How far it moves, right and down.
    pub offset: (f32, f32),
}

impl Default for VisualEffect {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl VisualEffect {
    /// Drawn as it is.
    pub const IDENTITY: VisualEffect = VisualEffect {
        opacity: 1.0,
        scale: 1.0,
        rotation: 0.0,
        offset: (0.0, 0.0),
    };

    /// Sets the opacity, 0 to 1.
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// Sets the scale, around the view's centre.
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// Sets the rotation, in degrees clockwise.
    pub fn rotation(mut self, degrees: f32) -> Self {
        self.rotation = degrees;
        self
    }

    /// Sets how far it moves, right and down.
    pub fn offset(mut self, x: f32, y: f32) -> Self {
        self.offset = (x, y);
        self
    }
}

/// A view drawn according to where it sits in its scroll. See
/// [`ViewExt::scroll_effect`](super::ViewExt::scroll_effect).
pub struct ScrollEffect<V> {
    view: V,
    effect: crate::tree::ScrollEffectFn,
}

impl<V: std::fmt::Debug> std::fmt::Debug for ScrollEffect<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScrollEffect")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

impl<V> ScrollEffect<V> {
    pub(crate) fn new(view: V, effect: impl Fn(ScrollPhase) -> VisualEffect + 'static) -> Self {
        ScrollEffect {
            view,
            effect: Rc::new(effect),
        }
    }

    /// The effect of `.parallax(speed)`.
    pub(crate) fn parallax(view: V, speed: f32) -> Self {
        Self::new(view, move |p| {
            // The content moved back by `scroll`; give back the share this
            // view does not move.
            let shift = p.scroll * (1.0 - speed);
            match p.axis {
                Axis::Vertical => VisualEffect::IDENTITY.offset(0.0, shift),
                Axis::Horizontal => VisualEffect::IDENTITY.offset(shift, 0.0),
            }
        })
    }
}

impl<V: View> View for ScrollEffect<V> {
    type State = V::State;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (node, state) = self.view.build(cx);
        cx.tree.set_scroll_effect(node, Some(self.effect.clone()));
        (node, state)
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, state, cx);
        // The closure may capture new values: always take the latest.
        cx.tree
            .set_scroll_effect(V::node(state), Some(self.effect.clone()));
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.view.teardown(state, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        V::node(state)
    }

    fn view_transition(&self) -> Option<crate::animation::Transition> {
        self.view.view_transition()
    }
}

impl<V: View> View for Scroll<V> {
    type State = (NodeId, V::State);

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let id = cx.tree.insert(Kind::Scroll { axis: self.axis });
        cx.tree.set_overscroll_style(id, self.overscroll, look());
        let (child, state) = self.content.build(cx);
        cx.tree.append_child(id, child);
        if self.offset.is_some() {
            cx.tree.bind_scroll(id, self.offset);
        }
        (id, (id, state))
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        if self.axis != prev.axis {
            cx.tree.set_kind(state.0, Kind::Scroll { axis: self.axis });
            let back = -cx.tree.scroll_offset(state.0);
            cx.tree.scroll_by(state.0, back);
        }
        if self.offset != prev.offset {
            cx.tree.bind_scroll(state.0, self.offset);
        }
        if self.overscroll != prev.overscroll {
            cx.tree
                .set_overscroll_style(state.0, self.overscroll, look());
        }
        self.content.rebuild(&prev.content, &mut state.1, cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.content.teardown(state.1, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        state.0
    }
}

#[cfg(test)]
#[path = "../app/scroll_effect_tests.rs"]
mod tests;
