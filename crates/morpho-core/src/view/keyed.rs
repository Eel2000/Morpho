//! Lists of views as stack children: `Vec<Keyed<K, V>>` from [`key`]
//! matched by key, and plain `Vec<V>` matched by position.
//!

use std::collections::HashMap;
use std::hash::Hash;

use super::{Cx, View, ViewSeq};
use crate::tree::NodeId;

/// A view with a key, made by [`key`]. As a child of a
/// stack, a `Vec` of them is matched to the previous pass by key, so each
/// view keeps its node when items move.
#[derive(Debug)]
pub struct Keyed<K, V> {
    key: K,
    view: V,
}

impl<K, V> Keyed<K, V> {
    /// The key.
    pub fn key(&self) -> &K {
        &self.key
    }

    /// The value `f` returned, for a `key(..)` used only to group state.
    pub fn into_inner(self) -> V {
        self.view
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
pub fn key<K, R>(id: K, f: impl FnOnce() -> R) -> Keyed<K, R>
where
    K: Hash + Eq + Clone + 'static,
{
    let view = crate::runtime::grouped(&id, f);
    Keyed { key: id, view }
}

/// Views matched by key: a key seen last pass rebuilds its view in place
/// (wherever it moved), a new key builds one, a key that is gone tears its
/// view down. Keys must be unique; debug builds panic on a duplicate.
impl<K, V> ViewSeq for Vec<Keyed<K, V>>
where
    K: Eq + Hash + 'static,
    V: View,
{
    type State = Vec<V::State>;

    fn build(&self, cx: &mut Cx) -> Self::State {
        check_unique(self);
        self.iter().map(|k| View::build(&k.view, cx).1).collect()
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        check_unique(self);
        let mut by_key: HashMap<&K, usize> =
            prev.iter().enumerate().map(|(i, k)| (&k.key, i)).collect();
        let mut old: Vec<Option<_>> = std::mem::take(state).into_iter().map(Some).collect();
        for item in self {
            let kept = by_key
                .remove(&item.key)
                .and_then(|i| Some((i, old[i].take()?)));
            match kept {
                Some((i, mut s)) => {
                    View::rebuild(&item.view, &prev[i].view, &mut s, cx);
                    state.push(s);
                }
                None => state.push(View::build(&item.view, cx).1),
            }
        }
        for (i, s) in old.into_iter().enumerate() {
            if let Some(s) = s {
                let node = V::node(&s);
                View::teardown(&prev[i].view, s, cx);
                cx.tree.remove(node);
            }
        }
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        for (k, s) in self.iter().zip(state) {
            View::teardown(&k.view, s, cx);
        }
    }

    fn nodes(state: &Self::State, out: &mut Vec<NodeId>) {
        out.extend(state.iter().map(V::node));
    }
}

fn check_unique<K: Eq + Hash, V>(items: &[Keyed<K, V>]) {
    if cfg!(debug_assertions) {
        let mut seen = std::collections::HashSet::with_capacity(items.len());
        assert!(
            items.iter().all(|k| seen.insert(&k.key)),
            "key: two children have the same key"
        );
    }
}

/// Views matched by position: the first view rebuilds the first node, and so
/// on; extra views are built at the end, missing ones torn down. For lists
/// whose items move, use [`key`].
impl<V: View> ViewSeq for Vec<V> {
    type State = Vec<V::State>;

    fn build(&self, cx: &mut Cx) -> Self::State {
        self.iter().map(|v| View::build(v, cx).1).collect()
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        let kept = self.len().min(prev.len());
        for (i, s) in state.iter_mut().enumerate().take(kept) {
            View::rebuild(&self[i], &prev[i], s, cx);
        }
        for (i, s) in state.drain(kept..).enumerate() {
            let node = V::node(&s);
            View::teardown(&prev[kept + i], s, cx);
            cx.tree.remove(node);
        }
        for v in &self[kept..] {
            state.push(View::build(v, cx).1);
        }
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        for (v, s) in self.iter().zip(state) {
            View::teardown(v, s, cx);
        }
    }

    fn nodes(state: &Self::State, out: &mut Vec<NodeId>) {
        out.extend(state.iter().map(V::node));
    }
}
