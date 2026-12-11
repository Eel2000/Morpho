//! What screen readers get: nodes, labels, roles, and actions.

use std::rc::Rc;

use crate::accessibility::{AccessibilityAction, AccessibilityNode, AccessibilityRole};
use crate::prelude::*;
use crate::text::FixedWidthText;

fn app(root: impl View) -> App {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app.frame();
    app
}

fn find<'a>(nodes: &'a [AccessibilityNode], label: &str) -> &'a AccessibilityNode {
    nodes
        .iter()
        .find(|n| n.label == label)
        .unwrap_or_else(|| panic!("no node `{label}` in {:#?}", nodes))
}

#[test]
fn text_and_buttons_are_read_in_order() {
    let app = app(vstack((text("Hello"), button("Save", || {}))));
    let nodes = app.accessibility_nodes();
    let labels: Vec<&str> = nodes.iter().map(|n| n.label.as_str()).collect();
    assert_eq!(labels, ["Hello", "Save"]);
    assert_eq!(nodes[0].role, AccessibilityRole::Text);
    assert!(!nodes[0].actionable);
    assert_eq!(nodes[1].role, AccessibilityRole::Button);
    assert!(nodes[1].actionable);
    assert!(nodes[1].rect.width > 0.0 && nodes[1].rect.height > 0.0);
}

#[test]
fn a_tappable_row_reads_its_texts_as_one_and_keeps_inner_buttons() {
    let app = app(vstack((hstack((
        vstack((text("Ada Lovelace"), text("1842 followers"))),
        button("Follow", || {}),
    ))
    .clickable(|| {}),)));
    let nodes = app.accessibility_nodes();
    let row = find(&nodes, "Ada Lovelace, 1842 followers");
    assert_eq!(row.role, AccessibilityRole::Button);
    assert_eq!(find(&nodes, "Follow").role, AccessibilityRole::Button);
    assert_eq!(nodes.len(), 2, "the texts are not read again: {nodes:#?}");
}

#[test]
fn labels_hints_and_hidden_views() {
    let app = app(vstack((
        text("★")
            .clickable(|| {})
            .accessibility_label("Favourite")
            .accessibility_hint("Adds it to your list"),
        text("decoration").accessibility_hidden(true),
        text("Settings").accessibility_role(AccessibilityRole::Header),
    )));
    let nodes = app.accessibility_nodes();
    let star = find(&nodes, "Favourite");
    assert_eq!(star.hint, "Adds it to your list");
    assert!(star.actionable);
    assert!(nodes.iter().all(|n| n.label != "decoration"));
    assert_eq!(find(&nodes, "Settings").role, AccessibilityRole::Header);
}

#[test]
fn a_switch_says_it_is_on_and_a_double_tap_flips_it() {
    let on = State::new(false);
    let mut app = app(vstack((toggle("Wi-Fi", on),)));
    let switch = find(&app.accessibility_nodes(), "Wi-Fi").clone();
    assert_eq!(switch.role, AccessibilityRole::Switch);
    assert_eq!(switch.checked, Some(false));
    assert!(app.accessibility_action(switch.id, AccessibilityAction::Activate));
    assert!(on.get());
    app.frame();
    assert_eq!(
        find(&app.accessibility_nodes(), "Wi-Fi").checked,
        Some(true)
    );
}

#[test]
fn a_field_reads_its_label_and_text_and_a_double_tap_focuses_it() {
    let name = State::new(String::from("Ada"));
    let mut app = app(vstack((text_field(name).placeholder("Your name"),)));
    let field = find(&app.accessibility_nodes(), "Your name").clone();
    assert_eq!(field.role, AccessibilityRole::TextField);
    assert_eq!(field.value, "Ada");
    assert!(!field.focused);
    assert!(app.accessibility_action(field.id, AccessibilityAction::Activate));
    app.frame();
    assert!(find(&app.accessibility_nodes(), "Your name").focused);
}

#[test]
fn an_alert_hides_the_screen_under_it() {
    let show = State::new(true);
    let app =
        app(vstack((text("Behind"),)).alert(show, "Delete this photo?", [button("Delete", || {})]));
    let nodes = app.accessibility_nodes();
    assert!(nodes.iter().any(|n| n.label == "Delete this photo?"));
    assert!(nodes.iter().any(|n| n.label == "Delete"));
    assert!(nodes.iter().all(|n| n.label != "Behind"), "{nodes:#?}");
}

#[test]
fn a_gone_node_does_nothing() {
    let mut app = app(text("x"));
    assert!(!app.accessibility_action(u64::MAX, AccessibilityAction::Activate));
}
