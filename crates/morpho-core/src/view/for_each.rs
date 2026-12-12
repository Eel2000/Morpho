//! `for_each(items, key, row)`: keyed rows for short collections inside a
//! stack (docs/dsl.md §8, docs/controls.md).

use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use super::component::{component_with, Component, ComponentState, Props};
use super::{Cx, View, ViewSeq};
use crate::tree::NodeId;

/// The item a row was made from. It is the row's only prop: the row's body is
/// skipped while its item stays equal.
#[derive(Clone, Debug)]
pub struct Row<T>(pub(crate) T);

impl<T: Clone + PartialEq + 'static> Props for Row<T> {
    fn update(&mut self, new: Self) -> bool {
        if self.0 == new.0 {
            false
        } else {
            self.0 = new.0;
            true
        }
    }
}

/// Rows built by [`for_each`]. Use it as the children of a stack, alone or in
/// a tuple with other children.
pub struct ForEach<K, T, V> {
    rows: Vec<(K, Component<V, Row<T>>)>,
}

impl<K: std::fmt::Debug, T, V> std::fmt::Debug for ForEach<K, T, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ForEach")
            .field(
                "keys",
                &self.rows.iter().map(|(k, _)| k).collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

/// One view per item, matched to the previous pass by key:
///
/// ```ignore
/// vstack((
///     text("Tags"),
///     for_each(tags.get(), |t| t.clone(), chip),
/// ))
/// ```
///
/// - Each row is its own recomposition scope, like a component whose only
///   parameter is the item. State a row creates belongs to its key: when items
///   move, rows keep their state and nodes.
/// - A row's body runs when its key is new or its item changed (`PartialEq`),
///   and is skipped otherwise.
/// - A key that disappears tears its row down and frees its state.
/// - Keys must be unique; debug builds panic on a duplicate.
///
/// Every row is built, so this is for short collections. Long ones will use
/// the lazy `list`.
pub fn for_each<I, T, K, V>(
    items: I,
    key: impl Fn(&T) -> K,
    row: impl Fn(T) -> V + 'static,
) -> ForEach<K, T, V>
where
    I: IntoIterator<Item = T>,
    T: Clone + PartialEq + 'static,
    K: Eq + Hash + Clone + 'static,
    V: View,
{
    let row: Rc<dyn Fn(T) -> V> = Rc::new(row);
    let rows: Vec<_> = items
        .into_iter()
        .map(|item| {
            let row = row.clone();
            let k = key(&item);
            (
                k,
                component_with(Row(item), move |r: &Row<T>| row(r.0.clone())),
            )
        })
        .collect();
    if cfg!(debug_assertions) {
        let mut seen = std::collections::HashSet::with_capacity(rows.len());
        assert!(
            rows.iter().all(|(k, _)| seen.insert(k)),
            "for_each: two items have the same key"
        );
    }
    ForEach { rows }
}

impl<K, T, V> ViewSeq for ForEach<K, T, V>
where
    K: Eq + Hash + Clone + 'static,
    T: Clone + PartialEq + 'static,
    V: View,
{
    type State = Vec<ComponentState<V, Row<T>>>;

    fn build(&self, cx: &mut Cx) -> Self::State {
        self.rows
            .iter()
            .map(|(_, row)| View::build(row, cx).1)
            .collect()
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        let mut by_key: HashMap<&K, usize> = prev
            .rows
            .iter()
            .enumerate()
            .map(|(i, (k, _))| (k, i))
            .collect();
        let mut old: Vec<Option<_>> = std::mem::take(state).into_iter().map(Some).collect();

        for (k, row) in &self.rows {
            let kept = by_key.remove(k).and_then(|i| Some((i, old[i].take()?)));
            match kept {
                Some((i, mut s)) => {
                    View::rebuild(row, &prev.rows[i].1, &mut s, cx);
                    state.push(s);
                }
                None => state.push(View::build(row, cx).1),
            }
        }

        // Keys that are gone: free the rows' state, then their nodes.
        for (i, s) in old.into_iter().enumerate() {
            if let Some(s) = s {
                let node = <Component<V, Row<T>> as View>::node(&s);
                View::teardown(&prev.rows[i].1, s, cx);
                cx.tree.remove(node);
            }
        }
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        for ((_, row), s) in self.rows.iter().zip(state) {
            View::teardown(row, s, cx);
        }
    }

    fn nodes(state: &Self::State, out: &mut Vec<NodeId>) {
        out.extend(state.iter().map(<Component<V, Row<T>> as View>::node));
    }
}
