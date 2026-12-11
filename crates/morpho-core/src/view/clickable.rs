//! `.clickable(..)`: makes any view tappable, with the Material press ripple.

use std::cell::RefCell;
use std::rc::Rc;

use super::{Cx, View};
use crate::layout::Modifier;
use crate::tree::{NodeId, SegmentId};
use crate::Color;

/// A view that runs an action when tapped and shows a ripple while pressed,
/// as on Android: the ripple starts where the finger touches, grows to fill
/// the view (clipped to its corner radius) and fades out after release.
/// Inside a scroll the ripple waits 100 ms, so starting a drag does not
/// flash it.
///
/// The ripple covers everything written before `.clickable(..)`:
/// `.padding(16).background(..).corner_radius(12).clickable(..)` ripples
/// over the padded card; modifiers written after it are outside the ripple.
pub struct Clickable<V> {
    view: V,
    color: Color,
    effect: Option<super::PressEffect>,
    on_tap: RefCell<Option<Box<dyn FnMut()>>>,
}

impl<V: std::fmt::Debug> std::fmt::Debug for Clickable<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Clickable")
            .field("view", &self.view)
            .field("color", &self.color)
            .field("effect", &self.effect)
            .finish_non_exhaustive()
    }
}

/// What a [`Clickable`] keeps between builds.
#[derive(Debug)]
pub struct ClickableState<S> {
    inner: S,
    /// Holds the ripple marker, and owns the tap handler.
    segment: SegmentId,
}

impl<V: View> Clickable<V> {
    pub(crate) fn new(view: V, on_tap: impl FnMut() + 'static) -> Self {
        Self {
            view,
            color: crate::theme::colors().on_surface,
            effect: None,
            on_tap: RefCell::new(Some(Box::new(on_tap))),
        }
    }

    /// The ripple colour, drawn at 10% opacity (Material's pressed state).
    /// Default: the text colour, right on light backgrounds; use the
    /// content colour on dark or coloured ones (white on a filled card).
    pub fn ripple_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// How a press shows, instead of the platform's way (Material's
    /// ripple, iOS's dimming). See [`PressEffect`](super::PressEffect).
    pub fn press_effect(mut self, effect: super::PressEffect) -> Self {
        self.effect = Some(effect);
        self
    }

    fn marker(&self) -> Vec<Modifier> {
        let mut m = vec![Modifier::Ripple(self.color)];
        if let Some(effect) = self.effect {
            m.push(Modifier::Press(effect));
        }
        m
    }

    fn take_callback(&self) -> Box<dyn FnMut()> {
        self.on_tap
            .borrow_mut()
            .take()
            .expect("a clickable value is built or rebuilt once")
    }
}

impl<V: View> View for Clickable<V> {
    type State = ClickableState<V::State>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (node, inner) = self.view.build(cx);
        let segment = cx.tree.add_segment(node, &self.marker());
        cx.segment_taps
            .insert(segment, Rc::new(RefCell::new(self.take_callback())));
        (node, ClickableState { inner, segment })
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, &mut state.inner, cx);
        if self.color != prev.color || self.effect != prev.effect {
            let node = V::node(&state.inner);
            cx.tree.set_segment(node, state.segment, &self.marker());
        }
        if let Some(handler) = cx.segment_taps.get(&state.segment) {
            *handler.borrow_mut() = self.take_callback();
        }
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        cx.segment_taps.remove(&state.segment);
        self.view.teardown(state.inner, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        V::node(&state.inner)
    }
}
