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
#[derive(Debug)]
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

    /// The text's colour.
    pub fn color(mut self, color: Color) -> Self {
        self.style.color = color;
        self
    }

    /// Bold text (weight 700).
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

    /// The text's weight, from `FontWeight::THIN` to `FontWeight::BLACK`.
    pub fn font_weight(mut self, weight: crate::font::FontWeight) -> Self {
        self.style.weight = weight.0;
        self
    }

    /// Italic text.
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

    /// Shows at most `lines` lines; text that needs more ends the last one
    /// with "…". A bar title, a row's subtitle.
    pub fn line_limit(mut self, lines: u16) -> Self {
        self.style.max_lines = lines;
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
#[derive(Debug)]
pub struct Image {
    source: ImageSource,
}

/// What an [`image`] shows: bytes the app has, or a URL.
#[derive(Clone, Debug, PartialEq)]
pub enum ImageSource {
    /// Decoded or encoded image bytes, in memory.
    Data(ImageData),
    /// An image fetched from this URL by the [`ImageLoader`](crate::view::ImageLoader) provided
    /// above it.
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

/// An image view: `image(ImageData::png(BYTES)?)` or `image(Image::url(..))`.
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

impl std::fmt::Debug for TextState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextState")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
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

/// A tappable label. Styled by [`ButtonStyle`] (filled by default), drawn
/// the way the current [`Look`](crate::env::Look) draws that style.
pub struct Button {
    label: String,
    role: Role,
    style: ButtonStyle,
    size: ButtonSize,
    disabled: bool,
    look: crate::env::Look,
    color: Option<Color>,
    label_color: Option<Color>,
    radius: Option<f32>,
    press: Option<super::PressEffect>,
    elevation: Option<f32>,
    on_tap: RefCell<Option<Box<dyn FnMut()>>>,
}

impl std::fmt::Debug for Button {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Button")
            .field("label", &self.label)
            .field("role", &self.role)
            .field("style", &self.style)
            .field("size", &self.size)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

/// A button: `button("Tap", move || count.update(|c| *c += 1))`.
///
/// The callback never makes the button rebuild: each pass simply stores the
/// latest closure.
pub fn button(label: impl Into<String>, on_tap: impl FnMut() + 'static) -> Button {
    Button {
        label: label.into(),
        role: Role::Normal,
        style: ButtonStyle::Filled,
        size: ButtonSize::Regular,
        disabled: false,
        look: crate::env::look(),
        color: None,
        label_color: None,
        radius: None,
        press: None,
        elevation: None,
        on_tap: RefCell::new(Some(Box::new(on_tap))),
    }
}

/// How a button is drawn (controls.md §4), from the most emphasis to the
/// least. Each look draws them its own way: on iOS, `Tonal` is
/// `.bordered`, `Filled` is `.borderedProminent` and `Text` and `Plain`
/// are `.borderless`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonStyle {
    /// The main action: a filled pill in the primary colour.
    #[default]
    Filled,
    /// A softer fill: Material's secondary container, or the tint at low
    /// opacity on iOS.
    Tonal,
    /// A light container raised off the screen by a shadow (Material's
    /// elevated button; on iOS a light button with a soft shadow).
    Elevated,
    /// A thin outline and no fill.
    Outlined,
    /// The label in the primary colour, with the press area around it.
    Text,
    /// Just the label, in the text colour, with no padding.
    Plain,
}

/// A button's size: padding and label size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    /// Less padding, a smaller label.
    Small,
    /// The usual size.
    #[default]
    Regular,
    /// More padding, a larger label.
    Large,
}

const BUTTON_LABEL: TextStyle = TextStyle {
    size: 16.0,
    color: Color::WHITE,
    bold: true,
    // Centred when the button is stretched (`.fill_max_width()`).
    align: TextAlign::Center,
    ..TextStyle::DEFAULT
};

/// What a button's style, role, size and state come to.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ButtonLook {
    fill: Option<Color>,
    border: Option<Color>,
    label: Color,
    ripple: Option<Color>,
    press: Option<super::PressEffect>,
    /// Material elevation in dp (0: none).
    elevation: f32,
    /// iOS's soft shadow.
    shadow: Option<super::Shadow>,
    padding: Insets,
    radius: f32,
    text_size: f32,
}

impl Button {
    /// The fill colour (the style's own by default). On a button this
    /// replaces its own background rather than adding one around it.
    pub fn background(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// The label colour (the style's own by default).
    pub fn color(mut self, color: Color) -> Self {
        self.label_color = Some(color);
        self
    }

    /// Corner radius (a pill by default).
    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
        self
    }

    /// How the button is drawn. See [`ButtonStyle`].
    pub fn button_style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }

    /// Smaller or larger than the regular size.
    pub fn button_size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// A disabled button is drawn faded (38 % on Material, the tertiary
    /// label colour on iOS) and ignores taps.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Lifts the button by `dp` of Material elevation (its shadows), on
    /// either look. By default elevated buttons sit at 1 on Material, and
    /// filled, tonal and elevated ones rise by 1 more while pressed.
    pub fn elevation(mut self, dp: f32) -> Self {
        self.elevation = Some(dp.max(0.0));
        self
    }

    /// How a press shows, instead of the style's own way. See
    /// [`PressEffect`](super::PressEffect).
    pub fn press_effect(mut self, effect: super::PressEffect) -> Self {
        self.press = Some(effect);
        self
    }

    /// What the button does. A destructive button is drawn in the error
    /// colour (red). In alerts and confirmation dialogs, the `Cancel` one is
    /// placed apart and runs when the dialog is dismissed.
    pub fn role(mut self, role: Role) -> Self {
        self.role = role;
        self
    }

    fn resolve(&self) -> ButtonLook {
        use crate::env::Look;
        let c = crate::theme::colors();
        let destructive = self.role == Role::Destructive;
        let (accent, on_accent) = if destructive {
            (c.error, c.on_error)
        } else {
            (c.primary, c.on_primary)
        };
        let (fill, border, label) = match (self.style, self.look) {
            (ButtonStyle::Filled, _) => (Some(accent), None, on_accent),
            (ButtonStyle::Tonal, Look::Material) if destructive => {
                (Some(c.error_container), None, c.on_error_container)
            }
            (ButtonStyle::Tonal, Look::Material) => {
                (Some(c.secondary_container), None, c.on_secondary_container)
            }
            (ButtonStyle::Tonal, Look::Cupertino) => (Some(accent.with_alpha(38)), None, accent),
            (ButtonStyle::Elevated, _) => (Some(c.surface_container_low), None, accent),
            (ButtonStyle::Outlined, Look::Material) => (None, Some(c.outline), accent),
            (ButtonStyle::Outlined, Look::Cupertino) => (None, Some(c.separator), accent),
            (ButtonStyle::Text, _) => (None, None, accent),
            (ButtonStyle::Plain, _) if destructive => (None, None, accent),
            (ButtonStyle::Plain, _) => (None, None, c.on_surface),
        };
        let (fill, border, label) = if self.disabled {
            match self.look {
                Look::Material => (
                    fill.map(|_| c.on_surface.with_alpha(31)),
                    border.map(|_| c.on_surface.with_alpha(31)),
                    c.on_surface.with_alpha(97),
                ),
                Look::Cupertino => (fill.map(|_| c.fill), border, c.on_surface.with_alpha(77)),
            }
        } else {
            (
                self.color.or(fill),
                border,
                self.label_color.unwrap_or(label),
            )
        };
        let (h, v, text_size) = match self.size {
            ButtonSize::Small => (16.0, 6.0, 14.0),
            ButtonSize::Regular => (24.0, 12.0, 16.0),
            ButtonSize::Large => (32.0, 16.0, 18.0),
        };
        let padding = match self.style {
            ButtonStyle::Plain => Insets::all(0.0),
            ButtonStyle::Text => Insets::symmetric(h / 2.0, v),
            _ => Insets::symmetric(h, v),
        };
        // Pressed, a filled button ripples in its label colour, as on
        // Android; the others in their accent.
        let ripple = (!self.disabled).then_some(if fill.is_some() { label } else { accent });
        // Buttons with a container: Material 3 Expressive's pressed shape
        // (the pill squares off a little) with the ripple; on iOS they
        // shrink a little and spring back, like iOS 26's controls.
        let contained = !matches!(self.style, ButtonStyle::Text | ButtonStyle::Plain);
        // Raised off the screen: Material's elevated button at level 1,
        // and on iOS a soft shadow under filled and elevated buttons. A
        // filled, tonal or elevated Material button rises one level more
        // while pressed.
        let raised = matches!(self.style, ButtonStyle::Elevated);
        let filled = matches!(
            self.style,
            ButtonStyle::Filled | ButtonStyle::Tonal | ButtonStyle::Elevated
        );
        let elevation = if self.disabled {
            0.0
        } else {
            self.elevation
                .unwrap_or(if raised && self.look == Look::Material {
                    1.0
                } else {
                    0.0
                })
        };
        let shadow = (!self.disabled
            && self.look == Look::Cupertino
            && self.elevation.is_none()
            && (raised || self.style == ButtonStyle::Filled))
            .then(super::Shadow::soft);
        let press = (!self.disabled).then(|| {
            self.press.unwrap_or(match self.look {
                Look::Material if contained => {
                    let mut effect = super::PressEffect::ripple();
                    if filled {
                        effect = effect.and(super::PressEffect::lift(1.0));
                    }
                    if crate::animation::motion_scheme()
                        == crate::animation::MotionScheme::Expressive
                    {
                        let corner = if self.size == ButtonSize::Large {
                            16.0
                        } else {
                            8.0
                        };
                        effect = effect.and(super::PressEffect::morph(corner));
                    }
                    effect
                }
                Look::Cupertino if contained => {
                    super::PressEffect::scale(0.96).and(super::PressEffect::dim(0.2))
                }
                look => super::PressEffect::platform(look),
            })
        });
        ButtonLook {
            fill,
            border,
            label,
            ripple,
            press,
            elevation,
            shadow,
            padding,
            radius: self.radius.unwrap_or(20.0),
            text_size,
        }
    }

    fn label_style(look: &ButtonLook) -> TextStyle {
        TextStyle {
            color: look.label,
            size: look.text_size,
            ..BUTTON_LABEL
        }
    }

    fn modifiers(look: &ButtonLook) -> Vec<Modifier> {
        let mut m = vec![Modifier::Padding(look.padding)];
        if let Some(fill) = look.fill {
            m.push(Modifier::Background(fill));
        }
        // Outside the fill, so the shadow is drawn first, under it.
        if look.elevation > 0.0 {
            m.push(Modifier::Elevation(look.elevation));
        }
        if let Some(shadow) = look.shadow {
            m.push(Modifier::Shadow(shadow));
        }
        if let Some(color) = look.border {
            m.push(Modifier::Border { width: 1.0, color });
        }
        m.push(Modifier::CornerRadius(look.radius));
        if let Some(color) = look.ripple {
            m.push(Modifier::Ripple(color));
        }
        if let Some(effect) = look.press {
            m.push(Modifier::Press(effect));
        }
        m
    }

    /// The label, role and callback, for a dialog that draws its own
    /// buttons.
    pub(crate) fn into_action(self) -> (String, Role, Box<dyn FnMut()>) {
        let on_tap = self.take_callback();
        (self.label, self.role, on_tap)
    }

    /// The callback, or one that does nothing while disabled (the button
    /// still takes the tap, so nothing under it gets it).
    fn take_callback(&self) -> Box<dyn FnMut()> {
        let on_tap = self
            .on_tap
            .borrow_mut()
            .take()
            .expect("a button value is built or rebuilt once");
        if self.disabled {
            Box::new(|| {})
        } else {
            on_tap
        }
    }
}

impl View for Button {
    type State = NodeId;

    fn build(&self, cx: &mut Cx) -> (NodeId, NodeId) {
        let look = self.resolve();
        let id = insert_text(cx, &self.label, Self::label_style(&look));
        cx.tree.set_modifiers(id, Self::modifiers(&look));
        cx.taps
            .insert(id, Rc::new(RefCell::new(self.take_callback())));
        (id, id)
    }

    fn rebuild(&self, prev: &Self, id: &mut NodeId, cx: &mut Cx) {
        let (look, before) = (self.resolve(), prev.resolve());
        if self.label != prev.label
            || look.label != before.label
            || look.text_size != before.text_size
        {
            set_text(cx, *id, &self.label, Self::label_style(&look));
        }
        if look != before {
            cx.tree.set_modifiers(*id, Self::modifiers(&look));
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
    /// An ordinary action.
    #[default]
    Normal,
    /// Closes the dialog without doing anything. Back runs it.
    Cancel,
    /// Deletes or discards something: drawn in red.
    Destructive,
}

/// Empty space that takes a share of the leftover room in a stack
/// (weight 1 unless changed with `.weight(..)`).
#[derive(Debug)]
pub struct Spacer;

/// Empty space that takes a share of the leftover room in a stack.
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

#[cfg(test)]
#[path = "../app/button_tests.rs"]
mod button_tests;
