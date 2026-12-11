//! `lazy_vgrid`: cells in columns, built only while their row is near the
//! visible area (docs/controls.md §3, docs/app-basics.md §11).
//!
//! ```ignore
//! scroll(lazy_vgrid(photos.get(), |p| p.id, thumbnail).columns(Columns::Adaptive(120.0)))
//! ```
//!
//! It is `lazy_vstack`'s machinery with rows of cells: the items are cut
//! into rows of as many cells as there are columns, each row keyed by its
//! first cell, so only rows near the visible area are built.

use std::cell::Cell;
use std::hash::Hash;
use std::rc::Rc;

use super::any::{AnyView, AnyViewState};
use super::{component, hstack, layout, lazy_vstack, zstack, Cx, Text, View, ViewExt};
use crate::layout::Constraints;
use crate::runtime::{remember, state, State};
use crate::tree::{LayoutChildren, LayoutPolicy, NodeId};
use crate::Size;

/// How many columns a [`lazy_vgrid`] has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Columns {
    /// This many, sharing the width.
    Fixed(usize),
    /// As many as fit at least this wide, sharing the width (photos, cards).
    Adaptive(f32),
}

impl Columns {
    /// The count across `width` with `spacing` between columns; one while
    /// the width is not known yet.
    fn count(self, width: Option<f32>, spacing: f32) -> usize {
        match self {
            Columns::Fixed(n) => n.max(1),
            Columns::Adaptive(min) => match width {
                Some(w) if min > 0.0 => (((w + spacing) / (min + spacing)).floor() as usize).max(1),
                _ => 1,
            },
        }
    }
}

/// A lazy grid. See [`lazy_vgrid`].
pub struct LazyGrid<K, T, V> {
    items: Rc<Vec<(K, T)>>,
    cell: Rc<dyn Fn(T) -> V>,
    columns: Columns,
    spacing: (f32, f32),
}

impl<K, T, V> std::fmt::Debug for LazyGrid<K, T, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LazyGrid")
            .field("items", &self.items.len())
            .field("columns", &self.columns)
            .field("spacing", &self.spacing)
            .finish_non_exhaustive()
    }
}

/// Cells left to right in rows, top to bottom, built only while their row
/// is near the visible area of the scroll they are in; two columns unless
/// [`LazyGrid::columns`] says otherwise.
///
/// - Rows are keyed by their first cell's key: a row's cells are built
///   again when one of its items changes, or when items before it move it.
/// - With [`Columns::Adaptive`] the count follows the grid's width; the
///   first frame the grid is shown lays it out in one column, the next in
///   the right count.
/// - Keys must be unique, as in `lazy_vstack`.
pub fn lazy_vgrid<I, T, K, V>(
    items: I,
    key: impl Fn(&T) -> K,
    cell: impl Fn(T) -> V + 'static,
) -> LazyGrid<K, T, V>
where
    I: IntoIterator<Item = T>,
    T: Clone + PartialEq + 'static,
    K: Eq + Hash + Clone + 'static,
    V: View,
{
    LazyGrid {
        items: Rc::new(items.into_iter().map(|t| (key(&t), t)).collect()),
        cell: Rc::new(cell),
        columns: Columns::Fixed(2),
        spacing: (0.0, 0.0),
    }
}

impl<K, T, V> LazyGrid<K, T, V> {
    /// How many columns, fixed or as many as fit.
    pub fn columns(mut self, columns: Columns) -> Self {
        self.columns = columns;
        self
    }

    /// The same gap between columns and between rows.
    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = (spacing, spacing);
        self
    }

    /// Different gaps: between columns, then between rows.
    pub fn spacing_xy(mut self, columns: f32, rows: f32) -> Self {
        self.spacing = (columns, rows);
        self
    }
}

/// A row: its cells and how many columns it is cut for.
#[derive(Clone, PartialEq)]
struct GridRow<K, T> {
    cells: Vec<(K, T)>,
    columns: usize,
}

impl<K, T, V> LazyGrid<K, T, V>
where
    T: Clone + PartialEq + 'static,
    K: Eq + Hash + Clone + 'static,
    V: View,
{
    fn inner(&self) -> AnyView {
        let (items, cell, columns, (gap_x, gap_y)) = (
            self.items.clone(),
            self.cell.clone(),
            self.columns,
            self.spacing,
        );
        component(move || {
            // The width the grid was last laid out in, for adaptive columns.
            let width = state(None::<f32>);
            let probe = remember(|| Rc::new(Cell::new(None::<f32>)));
            let count = columns.count(width.get(), gap_x);
            let rows: Vec<GridRow<K, T>> = items
                .chunks(count)
                .map(|cells| GridRow {
                    cells: cells.to_vec(),
                    columns: count,
                })
                .collect();
            let cell = cell.clone();
            let stack = lazy_vstack(
                rows,
                |r: &GridRow<K, T>| r.cells[0].0.clone(),
                move |r: GridRow<K, T>| row_view(r, &cell, gap_x),
            )
            .spacing(gap_y);
            layout((stack,), WidthProbe { width, seen: probe })
        })
        .any()
    }
}

fn row_view<K, T, V: View>(row: GridRow<K, T>, cell: &Rc<dyn Fn(T) -> V>, gap: f32) -> AnyView {
    let filled = row.cells.len();
    let mut views: Vec<AnyView> = row
        .cells
        .into_iter()
        .map(|(_, item)| zstack(cell(item)).weight(1.0).any())
        .collect();
    // The last row keeps the others' column widths.
    for _ in filled..row.columns {
        views.push(zstack(Vec::<Text>::new()).weight(1.0).any());
    }
    hstack(views).spacing(gap).fill_max_width().any()
}

impl<K, T, V> View for LazyGrid<K, T, V>
where
    T: Clone + PartialEq + 'static,
    K: Eq + Hash + Clone + 'static,
    V: View,
{
    type State = (AnyView, AnyViewState);

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let inner = self.inner();
        let (node, state) = inner.build(cx);
        (node, (inner, state))
    }

    fn rebuild(&self, _prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        let inner = self.inner();
        inner.rebuild(&state.0, &mut state.1, cx);
        state.0 = inner;
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        state.0.teardown(state.1, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        AnyView::node(&state.1)
    }
}

/// Lays its one child out as given, and notes the width it was given in
/// `width` when that changes, so adaptive columns follow it.
#[derive(Clone)]
struct WidthProbe {
    width: State<Option<f32>>,
    /// The width last noted, so layout reads no state.
    seen: Rc<Cell<Option<f32>>>,
}

impl PartialEq for WidthProbe {
    fn eq(&self, other: &Self) -> bool {
        self.width == other.width
    }
}

impl LayoutPolicy for WidthProbe {
    fn layout(&self, children: &mut LayoutChildren<'_>, c: Constraints) -> Size {
        let size = children.measure(0, c);
        children.place(0, 0.0, 0.0);
        let width = c.max_w.is_finite().then_some(c.max_w);
        if width.is_some() && self.seen.get() != width {
            self.seen.set(width);
            self.width.set(width);
        }
        size
    }
}

#[cfg(test)]
#[path = "../app/grid_tests.rs"]
mod tests;
