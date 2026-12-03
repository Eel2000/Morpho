//! Leaf views: `text`, `button` and `spacer`.

use std::cell::RefCell;
use std::rc::Rc;

use super::{Cx, View};
use crate::layout::{Constraints, Insets, Modifier};
use crate::text::{TextStyle, TextSystem};
use crate::tree::{Content, Kind, NodeId};
use crate::Color;

fn text_kind(system: &Rc<dyn TextSystem>, text: &str, style: TextStyle) -> Kind {
    let system = system.clone();
    let text = text.to_owned();
    Kind::Leaf(Box::new(move |c: Constraints| {
        c.constrain(system.measure(&text, &style, c.max_w))
    }))
}

fn text_content(text: &str, style: TextStyle) -> Option<Content> {
    Some(Content::Text {
        text: text.to_owned(),
        style,
    })
}

/// A new leaf node that measures and draws `text`.
fn insert_text(cx: &mut Cx, text: &str, style: TextStyle) -> NodeId {
    let id = cx.tree.insert(text_kind(&cx.text, text, style));
    cx.tree.set_content(id, text_content(text, style));
    id
}

fn set_text(cx: &mut Cx, id: NodeId, text: &str, style: TextStyle) {
    let kind = text_kind(&cx.text, text, style);
    cx.tree.set_kind(id, kind);
    cx.tree.set_content(id, text_content(text, style));
}

/// A run of text.
pub struct Text {
    text: String,
    style: TextStyle,
}

/// A run of text: `text("Hello")`, `text(format!("Taps: {n}"))`.
pub fn text(text: impl Into<String>) -> Text {
    Text {
        text: text.into(),
        style: TextStyle::default(),
    }
}

impl Text {
    /// Font size in logical pixels.
    pub fn font_size(mut self, size: f32) -> Self {
        self.style.size = size;
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.style.color = color;
        self
    }

    pub fn bold(mut self) -> Self {
        self.style.bold = true;
        self
    }
}

impl View for Text {
    type State = NodeId;

    fn build(&self, cx: &mut Cx) -> (NodeId, NodeId) {
        let id = insert_text(cx, &self.text, self.style);
        (id, id)
    }

    fn rebuild(&self, prev: &Self, id: &mut NodeId, cx: &mut Cx) {
        if self.text != prev.text || self.style != prev.style {
            set_text(cx, *id, &self.text, self.style);
        }
    }

    fn teardown(&self, _id: NodeId, _cx: &mut Cx) {}

    fn node(id: &NodeId) -> NodeId {
        *id
    }
}

/// A tappable label with a filled, rounded background (Material 3 filled
/// button proportions). Native-looking styles come with M4.
pub struct Button {
    label: String,
    on_tap: RefCell<Option<Box<dyn FnMut()>>>,
}

/// A button: `button("Tap", move || count.update(|c| *c += 1))`.
///
/// The callback never makes the button rebuild: each pass simply stores the
/// latest closure.
pub fn button(label: impl Into<String>, on_tap: impl FnMut() + 'static) -> Button {
    Button {
        label: label.into(),
        on_tap: RefCell::new(Some(Box::new(on_tap))),
    }
}

const BUTTON_LABEL: TextStyle = TextStyle {
    size: 16.0,
    color: Color::WHITE,
    bold: true,
};

impl Button {
    fn take_callback(&self) -> Box<dyn FnMut()> {
        self.on_tap
            .borrow_mut()
            .take()
            .expect("a button value is built or rebuilt once")
    }
}

impl View for Button {
    type State = NodeId;

    fn build(&self, cx: &mut Cx) -> (NodeId, NodeId) {
        let id = insert_text(cx, &self.label, BUTTON_LABEL);
        cx.tree.set_modifiers(
            id,
            vec![
                Modifier::Padding(Insets::symmetric(24.0, 12.0)),
                Modifier::Background(Color::PRIMARY),
                Modifier::CornerRadius(20.0),
            ],
        );
        cx.taps
            .insert(id, Rc::new(RefCell::new(self.take_callback())));
        (id, id)
    }

    fn rebuild(&self, prev: &Self, id: &mut NodeId, cx: &mut Cx) {
        if self.label != prev.label {
            set_text(cx, *id, &self.label, BUTTON_LABEL);
        }
        if let Some(handler) = cx.taps.get(id) {
            *handler.borrow_mut() = self.take_callback();
        }
    }

    fn teardown(&self, id: NodeId, cx: &mut Cx) {
        cx.taps.remove(&id);
    }

    fn node(id: &NodeId) -> NodeId {
        *id
    }
}

/// Empty space that takes a share of the leftover room in a stack
/// (weight 1 unless changed with `.weight(..)`).
pub struct Spacer;

pub fn spacer() -> Spacer {
    Spacer
}

impl View for Spacer {
    type State = NodeId;

    fn build(&self, cx: &mut Cx) -> (NodeId, NodeId) {
        let id = cx.tree.insert(Kind::Spacer);
        (id, id)
    }

    fn rebuild(&self, _prev: &Self, _id: &mut NodeId, _cx: &mut Cx) {}

    fn teardown(&self, _id: NodeId, _cx: &mut Cx) {}

    fn node(id: &NodeId) -> NodeId {
        *id
    }
}
