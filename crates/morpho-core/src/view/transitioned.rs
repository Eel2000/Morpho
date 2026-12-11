//! `.transition(..)`: how an optional view comes in and goes out.

use super::{Cx, View};
use crate::animation::Transition;
use crate::tree::NodeId;

/// A view with a [`Transition`]: when an optional view (`cond.then(|| ..)`)
/// shows it, it comes in with the transition; when the option goes back to
/// `None`, a picture of it goes out the same way, taking no input, while
/// what follows it moves up at once. The first build of a screen shows it
/// without a transition.
#[derive(Debug)]
pub struct Transitioned<V> {
    view: V,
    transition: Transition,
}

impl<V> Transitioned<V> {
    pub(crate) fn new(view: V, transition: Transition) -> Self {
        Transitioned { view, transition }
    }
}

impl<V: View> View for Transitioned<V> {
    type State = V::State;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        self.view.build(cx)
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, state, cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.view.teardown(state, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        V::node(state)
    }

    fn view_transition(&self) -> Option<Transition> {
        Some(self.transition)
    }
}
