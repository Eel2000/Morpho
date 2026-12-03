//! Optional views: `cond.then(|| view)`.

use super::{Cx, View};
use crate::tree::{Kind, NodeId};
use crate::Size;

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
