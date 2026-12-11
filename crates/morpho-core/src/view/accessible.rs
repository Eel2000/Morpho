//! `.accessibility_label(..)` and friends: what a view says to screen
//! readers (see [`crate::accessibility`]).

use super::{Cx, View};
use crate::accessibility::{AccessibilityRole, Semantics};
use crate::tree::NodeId;

/// A view with what it says to screen readers. Chain the methods: each
/// sets one part.
#[derive(Debug)]
pub struct Accessible<V> {
    view: V,
    semantics: Semantics,
}

impl<V> Accessible<V> {
    pub(crate) fn new(view: V) -> Self {
        Accessible {
            view,
            semantics: Semantics::default(),
        }
    }

    /// What it is called, read instead of the text inside it.
    pub fn accessibility_label(mut self, label: impl Into<String>) -> Self {
        self.semantics.label = Some(label.into());
        self
    }

    /// Its value, read after its label ("50 percent").
    pub fn accessibility_value(mut self, value: impl Into<String>) -> Self {
        self.semantics.value = Some(value.into());
        self
    }

    /// What it does, read after a pause ("Opens the settings").
    pub fn accessibility_hint(mut self, hint: impl Into<String>) -> Self {
        self.semantics.hint = Some(hint.into());
        self
    }

    /// What it is (a heading, a button, a switch…).
    pub fn accessibility_role(mut self, role: AccessibilityRole) -> Self {
        self.semantics.role = Some(role);
        self
    }

    /// Not read at all, with what is inside it (decoration).
    pub fn accessibility_hidden(mut self, hidden: bool) -> Self {
        self.semantics.hidden = hidden;
        self
    }

    /// On or off, for a switch, a checkbox or a radio button.
    pub fn accessibility_checked(mut self, checked: bool) -> Self {
        self.semantics.checked = Some(checked);
        self
    }

    /// The chosen one of a group (a tab, a segment).
    pub fn accessibility_selected(mut self, selected: bool) -> Self {
        self.semantics.selected = Some(selected);
        self
    }
}

impl<V: View> View for Accessible<V> {
    type State = V::State;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (node, state) = self.view.build(cx);
        cx.tree.set_semantics(node, Some(self.semantics.clone()));
        (node, state)
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, state, cx);
        let node = V::node(state);
        if self.semantics != prev.semantics || cx.tree.semantics(node).is_none() {
            cx.tree.set_semantics(node, Some(self.semantics.clone()));
        }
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
