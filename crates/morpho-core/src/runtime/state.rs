use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use super::with_inner;

/// An observable value in the runtime's arena.
///
/// `State<T>` is a small `Copy` handle (slot index plus generation), so closures
/// can capture it without cloning. It is `!Send`: it lives on the UI thread.
/// Using a handle after `dispose` panics instead of reading another value.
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

impl<T: 'static> State<T> {
    /// Create a state slot holding `value`.
    pub fn new(value: T) -> Self {
        let (index, generation) = with_inner(|rt| rt.alloc(Rc::new(RefCell::new(value))));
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

    /// Copy or clone the value out. Registers a dependency for the running scope.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    /// Replace the value and invalidate every scope that read it.
    pub fn set(&self, value: T) {
        self.update(|v| *v = value);
    }

    /// Change the value in place and invalidate every scope that read it.
    ///
    /// Do not read the same state from inside `f`.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        {
            let cell = self.cell(false);
            f(&mut cell.borrow_mut());
        }
        let requester = with_inner(|rt| rt.notify(self.index));
        if let Some(request) = requester {
            request();
        }
    }

    /// Free the slot. Every copy of this handle becomes invalid.
    pub fn dispose(self) {
        with_inner(|rt| {
            self.check(rt);
            rt.free(self.index);
        });
    }
}
