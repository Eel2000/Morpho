//! Optional views: `cond.then(|| view)`.

use super::{Cx, View};
use crate::tree::{Kind, NodeId, SegmentId};
use crate::Size;

/// State of an `Option<V>` view.
pub struct OptionState<S> {
    branch: Branch<S>,
    /// An empty segment around the branch's node. What comes after it was
    /// written outside the option, and moves along when the branch changes.
    marker: SegmentId,
}

impl<S> std::fmt::Debug for OptionState<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OptionState")
            .field("marker", &self.marker)
            .finish_non_exhaustive()
    }
}

enum Branch<S> {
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
        let (id, branch) = match self {
            Some(view) => {
                let (id, state) = view.build(cx);
                (id, Branch::Some(state))
            }
            None => {
                let id = empty(cx);
                (id, Branch::None(id))
            }
        };
        let marker = cx.tree.add_segment(id, &[]);
        (id, OptionState { branch, marker })
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        if let (Some(new), Some(old), Branch::Some(s)) = (self, prev, &mut state.branch) {
            new.rebuild(old, s, cx);
            return;
        }
        if self.is_none() && prev.is_none() {
            return;
        }
        // The branch changed: tear down the old one and put a new node in its place.
        let old_id = Self::node(state);
        // A view with a transition leaves as a picture, drawn while it goes.
        let leaving = prev
            .as_ref()
            .and_then(|old| old.view_transition())
            .map(|t| (cx.tree.picture(old_id), t));
        let (new_id, new_state) = self.build(cx);
        let old_state = std::mem::replace(state, new_state);
        if let (Some(old), Branch::Some(s)) = (prev, old_state.branch) {
            old.teardown(s, cx);
        }
        cx.tree.replace_inside(old_id, old_state.marker, new_id);
        match (self, leaving) {
            (Some(new), _) => {
                if let Some(t) = new.view_transition() {
                    cx.tree.transition_in(new_id, t);
                }
            }
            (None, Some((ghost, t))) => cx.tree.transition_out(new_id, ghost, t),
            (None, None) => {}
        }
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        if let (Some(view), Branch::Some(s)) = (self, state.branch) {
            view.teardown(s, cx);
        }
    }

    fn node(state: &Self::State) -> NodeId {
        match &state.branch {
            Branch::Some(s) => V::node(s),
            Branch::None(id) => *id,
        }
    }
}
