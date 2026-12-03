//! `lazy_vstack` and `lazy_hstack`: keyed rows of which only those near the
//! visible area are built (docs/architecture.md §5, "lazy").

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::{Rc, Weak};

use super::component::{component_with, Component, ComponentState};
use super::for_each::Row;
use super::{Cx, View};
use crate::tree::{Axis, Kind, LazyLayout, NodeId};

/// Extra space built beyond each end of the visible area, as a share of its
/// length, so a scroll shows built rows before the next frame catches up.
const MARGIN: f32 = 0.5;

/// A lazy stack. See [`lazy_vstack`].
pub struct LazyStack<K, T, V> {
    items: Rc<Vec<(K, T)>>,
    row: Rc<dyn Fn(T) -> V>,
    axis: Axis,
    spacing: f32,
}

/// Rows one above the other, built only while they are near the visible
/// area of the scroll they are in:
///
/// ```ignore
/// scroll(lazy_vstack(messages.get(), |m| m.id, message_row).spacing(8.0))
/// ```
///
/// - Rows are matched by key and each is its own recomposition scope whose
///   only prop is its item, as with [`for_each`](super::for_each): a row's
///   body runs when its key is new or its item changed.
/// - A row that scrolls far enough away is torn down and its state freed;
///   it is built again, with fresh state, when it comes back. Keep state
///   that must survive in the items.
/// - Rows not built yet are assumed to be as tall as the average of those
///   measured, so the scroll length adjusts as rows are seen.
/// - Outside a scroll it still builds only what fits in the window.
/// - Keys must be unique; debug builds panic on a duplicate.
pub fn lazy_vstack<I, T, K, V>(
    items: I,
    key: impl Fn(&T) -> K,
    row: impl Fn(T) -> V + 'static,
) -> LazyStack<K, T, V>
where
    I: IntoIterator<Item = T>,
    T: Clone + PartialEq + 'static,
    K: Eq + Hash + Clone + 'static,
    V: View,
{
    lazy(items, key, row, Axis::Vertical)
}

/// Rows side by side, built only while they are near the visible area; the
/// horizontal [`lazy_vstack`]. Put it in `scroll(..).axis(Axis::Horizontal)`.
pub fn lazy_hstack<I, T, K, V>(
    items: I,
    key: impl Fn(&T) -> K,
    row: impl Fn(T) -> V + 'static,
) -> LazyStack<K, T, V>
where
    I: IntoIterator<Item = T>,
    T: Clone + PartialEq + 'static,
    K: Eq + Hash + Clone + 'static,
    V: View,
{
    lazy(items, key, row, Axis::Horizontal)
}

fn lazy<I, T, K, V>(
    items: I,
    key: impl Fn(&T) -> K,
    row: impl Fn(T) -> V + 'static,
    axis: Axis,
) -> LazyStack<K, T, V>
where
    I: IntoIterator<Item = T>,
    K: Eq + Hash + Clone + 'static,
{
    let items: Vec<(K, T)> = items.into_iter().map(|t| (key(&t), t)).collect();
    if cfg!(debug_assertions) {
        let mut seen = std::collections::HashSet::with_capacity(items.len());
        assert!(
            items.iter().all(|(k, _)| seen.insert(k)),
            "lazy stack: two items have the same key"
        );
    }
    LazyStack {
        items: Rc::new(items),
        row: Rc::new(row),
        axis,
        spacing: 0.0,
    }
}

impl<K, T, V> LazyStack<K, T, V> {
    /// Gap between rows.
    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }
}

/// Something that builds the rows near the visible area after a layout.
pub(crate) trait LazyHost {
    /// The lazy node.
    fn node(&self) -> NodeId;
    fn axis(&self) -> Axis;
    /// Builds the rows overlapping `[start, end)` and tears down the others.
    /// `scrolls`: inside a scroll along the same axis, so a margin beyond
    /// each end is built too. Returns true if the rows changed, so layout
    /// must run again.
    fn show(&self, start: f32, end: f32, scrolls: bool, cx: &mut Cx) -> bool;
}

type RowView<V, T> = Component<V, Row<T>>;

struct Built<V: View, T> {
    view: RowView<V, T>,
    state: ComponentState<V, Row<T>>,
}

pub struct LazyState<K, T, V: View> {
    inner: Rc<Inner<K, T, V>>,
}

struct Inner<K, T, V: View> {
    node: NodeId,
    axis: Axis,
    layout: Rc<RefCell<LazyLayout>>,
    data: RefCell<Data<K, T, V>>,
}

struct Data<K, T, V: View> {
    items: Rc<Vec<(K, T)>>,
    row: Rc<dyn Fn(T) -> V>,
    /// Built rows by key.
    built: HashMap<K, Built<V, T>>,
    /// Measured main-axis sizes by key, kept after a row is torn down.
    sizes: HashMap<K, f32>,
}

fn row_view<T, V>(item: T, row: &Rc<dyn Fn(T) -> V>) -> RowView<V, T>
where
    T: Clone + PartialEq + 'static,
    V: View,
{
    let row = row.clone();
    component_with(Row(item), move |r: &Row<T>| row(r.0.clone()))
}

impl<K, T, V> Inner<K, T, V>
where
    K: Eq + Hash + Clone + 'static,
    T: Clone + PartialEq + 'static,
    V: View,
{
    /// Remembers the sizes the last layout measured, by key.
    fn collect_sizes(&self, data: &mut Data<K, T, V>) {
        let layout = self.layout.borrow();
        for (i, size) in layout.sizes.iter().enumerate() {
            if let (Some(size), Some((k, _))) = (size, data.items.get(i)) {
                data.sizes.insert(k.clone(), *size);
            }
        }
    }

    /// Writes the items' known sizes and the built rows (in item order) into
    /// the layout and the node's children.
    fn sync(&self, data: &Data<K, T, V>, cx: &mut Cx) {
        let mut built: Vec<(usize, NodeId)> = data
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, (k, _))| {
                data.built
                    .get(k)
                    .map(|b| (i, <RowView<V, T> as View>::node(&b.state)))
            })
            .collect();
        built.sort_by_key(|(i, _)| *i);
        {
            let mut layout = self.layout.borrow_mut();
            layout.sizes = data
                .items
                .iter()
                .map(|(k, _)| data.sizes.get(k).copied())
                .collect();
            layout.built = built.iter().map(|(i, _)| *i).collect();
        }
        let nodes: Vec<NodeId> = built.into_iter().map(|(_, n)| n).collect();
        cx.tree.set_children(self.node, &nodes);
    }

    fn tear_down(&self, row: Built<V, T>, cx: &mut Cx) {
        let node = <RowView<V, T> as View>::node(&row.state);
        View::teardown(&row.view, row.state, cx);
        cx.tree.remove(node);
    }
}

impl<K, T, V> LazyHost for Inner<K, T, V>
where
    K: Eq + Hash + Clone + 'static,
    T: Clone + PartialEq + 'static,
    V: View,
{
    fn node(&self) -> NodeId {
        self.node
    }

    fn axis(&self) -> Axis {
        self.axis
    }

    fn show(&self, start: f32, end: f32, scrolls: bool, cx: &mut Cx) -> bool {
        let mut data = self.data.borrow_mut();
        self.collect_sizes(&mut data);
        let wanted = if start < end {
            let margin = if scrolls { (end - start) * MARGIN } else { 0.0 };
            let layout = self.layout.borrow();
            let range = layout.items_in(start - margin, end + margin);
            if layout.sizes.iter().all(Option::is_none) {
                // No row measured yet, so the estimate is a guess: build one
                // row, and the next pass sizes the rest from it.
                range.start..(range.start + 1).min(range.end)
            } else {
                range
            }
        } else {
            0..0
        };
        let data = &mut *data;

        let mut changed = false;
        let gone: Vec<K> = data
            .built
            .keys()
            .filter(|k| !data.items[wanted.clone()].iter().any(|(key, _)| key == *k))
            .cloned()
            .collect();
        for k in gone {
            if let Some(row) = data.built.remove(&k) {
                self.tear_down(row, cx);
                changed = true;
            }
        }
        for (k, item) in &data.items[wanted] {
            if !data.built.contains_key(k) {
                let view = row_view(item.clone(), &data.row);
                let (_, state) = View::build(&view, cx);
                data.built.insert(k.clone(), Built { view, state });
                changed = true;
            }
        }
        if changed {
            self.sync(data, cx);
        }
        changed
    }
}

impl<K, T, V> View for LazyStack<K, T, V>
where
    K: Eq + Hash + Clone + 'static,
    T: Clone + PartialEq + 'static,
    V: View,
{
    type State = LazyState<K, T, V>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let mut layout = LazyLayout::new(self.axis);
        layout.spacing = self.spacing;
        let layout = Rc::new(RefCell::new(layout));
        let node = cx.tree.insert(Kind::Lazy(layout.clone()));
        let inner = Rc::new(Inner {
            node,
            axis: self.axis,
            layout,
            data: RefCell::new(Data {
                items: self.items.clone(),
                row: self.row.clone(),
                built: HashMap::new(),
                sizes: HashMap::new(),
            }),
        });
        // Nothing is built yet: the first layout places estimates, then the
        // app asks for the rows that show.
        inner.sync(&inner.data.borrow(), cx);
        let host: Weak<dyn LazyHost> = Rc::downgrade(&inner) as Weak<dyn LazyHost>;
        cx.lazies.push(host);
        (node, LazyState { inner })
    }

    fn rebuild(&self, _prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        let inner = &state.inner;
        if self.spacing != inner.layout.borrow().spacing {
            inner.layout.borrow_mut().spacing = self.spacing;
            cx.tree.invalidate(inner.node);
        }
        let mut data = inner.data.borrow_mut();
        inner.collect_sizes(&mut data);
        data.items = self.items.clone();
        data.row = self.row.clone();

        // Built rows whose key is still there take their new item; the
        // others go.
        let data = &mut *data;
        let index: HashMap<&K, usize> = data
            .items
            .iter()
            .enumerate()
            .map(|(i, (k, _))| (k, i))
            .collect();
        let old = std::mem::take(&mut data.built);
        for (k, mut row) in old {
            match index.get(&k) {
                Some(&i) => {
                    let view = row_view(data.items[i].1.clone(), &data.row);
                    View::rebuild(&view, &row.view, &mut row.state, cx);
                    row.view = view;
                    data.built.insert(k, row);
                }
                None => inner.tear_down(row, cx),
            }
        }
        drop(index);
        inner.sync(data, cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        let mut data = state.inner.data.borrow_mut();
        for (_, row) in data.built.drain() {
            View::teardown(&row.view, row.state, cx);
        }
    }

    fn node(state: &Self::State) -> NodeId {
        state.inner.node
    }
}
