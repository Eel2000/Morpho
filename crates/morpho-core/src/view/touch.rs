//! `.on_touch(..)`: a view that follows the finger itself, for controls
//! that taps and scrolls do not cover (a clock dial, a colour wheel).

use std::cell::RefCell;
use std::rc::Rc;

use super::{Cx, View};
use crate::tree::{NodeId, SegmentId};
use crate::Size;

/// Where a touch is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    /// The finger went down on the view.
    Down,
    /// It moved, perhaps out of the view.
    Move,
    /// It lifted.
    Up,
    /// The system took it (a gesture elsewhere, a call).
    Cancel,
}

/// What [`ViewExt::on_touch`](super::ViewExt::on_touch) is told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchEvent {
    /// Down, moving, lifted or taken away.
    pub phase: TouchPhase,
    /// The finger, in logical pixels from the view's top-left corner. It can
    /// be outside the view once the finger moves.
    pub position: (f32, f32),
    /// Where the finger went down.
    pub start: (f32, f32),
    /// The view's size, with what was written before `.on_touch(..)`.
    /// Padding written after it is outside.
    pub size: Size,
    /// The finger has moved further than a tap allows since it went down.
    pub dragged: bool,
}

type OnTouchFn = Box<dyn FnMut(TouchEvent)>;

/// What the app needs to hand a view its touches.
#[doc(hidden)]
pub struct TouchCtl {
    /// Marks where the view ends in its node's modifiers, and follows them
    /// to another node.
    pub(crate) segment: SegmentId,
    pub(crate) on_touch: RefCell<OnTouchFn>,
}

/// A view that takes the touches on it: see
/// [`ViewExt::on_touch`](super::ViewExt::on_touch).
pub struct OnTouch<V> {
    view: V,
    on_touch: RefCell<Option<OnTouchFn>>,
}

impl<V: std::fmt::Debug> std::fmt::Debug for OnTouch<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OnTouch")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

/// What an [`OnTouch`] keeps between builds.
pub struct OnTouchState<S> {
    inner: S,
    ctl: Rc<TouchCtl>,
}

impl<S: std::fmt::Debug> std::fmt::Debug for OnTouchState<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OnTouchState")
            .field("inner", &self.inner)
            .finish_non_exhaustive()
    }
}

impl<V: View> OnTouch<V> {
    pub(super) fn new(view: V, on_touch: impl FnMut(TouchEvent) + 'static) -> Self {
        Self {
            view,
            on_touch: RefCell::new(Some(Box::new(on_touch))),
        }
    }

    fn take_callback(&self) -> OnTouchFn {
        self.on_touch
            .borrow_mut()
            .take()
            .expect("an on_touch value is built or rebuilt once")
    }
}

impl<V: View> View for OnTouch<V> {
    type State = OnTouchState<V::State>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (node, inner) = self.view.build(cx);
        let ctl = Rc::new(TouchCtl {
            segment: cx.tree.add_segment(node, &[]),
            on_touch: RefCell::new(self.take_callback()),
        });
        cx.touches.push(Rc::downgrade(&ctl));
        (node, OnTouchState { inner, ctl })
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, &mut state.inner, cx);
        *state.ctl.on_touch.borrow_mut() = self.take_callback();
    }

    // Dropping the state ends it: the app holds it weakly.
    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.view.teardown(state.inner, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        V::node(&state.inner)
    }
}
