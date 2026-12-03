//! `scroll(content)`: a viewport the user drags (or wheels) through
//! (docs/controls.md).

use super::{Cx, View};
use crate::tree::{Axis, Kind, NodeId};

/// A scroll container. See [`scroll`].
pub struct Scroll<V> {
    content: V,
    axis: Axis,
}

/// Shows `content` through a viewport that scrolls when it is longer than
/// the space given:
///
/// ```ignore
/// scroll(vstack(for_each(items.get(), |i| i.id, row))).fill_max_size()
/// ```
///
/// - Vertical by default; `.axis(Axis::Horizontal)` for a row.
/// - The content gets unbounded space along the axis, so `fill_max_height()`
///   inside a vertical scroll is an error (reported by layout).
/// - The viewport takes all the space it is given, like SwiftUI's
///   `ScrollView`: in a stack, what the other children leave (or its share,
///   with `weight`). Inside unbounded space it takes its content's size and
///   does not scroll.
/// - Dragging scrolls it and cancels a tap that started on the content;
///   releasing a fast drag flings it. The desktop host scrolls with the
///   mouse wheel. The offset is kept while the view rebuilds.
pub fn scroll<V: View>(content: V) -> Scroll<V> {
    Scroll {
        content,
        axis: Axis::Vertical,
    }
}

impl<V> Scroll<V> {
    /// The direction it scrolls in.
    pub fn axis(mut self, axis: Axis) -> Self {
        self.axis = axis;
        self
    }
}

impl<V: View> View for Scroll<V> {
    type State = (NodeId, V::State);

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let id = cx.tree.insert(Kind::Scroll { axis: self.axis });
        let (child, state) = self.content.build(cx);
        cx.tree.append_child(id, child);
        (id, (id, state))
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        if self.axis != prev.axis {
            cx.tree.set_kind(state.0, Kind::Scroll { axis: self.axis });
            let back = -cx.tree.scroll_offset(state.0);
            cx.tree.scroll_by(state.0, back);
        }
        self.content.rebuild(&prev.content, &mut state.1, cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.content.teardown(state.1, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        state.0
    }
}
