//! Children of stacks: a view, tuples of children, `for_each` rows.

use super::{Cx, View};
use crate::tree::NodeId;

/// The children of a stack: one view, a tuple such as
/// `(text("a"), button("b", f))`, or [`for_each`](super::for_each) rows.
/// Tuples nest and flatten, so `(title, for_each(..))` puts the title and
/// every row side by side in the same stack.
pub trait ViewSeq: 'static {
    /// What the views keep between builds.
    type State: 'static;

    /// Builds every child as a detached node.
    fn build(&self, cx: &mut Cx) -> Self::State;
    /// Updates the children. It may add, remove and reorder nodes; the stack
    /// then takes the new list from [`ViewSeq::nodes`].
    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx);
    /// Releases what the views registered.
    fn teardown(&self, state: Self::State, cx: &mut Cx);
    /// The children's root nodes, in order.
    fn nodes(state: &Self::State, out: &mut Vec<NodeId>);
}

/// A single view is a sequence of one.
impl<V: View> ViewSeq for V {
    type State = V::State;

    fn build(&self, cx: &mut Cx) -> Self::State {
        View::build(self, cx).1
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        View::rebuild(self, prev, state, cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        View::teardown(self, state, cx);
    }

    fn nodes(state: &Self::State, out: &mut Vec<NodeId>) {
        out.push(V::node(state));
    }
}

/// Builds `children` under `parent`. For stacks.
pub(crate) fn build_children<S: ViewSeq>(children: &S, parent: NodeId, cx: &mut Cx) -> S::State {
    let state = children.build(cx);
    let mut nodes = Vec::new();
    S::nodes(&state, &mut nodes);
    cx.tree.set_children(parent, &nodes);
    state
}

/// Rebuilds `children` and gives `parent` their new node list. For stacks.
pub(crate) fn rebuild_children<S: ViewSeq>(
    children: &S,
    prev: &S,
    state: &mut S::State,
    parent: NodeId,
    cx: &mut Cx,
) {
    children.rebuild(prev, state, cx);
    let mut nodes = Vec::new();
    S::nodes(state, &mut nodes);
    cx.tree.set_children(parent, &nodes);
}

macro_rules! tuple_seq {
    ($($v:ident $i:tt),+) => {
        impl<$($v: ViewSeq),+> ViewSeq for ($($v,)+) {
            type State = ($($v::State,)+);

            fn build(&self, cx: &mut Cx) -> Self::State {
                ($(self.$i.build(cx),)+)
            }

            fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
                $(self.$i.rebuild(&prev.$i, &mut state.$i, cx);)+
            }

            fn teardown(&self, state: Self::State, cx: &mut Cx) {
                $(self.$i.teardown(state.$i, cx);)+
            }

            fn nodes(state: &Self::State, out: &mut Vec<NodeId>) {
                $($v::nodes(&state.$i, out);)+
            }
        }
    };
}

tuple_seq!(A 0);
tuple_seq!(A 0, B 1);
tuple_seq!(A 0, B 1, C 2);
tuple_seq!(A 0, B 1, C 2, D 3);
tuple_seq!(A 0, B 1, C 2, D 3, E 4);
tuple_seq!(A 0, B 1, C 2, D 3, E 4, F 5);
tuple_seq!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
tuple_seq!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);
tuple_seq!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8);
tuple_seq!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9);
