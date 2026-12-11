//! `menu`: a button that opens a short list of actions next to it, Material
//! 3's dropdown menu or the iOS pull-down menu (docs/controls.md §6,
//! docs/app-basics.md §11).
//!
//! ```ignore
//! menu(Glyph::MORE, [
//!     button("Edit", edit),
//!     button("Delete", delete).role(Role::Destructive),
//! ])
//! ```
//!
//! **In the tree** the list is a presented layer (§2.1) that takes the
//! input while it shows, so a tap outside closes it and reaches nothing
//! below; back closes it too. The layer lays the list out at the window's
//! top left; after layout the app moves it next to the button
//! (`app/popup.rs`), below it, or above when there is no room.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::any::{AnyView, AnyViewState};
use super::label::Label;
use super::{
    component, glyph_icon, hstack, text, tinted, vstack, zstack, Button, Cx, Glyph, Icon, Present,
    Role, Text, View, ViewExt,
};
use crate::env::{look, Look};
use crate::layer::{Appearance, Curve, LayerStyle, Timing};
use crate::layout::{Align, Alignment, Insets};
use crate::runtime::{remember, state, State};
use crate::tree::NodeId;
use crate::Color;

pub(crate) mod material {
    use crate::theme::colors;
    use crate::Color;
    pub fn container() -> Color {
        colors().surface_container
    }
    pub const EDGE: Color = Color::rgba(0, 0, 0, 24);
    pub fn on_surface() -> Color {
        colors().on_surface
    }
    pub fn on_surface_variant() -> Color {
        colors().on_surface_variant
    }
    pub fn primary() -> Color {
        colors().primary
    }
    pub fn error() -> Color {
        colors().error
    }
}

pub(crate) mod cupertino {
    use crate::theme::{colors, light_dark};
    use crate::Color;
    pub fn menu() -> Color {
        light_dark(Color::rgb(0xF2, 0xF2, 0xF2), Color::rgb(0x25, 0x25, 0x25))
    }
    pub const EDGE: Color = Color::rgba(0, 0, 0, 20);
    pub fn separator() -> Color {
        colors().outline
    }
    pub fn label() -> Color {
        colors().on_surface
    }
    pub fn blue() -> Color {
        colors().primary
    }
    pub fn red() -> Color {
        colors().error
    }
    /// `UIMenu`'s width.
    pub const WIDTH: f32 = 250.0;
}

/// What opens a [`menu`]: an icon, a word, or a [`Label`].
#[derive(Clone, Debug, PartialEq)]
pub enum MenuTrigger {
    /// An icon button (the "more" dots).
    Icon(Icon),
    /// A text button.
    Text(String),
    /// An icon and a text.
    Label(Label),
}

impl From<Glyph> for MenuTrigger {
    fn from(glyph: Glyph) -> Self {
        MenuTrigger::Icon(glyph.into())
    }
}

impl From<Icon> for MenuTrigger {
    fn from(icon: Icon) -> Self {
        MenuTrigger::Icon(icon)
    }
}

impl From<&str> for MenuTrigger {
    fn from(text: &str) -> Self {
        MenuTrigger::Text(text.to_string())
    }
}

impl From<String> for MenuTrigger {
    fn from(text: String) -> Self {
        MenuTrigger::Text(text)
    }
}

impl From<Label> for MenuTrigger {
    fn from(label: Label) -> Self {
        MenuTrigger::Label(label)
    }
}

/// The buttons of a [`menu`]: an array or a `Vec`, or a tuple.
pub trait MenuItems {
    /// The menu's items as buttons.
    fn into_buttons(self) -> Vec<Button>;
}

impl MenuItems for Vec<Button> {
    fn into_buttons(self) -> Vec<Button> {
        self
    }
}

impl<const N: usize> MenuItems for [Button; N] {
    fn into_buttons(self) -> Vec<Button> {
        self.into()
    }
}

macro_rules! menu_tuple {
    ($($v:ident),+) => {
        impl MenuItems for ($(button_type!($v),)+) {
            fn into_buttons(self) -> Vec<Button> {
                let ($($v,)+) = self;
                vec![$($v),+]
            }
        }
    };
}

macro_rules! button_type {
    ($v:ident) => {
        Button
    };
}

menu_tuple!(a);
menu_tuple!(a, b);
menu_tuple!(a, b, c);
menu_tuple!(a, b, c, d);
menu_tuple!(a, b, c, d, e);
menu_tuple!(a, b, c, d, e, f);
menu_tuple!(a, b, c, d, e, f, g);
menu_tuple!(a, b, c, d, e, f, g, h);

type Run = Rc<RefCell<Box<dyn FnMut()>>>;

/// One row of a menu: what a button said.
pub(crate) struct MenuAction {
    pub(crate) title: String,
    pub(crate) role: Role,
    pub(crate) run: Run,
}

pub(crate) fn actions(items: Vec<Button>) -> Vec<MenuAction> {
    items
        .into_iter()
        .map(|b| {
            let (title, role, run) = b.into_action();
            MenuAction {
                title,
                role,
                run: Rc::new(RefCell::new(run)),
            }
        })
        .collect()
}

/// A button that opens a list of actions: see [`menu`].
pub struct Menu {
    trigger: MenuTrigger,
    actions: Rc<Vec<MenuAction>>,
}

impl std::fmt::Debug for Menu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Menu")
            .field("trigger", &self.trigger)
            .finish_non_exhaustive()
    }
}

/// A button showing `trigger` that opens `items` next to it. Tapping an
/// item closes the menu and runs it; a tap outside or back closes it.
/// `Role::Destructive` items are red.
pub fn menu(trigger: impl Into<MenuTrigger>, items: impl MenuItems) -> Menu {
    Menu {
        trigger: trigger.into(),
        actions: Rc::new(actions(items.into_buttons())),
    }
}

impl Menu {
    fn inner(&self) -> AnyView {
        let (trigger, actions) = (self.trigger.clone(), self.actions.clone());
        component(move || {
            let open = state(false);
            let look = look();
            let rows = actions
                .iter()
                .map(|a| PopupRow {
                    title: a.title.clone(),
                    role: a.role,
                    checked: None,
                    run: a.run.clone(),
                })
                .collect();
            anchored(trigger_view(&trigger, look), open, rows, look)
        })
        .any()
    }
}

impl View for Menu {
    type State = (AnyView, AnyViewState);

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let inner = self.inner();
        let (node, state) = inner.build(cx);
        (node, (inner, state))
    }

    fn rebuild(&self, _prev: &Self, state: &mut Self::State, cx: &mut Cx) {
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

/// The button: an icon in a 48 dp (44 pt) target, or tinted text.
fn trigger_view(trigger: &MenuTrigger, look: Look) -> AnyView {
    let tint = match look {
        Look::Material => material::on_surface_variant(),
        Look::Cupertino => cupertino::blue(),
    };
    match (trigger, look) {
        (MenuTrigger::Icon(icon), Look::Material) => tinted(icon, tint, 24.0)
            .padding(12.0)
            .corner_radius(24.0)
            .any(),
        (MenuTrigger::Icon(icon), Look::Cupertino) => tinted(icon, tint, 22.0).padding(11.0).any(),
        (MenuTrigger::Text(title), Look::Material) => text(title.clone())
            .font_size(14.0)
            .color(material::primary())
            .padding_insets(Insets::symmetric(12.0, 10.0))
            .any(),
        (MenuTrigger::Text(title), Look::Cupertino) => text(title.clone())
            .font_size(17.0)
            .color(cupertino::blue())
            .padding_insets(Insets::symmetric(8.0, 11.0))
            .any(),
        (MenuTrigger::Label(label), _) => label
            .clone()
            .padding_insets(Insets::symmetric(12.0, 10.0))
            .any(),
    }
}

// --- The list, shared with `picker` ---------------------------------------

/// A row of a popup list.
pub(crate) struct PopupRow {
    pub(crate) title: String,
    pub(crate) role: Role,
    /// For a picker: whether this row is the current value.
    pub(crate) checked: Option<bool>,
    pub(crate) run: Run,
}

/// Where the app finds a popup's button and list after layout, to put the
/// list next to the button.
#[doc(hidden)]
pub struct PopupCtl {
    pub(crate) anchor: Cell<Option<NodeId>>,
    pub(crate) list: Cell<Option<NodeId>>,
    pub(crate) look: Cell<Look>,
}

/// `anchor` opens (`open`) a list of `rows` on a layer placed next to it.
pub(crate) fn anchored(
    anchor: AnyView,
    open: State<bool>,
    rows: Vec<PopupRow>,
    look: Look,
) -> AnyView {
    let ctl = remember(|| {
        Rc::new(PopupCtl {
            anchor: Cell::new(None),
            list: Cell::new(None),
            look: Cell::new(look),
        })
    });
    ctl.look.set(look);
    let button = Mark {
        view: anchor.clickable(move || open.set(true)).any(),
        slot: Slot::Anchor(ctl.clone()),
    };
    let list = open.get().then(|| Mark {
        view: popup_list(rows, open, look),
        slot: Slot::List(ctl.clone()),
    });
    Present::new(button, list, popup_style(look), move || open.set(false)).any()
}

/// Opaque to taps outside it (which close it), closed by back; it grows in
/// from a little smaller and fades in.
fn popup_style(look: Look) -> LayerStyle {
    let (hidden, enter, exit) = match look {
        Look::Material => (
            Appearance {
                scale: 0.85,
                opacity: 0.0,
                ..Appearance::SHOWN
            },
            Timing::new(0.15, Curve::EMPHASIZED_DECELERATE),
            Timing::new(0.1, Curve::EMPHASIZED_ACCELERATE),
        ),
        Look::Cupertino => (
            Appearance {
                scale: 0.6,
                opacity: 0.0,
                ..Appearance::SHOWN
            },
            Timing::new(0.3, Curve::IOS_EASE_OUT),
            Timing::new(0.2, Curve::IOS_EASE_OUT),
        ),
    };
    LayerStyle {
        alignment: Alignment::TOP_START,
        modal: true,
        scrim: None,
        dismiss_on_scrim_tap: true,
        dismiss_on_back: true,
        ignores_safe_area: true,
        hidden,
        enter,
        exit,
    }
}

/// Material: 112 to 280 dp wide in steps of 56, as wide as the longest
/// title needs (estimated from its length: rows fill the list's width, so
/// the list cannot take its width from them). iOS: 250 pt, like `UIMenu`.
fn list_width(rows: &[PopupRow], look: Look) -> f32 {
    match look {
        Look::Material => {
            let longest = rows
                .iter()
                .map(|r| r.title.chars().count() + if r.checked.is_some() { 4 } else { 0 })
                .max()
                .unwrap_or(0);
            let want = longest as f32 * 8.5 + 24.0;
            ((want / 56.0).ceil() * 56.0).clamp(112.0, 280.0)
        }
        Look::Cupertino => cupertino::WIDTH,
    }
}

fn popup_list(rows: Vec<PopupRow>, open: State<bool>, look: Look) -> AnyView {
    let width = list_width(&rows, look);
    let count = rows.len();
    let views: Vec<AnyView> = rows
        .into_iter()
        .enumerate()
        .map(|(i, row)| {
            let run = row.run.clone();
            let tap = move || {
                open.set(false);
                (run.borrow_mut())();
            };
            match look {
                Look::Material => material_row(&row).fill_max_width().clickable(tap).any(),
                Look::Cupertino => {
                    let separator = (i + 1 < count).then(|| {
                        zstack(Vec::<Text>::new())
                            .background(cupertino::separator())
                            .height(0.5)
                            .fill_max_width()
                    });
                    vstack((
                        // iOS menu rows turn grey while pressed rather
                        // than dimming.
                        cupertino_row(&row)
                            .fill_max_width()
                            .clickable(tap)
                            .press_effect(super::PressEffect::highlight(
                                crate::theme::colors().fill,
                            )),
                        separator,
                    ))
                    .any()
                }
            }
        })
        .collect();
    match look {
        Look::Material => vstack(views)
            .padding_insets(Insets::symmetric(0.0, 8.0))
            .width(width)
            .background(material::container())
            .border(1.0, material::EDGE)
            .shadow(
                crate::view::Shadow::new(Color::rgba(0, 0, 0, 40))
                    .offset(0.0, 2.0)
                    .blur(6.0),
            )
            .corner_radius(4.0)
            .any(),
        Look::Cupertino => vstack(views)
            .width(width)
            .background(cupertino::menu())
            .border(0.5, cupertino::EDGE)
            .shadow(
                crate::view::Shadow::new(Color::rgba(0, 0, 0, 36))
                    .offset(0.0, 6.0)
                    .blur(16.0),
            )
            .corner_radius(13.0)
            .any(),
    }
}

/// 48 dp tall, the title 12 dp in; a check before it in a picker.
fn material_row(row: &PopupRow) -> impl View {
    let color = match row.role {
        Role::Destructive => material::error(),
        _ => material::on_surface(),
    };
    let check = row.checked.map(|on| {
        zstack(on.then(|| glyph_icon(Glyph::CHECK.color(material::on_surface()), 24.0))).width(24.0)
    });
    // A missing check still takes a gap in a stack: no check, no gap.
    let gap = if check.is_some() { 12.0 } else { 0.0 };
    hstack((check, text(row.title.clone()).font_size(16.0).color(color)))
        .spacing(gap)
        .alignment(Align::Center)
        .padding_insets(Insets::symmetric(12.0, 0.0))
        .height(48.0)
}

/// 44 pt tall, the title 16 pt in; a check before it in a picker.
fn cupertino_row(row: &PopupRow) -> impl View {
    let color = match row.role {
        Role::Destructive => cupertino::red(),
        _ => cupertino::label(),
    };
    let check = row.checked.map(|on| {
        zstack(on.then(|| glyph_icon(Glyph::CHECK.color(cupertino::label()), 18.0))).width(18.0)
    });
    let gap = if check.is_some() { 8.0 } else { 0.0 };
    hstack((check, text(row.title.clone()).font_size(17.0).color(color)))
        .spacing(gap)
        .alignment(Align::Center)
        .padding_insets(Insets::symmetric(16.0, 0.0))
        .height(44.0)
}

// --- Marking nodes ----------------------------------------------------------

enum Slot {
    Anchor(Rc<PopupCtl>),
    List(Rc<PopupCtl>),
}

/// A view whose node is written to its popup's control: the button's, or
/// the list's (which also makes the app place it).
struct Mark {
    view: AnyView,
    slot: Slot,
}

impl Mark {
    fn note(&self, node: NodeId, cx: &mut Cx) {
        match &self.slot {
            Slot::Anchor(ctl) => ctl.anchor.set(Some(node)),
            Slot::List(ctl) => {
                if ctl.list.replace(Some(node)).is_none() {
                    cx.popups.push(Rc::downgrade(ctl));
                }
            }
        }
    }
}

impl View for Mark {
    type State = AnyViewState;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (node, state) = self.view.build(cx);
        self.note(node, cx);
        (node, state)
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, state, cx);
        self.note(AnyView::node(state), cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        if let Slot::List(ctl) = &self.slot {
            ctl.list.set(None);
        }
        self.view.teardown(state, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        AnyView::node(state)
    }
}
