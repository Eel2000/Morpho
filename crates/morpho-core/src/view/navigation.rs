//! `navigation_stack`: screens pushed over a root screen, each under a bar,
//! with the platform's push and pop transitions (docs/app-basics.md §3).
//!
//! ```ignore
//! #[derive(Clone, PartialEq)]
//! enum Route { Detail(u32), Settings }
//!
//! navigation_stack(home())
//!     .destination(|route: Route| match route {
//!         Route::Detail(id) => detail(id).any(),
//!         Route::Settings => settings().any(),
//!     })
//!
//! // in a screen's body
//! let nav = use_navigator::<Route>();
//! button("Open", move || nav.push(Route::Detail(7)))
//! ```
//!
//! **In the tree** the stack is a `zstack` of *pages*, root first. A page is
//! the screen's bar above a box holding the screen. Covered pages stay built
//! (their state and tasks live on) but are hidden: not painted, no input.
//! While a transition plays, the two pages it moves are shown and take no
//! input.
//!
//! **The bar** belongs to the page. A screen describes it with
//! `.navigation_title(..)`, `.toolbar(..)` and `.navigation_bar_hidden(..)`,
//! which write to their page's bar through the build context.

use std::any::type_name;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use super::component::{queue, Pending};
use super::ctx::{self, Ctx};
use super::{
    component, glyph_icon, hstack, spacer, text, vstack, zstack, AnyView, AnyViewState, Button, Cx,
    Glyph, Role, TapHandler, Text, View, ViewExt,
};
use crate::accessibility::AccessibilityRole;
use crate::env::{look, safe_area, Look};
use crate::layer::{Curve, Timing, Transition};
use crate::layout::{Align, Alignment, Insets, Modifier};
use crate::runtime::{request_frame, Scope, State};
use crate::text::TextAlign;
use crate::tree::{Kind, NodeId, StackProps};
use crate::Color;

mod material {
    use crate::theme::colors;
    use crate::Color;
    pub fn surface() -> Color {
        colors().surface
    }
    pub fn on_surface() -> Color {
        colors().on_surface
    }
    pub fn primary() -> Color {
        colors().primary
    }
    pub fn error() -> Color {
        colors().error
    }
    /// Small top app bar.
    pub const BAR_HEIGHT: f32 = 64.0;
    /// The shared-axis slide.
    pub const SLIDE: f32 = 30.0;
    /// The outgoing screen fades out over this part of the transition, then
    /// the incoming one fades in.
    pub const FADE_SPLIT: f32 = 0.35;
}

mod cupertino {
    use crate::theme::{colors, light_dark};
    use crate::Color;
    pub fn bar() -> Color {
        light_dark(Color::rgb(0xF9, 0xF9, 0xF9), Color::rgb(0x16, 0x16, 0x16))
    }
    pub fn page() -> Color {
        colors().surface
    }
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
    pub const BAR_HEIGHT: f32 = 44.0;
    /// The screen below moves this part of the width while one is pushed.
    pub const PARALLAX: f32 = 1.0 / 3.0;
    /// A back label longer than this shows as "Back".
    pub const BACK_LABEL_MAX: usize = 12;
}

/// The iOS edge swipe starts within this many points of the left edge.
pub(crate) const EDGE_SWIPE_WIDTH: f32 = 20.0;

fn timing(look: Look) -> Timing {
    match look {
        Look::Material => Timing::new(0.3, Curve::STANDARD),
        Look::Cupertino => Timing::new(0.35, Curve::IOS_EASE_OUT),
    }
}

// ---------------------------------------------------------------------------
// Navigator

/// A handle to the nearest `navigation_stack` whose routes are `R`, from
/// [`use_navigator`]. It is `Copy`: capture it in tap handlers and tasks.
#[derive(Debug)]
pub struct Navigator<R: 'static> {
    path: State<Vec<R>>,
}

impl<R: 'static> Clone for Navigator<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: 'static> Copy for Navigator<R> {}

impl<R: Clone + 'static> Navigator<R> {
    /// Opens the screen for `route` on top.
    pub fn push(&self, route: R) {
        self.path.update(|p| p.push(route));
    }

    /// Closes the top screen. False if only the root screen is left.
    pub fn pop(&self) -> bool {
        if self.path.with_untracked(|p| p.is_empty()) {
            return false;
        }
        self.path.update(|p| {
            p.pop();
        });
        true
    }

    /// Closes every pushed screen.
    pub fn pop_to_root(&self) {
        if !self.path.with_untracked(|p| p.is_empty()) {
            self.path.set(Vec::new());
        }
    }

    /// Replaces the pushed screens (a deep link).
    pub fn set_path(&self, path: Vec<R>) {
        self.path.set(path);
    }

    /// The pushed routes, bottom first. Reading it in a body makes the body
    /// run again when they change.
    pub fn path(&self) -> Vec<R> {
        self.path.get()
    }

    /// How many screens are pushed over the root one.
    pub fn depth(&self) -> usize {
        self.path.with(|p| p.len())
    }
}

/// The navigator of the nearest `navigation_stack` above this component
/// whose routes are `R`. Call it in a component body (or a `.destination`
/// closure), like `state(..)`.
///
/// Panics if there is none: the screen is not inside a stack of `R`.
pub fn use_navigator<R: Clone + 'static>() -> Navigator<R> {
    ctx::ambient::<Navigator<R>>().unwrap_or_else(|| {
        panic!(
            "use_navigator::<{}>(): no navigation_stack with these routes above this component",
            type_name::<R>()
        )
    })
}

// ---------------------------------------------------------------------------
// The bar a screen describes

#[derive(Clone)]
pub(crate) struct BarAction {
    label: String,
    role: Role,
    run: TapHandler,
}

impl BarAction {
    pub(crate) fn from_button(button: Button) -> Self {
        let (label, role, run) = button.into_action();
        BarAction {
            label,
            role,
            run: Rc::new(RefCell::new(run)),
        }
    }
}

/// What a page's bar shows, as its screen described it.
#[derive(Clone, Default)]
pub(crate) struct BarInfo {
    title: String,
    hidden: bool,
    actions: Vec<BarAction>,
}

/// Where a screen's bar modifiers write: its page's bar.
#[derive(Clone, Copy)]
struct BarSlot(State<BarInfo>);

/// A change a screen makes to its bar.
pub(crate) enum BarEdit {
    Title(String),
    Hidden(bool),
    Toolbar(Vec<BarAction>),
}

impl BarEdit {
    /// Writes to the bar of the page being built, if any. Only a real
    /// change notifies the bar; new closures for the same buttons are
    /// swapped in quietly.
    fn apply(&self, cx: &Cx) {
        let Some(BarSlot(info)) = cx.ctx.get::<BarSlot>() else {
            return;
        };
        if !info.is_alive() {
            return;
        }
        match self {
            BarEdit::Title(title) => {
                if info.with_untracked(|i| i.title != *title) {
                    info.update(|i| i.title = title.clone());
                }
            }
            BarEdit::Hidden(hidden) => {
                if info.with_untracked(|i| i.hidden != *hidden) {
                    info.update(|i| i.hidden = *hidden);
                }
            }
            BarEdit::Toolbar(actions) => {
                let same = info.with_untracked(|i| {
                    i.actions.len() == actions.len()
                        && i.actions
                            .iter()
                            .zip(actions)
                            .all(|(a, b)| a.label == b.label && a.role == b.role)
                });
                if same {
                    info.with_untracked(|i| {
                        for (old, new) in i.actions.iter().zip(actions) {
                            let run =
                                std::mem::replace(&mut *new.run.borrow_mut(), Box::new(|| {}));
                            *old.run.borrow_mut() = run;
                        }
                    });
                } else {
                    info.update(|i| i.actions = actions.clone());
                }
            }
        }
    }
}

/// A view that tells its screen's bar something: built by
/// `.navigation_title(..)`, `.toolbar(..)` and `.navigation_bar_hidden(..)`.
/// Outside a navigation stack it does nothing.
pub struct BarPref<V> {
    view: V,
    edit: BarEdit,
}

impl<V: std::fmt::Debug> std::fmt::Debug for BarPref<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BarPref")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

impl<V> BarPref<V> {
    pub(super) fn new(view: V, edit: BarEdit) -> Self {
        BarPref { view, edit }
    }
}

impl<V: View> View for BarPref<V> {
    type State = V::State;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let built = self.view.build(cx);
        self.edit.apply(cx);
        built
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, state, cx);
        self.edit.apply(cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.view.teardown(state, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        V::node(state)
    }
}

/// An empty box filled with `color`.
fn block(color: Color) -> impl View {
    zstack(Vec::<Text>::new()).background(color)
}

/// The bar of a page: reads its screen's [`BarInfo`] (and the previous
/// screen's, for the iOS back label), so it updates on its own.
fn bar_view(
    info: State<BarInfo>,
    prev: Option<State<BarInfo>>,
    back: Option<Rc<dyn Fn()>>,
) -> AnyView {
    component(move || {
        let bar = info.get();
        if bar.hidden {
            return zstack(Vec::<Text>::new()).any();
        }
        let top = safe_area().top;
        let prev_title = prev.map(|p| p.with(|p| p.title.clone()));
        match look() {
            Look::Material => material_bar(bar, back.clone(), top),
            Look::Cupertino => cupertino_bar(bar, prev_title, back.clone(), top),
        }
    })
    .any()
}

fn tap(run: &TapHandler) -> impl FnMut() + 'static {
    let run = Rc::clone(run);
    move || (run.borrow_mut())()
}

/// Material 3 small top app bar: back arrow, start-aligned title, actions.
fn material_bar(bar: BarInfo, back: Option<Rc<dyn Fn()>>, top: f32) -> AnyView {
    let has_back = back.is_some();
    let back = back.map(|b| {
        // Material's `arrow_back`: a 24 dp icon in a 48 dp touch target.
        glyph_icon(Glyph::ARROW_BACK.color(material::on_surface()), 24.0)
            .padding(12.0)
            .corner_radius(24.0)
            .clickable(move || b())
            // An icon alone: screen readers need its name.
            .accessibility_label("Back")
            .padding_insets(Insets::new(4.0, 0.0, 0.0, 0.0))
    });
    let actions: Vec<AnyView> = bar
        .actions
        .iter()
        .map(|a| {
            let color = match a.role {
                Role::Destructive => material::error(),
                _ => material::primary(),
            };
            text(a.label.clone())
                .font_size(14.0)
                .bold()
                .color(color)
                .padding_insets(Insets::symmetric(12.0, 10.0))
                .corner_radius(20.0)
                .clickable(tap(&a.run))
                .any()
        })
        .collect();
    let lead = if has_back { 4.0 } else { 16.0 };
    let row = hstack((
        back,
        text(bar.title)
            .font_size(22.0)
            .color(material::on_surface())
            .line_limit(1)
            .padding_insets(Insets::new(lead, 0.0, 8.0, 0.0))
            .weight(1.0)
            .accessibility_role(AccessibilityRole::Header),
        hstack(actions).alignment(Align::Center),
    ))
    .alignment(Align::Center)
    .padding_insets(Insets::new(0.0, 0.0, 4.0, 0.0))
    .height(material::BAR_HEIGHT)
    .fill_max_width();
    behind_status_bar(row, material::surface(), top)
}

/// iOS navigation bar: back chevron with the previous title, centred
/// title, trailing actions, a hairline under it.
fn cupertino_bar(
    bar: BarInfo,
    prev_title: Option<String>,
    back: Option<Rc<dyn Fn()>>,
    top: f32,
) -> AnyView {
    let back = back.map(|b| {
        let label = match prev_title {
            Some(t) if !t.is_empty() && t.chars().count() <= cupertino::BACK_LABEL_MAX => t,
            _ => "Back".to_string(),
        };
        // UIKit's back button: the chevron, then the previous title.
        hstack((
            glyph_icon(Glyph::CHEVRON_BACK.color(cupertino::blue()), 12.0),
            text(label).font_size(17.0).color(cupertino::blue()),
        ))
        .spacing(6.0)
        .alignment(Align::Center)
        .padding_insets(Insets::new(8.0, 10.0, 8.0, 10.0))
        .clickable(move || b())
    });
    let actions: Vec<AnyView> = bar
        .actions
        .iter()
        .map(|a| {
            let color = match a.role {
                Role::Destructive => cupertino::red(),
                _ => cupertino::blue(),
            };
            let label = text(a.label.clone()).font_size(17.0).color(color);
            let label = if a.role == Role::Cancel {
                label.bold()
            } else {
                label
            };
            label
                .padding_insets(Insets::symmetric(8.0, 10.0))
                .clickable(tap(&a.run))
                .any()
        })
        .collect();
    let row = zstack((
        text(bar.title)
            .font_size(17.0)
            .bold()
            .color(cupertino::label())
            .text_align(TextAlign::Center)
            .line_limit(1)
            .fill_max_width()
            .padding_insets(Insets::symmetric(88.0, 0.0))
            .accessibility_role(AccessibilityRole::Header),
        hstack((back, spacer(), hstack(actions).alignment(Align::Center)))
            .alignment(Align::Center)
            .fill_max_width(),
    ))
    .alignment(Alignment::CENTER)
    .height(cupertino::BAR_HEIGHT)
    .fill_max_width();
    let column = vstack((
        row,
        block(cupertino::separator()).height(0.5).fill_max_width(),
    ));
    behind_status_bar(column, cupertino::bar(), top)
}

/// The bar on its colour, which also fills the status bar area above it.
fn behind_status_bar(bar: impl View, color: Color, top: f32) -> AnyView {
    zstack((
        block(color).fill_max_width().height(top).offset(0.0, -top),
        bar,
    ))
    .background(color)
    .fill_max_width()
    .any()
}

// ---------------------------------------------------------------------------
// The stack

/// A stack of screens from [`navigation_stack`]; give it its screens with
/// [`NavigationRoot::destination`].
#[derive(Debug)]
pub struct NavigationRoot<Root> {
    root: Root,
}

/// Screens pushed over `root`, each under its bar, with the platform's
/// transitions; back (Android's, or the iOS edge swipe and the bar's back
/// button) pops them. Name the screens with `.destination(..)`.
pub fn navigation_stack<Root: View>(root: Root) -> NavigationRoot<Root> {
    NavigationRoot { root }
}

impl<Root: View> NavigationRoot<Root> {
    /// Builds the screen for each route pushed. Screens that call
    /// [`use_navigator`] must be components (or call it in this closure).
    pub fn destination<R, V, F>(self, destination: F) -> NavigationStack<Root, R, V>
    where
        R: Clone + PartialEq + 'static,
        V: View,
        F: Fn(R) -> V + 'static,
    {
        NavigationStack {
            root: self.root,
            destination: Rc::new(destination),
            path: None,
        }
    }
}

/// A navigation stack: see [`navigation_stack`].
pub struct NavigationStack<Root, R: 'static, V> {
    root: Root,
    destination: Rc<dyn Fn(R) -> V>,
    path: Option<State<Vec<R>>>,
}

impl<Root: std::fmt::Debug, R: 'static, V> std::fmt::Debug for NavigationStack<Root, R, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NavigationStack")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl<Root, R: Clone + 'static, V> NavigationStack<Root, R, V> {
    /// Uses `path` as the pushed routes, so the app can read and set them
    /// (a deep link). Without it the stack keeps its own.
    pub fn path(mut self, path: State<Vec<R>>) -> Self {
        self.path = Some(path);
        self
    }
}

/// A page: the bar above a box holding the screen.
struct Page {
    node: NodeId,
    holder: NodeId,
    info: State<BarInfo>,
    bar: AnyView,
    bar_state: Option<AnyViewState>,
}

/// Gives a page its background in the current look and light or dark. Run
/// again when the stack is rebuilt: a theme or appearance change reruns
/// every component, and pages made before the host reported dark mode would
/// otherwise stay light.
fn paint_page(cx: &mut Cx, node: NodeId) {
    let background = match look() {
        Look::Material => material::surface(),
        Look::Cupertino => cupertino::page(),
    };
    cx.tree.set_modifiers(
        node,
        vec![Modifier::Background(background), Modifier::MatchParentSize],
    );
}

impl Page {
    fn new(cx: &mut Cx, prev: Option<State<BarInfo>>, back: Option<Rc<dyn Fn()>>) -> Page {
        let info = State::new_unowned(BarInfo::default());
        let node = cx.tree.insert(Kind::VStack(StackProps::default()));
        paint_page(cx, node);
        let holder = cx.tree.insert(Kind::ZStack {
            alignment: Alignment::TOP_START,
        });
        cx.tree.set_modifiers(
            holder,
            vec![Modifier::fill_max_width(), Modifier::Weight(1.0)],
        );
        let bar = bar_view(info, prev, back);
        let (bar_node, bar_state) = View::build(&bar, cx);
        cx.tree.append_child(node, bar_node);
        cx.tree.append_child(node, holder);
        Page {
            node,
            holder,
            info,
            bar,
            bar_state: Some(bar_state),
        }
    }

    /// Releases the bar and its info; the nodes stay for whoever removes
    /// them.
    fn release(&mut self, cx: &mut Cx) {
        if let Some(state) = self.bar_state.take() {
            View::teardown(&self.bar, state, cx);
        }
        if self.info.is_alive() {
            self.info.dispose();
        }
    }
}

/// A pushed screen.
struct Screen<R, V: View> {
    route: R,
    page: Page,
    view: V,
    state: V::State,
}

/// A transition between two pages. Progress `p`: 1 = `top` fully shown,
/// 0 = `under` fully shown.
#[derive(Clone, Copy)]
struct Anim {
    top: NodeId,
    under: NodeId,
    from: f32,
    to: f32,
    /// Push (the top one arrives) or pop (it leaves): the order of the
    /// Material fades.
    push: bool,
    /// Remove `top`'s page when it ends.
    leaving: bool,
    timing: Timing,
    look: Look,
    /// Started on the first frame, which owns the clock.
    t: Option<Transition>,
    /// The finger sets the progress (the iOS edge swipe).
    interactive: Option<f32>,
}

/// What the app asks a stack: drive its transitions, pop on back, follow
/// the edge swipe.
pub(crate) trait NavHost {
    fn node(&self) -> NodeId;
    /// Screens pushed over the root one.
    fn depth(&self) -> usize;
    fn pop(&self);
    /// Places, fades, hides and shows the pages for `now`; removes a page
    /// whose exit ended. True while something moves.
    fn step(&self, now: f64, cx: &mut Cx) -> bool;
    /// True while a transition plays or a finger drags.
    fn moving(&self) -> bool;
    /// The finger dragging the top screen: `progress` 1 = in place, 0 =
    /// off the right edge.
    fn swipe_to(&self, progress: f32);
    /// The finger lifted: pop, or slide the screen back.
    fn swipe_end(&self, pop: bool);
}

struct Host<R: 'static, V: View> {
    node: NodeId,
    path: State<Vec<R>>,
    /// The stack made `path` and frees it.
    owns_path: bool,
    /// The context the stack was built in.
    ctx: RefCell<Ctx>,
    destination: RefCell<Rc<dyn Fn(R) -> V>>,
    root: RefCell<Page>,
    screens: RefCell<Vec<Screen<R, V>>>,
    /// A popped page playing its exit.
    leaving: Cell<Option<NodeId>>,
    anim: Cell<Option<Anim>>,
    /// Where a committed edge swipe left the screen, for the pop it starts.
    swipe_from: Cell<Option<f32>>,
    /// Reads the path, so changing it brings the stack up to date.
    watcher: RefCell<Option<Scope>>,
}

impl<R: Clone + PartialEq + 'static, V: View> Host<R, V> {
    fn navigator(&self) -> Navigator<R> {
        Navigator { path: self.path }
    }

    /// What a page's screen is built in: the stack's context with the
    /// navigator and the page's bar.
    fn page_ctx(&self, page: &Page) -> Ctx {
        self.ctx
            .borrow()
            .with(self.navigator())
            .with(BarSlot(page.info))
    }

    fn top_page(&self) -> NodeId {
        self.screens
            .borrow()
            .last()
            .map_or(self.root.borrow().node, |s| s.page.node)
    }

    /// The page under the top one.
    fn under_page(&self) -> NodeId {
        let screens = self.screens.borrow();
        match screens.len() {
            0 | 1 => self.root.borrow().node,
            n => screens[n - 2].page.node,
        }
    }

    fn build_screen(&self, route: R, cx: &mut Cx) -> Screen<R, V> {
        let prev = self
            .screens
            .borrow()
            .last()
            .map_or(self.root.borrow().info, |s| s.page.info);
        let nav = self.navigator();
        let page = Page::new(
            cx,
            Some(prev),
            Some(Rc::new(move || {
                nav.pop();
            })),
        );
        let ctx = self.page_ctx(&page);
        let destination = self.destination.borrow().clone();
        let view = ctx::with_ambient(&ctx, || destination(route.clone()));
        let outer = std::mem::replace(&mut cx.ctx, ctx);
        let (node, state) = view.build(cx);
        cx.ctx = outer;
        cx.tree.append_child(page.holder, node);
        Screen {
            route,
            page,
            view,
            state,
        }
    }

    fn drop_screen(&self, screen: Screen<R, V>, cx: &mut Cx) -> NodeId {
        let Screen {
            mut page,
            view,
            state,
            ..
        } = screen;
        view.teardown(state, cx);
        page.release(cx);
        page.node
    }

    /// Ends a transition at once: its leaving page goes.
    fn finish_anim(&self, cx: &mut Cx) {
        self.anim.set(None);
        if let Some(page) = self.leaving.take() {
            if cx.tree.contains(page) {
                cx.tree.remove(page);
            }
        }
    }

    /// Brings the pushed screens in line with the path: keeps the ones
    /// whose routes still match, tears down the rest, builds the new ones,
    /// and starts the transition.
    fn sync(&self, cx: &mut Cx) {
        let path = self.path.with_untracked(|p| p.clone());
        let keep = {
            let screens = self.screens.borrow();
            let keep = screens
                .iter()
                .zip(&path)
                .take_while(|(s, r)| s.route == **r)
                .count();
            if keep == screens.len() && keep == path.len() {
                return;
            }
            keep
        };
        let old_top = self.top_page();
        // A committed swipe already moved the top page.
        let swiped = self.swipe_from.take();
        self.finish_anim(cx);
        let popped: Vec<Screen<R, V>> = self.screens.borrow_mut().drain(keep..).collect();
        let pushed = path.len() > keep;
        for route in &path[keep..] {
            let screen = self.build_screen(route.clone(), cx);
            self.screens.borrow_mut().push(screen);
        }
        let mut leaving = None;
        for screen in popped.into_iter().rev() {
            let page = self.drop_screen(screen, cx);
            if page == old_top && !pushed {
                leaving = Some(page);
            } else {
                cx.tree.remove(page);
            }
        }
        let mut children = vec![self.root.borrow().node];
        children.extend(self.screens.borrow().iter().map(|s| s.page.node));
        children.extend(leaving);
        cx.tree.set_children(self.node, &children);
        self.leaving.set(leaving);

        let look = look();
        let timing = timing(look);
        let new_top = self.top_page();
        let anim = match leaving {
            // Pushed only: the new top page arrives.
            None if pushed && new_top != old_top => Some(Anim {
                top: new_top,
                under: old_top,
                from: 0.0,
                to: 1.0,
                push: true,
                leaving: false,
                timing,
                look,
                t: None,
                interactive: None,
            }),
            // Popped only: the old top page leaves.
            Some(page) => {
                let from = swiped.unwrap_or(1.0);
                Some(Anim {
                    top: page,
                    under: new_top,
                    from,
                    to: 0.0,
                    push: false,
                    leaving: true,
                    timing: Timing::new(timing.duration * from as f64, timing.curve),
                    look,
                    t: None,
                    interactive: None,
                })
            }
            None => None,
        };
        self.anim.set(anim);
        request_frame();
    }

    /// Applies new destination closures to the screens still pushed (their
    /// parent ran again).
    fn rebuild_screens(&self, cx: &mut Cx) {
        let destination = self.destination.borrow().clone();
        let mut screens = self.screens.borrow_mut();
        for screen in screens.iter_mut() {
            let ctx = self.page_ctx(&screen.page);
            let view = ctx::with_ambient(&ctx, || destination(screen.route.clone()));
            let outer = std::mem::replace(&mut cx.ctx, ctx);
            view.rebuild(&screen.view, &mut screen.state, cx);
            cx.ctx = outer;
            screen.view = view;
        }
    }

    fn pages(&self) -> Vec<NodeId> {
        let mut pages = vec![self.root.borrow().node];
        pages.extend(self.screens.borrow().iter().map(|s| s.page.node));
        pages.extend(self.leaving.get());
        pages
    }
}

impl<R: Clone + PartialEq + 'static, V: View> Pending for Host<R, V> {
    fn apply(&self, cx: &mut Cx) {
        self.sync(cx);
    }
}

/// Opacity and sideways offset of the top and under pages at progress `p`.
fn visuals(anim: &Anim, p: f32, width: f32) -> ((f32, f32), (f32, f32)) {
    match anim.look {
        Look::Material => {
            let s = material::FADE_SPLIT;
            let (top, under) = if anim.push {
                (((p - s) / (1.0 - s)), (1.0 - p / s))
            } else {
                (((p - (1.0 - s)) / s), ((1.0 - s - p) / (1.0 - s)))
            };
            (
                (top.clamp(0.0, 1.0), material::SLIDE * (1.0 - p)),
                (under.clamp(0.0, 1.0), -material::SLIDE * p),
            )
        }
        Look::Cupertino => (
            (1.0, width * (1.0 - p)),
            (1.0, -width * cupertino::PARALLAX * p),
        ),
    }
}

impl<R: Clone + PartialEq + 'static, V: View> NavHost for Host<R, V> {
    fn node(&self) -> NodeId {
        self.node
    }

    fn depth(&self) -> usize {
        self.screens.borrow().len()
    }

    fn pop(&self) {
        self.navigator().pop();
    }

    fn step(&self, now: f64, cx: &mut Cx) -> bool {
        let mut moving = false;
        let mut shown = None;
        if let Some(mut anim) = self.anim.get() {
            match anim.interactive {
                Some(p) => shown = Some((anim, p)),
                None => {
                    let t = *anim.t.get_or_insert_with(|| {
                        Transition::new(anim.from, anim.to, now, anim.timing)
                    });
                    if t.done(now) {
                        if anim.leaving {
                            self.finish_anim(cx);
                        } else {
                            self.anim.set(None);
                        }
                    } else {
                        self.anim.set(Some(anim));
                        shown = Some((anim, t.value(now)));
                        moving = true;
                    }
                }
            }
        }
        let width = cx.tree.size(self.node).width;
        let top = self.top_page();
        for page in self.pages() {
            if !cx.tree.contains(page) {
                continue;
            }
            let (hidden, inert, opacity, x) = match shown {
                Some((anim, p)) if page == anim.top || page == anim.under => {
                    let (t, u) = visuals(&anim, p, width);
                    let (opacity, x) = if page == anim.top { t } else { u };
                    (false, true, opacity, x)
                }
                Some(_) => (true, false, 1.0, 0.0),
                None => (page != top, false, 1.0, 0.0),
            };
            cx.tree.set_hidden(page, hidden);
            cx.tree.set_inert(page, inert);
            cx.tree.set_opacity(page, opacity);
            cx.tree.set_translation(page, (x, 0.0));
        }
        moving
    }

    fn moving(&self) -> bool {
        self.anim.get().is_some()
    }

    fn swipe_to(&self, progress: f32) {
        let p = progress.clamp(0.0, 1.0);
        let anim = match self.anim.get() {
            Some(mut a) if a.interactive.is_some() => {
                a.interactive = Some(p);
                a
            }
            _ => Anim {
                top: self.top_page(),
                under: self.under_page(),
                from: p,
                to: 1.0,
                push: false,
                leaving: false,
                timing: timing(Look::Cupertino),
                look: Look::Cupertino,
                t: None,
                interactive: Some(p),
            },
        };
        self.anim.set(Some(anim));
    }

    fn swipe_end(&self, pop: bool) {
        let Some(anim) = self.anim.get() else {
            return;
        };
        let Some(p) = anim.interactive else {
            return;
        };
        if pop {
            // The pop the path change starts carries on from here.
            self.anim.set(None);
            self.swipe_from.set(Some(p));
            self.navigator().pop();
        } else {
            // Slide back into place.
            self.anim.set(Some(Anim {
                from: p,
                to: 1.0,
                interactive: None,
                timing: Timing::new(anim.timing.duration * (1.0 - p) as f64, anim.timing.curve),
                ..anim
            }));
        }
        request_frame();
    }
}

/// What a [`NavigationStack`] keeps between builds.
pub struct NavigationStackState<RootState, R: 'static, V: View> {
    host: Rc<Host<R, V>>,
    root: RootState,
}

impl<RootState: std::fmt::Debug, R: 'static, V: View> std::fmt::Debug
    for NavigationStackState<RootState, R, V>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NavigationStackState")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl<Root: View, R: Clone + PartialEq + 'static, V: View> View for NavigationStack<Root, R, V> {
    type State = NavigationStackState<Root::State, R, V>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let node = cx.tree.insert(Kind::ZStack {
            alignment: Alignment::TOP_START,
        });
        cx.tree.set_modifiers(node, vec![Modifier::fill_max_size()]);
        let (path, owns_path) = match self.path {
            Some(path) => (path, false),
            None => (State::new_unowned(Vec::new()), true),
        };
        let root_page = Page::new(cx, None, None);
        let host = Rc::new(Host {
            node,
            path,
            owns_path,
            ctx: RefCell::new(cx.ctx.clone()),
            destination: RefCell::new(self.destination.clone()),
            root: RefCell::new(root_page),
            screens: RefCell::new(Vec::new()),
            leaving: Cell::new(None),
            anim: Cell::new(None),
            swipe_from: Cell::new(None),
            watcher: RefCell::new(None),
        });
        let root_ctx = host.page_ctx(&host.root.borrow());
        let outer = std::mem::replace(&mut cx.ctx, root_ctx);
        let (root_node, root) = self.root.build(cx);
        cx.ctx = outer;
        let holder = host.root.borrow().holder;
        cx.tree.append_child(holder, root_node);
        cx.tree.append_child(node, host.root.borrow().node);

        // Screens already in the path, then a scope that follows it.
        host.sync(cx);
        host.anim.set(None);
        let weak = Rc::downgrade(&host);
        let watcher = Scope::new(move || {
            let Some(host) = weak.upgrade() else { return };
            host.path.with(|_| ());
            let pending: Weak<dyn Pending> = weak.clone();
            queue(pending);
        });
        *host.watcher.borrow_mut() = Some(watcher);
        let nav: Weak<dyn NavHost> = Rc::downgrade(&host) as Weak<dyn NavHost>;
        cx.navs.push(nav);
        (node, NavigationStackState { host, root })
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        let host = &state.host;
        *host.ctx.borrow_mut() = cx.ctx.clone();
        *host.destination.borrow_mut() = self.destination.clone();
        let root_ctx = host.page_ctx(&host.root.borrow());
        let outer = std::mem::replace(&mut cx.ctx, root_ctx);
        self.root.rebuild(&prev.root, &mut state.root, cx);
        cx.ctx = outer;
        host.rebuild_screens(cx);
        for page in host.pages() {
            paint_page(cx, page);
        }
        host.sync(cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        let host = state.host;
        host.watcher.borrow_mut().take();
        let root_ctx = host.page_ctx(&host.root.borrow());
        let outer = std::mem::replace(&mut cx.ctx, root_ctx);
        self.root.teardown(state.root, cx);
        cx.ctx = outer;
        let screens: Vec<_> = host.screens.borrow_mut().drain(..).collect();
        for screen in screens.into_iter().rev() {
            host.drop_screen(screen, cx);
        }
        host.root.borrow_mut().release(cx);
        if host.owns_path && host.path.is_alive() {
            host.path.dispose();
        }
    }

    fn node(state: &Self::State) -> NodeId {
        state.host.node
    }
}
