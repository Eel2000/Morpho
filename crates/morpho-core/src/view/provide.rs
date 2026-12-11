//! Services: values a view provides to everything built inside it, read
//! with [`use_ctx`] (docs/app-basics.md §7). The app's own come from
//! [`app`]`(root).provide(..)`.

use std::any::Any;
use std::rc::Rc;

use super::ctx;
use super::{Cx, View};
use crate::tree::NodeId;

/// `view` with `values` visible to everything built inside it. Built by
/// [`super::ViewExt::provide`].
pub struct Provide<V> {
    view: V,
    values: Vec<Rc<dyn Any>>,
}

impl<V: std::fmt::Debug> std::fmt::Debug for Provide<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Provide")
            .field("view", &self.view)
            .field("values", &self.values.len())
            .finish_non_exhaustive()
    }
}

impl<V> Provide<V> {
    pub(super) fn new<T: Clone + 'static>(view: V, value: T) -> Self {
        Self {
            view,
            values: vec![Rc::new(value)],
        }
    }

    /// Runs `f` with the context extended by this view's values.
    fn inside<R>(&self, cx: &mut Cx, f: impl FnOnce(&mut Cx) -> R) -> R {
        let outer = cx.ctx.clone();
        cx.ctx = self
            .values
            .iter()
            .fold(outer.clone(), |c, v| c.with_any(Rc::clone(v)));
        let out = f(cx);
        cx.ctx = outer;
        out
    }
}

impl<V: View> View for Provide<V> {
    type State = V::State;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        self.inside(cx, |cx| self.view.build(cx))
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.inside(cx, |cx| self.view.rebuild(&prev.view, state, cx));
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.view.teardown(state, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        V::node(state)
    }
}

/// The value of type `T` that the nearest view above provided (or the app,
/// through [`app`]). Call it in a component's body, like `state(..)`, and
/// capture the value in closures and tasks.
///
/// # Panics
/// If nothing above provided a `T`; the message names the type. Use
/// [`try_use_ctx`] when a `T` is optional.
pub fn use_ctx<T: Clone + 'static>() -> T {
    try_use_ctx().unwrap_or_else(|| {
        panic!(
            "use_ctx: no {} was provided above this component; add .provide(..) to a view \
             above it or to app(root)",
            std::any::type_name::<T>()
        )
    })
}

/// The value of type `T` that the nearest view above provided, if any.
pub fn try_use_ctx<T: Clone + 'static>() -> Option<T> {
    ctx::ambient::<T>()
}

/// An app: its root view and the services every screen can read with
/// [`use_ctx`]. Hand it to the platform's `main!` macro:
/// `morpho_android::main!(app(root).provide(Settings::default()))`.
pub struct AppBuilder<F> {
    root: F,
    values: Vec<Rc<dyn Any>>,
    theme: Option<crate::theme::Theme>,
}

impl<F> std::fmt::Debug for AppBuilder<F> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppBuilder")
            .field("theme", &self.theme)
            .finish_non_exhaustive()
    }
}

/// Starts an app with `root`, a function that returns the root view.
pub fn app<F: FnOnce() -> V, V: View>(root: F) -> AppBuilder<F> {
    AppBuilder {
        root,
        values: Vec::new(),
        theme: None,
    }
}

impl<F> AppBuilder<F> {
    /// Makes `value` readable with [`use_ctx`] everywhere in the app. A
    /// view's own `.provide(..)` of the same type hides it in its subtree.
    pub fn provide<T: Clone + 'static>(mut self, value: T) -> Self {
        self.values.push(Rc::new(value));
        self
    }

    /// Bundles a font family with the app (docs/polish.md §3); use it with
    /// `.font_family("Name")` or `Theme::font_family("Name")`.
    pub fn font(self, family: crate::font::FontFamily) -> Self {
        crate::font::register_family(family);
        self
    }

    /// The app's theme: its design, light or dark, and its colours
    /// (docs/polish.md §2). [`crate::theme::Theme::platform`] by default.
    pub fn theme(mut self, theme: crate::theme::Theme) -> Self {
        self.theme = Some(theme);
        self
    }
}

/// What a host takes as the app: a function returning the root view, or
/// an [`AppBuilder`].
pub trait IntoRoot {
    /// The root view.
    type View: View;
    /// The root view, with what the app provides around it.
    fn into_root(self) -> Self::View;
}

impl<F: FnOnce() -> V, V: View> IntoRoot for F {
    type View = V;
    fn into_root(self) -> V {
        self()
    }
}

impl<F: FnOnce() -> V, V: View> IntoRoot for AppBuilder<F> {
    type View = Provide<V>;
    fn into_root(self) -> Provide<V> {
        if let Some(theme) = self.theme {
            crate::theme::set_app_theme(theme);
        }
        Provide {
            view: (self.root)(),
            values: self.values,
        }
    }
}
