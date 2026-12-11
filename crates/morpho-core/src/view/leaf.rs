//! Leaf views: `text`, `image`, `button` and `spacer`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use super::any::{AnyView, AnyViewState};
use super::component::{queue, Pending};
use super::{Cx, IntoReactive, Reactive, View, ViewExt};
use crate::image::ImageData;
use crate::layout::{Constraints, Insets, Modifier};
use crate::runtime::Scope;
use crate::text::{TextAlign, TextStyle, TextSystem};
use crate::tree::{Content, Kind, NodeId};
use crate::{Color, Size};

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
    text: Reactive<String>,
    style: TextStyle,
}

/// A run of text: `text("Hello")`, `text(format!("Taps: {n}"))`.
///
/// Given state or a closure (`text(count)`, `text(rx!("Taps: {count}"))`), the
/// text updates by itself when that state changes, without re-running the
/// component (a deferred read, docs/dsl.md §4).
pub fn text(text: impl IntoReactive<String>) -> Text {
    Text {
        text: text.into_reactive(),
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

    /// A text style of the platform's type scale, at the system's font
    /// size: `text("Settings").font(Font::Title)`.
    pub fn font(mut self, font: crate::font::Font) -> Self {
        let (size, weight) = font.resolve();
        self.style.size = size;
        self.style.weight = weight.0;
        self
    }

    pub fn font_weight(mut self, weight: crate::font::FontWeight) -> Self {
        self.style.weight = weight.0;
        self
    }

    pub fn italic(mut self) -> Self {
        self.style.italic = true;
        self
    }

    /// A family bundled with `app(root).font(..)`; until one of that name
    /// is registered, the system's.
    pub fn font_family(mut self, name: &str) -> Self {
        self.style.family = Some(crate::font::family_id(name));
        self
    }

    /// Where lines sit in the text's box: centre a heading, or a label
    /// stretched with `.fill_max_width()`.
    pub fn text_align(mut self, align: TextAlign) -> Self {
        self.style.align = align;
        self
    }
}

/// A picture, scaled to fit the space it gets while keeping its aspect ratio
/// (MAUI's `AspectFit`). Its natural size is its pixel size; give it one with
/// `.height(..)`, `.width(..)` or `.size(..)`.
///
/// ```ignore
/// image(ImageData::png(include_bytes!("../assets/logo.png")).unwrap()).height(185.0)
/// image(Image::url("https://example.com/cat.jpg")).size(120.0, 120.0)
/// ```
///
/// An image from a URL is fetched by the [`ImageLoader`](super::ImageLoader)
/// provided above it and shows once it has arrived: until then, or if it
/// fails, it is empty and as large as its modifiers make it.
pub struct Image {
    source: ImageSource,
}

/// What an [`image`] shows: bytes the app has, or a URL.
#[derive(Clone, Debug, PartialEq)]
pub enum ImageSource {
    Data(ImageData),
    Url(String),
}

impl From<ImageData> for ImageSource {
    fn from(data: ImageData) -> Self {
        ImageSource::Data(data)
    }
}

impl Image {
    /// An image fetched from `url` (PNG or JPEG), through the
    /// [`ImageLoader`](super::ImageLoader) provided above it.
    pub fn url(url: impl Into<String>) -> ImageSource {
        ImageSource::Url(url.into())
    }

    fn inner(&self) -> AnyView {
        match &self.source {
            ImageSource::Data(data) => DataImage { data: data.clone() }.any(),
            ImageSource::Url(url) => super::url_image::url_image(url.clone()),
        }
    }
}

pub fn image(source: impl Into<ImageSource>) -> Image {
    Image {
        source: source.into(),
    }
}

impl View for Image {
    type State = (AnyView, AnyViewState);

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let inner = self.inner();
        let (node, state) = inner.build(cx);
        (node, (inner, state))
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        if self.source == prev.source {
            return;
        }
        let inner = self.inner();
        inner.rebuild(&state.0, &mut state.1, cx);
        state.0 = inner;
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        state.0.teardown(state.1, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        AnyView::node(&state.1)
    }
}

/// The picture itself: a leaf drawing the bytes.
pub(crate) struct DataImage {
    pub(crate) data: ImageData,
}

fn image_kind(data: &ImageData) -> Kind {
    let (w, h) = (data.width() as f32, data.height() as f32);
    Kind::Leaf(Box::new(move |c: Constraints| {
        // As large as allowed, up to the natural size, keeping the ratio;
        // then whatever the constraints insist on.
        let scale = (c.max_w / w).min(c.max_h / h).min(1.0);
        let mut size = Size::new(w * scale, h * scale);
        if size.height < c.min_h {
            size = Size::new((c.min_h * w / h).min(c.max_w), c.min_h);
        }
        if size.width < c.min_w {
            size = Size::new(c.min_w, (c.min_w * h / w).min(c.max_h));
        }
        c.constrain(size)
    }))
}

impl View for DataImage {
    type State = NodeId;

    fn build(&self, cx: &mut Cx) -> (NodeId, NodeId) {
        let id = cx.tree.insert(image_kind(&self.data));
        cx.tree
            .set_content(id, Some(Content::Image(self.data.clone())));
        (id, id)
    }

    fn rebuild(&self, prev: &Self, id: &mut NodeId, cx: &mut Cx) {
        if self.data != prev.data {
            cx.tree.set_kind(*id, image_kind(&self.data));
            cx.tree
                .set_content(*id, Some(Content::Image(self.data.clone())));
        }
    }

    fn teardown(&self, _id: NodeId, _cx: &mut Cx) {}

    fn node(id: &NodeId) -> NodeId {
        *id
    }
}

pub struct TextState {
    id: NodeId,
    /// Present while the text is a deferred read.
    effect: Option<Rc<TextEffect>>,
}

/// Re-reads a deferred text when the state it read changes, and updates the
/// node after `recompose`, without the component.
struct TextEffect {
    node: Cell<Option<NodeId>>,
    read: RefCell<Rc<dyn Fn() -> String>>,
    style: Cell<TextStyle>,
    pending: RefCell<Option<String>>,
    /// What the node shows now.
    shown: RefCell<(String, TextStyle)>,
    scope: RefCell<Option<Scope>>,
}

impl TextEffect {
    /// Runs the closure once now and returns the effect and its first text.
    fn start(read: Rc<dyn Fn() -> String>, style: TextStyle) -> (Rc<Self>, String) {
        let effect = Rc::new(TextEffect {
            node: Cell::new(None),
            read: RefCell::new(read),
            style: Cell::new(style),
            pending: RefCell::new(None),
            shown: RefCell::new((String::new(), style)),
            scope: RefCell::new(None),
        });
        let weak = Rc::downgrade(&effect);
        let scope = Scope::new(move || {
            let Some(effect) = weak.upgrade() else { return };
            let read = effect.read.borrow().clone();
            *effect.pending.borrow_mut() = Some(read());
            let queued: Weak<dyn Pending> = weak.clone();
            queue(queued);
        });
        *effect.scope.borrow_mut() = Some(scope);
        let first = effect.pending.borrow_mut().take().unwrap_or_default();
        *effect.shown.borrow_mut() = (first.clone(), style);
        (effect, first)
    }

    /// The parent rebuilt with a new closure: re-read now with it.
    fn restart(&self, read: Rc<dyn Fn() -> String>, style: TextStyle, cx: &mut Cx) {
        *self.read.borrow_mut() = read;
        self.style.set(style);
        if let Some(scope) = self.scope.borrow().as_ref() {
            scope.run();
        }
        self.apply(cx);
    }
}

impl Pending for TextEffect {
    fn apply(&self, cx: &mut Cx) {
        let (Some(node), Some(text)) = (self.node.get(), self.pending.borrow_mut().take()) else {
            return;
        };
        let style = self.style.get();
        let mut shown = self.shown.borrow_mut();
        if shown.0 != text || shown.1 != style {
            set_text(cx, node, &text, style);
            *shown = (text, style);
        }
    }
}

impl View for Text {
    type State = TextState;

    fn build(&self, cx: &mut Cx) -> (NodeId, TextState) {
        let state = match &self.text {
            Reactive::Value(text) => TextState {
                id: insert_text(cx, text, self.style),
                effect: None,
            },
            Reactive::Read(read) => {
                let (effect, first) = TextEffect::start(read.clone(), self.style);
                let id = insert_text(cx, &first, self.style);
                effect.node.set(Some(id));
                TextState {
                    id,
                    effect: Some(effect),
                }
            }
        };
        (state.id, state)
    }

    fn rebuild(&self, prev: &Self, state: &mut TextState, cx: &mut Cx) {
        match (&self.text, &prev.text) {
            (Reactive::Value(text), Reactive::Value(old)) => {
                if text != old || self.style != prev.style {
                    set_text(cx, state.id, text, self.style);
                }
            }
            (Reactive::Value(text), Reactive::Read(_)) => {
                state.effect = None; // stops the effect
                set_text(cx, state.id, text, self.style);
            }
            (Reactive::Read(read), _) => match &state.effect {
                Some(effect) => effect.restart(read.clone(), self.style, cx),
                None => {
                    let (effect, first) = TextEffect::start(read.clone(), self.style);
                    effect.node.set(Some(state.id));
                    set_text(cx, state.id, &first, self.style);
                    state.effect = Some(effect);
                }
            },
        }
    }

    fn teardown(&self, _state: TextState, _cx: &mut Cx) {}

    fn node(state: &TextState) -> NodeId {
        state.id
    }
}

/// A tappable label with a filled, rounded background (Material 3 filled
/// button proportions). Native-looking styles come with M4.
pub struct Button {
    label: String,
    role: Role,
    color: Color,
    label_color: Color,
    radius: f32,
    on_tap: RefCell<Option<Box<dyn FnMut()>>>,
}

/// A button: `button("Tap", move || count.update(|c| *c += 1))`.
///
/// The callback never makes the button rebuild: each pass simply stores the
/// latest closure.
pub fn button(label: impl Into<String>, on_tap: impl FnMut() + 'static) -> Button {
    Button {
        label: label.into(),
        role: Role::Normal,
        color: crate::theme::colors().primary,
        label_color: crate::theme::colors().on_primary,
        radius: 20.0,
        on_tap: RefCell::new(Some(Box::new(on_tap))),
    }
}

const BUTTON_LABEL: TextStyle = TextStyle {
    size: 16.0,
    color: Color::WHITE,
    bold: true,
    // Centred when the button is stretched (`.fill_max_width()`).
    align: TextAlign::Center,
    ..TextStyle::DEFAULT
};

impl Button {
    /// The fill colour (`Color::PRIMARY` by default). On a button this
    /// replaces its own background rather than adding one around it.
    pub fn background(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// The label colour (white by default).
    pub fn color(mut self, color: Color) -> Self {
        self.label_color = color;
        self
    }

    fn label_style(&self) -> TextStyle {
        TextStyle {
            color: self.label_color,
            ..BUTTON_LABEL
        }
    }

    /// Corner radius (20, a pill, by default).
    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    fn modifiers(&self) -> Vec<Modifier> {
        vec![
            Modifier::Padding(Insets::symmetric(24.0, 12.0)),
            Modifier::Background(self.color),
            Modifier::CornerRadius(self.radius),
            // Pressed, a button ripples in its label colour, as on Android.
            Modifier::Ripple(self.label_color),
        ]
    }

    /// What the button does, for alerts and confirmation dialogs: a
    /// destructive action is drawn in red, and the `Cancel` one is placed
    /// apart and runs when the dialog is dismissed. No effect on a button
    /// shown on its own.
    pub fn role(mut self, role: Role) -> Self {
        self.role = role;
        self
    }

    /// The label, role and callback, for a dialog that draws its own
    /// buttons.
    pub(crate) fn into_action(self) -> (String, Role, Box<dyn FnMut()>) {
        let on_tap = self.take_callback();
        (self.label, self.role, on_tap)
    }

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
        let id = insert_text(cx, &self.label, self.label_style());
        cx.tree.set_modifiers(id, self.modifiers());
        cx.taps
            .insert(id, Rc::new(RefCell::new(self.take_callback())));
        (id, id)
    }

    fn rebuild(&self, prev: &Self, id: &mut NodeId, cx: &mut Cx) {
        if self.label != prev.label || self.label_color != prev.label_color {
            set_text(cx, *id, &self.label, self.label_style());
        }
        if self.color != prev.color
            || self.radius != prev.radius
            || self.label_color != prev.label_color
        {
            cx.tree.set_modifiers(*id, self.modifiers());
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

/// What a button in a dialog does ([`Button::role`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Normal,
    /// Closes the dialog without doing anything. Back runs it.
    Cancel,
    /// Deletes or discards something: drawn in red.
    Destructive,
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
