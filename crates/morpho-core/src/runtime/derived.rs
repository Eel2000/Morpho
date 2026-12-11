//! `derived(|| ..)`: a cached value computed from other state (Compose's
//! `derivedStateOf`, docs/dsl.md §3).

use std::cell::Cell;
use std::rc::Rc;

use super::{remember, Scope, State};

/// A read-only value computed from other state. Readers re-run only when the
/// computed value changes, not every time an input changes.
///
/// `Copy`, like [`State`]. It belongs to the component that created it and is
/// freed with it.
#[derive(Debug)]
pub struct Derived<T: 'static> {
    value: State<T>,
}

impl<T: 'static> Clone for Derived<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: 'static> Copy for Derived<T> {}

impl<T: 'static> Derived<T> {
    /// Read by borrowing. Registers a dependency for the running scope.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.value.with(f)
    }

    /// Copy or clone the value out. Registers a dependency for the running scope.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.value.get()
    }
}

impl<T: std::fmt::Display + 'static> std::fmt::Display for Derived<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.value.fmt(f)
    }
}

/// A value computed from other state and cached:
///
/// ```ignore
/// let items = state(vec![..]);
/// let empty = derived(move || items.with(Vec::is_empty));
/// // Components reading `empty` re-run when it flips, not on every edit.
/// ```
///
/// `compute` runs once now, then again whenever state it read changes, before
/// the components that read the result (so they see it in the same frame).
/// Readers are told only when the new value differs (`PartialEq`).
///
/// Like `state`, it is remembered by position in the component body, and
/// `compute` is the closure from the first run: capture state handles, not
/// plain values that change between runs.
pub fn derived<T: PartialEq + 'static>(compute: impl Fn() -> T + 'static) -> Derived<T> {
    remember(move || {
        let cell: Rc<Cell<Option<State<T>>>> = Rc::new(Cell::new(None));
        let out = cell.clone();
        let scope = Scope::new_eager(move || {
            let value = compute();
            match out.get() {
                // Created while this scope runs, so this scope owns it.
                None => out.set(Some(State::new(value))),
                Some(state) => {
                    if state.with_untracked(|old| *old != value) {
                        state.set(value);
                    }
                }
            }
        });
        let value = cell.get().expect("the first run created the value");
        (Derived { value }, Rc::new(scope))
    })
    .0
}
