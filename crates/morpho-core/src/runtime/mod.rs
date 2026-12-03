//! Reactive runtime: state, dependency tracking and recomposition scopes.
//!
//! See docs/architecture.md §4. This is the first slice: a main-thread arena of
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
}

impl Drop for Scope {
    fn drop(&mut self) {
        with_inner(|rt| {
            rt.clear_deps(self.id);
            let scope = &mut rt.scopes[self.id];
            scope.alive = false;
            scope.invalid = false;
            scope.body = None;
        });
    }
}

fn run_scope(id: ScopeId, body: &ScopeBody) {
    with_inner(|rt| {
        rt.clear_deps(id);
        rt.scopes[id].invalid = false;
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
