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

impl<F: ?Sized> Handler<F> {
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

struct Inner<V: View, P> {
    body: RefCell<Body<V, P>>,
    props: RefCell<P>,
    /// The value the body produced last, not yet applied to the tree.
    pending: RefCell<Option<V>>,
    /// The applied value and its state.
    current: RefCell<Option<(V, V::State)>>,
    scope: RefCell<Option<Scope>>,
}

/// Something with a view value waiting to be applied to the tree.
trait Pending {
    fn apply(&self, cx: &mut Cx);
}

thread_local! {
    /// Components whose body ran outside a build (during `recompose`).
    static PENDING: RefCell<Vec<Weak<dyn Pending>>> = const { RefCell::new(Vec::new()) };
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
        });
        let weak = Rc::downgrade(&inner);
        let scope = Scope::new(move || {
            let Some(inner) = weak.upgrade() else { return };
            let body = inner.body.borrow().clone();
            let view = body(&inner.props.borrow());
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
    /// Compares two parameter values if their type is `PartialEq`, and
    /// otherwise reports them as different (so the component re-runs).
    ///
    /// Autoref specialisation: `(&EqProbe(a, b)).probe_eq()` finds
    /// [`ViaPartialEq`] on `EqProbe` by value when `T: PartialEq`, and only
    /// then falls back to [`ViaFallback`] on `&EqProbe`.
    pub struct EqProbe<'a, T>(pub &'a T, pub &'a T);

    pub trait ViaPartialEq {
        fn probe_eq(&self) -> bool;
    }

    impl<T: PartialEq> ViaPartialEq for EqProbe<'_, T> {
        fn probe_eq(&self) -> bool {
            self.0 == self.1
        }
    }

    pub trait ViaFallback {
        fn probe_eq(&self) -> bool;
    }

    impl<T> ViaFallback for &EqProbe<'_, T> {
        fn probe_eq(&self) -> bool {
            false
        }
    }
}
