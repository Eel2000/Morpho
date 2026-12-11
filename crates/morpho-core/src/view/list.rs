//! `list(items, key, row)`: a scrolling, lazily built column of rows with
//! swipe actions, separators and pull to refresh (docs/app-basics.md §6).
//!
//! The views here build the nodes and register a controller for each row
//! with swipe actions ([`SwipeCtl`]) and each refreshable scroll
//! ([`RefreshCtl`]); the app moves them as the finger does
//! (`app/swipe.rs`, `app/refresh.rs`).

use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
use std::future::Future;
use std::hash::Hash;
use std::pin::Pin;
use std::rc::Rc;

use super::any::{AnyView, AnyViewState};
use super::{
    lazy_vstack, scroll, text, zstack, Button, Cx, Overscroll, Role, Scroll, View, ViewExt,
};
use crate::env::{look, Look};
use crate::layer::Transition;
use crate::layout::{Alignment, Constraints, Insets, Modifier};
use crate::tree::{Content, Kind, LayoutChildren, LayoutPolicy, NodeId};
use crate::{Color, DisplayList, DrawCmd, Rect, Size};

mod material {
    use crate::theme::{colors, light_dark};
    use crate::Color;
    pub fn surface() -> Color {
        colors().surface
    }
    pub fn primary() -> Color {
        colors().primary
    }
    pub fn error() -> Color {
        colors().error
    }
    pub fn outline() -> Color {
        light_dark(Color::rgb(0xE0, 0xDC, 0xE6), Color::rgb(0x49, 0x45, 0x4F))
    }
}

mod cupertino {
    use crate::theme::{colors, light_dark};
    use crate::Color;
    pub fn surface() -> Color {
        colors().surface
    }
    pub fn separator() -> Color {
        colors().outline
    }
    pub fn red() -> Color {
        colors().error
    }
    pub fn gray() -> Color {
        colors().secondary
    }
    pub fn spinner() -> Color {
        light_dark(Color::rgb(0x8A, 0x8A, 0x8E), Color::rgb(0x98, 0x98, 0x9D))
    }
}

/// What an action runs, shared by its button and a full swipe.
type Run = Rc<RefCell<Box<dyn FnMut()>>>;

/// A future that refreshes a list, started by each pull.
type RefreshFn = Rc<dyn Fn() -> Pin<Box<dyn Future<Output = ()>>>>;

/// One swipe action: its label, role and what it runs.
#[derive(Clone)]
pub(crate) struct SwipeAction {
    label: String,
    role: Role,
    pub(crate) run: Run,
}

impl SwipeAction {
    fn color(&self, look: Look) -> Color {
        match (self.role, look) {
            (Role::Destructive, Look::Material) => material::error(),
            (Role::Destructive, Look::Cupertino) => cupertino::red(),
            (_, Look::Material) => material::primary(),
            (_, Look::Cupertino) => cupertino::gray(),
        }
    }
}

type Actions<T> = Rc<dyn Fn(&T) -> Vec<Button>>;

/// A scrolling list. See [`list`].
pub struct List<K, T, V> {
    items: Rc<Vec<T>>,
    key: Rc<dyn Fn(&T) -> K>,
    row: Rc<dyn Fn(T) -> V>,
    actions: Option<Actions<T>>,
    separators: Option<bool>,
    refresh: Option<RefreshFn>,
    overscroll: Overscroll,
}

impl<K, T, V> std::fmt::Debug for List<K, T, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("List")
            .field("items", &self.items.len())
            .field("separators", &self.separators)
            .field("overscroll", &self.overscroll)
            .finish_non_exhaustive()
    }
}

/// Rows one above the other in a vertical scroll, built only while they
/// are near the visible area, like `scroll(lazy_vstack(..))`:
///
/// ```ignore
/// list(todos.get(), |t| t.id, todo_row)
///     .swipe_actions(|t| {
///         let id = t.id;
///         [button("Delete", move || delete(id)).role(Role::Destructive)]
///     })
///     .refreshable(move || async move { reload().await })
/// ```
///
/// - Rows are keyed and lazy, as in [`lazy_vstack`]: a row far from the
///   visible area is torn down and loses its state.
/// - The list takes all the space it is given, like `scroll`.
/// - Each row gets the list's background, so swipe actions stay hidden
///   under it.
pub fn list<I, T, K, V>(
    items: I,
    key: impl Fn(&T) -> K + 'static,
    row: impl Fn(T) -> V + 'static,
) -> List<K, T, V>
where
    I: IntoIterator<Item = T>,
    T: Clone + PartialEq + 'static,
    K: Eq + Hash + Clone + 'static,
    V: View,
{
    List {
        items: Rc::new(items.into_iter().collect()),
        key: Rc::new(key),
        row: Rc::new(row),
        actions: None,
        separators: None,
        refresh: None,
        overscroll: Overscroll::Automatic,
    }
}

impl<K, T, V> List<K, T, V> {
    /// Buttons a row reveals when it is dragged to the left, the first one
    /// at the trailing edge. A full swipe runs the first one when it is
    /// [`Role::Destructive`]. Each button's label and role are used; the
    /// list draws them, red for destructive ones. One row is open at a
    /// time; a touch anywhere else closes it.
    pub fn swipe_actions<A>(mut self, actions: impl Fn(&T) -> A + 'static) -> Self
    where
        A: IntoIterator<Item = Button>,
    {
        self.actions = Some(Rc::new(move |t| actions(t).into_iter().collect()));
        self
    }

    /// Lines between rows. By default only in the Cupertino look (inset,
    /// not under the last row), as on iOS; Material lists have none.
    pub fn separators(mut self, on: bool) -> Self {
        self.separators = Some(on);
        self
    }

    /// When the list can be pulled past its ends, as for `scroll`:
    /// [`Overscroll::Automatic`] by default.
    pub fn overscroll(mut self, overscroll: Overscroll) -> Self {
        self.overscroll = overscroll;
        self
    }

    /// Pulling the list down at its top past a threshold runs `refresh`;
    /// an indicator shows until its future completes. Each pull calls
    /// `refresh` again for a new future.
    pub fn refreshable<F>(mut self, refresh: impl Fn() -> F + 'static) -> Self
    where
        F: Future<Output = ()> + 'static,
    {
        self.refresh = Some(Rc::new(move || Box::pin(refresh())));
        self
    }
}

impl<K, T, V> List<K, T, V>
where
    T: Clone + PartialEq + 'static,
    K: Eq + Hash + Clone + 'static,
    V: View,
{
    fn inner(&self) -> AnyView {
        let look = look();
        let separators = self.separators.unwrap_or(look == Look::Cupertino);
        let count = self.items.len();
        let entries: Vec<(T, bool)> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, t)| (t.clone(), i + 1 == count))
            .collect();
        let key = self.key.clone();
        let row = self.row.clone();
        let actions = self.actions.clone();
        let rows = lazy_vstack(
            entries,
            move |(t, _)| key(t),
            move |(t, last): (T, bool)| SwipeRow {
                actions: actions
                    .as_ref()
                    .map(|a| a(&t).into_iter().map(SwipeAction::from).collect())
                    .unwrap_or_default(),
                content: row(t),
                separator: separators && !last,
                look,
            },
        );
        Refreshable {
            inner: scroll(rows).overscroll(self.overscroll),
            refresh: self.refresh.clone(),
            look,
        }
        .any()
    }
}

impl From<Button> for SwipeAction {
    fn from(button: Button) -> Self {
        let (label, role, run) = button.into_action();
        SwipeAction {
            label,
            role,
            run: Rc::new(RefCell::new(run)),
        }
    }
}

impl<K, T, V> View for List<K, T, V>
where
    T: Clone + PartialEq + 'static,
    K: Eq + Hash + Clone + 'static,
    V: View,
{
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

// --- Rows and swipe actions -------------------------------------------

/// A row with its swipe actions under it and its separator.
pub(crate) struct SwipeRow<V> {
    content: V,
    actions: Vec<SwipeAction>,
    separator: bool,
    look: Look,
}

/// What the app needs to move a row with swipe actions.
pub(crate) struct SwipeCtl {
    /// The row's outer node.
    pub node: NodeId,
    /// The actions, laid out at the trailing edge under the content.
    pub actions: Cell<NodeId>,
    /// The row's content and separator, which slide.
    pub content: NodeId,
    /// The first action, when a full swipe runs it.
    pub full_swipe: RefCell<Option<Run>>,
    /// The row has actions.
    pub enabled: Cell<bool>,
    /// How far the content is moved to the left (0 or less).
    pub offset: Cell<f32>,
    /// The offset moving after the finger let go.
    pub settle: Cell<Option<Transition>>,
    /// Once the settle ends, go back to 0 (after a full swipe whose
    /// action left the row in place).
    pub then_close: Cell<bool>,
}

/// Measures the content, then the actions as tall as it, at its trailing
/// edge.
#[derive(Clone, PartialEq)]
struct SwipeLayout;

impl LayoutPolicy for SwipeLayout {
    fn layout(&self, children: &mut LayoutChildren<'_>, constraints: Constraints) -> Size {
        let size = children.measure(1, constraints);
        let actions = children.measure(
            0,
            Constraints::new(0.0, f32::INFINITY, size.height, size.height),
        );
        children.place(0, size.width - actions.width, 0.0);
        children.place(1, 0.0, 0.0);
        size
    }
}

fn action_view(action: &SwipeAction, look: Look) -> impl View {
    let run = action.run.clone();
    zstack((text(action.label.clone())
        .font_size(15.0)
        .color(Color::WHITE),))
    .alignment(Alignment::CENTER)
    .padding_insets(Insets::symmetric(20.0, 0.0))
    .fill_max_height()
    .background(action.color(look))
    .clickable(move || (run.borrow_mut())())
}

impl<V> SwipeRow<V> {
    /// The actions, first at the trailing end.
    fn actions_view(&self) -> AnyView {
        let look = self.look;
        let views: Vec<_> = self
            .actions
            .iter()
            .rev()
            .map(|a| action_view(a, look))
            .collect();
        super::hstack(views).any()
    }

    /// A full swipe runs the first action when it is destructive.
    fn full_swipe(&self) -> Option<&SwipeAction> {
        self.actions.first().filter(|a| a.role == Role::Destructive)
    }

    /// Under everything: a full swipe drags the content past the actions,
    /// and the first action's colour fills the gap.
    fn row_modifiers(&self) -> Vec<Modifier> {
        self.full_swipe()
            .map(|a| vec![Modifier::Background(a.color(self.look))])
            .unwrap_or_default()
    }

    fn content_modifiers(&self) -> Vec<Modifier> {
        vec![Modifier::Background(match self.look {
            Look::Material => material::surface(),
            Look::Cupertino => cupertino::surface(),
        })]
    }

    /// An inset hairline, or nothing.
    fn separator_modifiers(&self) -> Vec<Modifier> {
        if self.separator {
            vec![
                Modifier::fill_max_width(),
                Modifier::height(0.5),
                // Material's divider colour, or iOS's opaque separator.
                Modifier::Background(match self.look {
                    Look::Material => crate::theme::colors().outline_variant,
                    Look::Cupertino => cupertino::separator(),
                }),
                Modifier::Padding(Insets {
                    left: 16.0,
                    ..Insets::default()
                }),
            ]
        } else {
            vec![Modifier::height(0.0)]
        }
    }
}

pub struct SwipeRowState<S> {
    ctl: Rc<SwipeCtl>,
    separator: NodeId,
    actions: (AnyView, AnyViewState),
    content: S,
}

impl<V: View> View for SwipeRow<V> {
    type State = SwipeRowState<V::State>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let row = cx.tree.insert(Kind::Custom(Rc::new(SwipeLayout)));
        cx.tree.set_modifiers(row, self.row_modifiers());
        let actions = self.actions_view();
        let (actions_node, actions_state) = actions.build(cx);
        let wrapper = cx.tree.insert(Kind::VStack(Default::default()));
        cx.tree.set_modifiers(wrapper, self.content_modifiers());
        let (content_node, content) = self.content.build(cx);
        let separator = cx.tree.insert(Kind::ZStack {
            alignment: Alignment::TOP_START,
        });
        cx.tree.set_modifiers(separator, self.separator_modifiers());
        cx.tree.append_child(wrapper, content_node);
        cx.tree.append_child(wrapper, separator);
        cx.tree.append_child(row, actions_node);
        cx.tree.append_child(row, wrapper);
        // Hidden until the row slides.
        cx.tree.set_hidden(actions_node, true);
        let ctl = Rc::new(SwipeCtl {
            node: row,
            actions: Cell::new(actions_node),
            content: wrapper,
            full_swipe: RefCell::new(self.full_swipe().map(|a| a.run.clone())),
            enabled: Cell::new(!self.actions.is_empty()),
            offset: Cell::new(0.0),
            settle: Cell::new(None),
            then_close: Cell::new(false),
        });
        cx.swipes.push(Rc::downgrade(&ctl));
        (
            row,
            SwipeRowState {
                ctl,
                separator,
                actions: (actions, actions_state),
                content,
            },
        )
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        let ctl = &state.ctl;
        let old_content = V::node(&state.content);
        self.content.rebuild(&prev.content, &mut state.content, cx);
        let content_node = V::node(&state.content);
        if content_node != old_content {
            cx.tree
                .set_children(ctl.content, &[content_node, state.separator]);
        }
        let actions = self.actions_view();
        actions.rebuild(&state.actions.0, &mut state.actions.1, cx);
        state.actions.0 = actions;
        let actions_node = AnyView::node(&state.actions.1);
        if actions_node != ctl.actions.get() {
            cx.tree.set_children(ctl.node, &[actions_node, ctl.content]);
            cx.tree.set_hidden(actions_node, ctl.offset.get() == 0.0);
            ctl.actions.set(actions_node);
        }
        if self.separator != prev.separator {
            cx.tree
                .set_modifiers(state.separator, self.separator_modifiers());
        }
        let row_modifiers = self.row_modifiers();
        if cx.tree.modifiers(ctl.node) != row_modifiers.as_slice() {
            cx.tree.set_modifiers(ctl.node, row_modifiers);
        }
        *ctl.full_swipe.borrow_mut() = self.full_swipe().map(|a| a.run.clone());
        ctl.enabled.set(!self.actions.is_empty());
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.content.teardown(state.content, cx);
        state.actions.0.teardown(state.actions.1, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        state.ctl.node
    }
}

// --- Pull to refresh --------------------------------------------------

/// A scroll that refreshes when pulled down. Built by
/// [`List::refreshable`] and [`Scroll::refreshable`].
pub struct Refreshable<V> {
    inner: V,
    refresh: Option<RefreshFn>,
    look: Look,
}

impl<V: std::fmt::Debug> std::fmt::Debug for Refreshable<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Refreshable")
            .field("inner", &self.inner)
            .field("look", &self.look)
            .finish_non_exhaustive()
    }
}

impl<V: View> Scroll<V> {
    /// Pulling the scroll down at its top past a threshold runs `refresh`;
    /// an indicator shows until its future completes. Each pull calls
    /// `refresh` again for a new future. See [`list`].
    pub fn refreshable<F>(self, refresh: impl Fn() -> F + 'static) -> Refreshable<Scroll<V>>
    where
        F: Future<Output = ()> + 'static,
    {
        Refreshable {
            inner: self,
            refresh: Some(Rc::new(move || Box::pin(refresh()))),
            look: look(),
        }
    }
}

impl<V> Refreshable<Scroll<V>> {
    /// When the scroll can be pulled past its edges: see
    /// [`Scroll::overscroll`]. A Cupertino pull to refresh moves the
    /// content down at the top even with [`Overscroll::Never`].
    pub fn overscroll(mut self, overscroll: Overscroll) -> Self {
        self.inner = self.inner.overscroll(overscroll);
        self
    }
}

/// What the app needs to pull a scroll and show its indicator.
pub(crate) struct RefreshCtl {
    /// The scroll node.
    pub scroll: NodeId,
    /// The indicator, over the scroll's top edge.
    pub indicator: NodeId,
    pub look: Look,
    pub refresh: RefCell<Option<RefreshFn>>,
    /// How far it is pulled down, logical pixels.
    pub pull: Cell<f32>,
    /// The pull moving after the finger let go.
    pub settle: Cell<Option<Transition>>,
    /// A refresh runs; since when (the app's clock).
    pub refreshing: Cell<Option<f64>>,
    /// The refresh's future completed.
    pub finished: Rc<Cell<bool>>,
}

/// What a [`Refreshable`] keeps between builds.
pub struct RefreshableState<S> {
    ctl: Rc<RefreshCtl>,
    outer: NodeId,
    inner: S,
}

impl<S: std::fmt::Debug> std::fmt::Debug for RefreshableState<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RefreshableState")
            .field("outer", &self.outer)
            .field("inner", &self.inner)
            .finish_non_exhaustive()
    }
}

/// The indicator's size: Material's disc, iOS's activity indicator.
pub(crate) fn spinner_size(look: Look) -> f32 {
    match look {
        Look::Material => 40.0,
        Look::Cupertino => 28.0,
    }
}

impl<V: View> View for Refreshable<V> {
    type State = RefreshableState<V::State>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let outer = cx.tree.insert(Kind::ZStack {
            alignment: Alignment::TOP_CENTER,
        });
        let (scroll_node, inner) = self.inner.build(cx);
        debug_assert!(
            matches!(
                cx.tree.scroll_axis(scroll_node),
                Some(crate::tree::Axis::Vertical)
            ),
            "refreshable: the view is not a vertical scroll"
        );
        let size = spinner_size(self.look);
        let indicator = cx.tree.fixed(size, size);
        cx.tree.set_content(
            indicator,
            Some(Content::Spinner(Spinner {
                look: self.look,
                progress: 0.0,
                phase: None,
                framed: true,
            })),
        );
        cx.tree.set_hidden(indicator, true);
        cx.tree.append_child(outer, scroll_node);
        cx.tree.append_child(outer, indicator);
        let ctl = Rc::new(RefreshCtl {
            scroll: scroll_node,
            indicator,
            look: self.look,
            refresh: RefCell::new(self.refresh.clone()),
            pull: Cell::new(0.0),
            settle: Cell::new(None),
            refreshing: Cell::new(None),
            finished: Rc::new(Cell::new(false)),
        });
        cx.refreshers.push(Rc::downgrade(&ctl));
        (outer, RefreshableState { ctl, outer, inner })
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.inner.rebuild(&prev.inner, &mut state.inner, cx);
        let scroll_node = V::node(&state.inner);
        if scroll_node != state.ctl.scroll {
            // The scroll was replaced: a new controller for the new node.
            cx.tree
                .set_children(state.outer, &[scroll_node, state.ctl.indicator]);
            let ctl = Rc::new(RefreshCtl {
                scroll: scroll_node,
                indicator: state.ctl.indicator,
                look: self.look,
                refresh: RefCell::new(None),
                pull: Cell::new(0.0),
                settle: Cell::new(None),
                refreshing: Cell::new(None),
                finished: Rc::new(Cell::new(false)),
            });
            cx.refreshers.push(Rc::downgrade(&ctl));
            state.ctl = ctl;
        }
        *state.ctl.refresh.borrow_mut() = self.refresh.clone();
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.inner.teardown(state.inner, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        state.outer
    }
}

/// The refresh indicator's drawing: Material's arc on a disc, or iOS's
/// spokes.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq)]
pub struct Spinner {
    pub(crate) look: Look,
    /// How far towards the threshold it is pulled, 0 to 1.
    pub(crate) progress: f32,
    /// Seconds since the refresh started, while one runs.
    pub(crate) phase: Option<f32>,
    /// On a white disc with an outline, as pull to refresh draws it on
    /// Material; a plain `progress()` has none.
    pub(crate) framed: bool,
}

impl Spinner {
    pub(crate) fn paint(&self, rect: Rect, list: &mut DisplayList) {
        let cx = rect.x + rect.width / 2.0;
        let cy = rect.y + rect.height / 2.0;
        match self.look {
            Look::Material => {
                let r = rect.width.min(rect.height) / 2.0;
                if self.framed {
                    list.push(DrawCmd::FillCircle {
                        x: cx,
                        y: cy,
                        radius: r,
                        color: material::outline(),
                    });
                    list.push(DrawCmd::FillCircle {
                        x: cx,
                        y: cy,
                        radius: r - 1.0,
                        color: material::surface(),
                    });
                }
                // While pulled, the arc grows with the pull; while
                // refreshing, it turns and breathes.
                let (start, sweep) = match self.phase {
                    None => (-0.25 + 0.3 * self.progress, 0.05 + 0.75 * self.progress),
                    Some(t) => (t * 1.2, 0.15 + 0.55 * (0.5 + 0.5 * (t * 4.0).sin())),
                };
                let radius = if self.framed { r * 0.45 } else { r - 2.0 };
                let steps = 32;
                let path = (0..=steps)
                    .map(|i| {
                        let a = (start + sweep * i as f32 / steps as f32) * TAU;
                        (cx + radius * a.cos(), cy + radius * a.sin())
                    })
                    .collect();
                list.push(DrawCmd::StrokePath {
                    paths: vec![path],
                    width: if self.framed { 3.0 } else { 4.0 },
                    color: material::primary(),
                    round: false,
                });
            }
            Look::Cupertino => {
                let r = rect.width.min(rect.height) / 2.0;
                let spokes = 8;
                // While pulled, spokes appear one by one; while refreshing,
                // the bright one goes round.
                let head = self.phase.map(|t| (t * 10.0) as usize % spokes);
                let shown = (self.progress * spokes as f32).ceil() as usize;
                for i in 0..spokes {
                    let alpha = match head {
                        Some(h) => 1.0 - ((h + spokes - i) % spokes) as f32 / spokes as f32 * 0.8,
                        None if i < shown => 0.6,
                        None => continue,
                    };
                    let a = (i as f32 / spokes as f32 - 0.25) * TAU;
                    let (inner, outer) = (r * 0.4, r * 0.9);
                    let mut color = cupertino::spinner();
                    color.a = (alpha * 255.0) as u8;
                    list.push(DrawCmd::StrokePath {
                        paths: vec![vec![
                            (cx + inner * a.cos(), cy + inner * a.sin()),
                            (cx + outer * a.cos(), cy + outer * a.sin()),
                        ]],
                        width: r * 0.16,
                        color,
                        round: true,
                    });
                }
            }
        }
    }
}
