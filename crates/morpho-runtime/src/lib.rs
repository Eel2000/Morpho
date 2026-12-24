//! Reactive runtime: state, dependency tracking and recomposition scopes.
//!
//! See docs/architecture.md §4: a main-thread arena of state slots, scopes that
//! record which state they read, invalidation when state is set, and a
//! once-per-frame `recompose` pass.
//!
//! **Owners:** a scope owns the state created while it runs (`state(..)` in a
//! component body) and the values it remembers. Dropping the scope frees them,
//! so state does not outlive the component that made it.
//!
//! The runtime is thread-local and `!Send`: it belongs to the UI thread.
//!
//! This crate knows nothing of views or drawing. `morpho-core` builds
//! components on it and drives it once per frame through [`host`]. Apps use
//! it through `morpho-ui`, which re-exports it as `runtime`.

mod derived;
mod executor;
mod keyed;
mod state;

pub use derived::{derived, Derived};
pub use executor::{compute, set_wake_hook, sleep, spawn, Compute, Task};
pub use state::{State, StateSender};

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

/// What drives the runtime: the frame loop, and the views that attach state
/// and tasks to themselves rather than to a component. For `morpho-core`;
/// apps do not call these, and they may change in any version.
#[doc(hidden)]
pub mod host {
    pub use crate::executor::{apply_sent, has_work, run_ready, spawn_unowned};
    pub use crate::keyed::grouped;
    pub use crate::{invalidate_all, recompose_with, request_frame};
}

pub(crate) type ScopeId = usize;

/// Where a scope runs in a `recompose` pass, lowest first: `(group, kind,
/// id)`. An ordinary scope is its own group, so parents (made first) run
/// before their children. A `derived` joins the group of the scope that made
/// it and runs just before that scope, so it never runs for a row that its
/// parent removed in the same pass.
type Order = (ScopeId, u8, ScopeId);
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
    /// Values from `remember` calls made inside another `remember`'s `init`.
    /// They run once, so they have no place in the call order; they are only
    /// kept alive (a `derived` must outlive the call).
    nested: Vec<Rc<dyn Any>>,
    /// A `remember` of this scope is running its `init`.
    in_init: bool,
    /// State slots created while this scope ran; freed when it is dropped.
    owned: Vec<usize>,
    /// Tasks spawned while this scope ran; cancelled when it is dropped.
    tasks: Vec<Task>,
    /// Values remembered inside `key(..)`, by key.
    groups: keyed::Groups,
    /// Settled before ordinary scopes in `recompose` (`derived` values), so
    /// their readers see the new value in the same frame.
    eager: bool,
    order: Order,
    invalid: bool,
    alive: bool,
}

#[derive(Default)]
pub(crate) struct Inner {
    slots: Vec<Slot>,
    free_slots: Vec<usize>,
    scopes: Vec<ScopeEntry>,
    /// The invalid scopes, in run order.
    dirty: BTreeSet<(Order, ScopeId)>,
    current: Vec<ScopeId>,
    frame_requester: Option<Rc<dyn Fn()>>,
    tasks: Vec<executor::TaskSlot>,
    free_tasks: Vec<usize>,
    /// What other threads use to reach this UI thread.
    shared: Arc<executor::Shared>,
}

thread_local! {
    static RUNTIME: RefCell<Inner> = RefCell::new(Inner::default());
}

pub(crate) fn with_inner<R>(f: impl FnOnce(&mut Inner) -> R) -> R {
    RUNTIME.with(|r| f(&mut r.borrow_mut()))
}

impl Inner {
    /// A new slot, owned by the running scope if there is one.
    pub(crate) fn alloc(&mut self, value: Rc<dyn Any>) -> (usize, u32) {
        let (index, generation) = self.alloc_unowned(value);
        if let Some(&scope) = self.current.last() {
            let entry = &mut self.scopes[scope];
            match entry.groups.active() {
                Some(group) => group.owned.push(index),
                None => entry.owned.push(index),
            }
        }
        (index, generation)
    }

    /// A new slot that no scope frees (environment values).
    pub(crate) fn alloc_unowned(&mut self, value: Rc<dyn Any>) -> (usize, u32) {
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

    /// The running scope, if one of its `remember` calls is running `init`.
    pub(crate) fn initialising(&self) -> Option<ScopeId> {
        let scope = *self.current.last()?;
        self.scopes[scope].in_init.then_some(scope)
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
                self.dirty.insert((scope.order, id));
                any = true;
            }
        }
        if any {
            self.frame_requester.clone()
        } else {
            None
        }
    }

    /// Frees a slot. Returns its value, to be dropped once the runtime is no
    /// longer borrowed (dropping it may run code that uses the runtime).
    #[must_use]
    pub(crate) fn free(&mut self, index: usize) -> Option<Rc<dyn Any>> {
        let slot = &mut self.slots[index];
        let value = slot.value.take()?;
        slot.generation = slot.generation.wrapping_add(1);
        slot.readers.clear();
        self.free_slots.push(index);
        Some(value)
    }

    /// Marks a scope as no longer invalid.
    fn settle(&mut self, id: ScopeId) {
        let scope = &mut self.scopes[id];
        if scope.invalid {
            scope.invalid = false;
            self.dirty.remove(&(scope.order, id));
        }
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

impl std::fmt::Debug for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scope").finish_non_exhaustive()
    }
}

impl Scope {
    /// Create a scope and run its body once, recording the state it reads.
    pub fn new(body: impl FnMut() + 'static) -> Scope {
        Self::with_priority(body, false)
    }

    /// A scope that `recompose` settles before ordinary ones.
    pub(crate) fn new_eager(body: impl FnMut() + 'static) -> Scope {
        Self::with_priority(body, true)
    }

    fn with_priority(body: impl FnMut() + 'static, eager: bool) -> Scope {
        let body: ScopeBody = Rc::new(RefCell::new(body));
        let id = with_inner(|rt| {
            let id = rt.scopes.len();
            let order = if eager {
                let group = rt.current.last().map_or(0, |&o| rt.scopes[o].order.0);
                (group, 0, id)
            } else {
                (id, 1, id)
            };
            rt.scopes.push(ScopeEntry {
                body: Some(body.clone()),
                deps: Vec::new(),
                memo: Vec::new(),
                cursor: 0,
                nested: Vec::new(),
                in_init: false,
                owned: Vec::new(),
                tasks: Vec::new(),
                groups: keyed::Groups::default(),
                eager,
                order,
                invalid: false,
                alive: true,
            });
            id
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
/// inside a loop or a condition must run the same number of times each pass;
/// in loops whose items change, wrap each item in `key(..)`. Outside any
/// scope, `init` runs every time.
///
/// `init` may itself call `state`, `derived` or `remember`, to build a model
/// that holds several of them: `remember(|| Model { count: state(0) })`.
pub fn remember<T: Clone + 'static>(init: impl FnOnce() -> T) -> T {
    if let Some(scope) = with_inner(|rt| rt.initialising()) {
        let value = init();
        with_inner(|rt| {
            let entry = &mut rt.scopes[scope];
            let nested = match entry.groups.active() {
                Some(group) => &mut group.nested,
                None => &mut entry.nested,
            };
            nested.push(Rc::new(value.clone()));
        });
        return value;
    }
    let found = with_inner(|rt| {
        let scope = *rt.current.last()?;
        let entry = &mut rt.scopes[scope];
        // Inside `key(..)`: the group's own call order.
        let (cursor, memo) = match entry.groups.active() {
            Some(group) => (&mut group.cursor, &group.memo),
            None => (&mut entry.cursor, &entry.memo),
        };
        let index = *cursor;
        *cursor += 1;
        Some((scope, index, memo.get(index).cloned()))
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
            with_inner(|rt| rt.scopes[scope].in_init = true);
            let value = init();
            with_inner(|rt| {
                let entry = &mut rt.scopes[scope];
                entry.in_init = false;
                let memo = match entry.groups.active() {
                    Some(group) => &mut group.memo,
                    None => &mut entry.memo,
                };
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
    /// Disposes the scope as an owner: its remembered values are dropped and
    /// the state it created is freed.
    fn drop(&mut self) {
        let (body, memo, values, futures) = with_inner(|rt| {
            rt.clear_deps(self.id);
            rt.settle(self.id);
            let scope = &mut rt.scopes[self.id];
            scope.alive = false;
            let body = scope.body.take();
            let memo = (
                std::mem::take(&mut scope.memo),
                std::mem::take(&mut scope.nested),
            );
            let owned = std::mem::take(&mut scope.owned);
            let tasks = std::mem::take(&mut scope.tasks);
            let values: Vec<_> = owned.into_iter().filter_map(|i| rt.free(i)).collect();
            let futures: Vec<_> = tasks.into_iter().filter_map(|t| t.cancel_in(rt)).collect();
            let groups = scope_groups(rt, self.id);
            let grouped = rt.release_groups(groups);
            (body, memo, values, (futures, grouped))
        });
        // Dropped here, outside the borrow: a remembered value may be another
        // scope (a `derived`), whose drop uses the runtime; so may a future.
        drop(futures);
        drop(memo);
        drop(values);
        drop(body);
    }
}

fn scope_groups(rt: &mut Inner, id: ScopeId) -> Vec<keyed::Group> {
    rt.scopes[id].groups.take_all()
}

fn run_scope(id: ScopeId, body: &ScopeBody) {
    with_inner(|rt| {
        rt.clear_deps(id);
        rt.settle(id);
        rt.scopes[id].cursor = 0;
        rt.scopes[id].in_init = false;
        rt.scopes[id].groups.begin_run();
        rt.current.push(id);
    });
    // The runtime is not borrowed while user code runs, so the body may read
    // and set state freely.
    (body.borrow_mut())();
    let leftovers = with_inner(|rt| {
        rt.current.pop();
        rt.end_groups(id)
    });
    // Keys this run did not use: dropped outside the borrow.
    drop(leftovers);
}

/// Runs every invalid scope once: parents before their children, each
/// `derived` just before the scope that made it. State set during the pass
/// invalidates ordinary scopes for the *next* frame; `derived` values settle
/// in this one. Returns how many scopes ran.
pub fn recompose() -> usize {
    recompose_with(|| {})
}

/// [`recompose`], calling `apply` after each scope runs. The app applies the
/// scope's new view there, so a child that its parent removed is dropped
/// before its turn and never runs.
#[doc(hidden)]
pub fn recompose_with(mut apply: impl FnMut()) -> usize {
    // Ordinary scopes invalid now, and those a `derived` value invalidates
    // during the pass (its readers see the new value in this frame). A
    // `derived` may run again in the pass, a bounded number of times in case
    // two feed each other.
    let mut waiting: std::collections::HashSet<ScopeId> =
        with_inner(|rt| rt.dirty.iter().map(|&(_, id)| id).collect());
    let mut runs: std::collections::HashMap<ScopeId, u32> = Default::default();
    let mut ran = 0;
    loop {
        let next = with_inner(|rt| {
            rt.dirty.iter().find_map(|&(_, id)| {
                let scope = &rt.scopes[id];
                let count = runs.get(&id).copied().unwrap_or(0);
                let allowed = if scope.eager {
                    count < 64
                } else {
                    count == 0 && waiting.contains(&id)
                };
                allowed
                    .then(|| scope.body.clone().map(|b| (id, b)))
                    .flatten()
            })
        });
        let Some((id, body)) = next else { return ran };
        *runs.entry(id).or_default() += 1;
        let before = with_inner(|rt| rt.scopes[id].eager.then(|| rt.dirty.clone()));
        run_scope(id, &body);
        if let Some(before) = before {
            with_inner(|rt| waiting.extend(rt.dirty.difference(&before).map(|&(_, i)| i)));
        }
        ran += 1;
        apply();
    }
}

/// Marks every live scope invalid, so all components run again in the next
/// frame: for changes that views read outside any tracked read (the theme).
#[doc(hidden)]
pub fn invalidate_all() {
    let requester = with_inner(|inner| {
        let Inner { scopes, dirty, .. } = inner;
        let mut any = false;
        for (id, scope) in scopes.iter_mut().enumerate() {
            if scope.alive && !scope.invalid {
                scope.invalid = true;
                dirty.insert((scope.order, id));
                any = true;
            }
        }
        if any {
            inner.frame_requester.clone()
        } else {
            None
        }
    });
    if let Some(request) = requester {
        request();
    }
}

/// Whether some scope waits to recompute: the next frame will rebuild.
pub fn has_invalid_scopes() -> bool {
    with_inner(|rt| !rt.dirty.is_empty())
}

/// Register the function called when state changes invalidate a scope. The host
/// uses it to request a frame (see `FrameScheduler::request_frame`).
pub fn set_frame_requester(requester: impl Fn() + 'static) {
    with_inner(|rt| rt.frame_requester = Some(Rc::new(requester)));
}

/// Asks the host for a frame for something other than state: a scroll that
/// moved, an animation still running.
#[doc(hidden)]
pub fn request_frame() {
    // Called outside the borrow: the requester may be host code.
    if let Some(requester) = with_inner(|rt| rt.frame_requester.clone()) {
        requester();
    }
}

#[cfg(test)]
mod tests;
