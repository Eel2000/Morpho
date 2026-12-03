//! Children of stacks (tuples of views) and optional views.

use super::{Cx, View};
use crate::tree::{Kind, NodeId};
use crate::Size;

/// An ordered, fixed-shape list of child views: a tuple, such as
/// `(text("a"), button("b", f))`.
pub trait ViewSeq: 'static {
    type State: 'static;

    /// Builds every child and appends it to `parent`.
    fn build(&self, parent: NodeId, cx: &mut Cx) -> Self::State;
    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx);
    fn teardown(&self, state: Self::State, cx: &mut Cx);
}

macro_rules! tuple_seq {
    ($($v:ident $i:tt),+) => {
        impl<$($v: View),+> ViewSeq for ($($v,)+) {
            type State = ($($v::State,)+);

            fn build(&self, parent: NodeId, cx: &mut Cx) -> Self::State {
                ($({
                    let (id, state) = self.$i.build(cx);
                    cx.tree.append_child(parent, id);
                    state
                },)+)
            }

            fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
                $(self.$i.rebuild(&prev.$i, &mut state.$i, cx);)+
            }

            fn teardown(&self, state: Self::State, cx: &mut Cx) {
                $(self.$i.teardown(state.$i, cx);)+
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

/// State of an `Option<V>` view.
pub enum OptionState<S> {
    Some(S),
    /// An empty, zero-sized placeholder keeps the slot in the parent.
    None(NodeId),
}

fn empty(cx: &mut Cx) -> NodeId {
    cx.tree
        .insert(Kind::Leaf(Box::new(|c: crate::layout::Constraints| {
            c.constrain(Size::default())
        })))
}

/// `cond.then(|| view)`: shows the view or nothing. Changing between the two
/// builds a fresh subtree; state inside the old branch is dropped.
impl<V: View> View for Option<V> {
    type State = OptionState<V::State>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        match self {
            Some(view) => {
                let (id, state) = view.build(cx);
                (id, OptionState::Some(state))
            }
            None => {
                let id = empty(cx);
                (id, OptionState::None(id))
            }
        }
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        if let (Some(new), Some(old), OptionState::Some(s)) = (self, prev, &mut *state) {
            new.rebuild(old, s, cx);
            return;
        }
        if self.is_none() && prev.is_none() {
            return;
        }
        // The branch changed: tear down the old one and put a new node in its place.
        let old_id = Self::node(state);
        let (new_id, new_state) = self.build(cx);
        let old_state = std::mem::replace(state, new_state);
        if let (Some(old), OptionState::Some(s)) = (prev, old_state) {
            old.teardown(s, cx);
        }
        cx.tree.replace(old_id, new_id);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        if let (Some(view), OptionState::Some(s)) = (self, state) {
            view.teardown(s, cx);
        }
    }

    fn node(state: &Self::State) -> NodeId {
        match state {
            OptionState::Some(s) => V::node(s),
            OptionState::None(id) => *id,
        }
    }
}
