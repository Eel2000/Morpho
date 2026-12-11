//! The screen reader's view of the app: [`App::accessibility_nodes`] and
//! [`App::accessibility_action`] (see [`crate::accessibility`]).

use super::App;
use crate::accessibility::{AccessibilityAction, AccessibilityNode, AccessibilityRole};
use crate::tree::{Content, NodeId};
use crate::Rect;

impl App {
    /// What a screen reader reads, in reading order: the window's views,
    /// or only the topmost modal layer (a sheet, an alert) while one is
    /// shown. Call it after [`App::frame`].
    pub fn accessibility_nodes(&self) -> Vec<AccessibilityNode> {
        let mut out = Vec::new();
        // Input roots are topmost first; read bottom to top.
        for (root, _) in self.input_roots().into_iter().rev() {
            self.collect(root, &mut out);
        }
        out
    }

    /// Performs a screen reader's action on node `id` (from
    /// [`App::accessibility_nodes`]): a double tap taps the view, or focuses
    /// the field. False if the node is gone or does nothing.
    pub fn accessibility_action(&mut self, id: u64, action: AccessibilityAction) -> bool {
        let node = NodeId::from_bits(id);
        if !self.cx.tree.contains(node) {
            return false;
        }
        match action {
            AccessibilityAction::Activate => {
                if matches!(self.cx.tree.content(node), Some(Content::Field(_))) {
                    let r = self.cx.tree.frame(node);
                    self.tap_field(node, r.x + r.width / 2.0, r.y + r.height / 2.0);
                    self.repaint();
                    return true;
                }
                let Some(handler) = self.cx.tap_handler(node).cloned() else {
                    return false;
                };
                (handler.borrow_mut())();
                self.close_swipes();
                self.tapped = true;
                self.repaint();
                true
            }
        }
    }

    /// Whether `id` is read as a node of its own rather than as part of the
    /// node around it.
    fn is_element(&self, id: NodeId) -> bool {
        let tree = &self.cx.tree;
        self.cx.tap_handler(id).is_some()
            || matches!(tree.content(id), Some(Content::Field(_)))
            || tree.semantics(id).is_some_and(|s| s.names_a_node())
    }

    /// Skipped with what is inside it: hidden, not taking input (a covered
    /// screen), or hidden from screen readers.
    fn skipped(&self, id: NodeId) -> bool {
        let tree = &self.cx.tree;
        let (hidden, inert) = tree.hidden_or_inert(id);
        hidden || inert || tree.semantics(id).is_some_and(|s| s.hidden)
    }

    fn collect(&self, id: NodeId, out: &mut Vec<AccessibilityNode>) {
        if self.skipped(id) {
            return;
        }
        let tree = &self.cx.tree;
        if self.is_element(id) {
            // Its own node, labelled with the text inside it; the elements
            // inside it (a button in a row) come after it.
            let mut texts = Vec::new();
            let mut inner = Vec::new();
            for &child in tree.children(id) {
                self.merge(child, &mut texts, &mut inner);
            }
            if let Some(node) = self.node_for(id, texts.join(", ")) {
                out.push(node);
            }
            out.extend(inner);
            return;
        }
        if let Some(Content::Text { text, .. }) = tree.content(id) {
            if !text.trim().is_empty() {
                out.push(self.plain(id, text.clone(), AccessibilityRole::Text));
            }
        }
        for &child in tree.children(id) {
            self.collect(child, out);
        }
    }

    /// The text of `id` and its descendants for the element around them;
    /// elements among them go to `inner` as nodes of their own.
    fn merge(&self, id: NodeId, texts: &mut Vec<String>, inner: &mut Vec<AccessibilityNode>) {
        if self.skipped(id) {
            return;
        }
        if self.is_element(id) {
            self.collect(id, inner);
            return;
        }
        let tree = &self.cx.tree;
        if let Some(label) = tree.semantics(id).and_then(|s| s.label.clone()) {
            texts.push(label);
            return;
        }
        if let Some(Content::Text { text, .. }) = tree.content(id) {
            if !text.trim().is_empty() {
                texts.push(text.clone());
            }
        }
        for &child in tree.children(id) {
            self.merge(child, texts, inner);
        }
    }

    fn plain(&self, id: NodeId, label: String, role: AccessibilityRole) -> AccessibilityNode {
        let sem = self.cx.tree.semantics(id);
        AccessibilityNode {
            id: id.to_bits(),
            rect: self.rect_of(id),
            role: sem.and_then(|s| s.role).unwrap_or(role),
            label: sem.and_then(|s| s.label.clone()).unwrap_or(label),
            value: sem.and_then(|s| s.value.clone()).unwrap_or_default(),
            hint: sem.and_then(|s| s.hint.clone()).unwrap_or_default(),
            checked: sem.and_then(|s| s.checked),
            selected: sem.and_then(|s| s.selected).unwrap_or(false),
            actionable: false,
            focused: false,
            secure: false,
        }
    }

    /// The node for element `id`, `merged` being the text inside it. None
    /// for a tappable view with nothing to read (an unlabelled icon).
    fn node_for(&self, id: NodeId, merged: String) -> Option<AccessibilityNode> {
        let tree = &self.cx.tree;
        if let Some(Content::Field(field)) = tree.content(id) {
            let (label, value, secure, below) = field.0.accessibility();
            let mut node = self.plain(id, label, AccessibilityRole::TextField);
            node.value = value;
            node.secure = secure;
            node.focused = field.0.focused.get();
            node.actionable = true;
            if node.hint.is_empty() {
                node.hint = below;
            }
            return Some(node);
        }
        let tappable = self.cx.tap_handler(id).is_some();
        let own = match tree.content(id) {
            Some(Content::Text { text, .. }) => text.clone(),
            _ => String::new(),
        };
        let text = [own, merged]
            .into_iter()
            .filter(|t| !t.trim().is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        let role = if tappable {
            AccessibilityRole::Button
        } else {
            AccessibilityRole::Text
        };
        let mut node = self.plain(id, text, role);
        node.actionable = tappable;
        if node.label.trim().is_empty() && node.value.is_empty() {
            return None;
        }
        Some(node)
    }

    /// Where `id` is on the window (its frame, which includes its padding).
    fn rect_of(&self, id: NodeId) -> Rect {
        self.cx.tree.frame(id)
    }
}

#[cfg(test)]
#[path = "accessibility_tests.rs"]
mod tests;
