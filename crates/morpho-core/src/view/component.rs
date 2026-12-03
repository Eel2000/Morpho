//! Components: recomposition scopes that produce views.
//!
//! `component(|| ...)` runs its body inside a [`Scope`]. State read in the
//! body makes it run again (once per frame at most); the new view value is
//! then rebuilt against the previous one. `#[component]` (later) generates the
//! same thing from a function, adding parameter skipping.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::{Cx, View};
use crate::runtime::Scope;
use crate::tree::NodeId;

/// A view produced by a reactive body.
pub struct Component<V> {
    body: Rc<dyn Fn() -> V>,
}

/// A component: `component(|| { let n = state(0); text(format!("{}", n.get())) })`.
///
/// Until `#[component]` arrives, a component re-runs whenever its parent
/// rebuilds (there is no parameter skipping yet).
pub fn component<V: View>(body: impl Fn() -> V + 'static) -> Component<V> {
    Component {
        body: Rc::new(body),
    }
}

pub struct ComponentState<V: View> {
    inner: Rc<Inner<V>>,
}

struct Inner<V: View> {
    body: RefCell<Rc<dyn Fn() -> V>>,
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

impl<V: View> Pending for Inner<V> {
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

impl<V: View> View for Component<V> {
    type State = ComponentState<V>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let inner = Rc::new(Inner {
            body: RefCell::new(self.body.clone()),
            pending: RefCell::new(None),
            current: RefCell::new(None),
            scope: RefCell::new(None),
        });
        let weak = Rc::downgrade(&inner);
        let scope = Scope::new(move || {
            let Some(inner) = weak.upgrade() else { return };
            let body = inner.body.borrow().clone();
            let view = body();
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
        if let Some(scope) = state.inner.scope.borrow().as_ref() {
            scope.run();
        }
        state.inner.apply(cx);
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
