//! Accessibility (docs/polish.md §11): what screen readers (TalkBack on
//! Android, VoiceOver on iOS) see of an app that Skia draws.
//!
//! The app gives the host a flat list of [`AccessibilityNode`]s in reading
//! order, built from the control tree after each frame
//! ([`App::accessibility_nodes`](crate::app::App::accessibility_nodes)):
//!
//! - a tappable view (a button, a `.clickable` row) is one node, labelled
//!   with the text inside it unless it says otherwise;
//! - a text field is one node, with its label and its text;
//! - text outside them is read as it is;
//! - controls say what they are (a switch, a checkbox, a slider, a tab) and
//!   their state;
//! - images are skipped unless they are given a label.
//!
//! Views add to it with `.accessibility_label(..)`, `.accessibility_hint(..)`,
//! `.accessibility_value(..)`, `.accessibility_role(..)` and
//! `.accessibility_hidden(true)`. The host performs a screen reader's
//! double tap with
//! [`App::accessibility_action`](crate::app::App::accessibility_action).

use crate::Rect;

/// What a node is, for the screen reader to announce.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccessibilityRole {
    /// Text or a group, read as it is.
    #[default]
    Text,
    /// A heading (a screen's title): screen readers can jump between them.
    Header,
    /// Something that acts when tapped.
    Button,
    /// A link to another page or site.
    Link,
    /// A picture, read by its label.
    Image,
    /// An editable field.
    TextField,
    /// An on / off switch.
    Switch,
    /// A checkbox.
    Checkbox,
    /// One choice of a group.
    RadioButton,
    /// A value along a track.
    Slider,
    /// One of a tab bar's tabs.
    Tab,
    /// How far something has got.
    ProgressBar,
}

impl AccessibilityRole {
    /// A short stable name, for the hosts.
    pub fn name(self) -> &'static str {
        match self {
            AccessibilityRole::Text => "text",
            AccessibilityRole::Header => "header",
            AccessibilityRole::Button => "button",
            AccessibilityRole::Link => "link",
            AccessibilityRole::Image => "image",
            AccessibilityRole::TextField => "textfield",
            AccessibilityRole::Switch => "switch",
            AccessibilityRole::Checkbox => "checkbox",
            AccessibilityRole::RadioButton => "radio",
            AccessibilityRole::Slider => "slider",
            AccessibilityRole::Tab => "tab",
            AccessibilityRole::ProgressBar => "progress",
        }
    }
}

/// What a view says about itself, set with the `.accessibility_*`
/// modifiers. Every part is optional: what is not set comes from the view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Semantics {
    /// What it is called, read first.
    pub label: Option<String>,
    /// Its value (a slider's percentage, a field's text).
    pub value: Option<String>,
    /// What it does, read after a pause.
    pub hint: Option<String>,
    /// What kind of control it is.
    pub role: Option<AccessibilityRole>,
    /// Not read at all, with what is inside it (decoration).
    pub hidden: bool,
    /// On or off (a switch, a checkbox, a radio button).
    pub checked: Option<bool>,
    /// The chosen one of a group (a tab, a segment).
    pub selected: Option<bool>,
}

impl Semantics {
    /// Whether it makes its view a node of its own.
    pub(crate) fn names_a_node(&self) -> bool {
        self.label.is_some() || self.role.is_some()
    }
}

/// One thing a screen reader reads, in window coordinates (logical pixels).
#[derive(Clone, Debug, PartialEq)]
pub struct AccessibilityNode {
    /// Stable while the view exists: pass it back to
    /// [`App::accessibility_action`](crate::app::App::accessibility_action).
    pub id: u64,
    /// Where it is, in window coordinates.
    pub rect: Rect,
    /// What kind of control it is.
    pub role: AccessibilityRole,
    /// What it is called.
    pub label: String,
    /// Its value.
    pub value: String,
    /// What it does.
    pub hint: String,
    /// On or off, for a switch, a checkbox or a radio button.
    pub checked: Option<bool>,
    /// Whether it is the chosen one of its group.
    pub selected: bool,
    /// A double tap does something (it taps it, or focuses the field).
    pub actionable: bool,
    /// A text field that has the keyboard.
    pub focused: bool,
    /// Masked text (a password).
    pub secure: bool,
}

/// What a screen reader asks a node to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessibilityAction {
    /// A double tap: tap the view, or focus the field.
    Activate,
}

/// The nodes as one string for a host across JNI: one line per node, fields
/// separated by U+001F (unit separator), in this order: id, x, y, width,
/// height, role, flags (`a` actionable, `c` checked, `u` unchecked, `s`
/// selected, `f` focused, `p` secure), label, value, hint. Line breaks and
/// separators inside texts become spaces.
pub fn encode(nodes: &[AccessibilityNode]) -> String {
    let clean = |s: &str| s.replace(['\n', '\r', '\u{1f}'], " ");
    let mut out = String::new();
    for n in nodes {
        let mut flags = String::new();
        if n.actionable {
            flags.push('a');
        }
        match n.checked {
            Some(true) => flags.push('c'),
            Some(false) => flags.push('u'),
            None => {}
        }
        if n.selected {
            flags.push('s');
        }
        if n.focused {
            flags.push('f');
        }
        if n.secure {
            flags.push('p');
        }
        let fields = [
            n.id.to_string(),
            format!("{}", n.rect.x),
            format!("{}", n.rect.y),
            format!("{}", n.rect.width),
            format!("{}", n.rect.height),
            n.role.name().to_string(),
            flags,
            clean(&n.label),
            clean(&n.value),
            clean(&n.hint),
        ];
        out.push_str(&fields.join("\u{1f}"));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nodes_encode_one_per_line() {
        let node = AccessibilityNode {
            id: 7,
            rect: Rect::new(1.0, 2.0, 30.0, 40.0),
            role: AccessibilityRole::Switch,
            label: "Wi-Fi\non".into(),
            value: String::new(),
            hint: "Double tap to toggle".into(),
            checked: Some(true),
            selected: false,
            actionable: true,
            focused: false,
            secure: false,
        };
        let line = encode(&[node]);
        let fields: Vec<&str> = line.trim_end().split('\u{1f}').collect();
        assert_eq!(
            fields,
            [
                "7",
                "1",
                "2",
                "30",
                "40",
                "switch",
                "ac",
                "Wi-Fi on",
                "",
                "Double tap to toggle"
            ]
        );
    }
}
