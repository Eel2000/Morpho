//! `view.any()`: a view whose concrete type is erased, so different views
//! can come out of one expression (`match` arms, a look per platform).

use std::any::Any;

use super::{Cx, View};
use crate::tree::{NodeId, SegmentId};

/// Any view, its type erased. Built by [`super::ViewExt::any`].
///
/// When it rebuilds against a value of the same concrete type, it updates
/// it in place, keeping its state. A different type tears the old one down
/// and builds the new one in its place, as a changed `Option` branch does.
pub struct AnyView(Box<dyn Erased>);

impl std::fmt::Debug for AnyView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("AnyView").finish_non_exhaustive()
    }
}

impl AnyView {
    /// Erases the view's type.
    pub fn new(view: impl View) -> Self {
        AnyView(Box::new(view))
    }
}

/// What an [`AnyView`] keeps between builds.
pub struct AnyViewState {
    inner: Box<dyn Any>,
    node: fn(&dyn Any) -> NodeId,
    /// An empty segment around the node, as in `Option`: modifiers written
    /// around this view move to a replacement node.
    marker: SegmentId,
}

impl std::fmt::Debug for AnyViewState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnyViewState")
            .field("marker", &self.marker)
            .finish_non_exhaustive()
    }
}

trait Erased: 'static {
    fn build(&self, cx: &mut Cx) -> (NodeId, Box<dyn Any>);
    /// Rebuilds against `prev` if it has the same type; false otherwise.
    fn rebuild(&self, prev: &dyn Erased, state: &mut Box<dyn Any>, cx: &mut Cx) -> bool;
    fn teardown(&self, state: Box<dyn Any>, cx: &mut Cx);
    fn node_fn(&self) -> fn(&dyn Any) -> NodeId;
    fn as_any(&self) -> &dyn Any;
}

impl<V: View> Erased for V {
    fn build(&self, cx: &mut Cx) -> (NodeId, Box<dyn Any>) {
        let (node, state) = View::build(self, cx);
        (node, Box::new(state))
    }

    fn rebuild(&self, prev: &dyn Erased, state: &mut Box<dyn Any>, cx: &mut Cx) -> bool {
        let Some(prev) = prev.as_any().downcast_ref::<V>() else {
            return false;
        };
        let state = state
            .downcast_mut::<V::State>()
            .expect("the state matches its view");
        View::rebuild(self, prev, state, cx);
        true
    }

    fn teardown(&self, state: Box<dyn Any>, cx: &mut Cx) {
        let state = state
            .downcast::<V::State>()
            .expect("the state matches its view");
        View::teardown(self, *state, cx);
    }

    fn node_fn(&self) -> fn(&dyn Any) -> NodeId {
        |state| {
            V::node(
                state
                    .downcast_ref::<V::State>()
                    .expect("the state matches its view"),
            )
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl View for AnyView {
    type State = AnyViewState;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (node, inner) = self.0.build(cx);
        let marker = cx.tree.add_segment(node, &[]);
        (
            node,
            AnyViewState {
                inner,
                node: self.0.node_fn(),
                marker,
            },
        )
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        if self.0.rebuild(&*prev.0, &mut state.inner, cx) {
            return;
        }
        let old_id = Self::node(state);
        let (new_id, new_state) = View::build(self, cx);
        let old = std::mem::replace(state, new_state);
        prev.0.teardown(old.inner, cx);
        cx.tree.replace_inside(old_id, old.marker, new_id);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.0.teardown(state.inner, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        (state.node)(&*state.inner)
    }
}
