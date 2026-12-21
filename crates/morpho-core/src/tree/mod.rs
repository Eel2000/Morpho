//! The retained control tree and its layout pass.
//!
//! Nodes live in an arena and are addressed by [`NodeId`]. Layout follows
//! `docs/architecture.md` Â§7: constraints down, sizes up, one measurement per
//! node per pass, with cached results and relayout boundaries.

mod custom;
mod measure;
mod paint;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use crate::image::ImageData;
use crate::layout::{Align, Alignment, Arrangement, Constraints, Modifier};
use crate::text::TextStyle;
use crate::{Rect, Size};

pub use custom::{Flow, LayoutChildren, LayoutPolicy};
pub use measure::{Axis, LayoutError};
pub(crate) use paint::Ink;

/// Handle to a node. Stale handles (removed nodes) are detected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId {
    index: u32,
    generation: u32,
}

impl NodeId {
    /// The handle as one number (for hosts: accessibility node ids).
    pub fn to_bits(self) -> u64 {
        (u64::from(self.generation) << 32) | u64::from(self.index)
    }

    /// The handle back from [`NodeId::to_bits`]. It may be stale: check it
    /// with [`Tree::contains`].
    pub fn from_bits(bits: u64) -> NodeId {
        NodeId {
            index: bits as u32,
            generation: (bits >> 32) as u32,
        }
    }
}

/// Measures a leaf control (text, image, ...). In V1 backends provide these.
pub trait Measure {
    /// Must return a size that satisfies `constraints`.
    fn measure(&self, constraints: Constraints) -> Size;
}

impl<F: Fn(Constraints) -> Size> Measure for F {
    fn measure(&self, constraints: Constraints) -> Size {
        self(constraints)
    }
}

/// Stack configuration shared by `vstack` and `hstack`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct StackProps {
    /// Gap between children (ignored by the `Space*` arrangements).
    pub spacing: f32,
    /// How the children share the main axis.
    pub arrangement: Arrangement,
    /// Default alignment of children on the cross axis.
    pub cross: Align,
}

/// What a node is.
pub enum Kind {
    /// Children one under the other.
    VStack(StackProps),
    /// Children side by side.
    HStack(StackProps),
    /// Children on top of each other.
    ZStack {
        /// Where each child sits, unless it says otherwise.
        alignment: Alignment,
    },
    /// Empty, weighted child (`weight` 1 by default).
    Spacer,
    /// A control that measures itself (text, an image, a field).
    Leaf(Box<dyn Measure>),
    /// A viewport onto one child that may be longer than it along `axis`.
    /// The child is measured with unbounded space on that axis and drawn
    /// shifted by the scroll offset, clipped to the viewport.
    Scroll {
        /// The axis that scrolls.
        axis: Axis,
    },
    /// A stack of `count` items of which only some are built (the node's
    /// children). Items not built take the average size of those measured.
    /// Shared with the lazy view, which reads the offsets to decide what to
    /// build.
    Lazy(Rc<RefCell<LazyLayout>>),
    /// Children measured and placed by a [`LayoutPolicy`].
    Custom(std::rc::Rc<dyn LayoutPolicy>),
}

impl std::fmt::Debug for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Kind::VStack(props) => f.debug_tuple("VStack").field(props).finish(),
            Kind::HStack(props) => f.debug_tuple("HStack").field(props).finish(),
            Kind::ZStack { alignment } => f
                .debug_struct("ZStack")
                .field("alignment", alignment)
                .finish(),
            Kind::Spacer => f.write_str("Spacer"),
            Kind::Leaf(_) => f.debug_tuple("Leaf").finish_non_exhaustive(),
            Kind::Scroll { axis } => f.debug_struct("Scroll").field("axis", axis).finish(),
            Kind::Lazy(layout) => f.debug_tuple("Lazy").field(layout).finish(),
            Kind::Custom(_) => f.debug_tuple("Custom").finish_non_exhaustive(),
        }
    }
}

/// Layout data of a [`Kind::Lazy`] node.
///
/// Item sizes are kept in two Fenwick trees (sum and count of the measured
/// ones), so an item's offset and the stack's length cost O(log items) and
/// a frame's work does not grow with the number of items.
#[derive(Debug)]
pub struct LazyLayout {
    /// The stacking axis.
    pub axis: Axis,
    /// The gap between items.
    pub spacing: f32,
    /// Main-axis size of each item, once measured (by item index).
    sizes: Vec<Option<f32>>,
    known_sum: Fenwick,
    known_count: Fenwick,
    total_known: f64,
    count_known: usize,
    /// The item index of each child node, in child order (ascending).
    pub built: Vec<usize>,
    /// Size assumed for items never measured, when none is known yet.
    pub default_size: f32,
}

impl LazyLayout {
    /// An empty layout along `axis`.
    pub fn new(axis: Axis) -> Self {
        Self {
            axis,
            spacing: 0.0,
            sizes: Vec::new(),
            known_sum: Fenwick::new(0),
            known_count: Fenwick::new(0),
            total_known: 0.0,
            count_known: 0,
            built: Vec::new(),
            default_size: 48.0,
        }
    }

    /// Number of items.
    pub fn len(&self) -> usize {
        self.sizes.len()
    }

    /// Whether there are no items.
    pub fn is_empty(&self) -> bool {
        self.sizes.is_empty()
    }

    /// Replaces every item's known size (the items changed). O(items).
    pub fn set_sizes(&mut self, sizes: Vec<Option<f32>>) {
        let n = sizes.len();
        self.known_sum = Fenwick::new(n);
        self.known_count = Fenwick::new(n);
        self.total_known = 0.0;
        self.count_known = 0;
        for (i, size) in sizes.iter().enumerate() {
            if let Some(v) = *size {
                self.known_sum.add(i, v as f64);
                self.known_count.add(i, 1.0);
                self.total_known += v as f64;
                self.count_known += 1;
            }
        }
        self.sizes = sizes;
    }

    /// The measured size of item `i`.
    pub fn size(&self, i: usize) -> Option<f32> {
        self.sizes.get(i).copied().flatten()
    }

    /// Records the measured size of item `i`. O(log items).
    pub fn set_size(&mut self, i: usize, size: f32) {
        let Some(slot) = self.sizes.get_mut(i) else {
            return;
        };
        match *slot {
            Some(old) if old == size => return,
            Some(old) => {
                self.known_sum.add(i, (size - old) as f64);
                self.total_known += (size - old) as f64;
            }
            None => {
                self.known_sum.add(i, size as f64);
                self.known_count.add(i, 1.0);
                self.total_known += size as f64;
                self.count_known += 1;
            }
        }
        *slot = Some(size);
    }

    /// True once any item was measured.
    pub fn any_measured(&self) -> bool {
        self.count_known > 0
    }

    /// The size used for an item that was never measured: the average of
    /// those that were.
    pub fn estimate(&self) -> f32 {
        if self.count_known == 0 {
            self.default_size
        } else {
            (self.total_known / self.count_known as f64) as f32
        }
    }

    /// Where item `i` starts along the main axis (`i == len()` gives the end
    /// plus one spacing). O(log items).
    pub fn offset(&self, i: usize) -> f32 {
        let known = self.known_sum.prefix(i);
        let counted = self.known_count.prefix(i);
        (known + (i as f64 - counted) * self.estimate() as f64 + i as f64 * self.spacing as f64)
            as f32
    }

    /// The whole length of the stack.
    pub fn total(&self) -> f32 {
        if self.sizes.is_empty() {
            0.0
        } else {
            self.offset(self.sizes.len()) - self.spacing
        }
    }

    /// Item indices overlapping `[start, end)` along the main axis.
    pub fn items_in(&self, start: f32, end: f32) -> std::ops::Range<usize> {
        let n = self.sizes.len();
        let estimate = self.estimate();
        let end_of = |i: usize| self.offset(i) + self.size(i).unwrap_or(estimate);
        let first = partition_point(n, |i| end_of(i) <= start);
        let last = first + partition_point(n - first, |k| self.offset(first + k) < end);
        first..last
    }
}

/// The first `i` in `0..n` for which `pred` is false (`pred` is true then
/// false). O(log n) calls.
fn partition_point(n: usize, pred: impl Fn(usize) -> bool) -> usize {
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if pred(mid) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

/// A Fenwick (binary indexed) tree of sums.
#[derive(Debug)]
struct Fenwick {
    tree: Vec<f64>,
}

/// The lowest set bit of `k` (`usize::isolate_lowest_one`, written out so
/// Morpho builds on Rust versions before that method).
const fn lowest_bit(k: usize) -> usize {
    k & k.wrapping_neg()
}

impl Fenwick {
    fn new(n: usize) -> Self {
        Self {
            tree: vec![0.0; n + 1],
        }
    }

    fn add(&mut self, i: usize, delta: f64) {
        let mut k = i + 1;
        while k < self.tree.len() {
            self.tree[k] += delta;
            k += lowest_bit(k);
        }
    }

    /// Sum of the first `i` values.
    fn prefix(&self, i: usize) -> f64 {
        let mut k = i.min(self.tree.len() - 1);
        let mut sum = 0.0;
        while k > 0 {
            sum += self.tree[k];
            k -= lowest_bit(k);
        }
        sum
    }
}

/// What a node draws inside its content box, after its backgrounds and
/// before its children.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// Text, laid out to the content box's width.
    Text {
        /// The text.
        text: String,
        /// Its font, size, colour and alignment.
        style: TextStyle,
    },
    /// Drawn as large as fits in the content box, keeping its aspect ratio,
    /// centred.
    Image(ImageData),
    /// An editable field, drawn from its live editor state.
    Field(crate::view::FieldPaint),
    /// A line icon, as large as fits in the content box, centred.
    Icon(crate::view::Glyph),
    /// A filled SVG path in its view box (x, y, width, height), as large as
    /// fits in the content box, centred.
    Svg {
        /// The SVG path data.
        svg: std::rc::Rc<str>,
        /// The path's view box: x, y, width, height.
        view: [f32; 4],
        /// The fill colour.
        color: crate::Color,
    },
    /// A refresh indicator, drawn in the content box.
    Spinner(crate::view::Spinner),
}

#[derive(Clone, Copy)]
struct LayoutCache {
    /// Constraints of the last measurement (`None` = never measured).
    constraints: Option<Constraints>,
    /// Outer size, after all modifiers.
    size: Size,
    /// Offset from the node's outer origin to its content origin
    /// (padding and `offset` modifiers).
    content_offset: (f32, f32),
    /// Position of the outer box inside the parent's content area.
    position: (f32, f32),
    /// The control itself was measured with tight constraints on both axes,
    /// so its size cannot depend on its content: a relayout boundary.
    content_tight: bool,
}

/// The modifiers one view layer added around a node (`.padding(..)`,
/// `.clickable(..)`). It keeps them apart from the node's own and from other
/// layers', and they follow when a branch replaces the node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SegmentId(u64);

struct Node {
    kind: Kind,
    /// In DSL order: the view's own, then those of each segment.
    modifiers: Vec<Modifier>,
    /// Each segment and how many modifiers it has, inside to outside.
    segments: Vec<(SegmentId, usize)>,
    children: Vec<NodeId>,
    parent: Option<NodeId>,
    layout: LayoutCache,
    /// For each layer `k` (0 = the control, `k` = after the k-th modifier):
    /// the layer's size and where layer `k - 1` sits inside it. Lets the paint
    /// pass place each drawing modifier on the exact box it wraps.
    layer_boxes: Vec<(Size, (f32, f32))>,
    content: Option<Content>,
    /// `Kind::Scroll` only: how far the content is scrolled, and how far it
    /// can be (content length minus viewport length, from the last layout).
    scroll: f32,
    max_scroll: f32,
    /// `Kind::Scroll` only: how far the content is pulled past an edge
    /// (polish.md §15), logical pixels along the axis, below zero past the
    /// start. In the Cupertino look it moves the content (the bounce); in
    /// Material's it stretches the content from that edge, so that the far
    /// side of the viewport moves by it. Painting and hit testing only; the
    /// offset stays in its range.
    overscroll: f32,
    /// When it overscrolls, and the look it was built in.
    overscroll_mode: crate::view::Overscroll,
    overscroll_look: crate::env::Look,
    /// Moves the node and its subtree from where layout placed it, for
    /// painting and hit testing; layout ignores it. Presented layers slide
    /// with it.
    translation: (f32, f32),
    /// Not painted and takes no input, with its subtree; still laid out.
    /// A screen covered by another in a navigation stack.
    hidden: bool,
    /// Painted but takes no input, with its subtree (screens while they
    /// move).
    inert: bool,
    /// Painted at this opacity, with its subtree, as one group.
    opacity: f32,
    /// Painted at this scale around its centre, with its subtree (drawing
    /// only: layout and input keep the node's own size).
    scale: f32,
    /// A view coming in, or (with `ghost`) the picture of one going out.
    transition: Option<Box<crate::animation::TransitionRun>>,
    /// What it says to screen readers (`.accessibility_*`).
    semantics: Option<Box<crate::accessibility::Semantics>>,
    /// `.scroll_effect(..)`: how it is drawn for where it sits in the
    /// scroll it is in.
    scroll_effect: Option<ScrollEffectFn>,
    /// `scroll(..).scroll_offset(state)`: the state that mirrors this
    /// scroll node's offset.
    scroll_binding: Option<Box<ScrollBinding>>,
    /// What a view that went out looked like, drawn in its old place while
    /// it leaves. Only on the empty node that took its place.
    ghost: Option<Box<Ghost>>,
    /// This node's own size could change.
    dirty: bool,
    /// A descendant is dirty, so the measure body must run again.
    child_dirty: bool,
    measured_pass: u64,
}

impl Node {
    fn segment_index(&self, segment: SegmentId) -> usize {
        self.segments
            .iter()
            .position(|s| s.0 == segment)
            .expect("the segment is on this node")
    }

    /// Where the modifiers of segment `index` start (the end, past the last).
    fn segment_start(&self, index: usize) -> usize {
        let after: usize = self.segments[index..].iter().map(|s| s.1).sum();
        self.modifiers.len() - after
    }
}

struct Slot {
    generation: u32,
    node: Option<Node>,
}

/// Counters used by tests and benchmarks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Nodes whose measure actually ran (cache misses).
    pub measures: u64,
}

/// The retained control tree.
#[derive(Default)]
pub struct Tree {
    slots: Vec<Slot>,
    free: Vec<u32>,
    pass: u64,
    relayout_roots: Vec<NodeId>,
    next_segment: u64,
    errors: Vec<LayoutError>,
    stats: Stats,
    /// Ripples to draw this frame, set by the app before painting.
    pub(crate) ink: Vec<paint::Ink>,
    /// Nodes with a transition running.
    transitions: Vec<NodeId>,
    /// Scroll nodes whose offset a state mirrors.
    bound_scrolls: Vec<NodeId>,
    /// Scrolls whose overscroll went when the app set their offset; the
    /// app forgets their pull or spring.
    dropped_overscrolls: Vec<NodeId>,
}

impl std::fmt::Debug for Tree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tree")
            .field("errors", &self.errors)
            .field("stats", &self.stats)
            .finish_non_exhaustive()
    }
}

/// What `.scroll_effect(..)` computes from a view's place in its scroll.
pub(crate) type ScrollEffectFn =
    std::rc::Rc<dyn Fn(crate::view::ScrollPhase) -> crate::view::VisualEffect>;

/// A state mirroring a scroll node's offset, and the offset it last held.
pub(crate) struct ScrollBinding {
    state: crate::runtime::State<f32>,
    last: f32,
}

/// A view that went out: its drawing when it left, where it was then.
pub(crate) struct Ghost {
    pub(crate) list: crate::DisplayList,
    pub(crate) frame: Rect,
    /// Its parent's frame then: the picture follows the parent if it moves.
    pub(crate) parent: Rect,
}

impl Tree {
    /// An empty tree.
    pub fn new() -> Self {
        Self::default()
    }

    /// How much work layout did, for tests and budgets.
    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// Creates a detached node.
    pub fn insert(&mut self, kind: Kind) -> NodeId {
        let mut node = Node {
            kind,
            modifiers: Vec::new(),
            segments: Vec::new(),
            children: Vec::new(),
            parent: None,
            layout: LayoutCache {
                constraints: None,
                size: Size::default(),
                content_offset: (0.0, 0.0),
                position: (0.0, 0.0),
                content_tight: false,
            },
            layer_boxes: Vec::new(),
            content: None,
            scroll: 0.0,
            max_scroll: 0.0,
            overscroll: 0.0,
            overscroll_mode: crate::view::Overscroll::Automatic,
            overscroll_look: crate::env::Look::Material,
            translation: (0.0, 0.0),
            hidden: false,
            inert: false,
            opacity: 1.0,
            scale: 1.0,
            transition: None,
            semantics: None,
            scroll_effect: None,
            scroll_binding: None,
            ghost: None,
            dirty: true,
            child_dirty: false,
            measured_pass: 0,
        };
        if matches!(node.kind, Kind::Spacer) {
            node.modifiers.push(Modifier::Weight(1.0));
        }
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            slot.node = Some(node);
            NodeId {
                index,
                generation: slot.generation,
            }
        } else {
            self.slots.push(Slot {
                generation: 0,
                node: Some(node),
            });
            NodeId {
                index: (self.slots.len() - 1) as u32,
                generation: 0,
            }
        }
    }

    /// A leaf of a fixed size (clamped by constraints).
    pub fn fixed(&mut self, width: f32, height: f32) -> NodeId {
        let size = Size::new(width, height);
        self.insert(Kind::Leaf(Box::new(move |c: Constraints| {
            c.constrain(size)
        })))
    }

    /// Whether node `id` is in the tree.
    pub fn contains(&self, id: NodeId) -> bool {
        self.slots
            .get(id.index as usize)
            .is_some_and(|s| s.generation == id.generation && s.node.is_some())
    }

    /// Node `id`'s children, in order.
    pub fn children(&self, id: NodeId) -> &[NodeId] {
        &self.node(id).children
    }

    /// Node `id`'s parent, if it has one.
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).parent
    }

    /// Appends `child` (which must be detached) to `parent`.
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) {
        assert!(
            self.node(child).parent.is_none(),
            "child already has a parent"
        );
        assert_ne!(parent, child, "a node cannot contain itself");
        self.node_mut(child).parent = Some(parent);
        self.node_mut(parent).children.push(child);
        self.invalidate(parent);
    }

    /// Makes `children` the child list of `parent`, in that order. Each one is
    /// already a child of `parent` or detached. Children left out are
    /// detached, not removed: remove them first if they are gone for good.
    /// Does nothing when the list is unchanged.
    pub fn set_children(&mut self, parent: NodeId, children: &[NodeId]) {
        if self.node(parent).children == children {
            return;
        }
        for &child in children {
            let current = self.node(child).parent;
            assert!(
                current.is_none() || current == Some(parent),
                "child belongs to another parent"
            );
            assert_ne!(parent, child, "a node cannot contain itself");
        }
        let old = std::mem::replace(&mut self.node_mut(parent).children, children.to_vec());
        for child in old {
            if !children.contains(&child) {
                self.node_mut(child).parent = None;
            }
        }
        for &child in children {
            self.node_mut(child).parent = Some(parent);
        }
        self.invalidate(parent);
    }

    /// Where a node's children are placed from, relative to its outer origin:
    /// its content origin, moved back by the scroll offset in a scroll node
    /// (and by a bounce past its edge; a stretch moves nothing).
    pub(crate) fn child_origin(&self, id: NodeId) -> (f32, f32) {
        let n = self.node(id);
        let (x, y) = n.layout.content_offset;
        let back = match n.overscroll_look {
            crate::env::Look::Cupertino => n.scroll + n.overscroll,
            crate::env::Look::Material => n.scroll,
        };
        match n.kind {
            Kind::Scroll {
                axis: Axis::Vertical,
            } => (x, y - back),
            Kind::Scroll {
                axis: Axis::Horizontal,
            } => (x - back, y),
            _ => (x, y),
        }
    }

    /// The part of a node that shows through the window and every scroll
    /// viewport above it, along `axis`, in the node's own coordinates
    /// (`start >= end` when nothing shows). `window` is the root's size.
    pub fn visible_range(&self, id: NodeId, axis: Axis, window: Size) -> (f32, f32) {
        let frame = self.frame(id);
        let mut view = Rect::new(0.0, 0.0, window.width, window.height);
        let mut cur = self.node(id).parent;
        while let Some(p) = cur {
            if matches!(self.node(p).kind, Kind::Scroll { .. }) {
                view = view.intersection(&self.frame(p));
            }
            cur = self.node(p).parent;
        }
        match axis {
            Axis::Vertical => (view.y - frame.y, view.y + view.height - frame.y),
            Axis::Horizontal => (view.x - frame.x, view.x + view.width - frame.x),
        }
    }

    /// True if a scroll along `axis` contains `id`.
    pub fn in_scroll(&self, id: NodeId, axis: Axis) -> bool {
        let mut cur = self.node(id).parent;
        while let Some(p) = cur {
            if matches!(self.node(p).kind, Kind::Scroll { axis: a } if a == axis) {
                return true;
            }
            cur = self.node(p).parent;
        }
        false
    }

    /// True if `id` is `root` or inside it.
    pub fn is_attached(&self, id: NodeId, root: NodeId) -> bool {
        let mut cur = Some(id);
        while let Some(n) = cur {
            if n == root {
                return true;
            }
            cur = self.node(n).parent;
        }
        false
    }

    /// The scroll axis of a `Kind::Scroll` node.
    pub fn scroll_axis(&self, id: NodeId) -> Option<Axis> {
        match self.node(id).kind {
            Kind::Scroll { axis } => Some(axis),
            _ if self.scrolls_itself(id) => Some(Axis::Vertical),
            _ => None,
        }
    }

    /// How far a scroll node is scrolled, logical pixels.
    pub fn scroll_offset(&self, id: NodeId) -> f32 {
        self.node(id).scroll
    }

    /// How far a scroll node can scroll, from its last layout.
    pub fn max_scroll(&self, id: NodeId) -> f32 {
        self.node(id).max_scroll
    }

    /// Scrolls by `delta` (positive moves the content back, showing what
    /// comes after), clamped to the content. Returns the distance actually
    /// moved. Only painting changes, so no layout is needed.
    pub fn scroll_by(&mut self, id: NodeId, delta: f32) -> f32 {
        let n = self.node_mut(id);
        let old = n.scroll;
        n.scroll = (old + delta).clamp(0.0, n.max_scroll);
        let moved = n.scroll - old;
        self.mirror_field_scroll(id);
        moved
    }

    /// How far a scroll's content is pulled past an edge: logical pixels
    /// along its axis, below zero past the start, 0 when it is not.
    pub fn overscroll(&self, id: NodeId) -> f32 {
        self.node(id).overscroll
    }

    /// Shows a scroll's content `amount` past an edge (below zero: past
    /// the start), moved or stretched by its look. Only painting changes.
    pub(crate) fn set_overscroll(&mut self, id: NodeId, amount: f32) {
        self.node_mut(id).overscroll = amount;
    }

    /// Scrolls whose overscroll the app dropped by setting their offset.
    pub(crate) fn take_dropped_overscrolls(&mut self) -> Vec<NodeId> {
        std::mem::take(&mut self.dropped_overscrolls)
    }

    /// When a scroll node overscrolls, and the look its view was built in.
    /// `None` for other nodes, text areas included.
    pub(crate) fn overscroll_style(
        &self,
        id: NodeId,
    ) -> Option<(crate::view::Overscroll, crate::env::Look)> {
        let n = self.node(id);
        matches!(n.kind, Kind::Scroll { .. }).then_some((n.overscroll_mode, n.overscroll_look))
    }

    pub(crate) fn set_overscroll_style(
        &mut self,
        id: NodeId,
        mode: crate::view::Overscroll,
        look: crate::env::Look,
    ) {
        let n = self.node_mut(id);
        n.overscroll_mode = mode;
        n.overscroll_look = look;
    }

    /// The length of a scroll's viewport along its axis, from the last
    /// layout.
    pub(crate) fn viewport_length(&self, id: NodeId) -> f32 {
        let viewport = self.content_box(id);
        match self.scroll_axis(id) {
            Some(Axis::Horizontal) => viewport.width,
            _ => viewport.height,
        }
    }

    /// A text area scrolls its own text: it reads the offset from a copy.
    pub(crate) fn mirror_field_scroll(&self, id: NodeId) {
        let n = self.node(id);
        if let Some(Content::Field(f)) = &n.content {
            f.0.scroll_y.set(n.scroll);
        }
    }

    /// A text area whose text is taller than it shows: it scrolls itself
    /// vertically, like a scroll node.
    fn scrolls_itself(&self, id: NodeId) -> bool {
        let n = self.node(id);
        n.max_scroll > 0.0 && matches!(n.content, Some(Content::Field(_)))
    }

    /// Adds one of the node's own modifiers, in DSL order: it wraps its
    /// others, and segments wrap it.
    pub fn modify(&mut self, id: NodeId, modifier: Modifier) {
        let end = self.node(id).segment_start(0);
        self.node_mut(id).modifiers.insert(end, modifier);
        self.invalidate_from(id, false);
    }

    /// Replaces the node's own modifiers. Those in segments stay.
    pub fn set_modifiers(&mut self, id: NodeId, modifiers: Vec<Modifier>) {
        let end = self.node(id).segment_start(0);
        self.splice_modifiers(id, 0..end, &modifiers);
    }

    /// Adds a segment around everything the node has so far.
    pub fn add_segment(&mut self, id: NodeId, modifiers: &[Modifier]) -> SegmentId {
        self.next_segment += 1;
        let segment = SegmentId(self.next_segment);
        let node = self.node_mut(id);
        node.segments.push((segment, modifiers.len()));
        let end = node.modifiers.len();
        self.splice_modifiers(id, end..end, modifiers);
        segment
    }

    /// Replaces the modifiers of a segment of this node.
    pub fn set_segment(&mut self, id: NodeId, segment: SegmentId, modifiers: &[Modifier]) {
        let node = self.node_mut(id);
        let index = node.segment_index(segment);
        let start = node.segment_start(index);
        let end = start + node.segments[index].1;
        node.segments[index].1 = modifiers.len();
        self.splice_modifiers(id, start..end, modifiers);
    }

    /// The node's segments, inside to outside.
    pub fn segments(&self, id: NodeId) -> impl DoubleEndedIterator<Item = SegmentId> + '_ {
        self.node(id).segments.iter().map(|s| s.0)
    }

    /// The node that has `segment` now: a branch that changes hands its
    /// segments to a new node.
    pub(crate) fn segment_node(&self, segment: SegmentId) -> Option<NodeId> {
        self.slots.iter().zip(0..).find_map(|(slot, index)| {
            let node = slot.node.as_ref()?;
            node.segments
                .iter()
                .any(|s| s.0 == segment)
                .then_some(NodeId {
                    index,
                    generation: slot.generation,
                })
        })
    }

    /// How many modifiers were written before `segment`.
    fn segment_start(&self, id: NodeId, segment: SegmentId) -> usize {
        let node = self.node(id);
        node.segment_start(node.segment_index(segment))
    }

    fn splice_modifiers(&mut self, id: NodeId, range: Range<usize>, new: &[Modifier]) {
        let node = self.node_mut(id);
        if node.modifiers[range.clone()] != *new {
            node.modifiers.splice(range, new.iter().copied());
            self.invalidate_from(id, false);
        }
    }

    /// The modifier list in DSL order.
    pub fn modifiers(&self, id: NodeId) -> &[Modifier] {
        &self.node(id).modifiers
    }

    /// Replaces a node's kind (properties changed, for example spacing).
    pub fn set_kind(&mut self, id: NodeId, kind: Kind) {
        self.node_mut(id).kind = kind;
        self.invalidate(id);
    }

    /// What the node draws. Changing it does not affect layout; change the
    /// kind's measure as well when the size can change.
    pub fn set_content(&mut self, id: NodeId, content: Option<Content>) {
        self.node_mut(id).content = content;
    }

    /// What node `id` draws, if anything.
    pub fn content(&self, id: NodeId) -> Option<&Content> {
        self.node(id).content.as_ref()
    }

    /// [`replace`](Tree::replace) for a view whose branch changed: first moves
    /// every segment outside `marker` from `old` to `new`, so what was written
    /// around the view stays. The view adds `marker`, an empty segment, to each
    /// branch it builds.
    pub fn replace_inside(&mut self, old: NodeId, marker: SegmentId, new: NodeId) {
        let node = self.node_mut(old);
        let first = node.segment_index(marker) + 1;
        let start = node.segment_start(first);
        let segments = node.segments.split_off(first);
        let modifiers = node.modifiers.split_off(start);
        self.node_mut(new).segments.extend(segments);
        let end = self.node(new).modifiers.len();
        self.splice_modifiers(new, end..end, &modifiers);
        self.replace(old, new);
    }

    /// Puts the detached node `new` where `old` is (same parent, same
    /// position), then removes `old` and its subtree.
    pub fn replace(&mut self, old: NodeId, new: NodeId) {
        assert!(
            self.node(new).parent.is_none(),
            "new node already has a parent"
        );
        if let Some(parent) = self.node(old).parent {
            let children = &mut self.node_mut(parent).children;
            let index = children
                .iter()
                .position(|c| *c == old)
                .expect("child is listed by its parent");
            children[index] = new;
            self.node_mut(old).parent = None;
            self.node_mut(new).parent = Some(parent);
            self.invalidate(parent);
        }
        self.remove(old);
    }

    /// Removes `id` and its whole subtree, freeing the slots.
    pub fn remove(&mut self, id: NodeId) {
        if let Some(parent) = self.node(id).parent {
            self.node_mut(parent).children.retain(|c| *c != id);
            self.invalidate(parent);
        }
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            let slot = &mut self.slots[cur.index as usize];
            if let Some(node) = slot.node.take() {
                stack.extend(node.children);
                slot.generation += 1;
                self.free.push(cur.index);
            }
            self.relayout_roots.retain(|r| *r != cur);
        }
    }

    /// Marks a node's content as possibly changed (text, props, children).
    ///
    /// Marking walks up to the nearest relayout boundary: a node whose control
    /// was measured with tight constraints on both axes cannot change its own
    /// size, so its parents need not run again.
    pub fn invalidate(&mut self, id: NodeId) {
        self.invalidate_from(id, true);
    }

    /// `check_self` is false when the node's own outer size can change
    /// (its modifiers changed), so it cannot act as a boundary for itself.
    fn invalidate_from(&mut self, id: NodeId, check_self: bool) {
        self.node_mut(id).dirty = true;
        let mut cur = id;
        let mut first = true;
        loop {
            let skip = first && !check_self;
            first = false;
            if !skip && self.is_boundary(cur) {
                if !self.relayout_roots.contains(&cur) {
                    self.relayout_roots.push(cur);
                }
                return;
            }
            let Some(parent) = self.node(cur).parent else {
                return;
            };
            if self.node(parent).child_dirty {
                return;
            }
            self.node_mut(parent).child_dirty = true;
            cur = parent;
        }
    }

    fn is_boundary(&self, id: NodeId) -> bool {
        let n = self.node(id);
        n.layout.content_tight && n.parent.is_some()
    }

    /// Absolute frame of a node after layout, in logical pixels.
    pub fn frame(&self, id: NodeId) -> Rect {
        let (mut x, mut y) = (0.0, 0.0);
        let mut cur = id;
        while let Some(parent) = self.node(cur).parent {
            let (ox, oy) = self.child_origin(parent);
            let pos = self.placed(cur);
            x += pos.0 + ox;
            y += pos.1 + oy;
            cur = parent;
        }
        let size = self.node(id).layout.size;
        Rect::new(x, y, size.width, size.height)
    }

    /// Moves a node and its subtree by (x, y) logical pixels from where
    /// layout put it, without a relayout. Frames, painting and hit testing
    /// follow; constraints and sizes do not change.
    pub fn set_translation(&mut self, id: NodeId, translation: (f32, f32)) {
        self.node_mut(id).translation = translation;
    }

    /// The node's translation (see [`Tree::set_translation`]).
    pub(crate) fn translation(&self, id: NodeId) -> (f32, f32) {
        self.node(id).translation
    }

    /// Hides a node and its subtree: not painted, no input. Layout still
    /// runs, so showing it again needs no relayout.
    pub fn set_hidden(&mut self, id: NodeId, hidden: bool) {
        self.node_mut(id).hidden = hidden;
    }

    /// What node `id` says to screen readers.
    pub fn set_semantics(
        &mut self,
        id: NodeId,
        semantics: Option<crate::accessibility::Semantics>,
    ) {
        self.node_mut(id).semantics = semantics.map(Box::new);
    }

    /// What node `id` says to screen readers, if it set anything.
    pub fn semantics(&self, id: NodeId) -> Option<&crate::accessibility::Semantics> {
        self.node(id).semantics.as_deref()
    }

    /// Hidden itself (not through an ancestor), or not taking input.
    pub(crate) fn hidden_or_inert(&self, id: NodeId) -> (bool, bool) {
        let n = self.node(id);
        (n.hidden, n.inert)
    }

    /// Stops a node and its subtree from taking input; it is still painted.
    pub fn set_inert(&mut self, id: NodeId, inert: bool) {
        self.node_mut(id).inert = inert;
    }

    /// Starts `transition` on a view that just came in.
    /// The part of tappable node `id` marked with `.press_target()`, where
    /// its press shows: searched depth first, not inside other tappable
    /// views.
    pub(crate) fn press_target(&self, id: NodeId) -> Option<NodeId> {
        for &child in &self.node(id).children {
            let mods = &self.node(child).modifiers;
            if mods.iter().any(|m| matches!(m, Modifier::PressTarget)) {
                return Some(child);
            }
            if mods.iter().any(|m| matches!(m, Modifier::Ripple(_))) {
                continue;
            }
            if let Some(found) = self.press_target(child) {
                return Some(found);
            }
        }
        None
    }

    /// Draws `id` with `effect`, given its place in the scroll it is in
    /// (`None` removes it).
    pub(crate) fn set_scroll_effect(&mut self, id: NodeId, effect: Option<ScrollEffectFn>) {
        self.node_mut(id).scroll_effect = effect;
    }

    /// Mirrors the offset of scroll node `id` in `state` (`None` stops).
    pub(crate) fn bind_scroll(&mut self, id: NodeId, state: Option<crate::runtime::State<f32>>) {
        let node = self.node_mut(id);
        let last = node.scroll;
        node.scroll_binding = state.map(|state| Box::new(ScrollBinding { state, last }));
        if state.is_some() && !self.bound_scrolls.contains(&id) {
            self.bound_scrolls.push(id);
        }
    }

    /// After layout: a scroll offset that moved is written to its state;
    /// a state the app changed scrolls its node there. True if anything
    /// changed (the app then needs another frame).
    pub(crate) fn sync_scroll_states(&mut self) -> bool {
        let mut changed = false;
        let mut ids = std::mem::take(&mut self.bound_scrolls);
        ids.retain(|&id| {
            if !self.contains(id) {
                return false;
            }
            let Some(mut b) = self.node_mut(id).scroll_binding.take() else {
                return false;
            };
            let Some(wanted) = b.state.try_get() else {
                return false;
            };
            if wanted != b.last {
                // The app set it: scroll there (clamped to the content),
                // dropping any overscroll.
                if self.node(id).overscroll != 0.0 {
                    self.set_overscroll(id, 0.0);
                    self.dropped_overscrolls.push(id);
                }
                let offset = self.scroll_offset(id);
                self.scroll_by(id, wanted - offset);
                b.last = self.scroll_offset(id);
                if b.last != wanted {
                    b.state.set(b.last);
                }
                changed = true;
            } else {
                let offset = self.scroll_offset(id);
                if offset != b.last {
                    b.last = offset;
                    b.state.set(offset);
                    changed = true;
                }
            }
            self.node_mut(id).scroll_binding = Some(b);
            true
        });
        self.bound_scrolls = ids;
        changed
    }

    /// Where `id`, painted at (`x`, `y`), sits in the nearest scroll above
    /// it, if there is one.
    fn scroll_phase(&self, id: NodeId, x: f32, y: f32) -> Option<crate::view::ScrollPhase> {
        let mut cur = self.node(id).parent;
        while let Some(p) = cur {
            if let Kind::Scroll { axis } = self.node(p).kind {
                let viewport = self.content_box(p);
                let size = self.node(id).layout.size;
                let (position, length, extent) = match axis {
                    Axis::Vertical => (y - viewport.y, size.height, viewport.height),
                    Axis::Horizontal => (x - viewport.x, size.width, viewport.width),
                };
                return Some(crate::view::ScrollPhase {
                    axis,
                    scroll: self.node(p).scroll,
                    overscroll: self.node(p).overscroll,
                    position,
                    size: length,
                    viewport: extent,
                });
            }
            cur = self.node(p).parent;
        }
        None
    }

    pub(crate) fn transition_in(&mut self, id: NodeId, transition: crate::animation::Transition) {
        let run =
            crate::animation::TransitionRun::new(transition, false, crate::animation::frame_time());
        self.node_mut(id).transition = Some(Box::new(run));
        self.transitions.push(id);
    }

    /// Takes a picture of `old`, a view about to go, for
    /// [`transition_out`](Self::transition_out).
    pub(crate) fn picture(&self, old: NodeId) -> Ghost {
        let mut list = crate::DisplayList::new();
        self.paint(old, &mut list);
        let parent = self
            .node(old)
            .parent
            .map_or(Rect::new(0.0, 0.0, 0.0, 0.0), |p| self.frame(p));
        Ghost {
            list,
            frame: self.frame(old),
            parent,
        }
    }

    /// Draws `ghost`, a view that went, on `place` (the empty node that took
    /// its place) while `transition` takes it out.
    pub(crate) fn transition_out(
        &mut self,
        place: NodeId,
        ghost: Ghost,
        transition: crate::animation::Transition,
    ) {
        let run =
            crate::animation::TransitionRun::new(transition, true, crate::animation::frame_time());
        let node = self.node_mut(place);
        node.transition = Some(Box::new(run));
        node.ghost = Some(Box::new(ghost));
        self.transitions.push(place);
    }

    /// Moves running transitions to `now`; ended ones stop (a ghost goes).
    /// True while any runs.
    pub(crate) fn step_transitions(&mut self, now: f64) -> bool {
        let mut ids = std::mem::take(&mut self.transitions);
        ids.retain(|&id| {
            if !self.contains(id) {
                return false;
            }
            let node = self.node_mut(id);
            let Some(run) = node.transition.as_mut() else {
                return false;
            };
            if run.step(now) {
                return true;
            }
            node.transition = None;
            node.ghost = None;
            false
        });
        ids.append(&mut self.transitions);
        self.transitions = ids;
        !self.transitions.is_empty()
    }

    /// Paints a node and its subtree `scale` times larger around its
    /// centre (drawing only).
    pub fn set_scale(&mut self, id: NodeId, scale: f32) {
        self.node_mut(id).scale = scale.max(0.0);
    }

    /// Paints a node and its subtree at `opacity` (0 to 1), as one group.
    pub fn set_opacity(&mut self, id: NodeId, opacity: f32) {
        self.node_mut(id).opacity = opacity.clamp(0.0, 1.0);
    }

    /// False if the node or one of its ancestors is hidden.
    pub fn is_shown(&self, id: NodeId) -> bool {
        let mut at = Some(id);
        while let Some(n) = at {
            let node = self.node(n);
            if node.hidden {
                return false;
            }
            at = node.parent;
        }
        true
    }

    /// Where a node sits inside its parent's content origin: its layout
    /// position plus its translation.
    pub(crate) fn placed(&self, id: NodeId) -> (f32, f32) {
        let n = self.node(id);
        (
            n.layout.position.0 + n.translation.0,
            n.layout.position.1 + n.translation.1,
        )
    }

    /// Measured outer size from the last layout.
    pub fn size(&self, id: NodeId) -> Size {
        self.node(id).layout.size
    }

    fn node(&self, id: NodeId) -> &Node {
        let slot = &self.slots[id.index as usize];
        assert_eq!(slot.generation, id.generation, "stale NodeId");
        slot.node.as_ref().expect("stale NodeId")
    }

    fn node_mut(&mut self, id: NodeId) -> &mut Node {
        let slot = &mut self.slots[id.index as usize];
        assert_eq!(slot.generation, id.generation, "stale NodeId");
        slot.node.as_mut().expect("stale NodeId")
    }
}
