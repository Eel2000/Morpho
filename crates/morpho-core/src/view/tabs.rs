//! `tab_view`: screens side by side behind a bar at the bottom, one shown at
//! a time (docs/controls.md §4, docs/app-basics.md §11).
//!
//! ```ignore
//! tab_view((
//!     tab("Home", Glyph::HOME, home()),
//!     tab("Search", Glyph::SEARCH, search()),
//!     tab("Profile", Glyph::PERSON, profile()).badge(rx!(unread.get())),
//! ))
//! .selection(current_tab)
//! ```
//!
//! **In the tree** the tabs' screens are children of one `zstack`, all built
//! once and kept: a screen that is not selected is hidden (not painted, no
//! input, its stack ignored by back) but keeps its state, its tasks, its
//! navigation stack and its scroll positions. The bar is a component of its
//! own that reads the selection and the badges.

use std::rc::Rc;

use super::any::{AnyView, AnyViewState};
use super::{
    component, hstack, spacer, text, tinted, vstack, zstack, Cx, Icon, Text, View, ViewExt,
};
use crate::env::{look, safe_area, Look};
use crate::layout::{Align, Alignment, Insets, Modifier};
use crate::runtime::{state, State};
use crate::tree::{Kind, NodeId};
use crate::Color;

mod material {
    use crate::theme::colors;
    use crate::Color;
    pub fn container() -> Color {
        colors().surface_container
    }
    pub fn indicator() -> Color {
        colors().secondary_container
    }
    pub fn on_indicator() -> Color {
        colors().on_secondary_container
    }
    pub fn on_surface() -> Color {
        colors().on_surface
    }
    pub fn on_surface_variant() -> Color {
        colors().on_surface_variant
    }
    pub fn error() -> Color {
        colors().error
    }
    /// Material 3's navigation bar.
    pub const BAR_HEIGHT: f32 = 80.0;
}

mod cupertino {
    use crate::theme::{colors, light_dark};
    use crate::Color;
    pub fn bar() -> Color {
        light_dark(Color::rgb(0xF9, 0xF9, 0xF9), Color::rgb(0x16, 0x16, 0x16))
    }
    pub fn separator() -> Color {
        colors().separator
    }
    pub fn blue() -> Color {
        colors().primary
    }
    pub fn gray() -> Color {
        light_dark(Color::rgb(0x99, 0x99, 0x99), Color::rgb(0x8E, 0x8E, 0x93))
    }
    pub fn red() -> Color {
        colors().error
    }
    /// `UITabBar` without the home indicator.
    pub const BAR_HEIGHT: f32 = 49.0;
}

/// What a tab's badge says: see [`Tab::badge`].
pub trait Badge {
    /// `None`: no badge. `Some("")`: a dot.
    fn badge_text(self) -> Option<String>;
}

macro_rules! count_badge {
    ($($t:ty),*) => {$(
        /// A count: none at 0, "99+" past 99.
        impl Badge for $t {
            fn badge_text(self) -> Option<String> {
                match self {
                    0 => None,
                    n if n > 99 => Some("99+".to_string()),
                    n => Some(n.to_string()),
                }
            }
        }
    )*};
}

count_badge!(u8, u16, u32, u64, usize, i32, i64);

/// A dot when true.
impl Badge for bool {
    fn badge_text(self) -> Option<String> {
        self.then(String::new)
    }
}

/// Text; none when empty.
impl Badge for String {
    fn badge_text(self) -> Option<String> {
        (!self.is_empty()).then_some(self)
    }
}

impl Badge for &'static str {
    fn badge_text(self) -> Option<String> {
        self.to_string().badge_text()
    }
}

impl<B: Badge> Badge for Option<B> {
    fn badge_text(self) -> Option<String> {
        self.and_then(B::badge_text)
    }
}

type BadgeFn = Rc<dyn Fn() -> Option<String>>;

/// One tab of a [`tab_view`]: see [`tab`].
pub struct Tab {
    label: String,
    icon: Icon,
    content: AnyView,
    badge: Option<BadgeFn>,
}

impl std::fmt::Debug for Tab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tab")
            .field("label", &self.label)
            .field("icon", &self.icon)
            .finish_non_exhaustive()
    }
}

/// A tab with its label and icon in the bar, showing `content` when picked.
pub fn tab(label: impl Into<String>, icon: impl Into<Icon>, content: impl View) -> Tab {
    Tab {
        label: label.into(),
        icon: icon.into(),
        content: content.any(),
        badge: None,
    }
}

impl Tab {
    /// A badge on the tab's icon, read again when the states it reads
    /// change: a count (none at 0), `true` for a dot, or text.
    ///
    /// ```ignore
    /// tab("Inbox", Glyph::LIST, inbox()).badge(rx!(unread.get()))
    /// ```
    pub fn badge<B: Badge>(mut self, badge: impl Fn() -> B + 'static) -> Self {
        self.badge = Some(Rc::new(move || badge().badge_text()));
        self
    }
}

/// The tabs of a [`tab_view`]: a tuple of [`Tab`]s, an array or a `Vec`.
pub trait TabSeq {
    /// The tabs, in order.
    fn into_tabs(self) -> Vec<Tab>;
}

impl TabSeq for Vec<Tab> {
    fn into_tabs(self) -> Vec<Tab> {
        self
    }
}

impl<const N: usize> TabSeq for [Tab; N] {
    fn into_tabs(self) -> Vec<Tab> {
        self.into()
    }
}

macro_rules! tab_tuple {
    ($($v:ident),+) => {
        impl TabSeq for ($(tab_type!($v),)+) {
            fn into_tabs(self) -> Vec<Tab> {
                let ($($v,)+) = self;
                vec![$($v),+]
            }
        }
    };
}

macro_rules! tab_type {
    ($v:ident) => {
        Tab
    };
}

tab_tuple!(a);
tab_tuple!(a, b);
tab_tuple!(a, b, c);
tab_tuple!(a, b, c, d);
tab_tuple!(a, b, c, d, e);
tab_tuple!(a, b, c, d, e, f);

/// A tab's bar item.
struct TabItem {
    label: String,
    icon: Icon,
    badge: Option<BadgeFn>,
}

/// Screens behind a bar of tabs: see [`tab_view`].
pub struct TabView {
    pages: Rc<Vec<AnyView>>,
    items: Rc<Vec<TabItem>>,
    selection: Option<State<usize>>,
}

impl std::fmt::Debug for TabView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TabView")
            .field("pages", &self.pages.len())
            .field("selection", &self.selection)
            .finish_non_exhaustive()
    }
}

/// Tabs with a bar at the bottom: Material 3's navigation bar, or the iOS
/// tab bar. Each tab's screen is built once and kept while another is
/// shown, with its navigation stack and scroll positions.
pub fn tab_view(tabs: impl TabSeq) -> TabView {
    let (pages, items) = tabs
        .into_tabs()
        .into_iter()
        .map(|t| {
            (
                t.content,
                TabItem {
                    label: t.label,
                    icon: t.icon,
                    badge: t.badge,
                },
            )
        })
        .unzip();
    TabView {
        pages: Rc::new(pages),
        items: Rc::new(items),
        selection: None,
    }
}

impl TabView {
    /// The index of the shown tab, kept in `selection`: set it to switch
    /// tabs from code. Without it the tab view keeps its own, starting at
    /// the first tab.
    pub fn selection(mut self, selection: State<usize>) -> Self {
        self.selection = Some(selection);
        self
    }

    fn inner(&self) -> AnyView {
        let (pages, items, selection) = (self.pages.clone(), self.items.clone(), self.selection);
        component(move || {
            let own = state(0usize);
            let selection = selection.unwrap_or(own);
            let last = pages.len().saturating_sub(1);
            let selected = selection.get().min(last);
            let look = look();
            let bottom = safe_area().bottom;
            vstack((
                TabPages {
                    pages: pages.clone(),
                    selected,
                }
                .weight(1.0),
                bar(&items, selected, selection, look, bottom),
            ))
            .fill_max_size()
        })
        .any()
    }
}

impl View for TabView {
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

// --- The screens ----------------------------------------------------------

/// Every tab's screen in one `zstack`, all but the selected one hidden.
struct TabPages {
    pages: Rc<Vec<AnyView>>,
    selected: usize,
}

struct TabPagesState {
    node: NodeId,
    pages: Vec<AnyViewState>,
}

impl TabPages {
    fn place(&self, state: &TabPagesState, cx: &mut Cx) {
        let nodes: Vec<NodeId> = state.pages.iter().map(AnyView::node).collect();
        if cx.tree.children(state.node) != nodes.as_slice() {
            cx.tree.set_children(state.node, &nodes);
        }
        for (i, &page) in nodes.iter().enumerate() {
            cx.tree.set_hidden(page, i != self.selected);
        }
    }
}

impl View for TabPages {
    type State = TabPagesState;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let node = cx.tree.insert(Kind::ZStack {
            alignment: Alignment::TOP_START,
        });
        let pages = self.pages.iter().map(|p| p.build(cx).1).collect();
        let state = TabPagesState { node, pages };
        self.place(&state, cx);
        (node, state)
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        // Only the selection changed: the same screens.
        if !Rc::ptr_eq(&self.pages, &prev.pages) {
            if self.pages.len() == prev.pages.len() {
                for (i, page) in self.pages.iter().enumerate() {
                    page.rebuild(&prev.pages[i], &mut state.pages[i], cx);
                }
            } else {
                let old = std::mem::take(&mut state.pages);
                for (page, s) in prev.pages.iter().zip(old) {
                    page.teardown(s, cx);
                }
                state.pages = self.pages.iter().map(|p| p.build(cx).1).collect();
            }
        }
        self.place(state, cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        for (page, s) in self.pages.iter().zip(state.pages) {
            page.teardown(s, cx);
        }
    }

    fn node(state: &Self::State) -> NodeId {
        state.node
    }
}

// --- The bar --------------------------------------------------------------

/// At least `width` wide (a badge grows with its text), exactly `height`
/// tall.
fn min_size(width: f32, height: f32) -> Modifier {
    Modifier::SizeIn {
        min_w: Some(width),
        max_w: None,
        min_h: Some(height),
        max_h: Some(height),
    }
}

fn block(color: Color) -> impl View {
    zstack(Vec::<Text>::new()).background(color)
}

/// The bar on its colour, which also fills the home indicator's area below
/// it.
fn bar(
    items: &[TabItem],
    selected: usize,
    selection: State<usize>,
    look: Look,
    bottom: f32,
) -> AnyView {
    let (color, height) = match look {
        Look::Material => (material::container(), material::BAR_HEIGHT),
        Look::Cupertino => (cupertino::bar(), cupertino::BAR_HEIGHT),
    };
    let row: Vec<AnyView> = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let badge = item.badge.as_ref().and_then(|b| b());
            let picked = i == selected;
            let content = match look {
                Look::Material => material_item(item, picked, badge),
                Look::Cupertino => cupertino_item(item, picked, badge),
            };
            content
                .weight(1.0)
                .clickable(move || {
                    if selection.try_get() != Some(i) {
                        selection.set(i);
                    }
                })
                .accessibility_role(crate::accessibility::AccessibilityRole::Tab)
                .accessibility_selected(picked)
                .any()
        })
        .collect();
    let row = hstack(row).height(height).fill_max_width();
    let column = match look {
        Look::Material => vstack((row,)).any(),
        Look::Cupertino => vstack((
            block(cupertino::separator()).height(0.5).fill_max_width(),
            row,
        ))
        .any(),
    };
    zstack((
        block(color)
            .fill_max_width()
            .height(bottom)
            .offset(0.0, bottom),
        column,
    ))
    .alignment(Alignment::BOTTOM_CENTER)
    .background(color)
    .fill_max_width()
    .any()
}

/// Material 3: the icon in a pill when selected, the label under it.
fn material_item(item: &TabItem, picked: bool, badge: Option<String>) -> AnyView {
    let (tint, label) = if picked {
        (material::on_indicator(), material::on_surface())
    } else {
        (
            material::on_surface_variant(),
            material::on_surface_variant(),
        )
    };
    // The press ripples in the pill's place, not over the whole tab, and
    // the selected pill grows in from the middle on a spring.
    let pill = spacer().size(64.0, 32.0).corner_radius(16.0).press_target();
    let selected_pill = picked.then(|| {
        block(material::indicator())
            .size(64.0, 32.0)
            .corner_radius(16.0)
            .transition(
                crate::animation::Transition::scale(0.4)
                    .and(crate::animation::Transition::fade())
                    .animation(crate::animation::Animation::spatial(
                        crate::animation::MotionSpeed::Fast,
                    )),
            )
    });
    let badge = badge.map(|b| match b.is_empty() {
        // Small: a 6 dp dot at the icon's top end.
        true => zstack(
            spacer()
                .size(6.0, 6.0)
                .background(material::error())
                .corner_radius(3.0),
        )
        .offset(40.0, 4.0)
        .any(),
        // Large: 16 dp tall, from the icon's centre plus 4 dp.
        false => zstack(
            text(b)
                .font_size(11.0)
                .color(crate::theme::colors().on_error),
        )
        .alignment(Alignment::CENTER)
        .padding_insets(Insets::symmetric(4.0, 0.0))
        .modifier(min_size(16.0, 16.0))
        .background(material::error())
        .corner_radius(8.0)
        .offset(36.0, 0.0)
        .any(),
    });
    let indicator = zstack((
        zstack((pill, selected_pill, tinted(&item.icon, tint, 24.0))).alignment(Alignment::CENTER),
        badge,
    ));
    vstack((
        indicator,
        text(item.label.clone()).font_size(12.0).color(label),
    ))
    .spacing(4.0)
    .alignment(Align::Center)
    .padding_insets(Insets::new(0.0, 12.0, 0.0, 16.0))
    .any()
}

/// iOS: the icon over a small label, both tinted blue when selected.
fn cupertino_item(item: &TabItem, picked: bool, badge: Option<String>) -> AnyView {
    let tint = if picked {
        cupertino::blue()
    } else {
        cupertino::gray()
    };
    let badge = badge.map(|b| {
        let dot = b.is_empty();
        zstack(text(b).font_size(13.0).color(Color::WHITE))
            .alignment(Alignment::CENTER)
            .padding_insets(Insets::symmetric(if dot { 0.0 } else { 5.0 }, 0.0))
            .modifier(if dot {
                min_size(10.0, 10.0)
            } else {
                min_size(18.0, 18.0)
            })
            .background(cupertino::red())
            .corner_radius(9.0)
            .offset(15.0, -4.0)
    });
    let glyph = zstack((tinted(&item.icon, tint, 25.0), badge));
    vstack((glyph, text(item.label.clone()).font_size(10.0).color(tint)))
        .spacing(2.0)
        .alignment(Align::Center)
        .padding_insets(Insets::new(0.0, 6.0, 0.0, 0.0))
        .any()
}
