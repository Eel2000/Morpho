//! `key(id, || ..)`: remembered values that follow an item instead of a call
//! position (Compose's `key {}`, docs/dsl.md §2).
//!
//! Inside `key`, `remember`, `state` and `spawn` attach to a *group* named
//! by the key (and by the group it is nested in), not to the scope's call
//! order. A group that a run of the body does not visit is dropped at the
//! end of that run: its values are dropped, its state freed and its tasks
//! cancelled.

use std::any::{Any, TypeId};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use super::executor::Task;
use super::{with_inner, Inner};

/// A keyed group's values.
pub(crate) struct Group {
    parent: Option<usize>,
    key: Box<dyn Any>,
    pub(crate) memo: Vec<Rc<dyn Any>>,
    pub(crate) cursor: usize,
    /// As `ScopeEntry::nested`.
    pub(crate) nested: Vec<Rc<dyn Any>>,
    pub(crate) owned: Vec<usize>,
    pub(crate) tasks: Vec<Task>,
    /// Visited during the current run.
    seen: bool,
}

type Lookup = (Option<usize>, TypeId, u64);

/// The keyed groups of one scope.
#[derive(Default)]
pub(crate) struct Groups {
    slab: Vec<Option<Group>>,
    free: Vec<usize>,
    index: HashMap<Lookup, Vec<usize>>,
    /// Groups entered and not yet left, innermost last.
    pub(crate) stack: Vec<usize>,
}

/// What a dropped group leaves to drop outside the runtime borrow.
pub(crate) type Leftovers = (
    Vec<Rc<dyn Any>>,
    Vec<Rc<dyn Any>>,
    Vec<super::executor::LocalFuture>,
);

impl Groups {
    pub(crate) fn active(&mut self) -> Option<&mut Group> {
        let &i = self.stack.last()?;
        self.slab[i].as_mut()
    }

    /// Start of a run: nothing visited yet.
    pub(crate) fn begin_run(&mut self) {
        self.stack.clear();
        for g in self.slab.iter_mut().flatten() {
            g.seen = false;
        }
    }

    /// End of a run: the groups not visited, removed.
    fn take_unseen(&mut self) -> Vec<Group> {
        let mut gone = Vec::new();
        for i in 0..self.slab.len() {
            if self.slab[i].as_ref().is_some_and(|g| !g.seen) {
                gone.push(self.remove(i));
            }
        }
        gone
    }

    /// Every group (the scope is going away).
    pub(crate) fn take_all(&mut self) -> Vec<Group> {
        let all = (0..self.slab.len())
            .filter(|&i| self.slab[i].is_some())
            .collect::<Vec<_>>();
        all.into_iter().map(|i| self.remove(i)).collect()
    }

    fn remove(&mut self, i: usize) -> Group {
        let g = self.slab[i].take().expect("live group");
        self.free.push(i);
        for list in self.index.values_mut() {
            list.retain(|&x| x != i);
        }
        self.index.retain(|_, list| !list.is_empty());
        g
    }
}

impl Inner {
    /// Frees what dropped groups owned. Returns values to drop after the
    /// borrow ends.
    pub(crate) fn release_groups(&mut self, groups: Vec<Group>) -> Leftovers {
        let mut memo = Vec::new();
        let mut values = Vec::new();
        let mut futures = Vec::new();
        for g in groups {
            memo.extend(g.memo);
            memo.extend(g.nested);
            values.extend(g.owned.into_iter().filter_map(|i| self.free(i)));
            futures.extend(g.tasks.into_iter().filter_map(|t| t.cancel_in(self)));
        }
        (memo, values, futures)
    }

    /// End of a scope run: drops the groups it did not visit.
    pub(crate) fn end_groups(&mut self, scope: usize) -> Leftovers {
        let gone = self.scopes[scope].groups.take_unseen();
        self.release_groups(gone)
    }
}

/// Runs `f` with remembered values attached to `id`, so they follow an item
/// when a loop reorders, inserts or removes items:
///
/// ```ignore
/// vstack(
///     todos.get().into_iter()
///         .map(|t| key(t.id, move || {
///             let editing = state(false);   // belongs to this todo
///             todo_row(t, editing)
///         }))
///         .collect::<Vec<_>>(),
/// )
/// ```
///
/// A key not used in a run of the body is dropped with its values at the
/// end of that run. Keys must be unique among their siblings; debug builds
/// panic on a key used twice in one run. Outside a component body `f` just
/// runs.
///
/// As a child of a stack, a `Vec` of `key(..)` views is also matched by key,
/// so the views' nodes and components move with their items.
pub fn key<K, R>(id: K, f: impl FnOnce() -> R) -> crate::view::Keyed<K, R>
where
    K: Hash + Eq + Clone + 'static,
{
    let entered = with_inner(|rt| enter(rt, &id));
    let view = f();
    if entered {
        with_inner(|rt| {
            if let Some(&scope) = rt.current.last() {
                rt.scopes[scope].groups.stack.pop();
            }
        });
    }
    crate::view::Keyed::new(id, view)
}

fn enter<K: Hash + Eq + Clone + 'static>(rt: &mut Inner, id: &K) -> bool {
    let Some(&scope) = rt.current.last() else {
        return false;
    };
    // Inside a `remember`'s `init`, which runs once: a group made here would
    // be dropped by the next run.
    if rt.initialising().is_some() {
        return false;
    }
    let groups = &mut rt.scopes[scope].groups;
    let parent = groups.stack.last().copied();
    let mut h = DefaultHasher::new();
    id.hash(&mut h);
    let lookup = (parent, TypeId::of::<K>(), h.finish());
    let existing = groups.index.get(&lookup).and_then(|list| {
        list.iter().copied().find(|&i| {
            groups.slab[i]
                .as_ref()
                .is_some_and(|g| g.key.downcast_ref::<K>() == Some(id))
        })
    });
    let i = match existing {
        Some(i) => {
            let g = groups.slab[i].as_mut().expect("indexed group");
            assert!(
                !(cfg!(debug_assertions) && g.seen),
                "key: the same key was used twice in one run"
            );
            i
        }
        None => {
            let group = Group {
                parent,
                key: Box::new(id.clone()),
                memo: Vec::new(),
                cursor: 0,
                nested: Vec::new(),
                owned: Vec::new(),
                tasks: Vec::new(),
                seen: false,
            };
            let i = match groups.free.pop() {
                Some(i) => {
                    groups.slab[i] = Some(group);
                    i
                }
                None => {
                    groups.slab.push(Some(group));
                    groups.slab.len() - 1
                }
            };
            groups.index.entry(lookup).or_default().push(i);
            i
        }
    };
    let g = groups.slab[i].as_mut().expect("group");
    debug_assert_eq!(g.parent, parent);
    g.seen = true;
    g.cursor = 0;
    groups.stack.push(i);
    true
}
