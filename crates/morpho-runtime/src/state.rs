use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Arc;

use super::executor::{Sent, Shared};
use super::with_inner;

/// An observable value in the runtime's arena.
///
/// `State<T>` is a small `Copy` handle (slot index plus generation), so closures
/// can capture it without cloning. It is `!Send`: it lives on the UI thread.
/// Once the slot is freed (`dispose`, or its component left the tree), reading
/// panics instead of returning another value, and writing does nothing: a
/// task may finish after the screen that started it is gone. Use
/// [`try_get`](State::try_get) to read in such a task.
pub struct State<T: 'static> {
    index: usize,
    generation: u32,
    _marker: PhantomData<*const T>,
}

impl<T: 'static> Clone for State<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: 'static> Copy for State<T> {}

/// Two handles are equal when they name the same slot.
impl<T: 'static> PartialEq for State<T> {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && self.generation == other.generation
    }
}

impl<T: 'static> Eq for State<T> {}

impl<T: 'static> State<T> {
    /// Create a state slot holding `value`. When a scope is running (a
    /// component body), the scope owns the slot and frees it when it goes away.
    pub fn new(value: T) -> Self {
        let (index, generation) = with_inner(|rt| rt.alloc(Rc::new(RefCell::new(value))));
        Self::from_slot(index, generation)
    }

    /// A slot that lives until disposed by hand (environment values).
    #[doc(hidden)]
    pub fn new_unowned(value: T) -> Self {
        let (index, generation) = with_inner(|rt| rt.alloc_unowned(Rc::new(RefCell::new(value))));
        Self::from_slot(index, generation)
    }

    fn from_slot(index: usize, generation: u32) -> Self {
        State {
            index,
            generation,
            _marker: PhantomData,
        }
    }

    fn check(&self, rt: &super::Inner) {
        assert!(
            rt.is_live(self.index, self.generation),
            "State used after it was disposed"
        );
    }

    fn cell(&self, track: bool) -> Rc<RefCell<T>> {
        let any = with_inner(|rt| {
            self.check(rt);
            if track {
                rt.track_read(self.index);
            }
            rt.slot_value(self.index)
        });
        any.downcast::<RefCell<T>>().expect("state type")
    }

    /// Read by borrowing. Registers a dependency for the running scope.
    ///
    /// Do not call `set` or `update` on the same state from inside `f`.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let cell = self.cell(true);
        let value = cell.borrow();
        f(&value)
    }

    /// Read without registering a dependency.
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let cell = self.cell(false);
        let value = cell.borrow();
        f(&value)
    }

    /// True while the slot has not been freed (by `dispose` or its owner).
    pub fn is_alive(&self) -> bool {
        with_inner(|rt| rt.is_live(self.index, self.generation))
    }

    /// Copy or clone the value out. Registers a dependency for the running scope.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    /// [`get`](State::get), or `None` once the slot has been freed. For tasks
    /// that may outlive the component that owns the state.
    pub fn try_get(&self) -> Option<T>
    where
        T: Clone,
    {
        self.is_alive().then(|| self.get())
    }

    /// Replace the value and invalidate every scope that read it. Does
    /// nothing once the slot has been freed.
    #[track_caller]
    pub fn set(&self, value: T) {
        self.update(|v| *v = value);
    }

    /// Change the value in place and invalidate every scope that read it.
    /// Once the slot has been freed, does nothing: `f` is not called.
    ///
    /// Do not read the same state from inside `f`.
    #[track_caller]
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        if !self.is_alive() {
            note_late_write(std::panic::Location::caller());
            return;
        }
        {
            let cell = self.cell(false);
            f(&mut cell.borrow_mut());
        }
        // `f` may have freed the slot.
        let requester = with_inner(|rt| {
            rt.is_live(self.index, self.generation)
                .then(|| rt.notify(self.index))
                .flatten()
        });
        if let Some(request) = requester {
            request();
        }
    }

    /// A handle other threads use to set this state (`Send + Clone`). Values
    /// are applied on the UI thread at the start of the next frame, the
    /// latest one per state; values sent after the state is freed are
    /// dropped.
    ///
    /// ```ignore
    /// let tx = progress.sender();
    /// std::thread::spawn(move || for p in work() { tx.set(p) });
    /// ```
    pub fn sender(&self) -> StateSender<T>
    where
        T: Send,
    {
        StateSender {
            index: self.index,
            generation: self.generation,
            shared: with_inner(|rt| rt.shared()),
            _marker: PhantomData,
        }
    }

    /// Free the slot. Every copy of this handle becomes invalid.
    pub fn dispose(self) {
        let value = with_inner(|rt| {
            self.check(rt);
            rt.free(self.index)
        });
        drop(value);
    }
}

/// Debug builds: reports the first write to a freed state.
fn note_late_write(at: &std::panic::Location<'_>) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if cfg!(debug_assertions) {
        ONCE.call_once(|| {
            eprintln!("morpho: {at} set a State whose component is gone; ignored (reported once)");
        });
    }
}

/// Sets a [`State`] from any thread. See [`State::sender`].
pub struct StateSender<T> {
    index: usize,
    generation: u32,
    shared: Arc<Shared>,
    _marker: PhantomData<fn(T)>,
}

impl<T> std::fmt::Debug for StateSender<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StateSender")
            .field("index", &self.index)
            .field("generation", &self.generation)
            .finish_non_exhaustive()
    }
}

impl<T> Clone for StateSender<T> {
    fn clone(&self) -> Self {
        StateSender {
            index: self.index,
            generation: self.generation,
            shared: self.shared.clone(),
            _marker: PhantomData,
        }
    }
}

impl<T: Send + 'static> StateSender<T> {
    /// Replaces the value on the UI thread. A newer `set` replaces one still
    /// waiting.
    pub fn set(&self, value: T) {
        let (index, generation) = (self.index, self.generation);
        self.shared.send(Sent {
            key: Some((index, generation)),
            apply: Box::new(move || {
                let state = State::<T>::from_slot(index, generation);
                if state.is_alive() {
                    state.set(value);
                }
            }),
        });
    }

    /// Changes the value in place on the UI thread.
    pub fn update(&self, f: impl FnOnce(&mut T) + Send + 'static) {
        let (index, generation) = (self.index, self.generation);
        self.shared.send(Sent {
            key: None,
            apply: Box::new(move || {
                let state = State::<T>::from_slot(index, generation);
                if state.is_alive() {
                    state.update(f);
                }
            }),
        });
    }
}

/// `format!("{count}")` reads the value (and registers a dependency), so
/// `rx!("Taps: {count}")` works with state directly.
impl<T: std::fmt::Display + 'static> std::fmt::Display for State<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.with(|v| v.fmt(f))
    }
}

impl<T: std::fmt::Debug + 'static> std::fmt::Debug for State<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_alive() {
            self.with_untracked(|v| f.debug_tuple("State").field(v).finish())
        } else {
            f.write_str("State(<disposed>)")
        }
    }
}
