//! Custom layouts: a [`LayoutPolicy`] measures and places a node's children
//! (Compose's `Layout { measurables, constraints -> }`, SwiftUI's `Layout`).

use super::{NodeId, Tree};
use crate::layout::{Align, Constraints};
use crate::Size;

/// How a custom layout node sizes itself and places its children. Use it
/// with [`layout`](crate::view::layout):
///
/// ```ignore
/// #[derive(Clone, PartialEq)]
/// struct Diagonal;
///
/// impl LayoutPolicy for Diagonal {
///     fn layout(&self, children: &mut LayoutChildren, c: Constraints) -> Size {
///         let (mut x, mut y) = (0.0, 0.0);
///         for i in 0..children.len() {
///             let s = children.measure(i, c.loosen());
///             children.place(i, x, y);
///             (x, y) = (x + s.width, y + s.height);
///         }
///         Size::new(x, y)
///     }
/// }
/// ```
pub trait LayoutPolicy: 'static {
    /// Measures the children (each at most once), places them relative to
    /// this node's content origin, and returns this node's size. The size is
    /// clamped to `constraints`. A child that is not placed sits at (0, 0).
    fn layout(&self, children: &mut LayoutChildren<'_>, constraints: Constraints) -> Size;
}

/// The children of a custom layout node, for [`LayoutPolicy::layout`].
pub struct LayoutChildren<'a> {
    tree: &'a mut Tree,
    ids: &'a [NodeId],
}

impl std::fmt::Debug for LayoutChildren<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LayoutChildren")
            .field("ids", &self.ids)
            .finish()
    }
}

impl LayoutChildren<'_> {
    /// How many children.
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// Whether there are no children.
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// Measures child `i`, modifiers included. Each child may be measured
    /// once per layout pass (debug builds panic on a second time).
    pub fn measure(&mut self, i: usize, constraints: Constraints) -> Size {
        self.tree.measure_outer(self.ids[i], constraints)
    }

    /// Puts child `i`'s top-left corner at (`x`, `y`).
    pub fn place(&mut self, i: usize, x: f32, y: f32) {
        self.tree.node_mut(self.ids[i]).layout.position = (x, y);
    }
}

impl Tree {
    pub(super) fn measure_custom(
        &mut self,
        id: NodeId,
        policy: &dyn LayoutPolicy,
        c: Constraints,
    ) -> Size {
        let children = std::mem::take(&mut self.node_mut(id).children);
        for &ch in &children {
            self.node_mut(ch).layout.position = (0.0, 0.0);
        }
        let size = policy.layout(
            &mut LayoutChildren {
                tree: self,
                ids: &children,
            },
            c,
        );
        self.node_mut(id).children = children;
        c.constrain(size)
    }
}

/// Children left to right, wrapping onto a new line when the next one does
/// not fit (chips, tags). As wide as its widest line; lines are aligned
/// within that width. See [`flow`](crate::view::flow).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Flow {
    /// Gap between children on a line.
    pub spacing: f32,
    /// Gap between lines.
    pub line_spacing: f32,
    /// Where each line sits across the width (start, center or end).
    pub alignment: Align,
}

impl LayoutPolicy for Flow {
    fn layout(&self, children: &mut LayoutChildren<'_>, c: Constraints) -> Size {
        let max_w = c.max_w;
        let child = Constraints::new(0.0, max_w, 0.0, c.max_h);
        // Lines as (first child, end, width, height).
        let mut lines: Vec<(usize, usize, f32, f32)> = Vec::new();
        let mut sizes = Vec::with_capacity(children.len());
        let (mut start, mut w, mut h) = (0, 0.0f32, 0.0f32);
        for i in 0..children.len() {
            let s = children.measure(i, child);
            sizes.push(s);
            let next = if i == start {
                s.width
            } else {
                w + self.spacing + s.width
            };
            if i > start && next > max_w {
                lines.push((start, i, w, h));
                (start, w, h) = (i, s.width, s.height);
            } else {
                (w, h) = (next, h.max(s.height));
            }
        }
        if start < children.len() {
            lines.push((start, children.len(), w, h));
        }

        // As wide as the widest line (`fill_max_width` to take the row).
        let width = lines.iter().map(|l| l.2).fold(c.min_w, f32::max);
        let mut y = 0.0;
        for (n, &(first, end, line_w, line_h)) in lines.iter().enumerate() {
            if n > 0 {
                y += self.line_spacing;
            }
            let mut x = self.alignment.offset(width, line_w);
            for (i, s) in sizes.iter().enumerate().take(end).skip(first) {
                children.place(i, x, y);
                x += s.width + self.spacing;
            }
            y += line_h;
        }
        Size::new(width, y)
    }
}
