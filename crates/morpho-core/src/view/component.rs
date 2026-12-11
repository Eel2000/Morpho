//! Components: recomposition scopes that produce views.
//!
//! A component runs its body inside a [`Scope`]. State read in the body makes
//! it run again (once per frame at most); the new view value is then rebuilt
//! against the previous one.
//!
//! `#[component]` (from `morpho-macros`) turns a function into a component
//! whose parameters become [`Props`]: when a parent rebuilds and passes equal
//! parameters, the body is skipped (docs/architecture.md §4, "Skipping").
//! `component(|| ..)` is the closure form; a closure cannot be compared, so it
//! re-runs whenever its parent rebuilds.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::ctx::{self, Ctx};
use super::{Cx, View};
use crate::runtime::Scope;
use crate::tree::NodeId;

/// The parameters of a component. `#[component]` implements it for the struct
/// it generates from a function's parameters.
pub trait Props: Clone + 'static {
    /// Takes the parameters a parent passed this time and reports whether the
    /// body must run again. Fields that compare equal are left alone; callback
    /// fields ([`Handler`]) take the new closure without counting as a change.
    fn update(&mut self, new: Self) -> bool;
}

/// No parameters to compare: the closure form, which always re-runs.
impl Props for () {
    fn update(&mut self, _new: Self) -> bool {
        true
    }
}

/// A callback parameter of a component. It always calls the latest closure
/// the parent passed, and a new closure never counts as a change, so a
/// component is skipped even when its callbacks capture new values (React's
/// `useEvent` pattern).
pub struct Handler<F: ?Sized> {
    slot: Rc<RefCell<Rc<F>>>,
}

impl<F: ?Sized> std::fmt::Debug for Handler<F> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Handler").finish_non_exhaustive()
    }
}

impl<F: ?Sized> Handler<F> {
    /// A component from its body function (`#[component]` writes this).
    pub fn new(f: Rc<F>) -> Self {
        Handler {
            slot: Rc::new(RefCell::new(f)),
        }
    }

    /// The latest closure.
    pub fn get(&self) -> Rc<F> {
        self.slot.borrow().clone()
    }

    /// Points this handler, and every caller made from it, at `new`'s closure.
    pub fn set(&self, new: Handler<F>) {
        let f = new.get();
        *self.slot.borrow_mut() = f;
    }
}

impl<F: ?Sized> Clone for Handler<F> {
    fn clone(&self) -> Self {
        Handler {
            slot: self.slot.clone(),
        }
    }
}

/// A view produced by a reactive body from props `P`.
pub struct Component<V, P = ()> {
    props: P,
    body: Body<V, P>,
}

impl<V, P: std::fmt::Debug> std::fmt::Debug for Component<V, P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Component")
            .field("props", &self.props)
            .finish_non_exhaustive()
    }
}

type Body<V, P> = Rc<dyn Fn(&P) -> V>;

/// A component: `component(|| { let n = state(0); text(format!("{}", n.get())) })`.
///
/// It re-runs whenever its parent rebuilds. Use `#[component]` on a function
/// to skip the body when the parameters did not change.
pub fn component<V: View>(body: impl Fn() -> V + 'static) -> Component<V> {
    Component {
        props: (),
        body: Rc::new(move |_: &()| body()),
    }
}

/// The component `#[component]` expands to: `body` runs with `props`, and is
/// skipped when a parent passes props that [`Props::update`] finds unchanged.
pub fn component_with<P: Props, V: View>(
    props: P,
    body: impl Fn(&P) -> V + 'static,
) -> Component<V, P> {
    Component {
        props,
        body: Rc::new(body),
    }
}

pub struct ComponentState<V: View, P> {
    inner: Rc<Inner<V, P>>,
}

impl<V: View, P> std::fmt::Debug for ComponentState<V, P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ComponentState").finish_non_exhaustive()
    }
}

struct Inner<V: View, P> {
    body: RefCell<Body<V, P>>,
    props: RefCell<P>,
    /// The value the body produced last, not yet applied to the tree.
    pending: RefCell<Option<V>>,
    /// The applied value and its state.
    current: RefCell<Option<(V, V::State)>>,
    scope: RefCell<Option<Scope>>,
    /// The context it was built in: ambient while the body runs, and the
    /// one its children are built in.
    ctx: RefCell<Ctx>,
}

/// Something with a view value waiting to be applied to the tree.
pub(crate) trait Pending {
    fn apply(&self, cx: &mut Cx);
}

thread_local! {
    /// Components whose body ran outside a build (during `recompose`).
    static PENDING: RefCell<Vec<Weak<dyn Pending>>> = const { RefCell::new(Vec::new()) };
}

/// Queues `pending` to be applied after this frame's `recompose`.
pub(crate) fn queue(pending: Weak<dyn Pending>) {
    PENDING.with(|p| p.borrow_mut().push(pending));
}

/// Applies the values of every component that recomposed, in the order they
/// ran (parents first). Called by [`crate::app::App`] after `recompose`.
pub(crate) fn apply_pending(cx: &mut Cx) {
    loop {
        let batch = PENDING.with(|p| std::mem::take(&mut *p.borrow_mut()));
        if batch.is_empty() {
            return;
        }
        for pending in batch.iter().filter_map(Weak::upgrade) {
            pending.apply(cx);
        }
    }
}

impl<V: View, P: 'static> Pending for Inner<V, P> {
    fn apply(&self, cx: &mut Cx) {
        let Some(new) = self.pending.borrow_mut().take() else {
            return; // already applied by a parent's rebuild
        };
        let mut current = self.current.borrow_mut();
        let outer = std::mem::replace(&mut cx.ctx, self.ctx.borrow().clone());
        match current.take() {
            Some((old, mut state)) => {
                new.rebuild(&old, &mut state, cx);
                *current = Some((new, state));
            }
            None => {
                let (_, state) = new.build(cx);
                *current = Some((new, state));
            }
        }
        cx.ctx = outer;
    }
}

impl<V: View, P: Props> View for Component<V, P> {
    type State = ComponentState<V, P>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let inner = Rc::new(Inner {
            body: RefCell::new(self.body.clone()),
            props: RefCell::new(self.props.clone()),
            pending: RefCell::new(None),
            current: RefCell::new(None),
            scope: RefCell::new(None),
            ctx: RefCell::new(cx.ctx.clone()),
        });
        let weak = Rc::downgrade(&inner);
        let scope = Scope::new(move || {
            let Some(inner) = weak.upgrade() else { return };
            let body = inner.body.borrow().clone();
            let context = inner.ctx.borrow().clone();
            let view = ctx::with_ambient(&context, || body(&inner.props.borrow()));
            *inner.pending.borrow_mut() = Some(view);
            let queued: Weak<dyn Pending> = weak.clone();
            PENDING.with(|p| p.borrow_mut().push(queued));
        });
        *inner.scope.borrow_mut() = Some(scope);
        inner.apply(cx);
        let state = ComponentState { inner };
        (Self::node(&state), state)
    }

    fn rebuild(&self, _prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        *state.inner.body.borrow_mut() = self.body.clone();
        *state.inner.ctx.borrow_mut() = cx.ctx.clone();
        let changed = state.inner.props.borrow_mut().update(self.props.clone());
        if changed {
            if let Some(scope) = state.inner.scope.borrow().as_ref() {
                scope.run();
            }
            state.inner.apply(cx);
        }
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        state.inner.scope.borrow_mut().take();
        if let Some((view, s)) = state.inner.current.borrow_mut().take() {
            view.teardown(s, cx);
        }
    }

    fn node(state: &Self::State) -> NodeId {
        let current = state.inner.current.borrow();
        let (_, s) = current.as_ref().expect("component is built");
        V::node(s)
    }
}

/// Support code for `#[component]`. Not part of the public API.
#[doc(hidden)]
pub mod private {
    use std::rc::Rc;
    use std::sync::Arc;

    /// Compares two values of a parameter: `(&&EqProbe(a, b)).probe_eq(name)`.
    ///
    /// Autoref specialisation picks, in this order:
    /// 1. [`ViaPointer`] (on `&EqProbe`): `Rc` / `Arc` of a `PartialEq` type,
    ///    equal when they point to the same value, else compared by value;
    /// 2. [`ViaPartialEq`] (on `&&EqProbe`): any `PartialEq` type;
    /// 3. [`ViaFallback`] (on `EqProbe`): anything else, never equal, so the
    ///    component re-runs; debug builds report the parameter once.
    #[derive(Debug)]
    pub struct EqProbe<'a, T>(pub &'a T, pub &'a T);

    pub trait ViaPointer {
        fn probe_eq(&self, name: &'static str) -> bool;
    }

    impl<T: ?Sized + PartialEq> ViaPointer for &EqProbe<'_, Rc<T>> {
        fn probe_eq(&self, _: &'static str) -> bool {
            Rc::ptr_eq(self.0, self.1) || self.0 == self.1
        }
    }

    impl<T: ?Sized + PartialEq> ViaPointer for &EqProbe<'_, Arc<T>> {
        fn probe_eq(&self, _: &'static str) -> bool {
            Arc::ptr_eq(self.0, self.1) || self.0 == self.1
        }
    }

    pub trait ViaPartialEq {
        fn probe_eq(&self, name: &'static str) -> bool;
    }

    impl<T: PartialEq> ViaPartialEq for &&EqProbe<'_, T> {
        fn probe_eq(&self, _: &'static str) -> bool {
            self.0 == self.1
        }
    }

    pub trait ViaFallback {
        fn probe_eq(&self, name: &'static str) -> bool;
    }

    impl<T> ViaFallback for EqProbe<'_, T> {
        fn probe_eq(&self, name: &'static str) -> bool {
            super::note_not_skippable(name);
            false
        }
    }
}

// The initialiser is const; the lint misfires on some targets.
#[allow(clippy::missing_const_for_thread_local)]
mod tls {
    use std::cell::RefCell;
    thread_local! {
        pub(super) static NOT_SKIPPABLE: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }
}
use tls::NOT_SKIPPABLE;

/// Debug builds: records a parameter that cannot be compared, and prints it
/// the first time.
fn note_not_skippable(name: &'static str) {
    if !cfg!(debug_assertions) {
        return;
    }
    NOT_SKIPPABLE.with_borrow_mut(|seen| {
        if !seen.contains(&name) {
            seen.push(name);
            eprintln!(
                "morpho: {name} is not PartialEq, so this component re-runs whenever its \
                 parent does. Derive PartialEq on its type to let it be skipped."
            );
        }
    });
}

/// Debug builds: the component parameters seen so far that are not
/// `PartialEq`, as `module::component: `param``. Each makes its component
/// re-run with its parent (docs/architecture.md §4). Empty in release builds.
pub fn not_skippable() -> Vec<&'static str> {
    NOT_SKIPPABLE.with_borrow(|seen| seen.clone())
}
