//! `layout(children, policy)` and `flow(children)`: stacks whose children a
//! [`LayoutPolicy`] measures and places.

use std::rc::Rc;

use super::seq::{build_children, rebuild_children};
use super::{Cx, View, ViewSeq};
use crate::layout::Align;
use crate::tree::{Flow, Kind, LayoutPolicy, NodeId};

/// Children laid out by a policy. See [`layout`].
#[derive(Debug)]
pub struct CustomLayout<L, S> {
    children: S,
    policy: L,
}

/// Children measured and placed by `policy`, for arrangements the stacks do
/// not cover (Compose's `Layout`, SwiftUI's `Layout`). The node is laid out
/// again when the policy changes (`PartialEq`) or a child's size may have.
///
/// ```ignore
/// layout((text("a"), text("b")), Diagonal)
/// ```
pub fn layout<L, S>(children: S, policy: L) -> CustomLayout<L, S>
where
    L: LayoutPolicy + Clone + PartialEq,
    S: ViewSeq,
{
    CustomLayout { children, policy }
}

/// Children left to right, wrapping onto new lines when a line is full:
///
/// ```ignore
/// flow(for_each(tags.get(), |t| t.clone(), chip))
///     .spacing(8.0)
///     .line_spacing(8.0)
/// ```
pub fn flow<S: ViewSeq>(children: S) -> CustomLayout<Flow, S> {
    layout(children, Flow::default())
}

impl<S> CustomLayout<Flow, S> {
    /// Gap between children on a line.
    pub fn spacing(mut self, spacing: f32) -> Self {
        self.policy.spacing = spacing;
        self
    }

    /// Gap between lines.
    pub fn line_spacing(mut self, spacing: f32) -> Self {
        self.policy.line_spacing = spacing;
        self
    }

    /// Where each line sits across the flow's width.
    pub fn alignment(mut self, align: Align) -> Self {
        self.policy.alignment = align;
        self
    }
}

impl<L, S> View for CustomLayout<L, S>
where
    L: LayoutPolicy + Clone + PartialEq,
    S: ViewSeq,
{
    type State = (NodeId, S::State);

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let id = cx.tree.insert(Kind::Custom(Rc::new(self.policy.clone())));
        let children = build_children(&self.children, id, cx);
        (id, (id, children))
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        if self.policy != prev.policy {
            cx.tree
                .set_kind(state.0, Kind::Custom(Rc::new(self.policy.clone())));
        }
        rebuild_children(&self.children, &prev.children, &mut state.1, state.0, cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.children.teardown(state.1, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        state.0
    }
}
