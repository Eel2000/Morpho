//! Deferred reads (`rx!`, docs/dsl.md §4): a property given as a closure is
//! read by a small effect bound to that property, so changing the state it
//! reads updates that property only, without re-running the component.

use std::rc::Rc;

use crate::runtime::{Derived, State};

/// A property value: fixed, or read from state each time it changes.
pub enum Reactive<T> {
    /// A fixed value.
    Value(T),
    /// A value read each time the view builds (a state, a derived value).
    Read(Rc<dyn Fn() -> T>),
}

impl<T: std::fmt::Debug> std::fmt::Debug for Reactive<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reactive::Value(value) => f.debug_tuple("Value").field(value).finish(),
            Reactive::Read(_) => f.debug_tuple("Read").finish_non_exhaustive(),
        }
    }
}

/// What a reactive property accepts: a plain value, a [`State`] or
/// [`Derived`] (a deferred read of it), or a closure (`rx!(..)`).
pub trait IntoReactive<T> {
    /// The value, fixed or read.
    fn into_reactive(self) -> Reactive<T>;
}

impl IntoReactive<String> for String {
    fn into_reactive(self) -> Reactive<String> {
        Reactive::Value(self)
    }
}

impl IntoReactive<String> for &str {
    fn into_reactive(self) -> Reactive<String> {
        Reactive::Value(self.to_owned())
    }
}

impl IntoReactive<String> for &String {
    fn into_reactive(self) -> Reactive<String> {
        Reactive::Value(self.clone())
    }
}

impl<F, S> IntoReactive<String> for F
where
    F: Fn() -> S + 'static,
    S: Into<String>,
{
    fn into_reactive(self) -> Reactive<String> {
        Reactive::Read(Rc::new(move || self().into()))
    }
}

impl<T: std::fmt::Display + 'static> IntoReactive<String> for State<T> {
    fn into_reactive(self) -> Reactive<String> {
        Reactive::Read(Rc::new(move || self.to_string()))
    }
}

impl<T: std::fmt::Display + 'static> IntoReactive<String> for Derived<T> {
    fn into_reactive(self) -> Reactive<String> {
        Reactive::Read(Rc::new(move || self.to_string()))
    }
}

/// A deferred read: `rx!("Taps: {count}")` is `move || format!("Taps: {count}")`,
/// and `rx!(expr)` is `move || expr`. Give it to a property (`text(rx!(..))`)
/// and only that property updates when the state it reads changes; the
/// component does not re-run. An optimisation, never needed for correctness.
#[macro_export]
macro_rules! rx {
    ($fmt:literal $(, $arg:expr)* $(,)?) => {
        move || ::std::format!($fmt $(, $arg)*)
    };
    ($e:expr) => {
        move || $e
    };
}
