//! Reactive runtime: state, dependency tracking and recomposition scopes.
//!
//! See docs/architecture.md Â§4. This is the first slice: a main-thread arena of
//! state slots, scopes that record which state they read, invalidation when
//! state is set, and a once-per-frame `recompose` pass. Positional memory
//! (`remember`), skipping and `#[component]` come in later changes.
//!
//! The runtime is thread-local and `!Send`: it belongs to the UI thread.

mod state;

pub use state::State;

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

pub(crate) type ScopeId = usize;
type ScopeBody = Rc<RefCell<dyn FnMut()>>;

struct Slot {
    generation: u32,
    value: Option<Rc<dyn Any>>,
    readers: BTreeSet<ScopeId>,
}

struct ScopeEntry {
    body: Option<ScopeBody>,
    deps: Vec<usize>,
    /// Values kept by `remember`, in call order.
    memo: Vec<Rc<dyn Any>>,
    /// Next `memo` index while the body runs.
    cursor: usize,
    invalid: bool,
    alive: bool,
}

#[derive(Default)]
pub(crate) struct Inner {
    slots: Vec<Slot>,
    free_slots: Vec<usize>,
    scopes: Vec<ScopeEntry>,
    current: Vec<ScopeId>,
    frame_requester: Option<Rc<dyn Fn()>>,
}

thread_local! {
    static RUNTIME: RefCell<Inner> = RefCell::new(Inner::default());
}

pub(crate) fn with_inner<R>(f: impl FnOnce(&mut Inner) -> R) -> R {
    RUNTIME.with(|r| f(&mut r.borrow_mut()))
}

impl Inner {
    pub(crate) fn alloc(&mut self, value: Rc<dyn Any>) -> (usize, u32) {
        if let Some(index) = self.free_slots.pop() {
            let slot = &mut self.slots[index];
            slot.value = Some(value);
            (index, slot.generation)
        } else {
            self.slots.push(Slot {
                generation: 0,
                value: Some(value),
                readers: BTreeSet::new(),
            });
            (self.slots.len() - 1, 0)
        }
    }

    pub(crate) fn is_live(&self, index: usize, generation: u32) -> bool {
        self.slots
            .get(index)
            .is_some_and(|s| s.generation == generation && s.value.is_some())
    }

    pub(crate) fn slot_value(&self, index: usize) -> Rc<dyn Any> {
        self.slots[index]
            .value
            .clone()
            .expect("live slot has a value")
    }

    /// Record that the running scope (if any) read this slot.
    pub(crate) fn track_read(&mut self, index: usize) {
        if let Some(&scope) = self.current.last() {
            self.slots[index].readers.insert(scope);
            let deps = &mut self.scopes[scope].deps;
            if !deps.contains(&index) {
                deps.push(index);
            }
        }
    }

    /// Mark every reader of this slot invalid and ask for a frame.
    pub(crate) fn notify(&mut self, index: usize) -> Option<Rc<dyn Fn()>> {
        let readers: Vec<ScopeId> = self.slots[index].readers.iter().copied().collect();
        let mut any = false;
        for id in readers {
            let scope = &mut self.scopes[id];
            if scope.alive && !scope.invalid {
                scope.invalid = true;
                any = true;
            }
        }
        if any {
            self.frame_requester.clone()
        } else {
            None
        }
    }

    pub(crate) fn free(&mut self, index: usize) {
        let slot = &mut self.slots[index];
        slot.value = None;
        slot.generation = slot.generation.wrapping_add(1);
        slot.readers.clear();
        self.free_slots.push(index);
    }

    fn clear_deps(&mut self, scope: ScopeId) {
        for dep in std::mem::take(&mut self.scopes[scope].deps) {
            self.slots[dep].readers.remove(&scope);
        }
    }
}

/// A recomposition scope: a body that re-runs when state it read changes.
///
/// Dropping the handle disposes the scope; its dependencies are released.
pub struct Scope {
    id: ScopeId,
}

impl Scope {
    /// Create a scope and run its body once, recording the state it reads.
    pub fn new(body: impl FnMut() + 'static) -> Scope {
        let body: ScopeBody = Rc::new(RefCell::new(body));
        let id = with_inner(|rt| {
            rt.scopes.push(ScopeEntry {
                body: Some(body.clone()),
                deps: Vec::new(),
                memo: Vec::new(),
                cursor: 0,
                invalid: false,
                alive: true,
            });
            rt.scopes.len() - 1
        });
        run_scope(id, &body);
        Scope { id }
    }

    /// True if state this scope read has changed since it last ran.
    pub fn is_invalid(&self) -> bool {
        with_inner(|rt| rt.scopes[self.id].invalid)
    }

    /// Run the body again now, for example because the parent passed new
    /// parameters. Values from `remember` and `state` are kept.
    pub fn run(&self) {
        let body = with_inner(|rt| rt.scopes[self.id].body.clone());
        if let Some(body) = body {
            run_scope(self.id, &body);
        }
    }
}

/// Keep a value across recompositions of the running scope.
///
/// The first run calls `init`; later runs return a clone of the stored value.
/// Identity is the call order inside the body, as in Compose: a `remember`
/// inside a loop or a condition must run the same number of times each pass
/// (keys for loops come later). Outside any scope, `init` runs every time.
pub fn remember<T: Clone + 'static>(init: impl FnOnce() -> T) -> T {
    let found = with_inner(|rt| {
        let scope = *rt.current.last()?;
        let entry = &mut rt.scopes[scope];
        let index = entry.cursor;
        entry.cursor += 1;
        Some((scope, index, entry.memo.get(index).cloned()))
    });
    match found {
        None => init(),
        Some((_, _, Some(stored))) => stored
            .downcast_ref::<T>()
            .expect(
                "remember: a different type at this position; calls changed order between passes",
            )
            .clone(),
        Some((scope, index, None)) => {
            // `init` may create state, so the runtime is not borrowed here.
            let value = init();
            with_inner(|rt| {
                let memo = &mut rt.scopes[scope].memo;
                debug_assert_eq!(memo.len(), index, "remember: calls changed order");
                memo.push(Rc::new(value.clone()));
            });
            value
        }
    }
}

/// A state value remembered by the running scope: created with `init` on the
/// first run, the same `State` on every later run.
///
/// ```ignore
/// let count = state(0);
/// button("Tap", move || count.update(|c| *c += 1))
/// ```
pub fn state<T: 'static>(init: T) -> State<T> {
    remember(|| State::new(init))
}

impl Drop for Scope {
    fn drop(&mut self) {
        with_inner(|rt| {
            rt.clear_deps(self.id);
            let scope = &mut rt.scopes[self.id];
            scope.alive = false;
            scope.invalid = false;
            scope.body = None;
            scope.memo.clear();
        });
    }
}

fn run_scope(id: ScopeId, body: &ScopeBody) {
    with_inner(|rt| {
        rt.clear_deps(id);
        rt.scopes[id].invalid = false;
        rt.scopes[id].cursor = 0;
        rt.current.push(id);
    });
    // The runtime is not borrowed while user code runs, so the body may read
    // and set state freely.
    (body.borrow_mut())();
    with_inner(|rt| {
        rt.current.pop();
    });
}

/// Run every invalid scope once, in creation order (parents before children).
/// State set during this pass invalidates scopes for the *next* frame.
/// Returns how many scopes ran.
pub fn recompose() -> usize {
    let pending: Vec<(ScopeId, ScopeBody)> = with_inner(|rt| {
        rt.scopes
            .iter()
            .enumerate()
            .filter(|(_, s)| s.alive && s.invalid)
            .filter_map(|(id, s)| s.body.clone().map(|b| (id, b)))
            .collect()
    });
    let mut ran = 0;
    for (id, body) in pending {
        // A scope disposed or already re-run by an earlier scope in this pass is skipped.
        let still_invalid = with_inner(|rt| rt.scopes[id].alive && rt.scopes[id].invalid);
        if still_invalid {
            run_scope(id, &body);
            ran += 1;
        }
    }
    ran
}

/// True if any scope is waiting to recompose.
pub fn has_invalid_scopes() -> bool {
    with_inner(|rt| rt.scopes.iter().any(|s| s.alive && s.invalid))
}

/// Register the function called when state changes invalidate a scope. The host
/// uses it to request a frame (see `FrameScheduler::request_frame`).
pub fn set_frame_requester(requester: impl Fn() + 'static) {
    with_inner(|rt| rt.frame_requester = Some(Rc::new(requester)));
}

#[cfg(test)]
mod tests;
