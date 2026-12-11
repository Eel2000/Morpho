use std::cell::RefCell;

use super::{Kind, LazyLayout, NodeId, StackProps, Tree};
use crate::layout::{modifier::size_in, Align, Alignment, Arrangement, Constraints, Modifier};
use crate::Size;
use std::fmt;

/// An axis of the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Left to right.
    Horizontal,
    /// Top to bottom.
    Vertical,
}

/// A mistake in the view tree found during layout. The pass still completes,
/// treating the offending modifier as a no-op.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutError {
    /// `fill_max_*` was used on an axis with infinite space, for example
    /// `fill_max_height()` inside a vertical scroll container.
    FillMaxOnUnboundedAxis {
        /// The node with the modifier.
        node: NodeId,
        /// The unbounded axis.
        axis: Axis,
    },
    /// `weight` was used in a stack with unbounded space along its axis,
    /// for example inside a vertical scroll: there is no leftover space to
    /// share, so the view gets none.
    WeightOnUnboundedAxis {
        /// The node with the modifier.
        node: NodeId,
        /// The unbounded axis.
        axis: Axis,
    },
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayoutError::FillMaxOnUnboundedAxis { axis, .. } => write!(
                f,
                "fill_max on the {axis:?} axis, but the parent gives unbounded space there \
                 (for example fill_max_height inside a vertical scroll)"
            ),
            LayoutError::WeightOnUnboundedAxis { axis, .. } => write!(
                f,
                "weight on the {axis:?} axis, but the stack has unbounded space there \
                 (for example inside a vertical scroll), so the view gets no space; \
                 give it a size instead"
            ),
        }
    }
}

impl std::error::Error for LayoutError {}

#[derive(Default, Clone, Copy)]
struct ParentData {
    weight: Option<f32>,
    align: Option<Alignment>,
    match_parent: bool,
}

impl Tree {
    /// Lays out the tree under `root`. Returns layout errors, if any.
    ///
    /// Only nodes that changed (or got different constraints) are measured again.
    pub fn layout(&mut self, root: NodeId, constraints: Constraints) -> Vec<LayoutError> {
        self.pass += 1;
        self.measure_outer(root, constraints);
        self.node_mut(root).layout.position = (0.0, 0.0);

        // Relayout boundaries that the main pass did not reach: measure them
        // again with the constraints they already had.
        let mut roots = std::mem::take(&mut self.relayout_roots);
        // Outermost first: an outer boundary may give an inner one new constraints.
        roots.sort_by_cached_key(|&id| {
            std::iter::successors(Some(id), |&n| self.node(n).parent).count()
        });
        for id in roots {
            if !self.contains(id) {
                continue;
            }
            let n = self.node(id);
            if n.dirty || n.child_dirty {
                let c = n.layout.constraints.expect("boundary was measured");
                self.measure_outer(id, c);
            }
        }
        std::mem::take(&mut self.errors)
    }

    fn parent_data(&self, id: NodeId) -> ParentData {
        let mut data = ParentData::default();
        for m in &self.node(id).modifiers {
            match *m {
                Modifier::Weight(w) => data.weight = Some(w),
                Modifier::Align(a) => data.align = Some(a),
                Modifier::MatchParentSize => data.match_parent = true,
                _ => {}
            }
        }
        data
    }

    /// Measures a node including all its modifiers. Cached when nothing changed.
    pub(super) fn measure_outer(&mut self, id: NodeId, c: Constraints) -> Size {
        let pass = self.pass;
        let node = self.node(id);
        if !node.dirty && !node.child_dirty && node.layout.constraints == Some(c) {
            return node.layout.size;
        }
        debug_assert!(
            node.measured_pass != pass,
            "a node was measured twice in one layout pass; Morpho allows one measurement per child"
        );
        self.stats.measures += 1;
        let layers = self.node(id).modifiers.len();
        self.node_mut(id)
            .layer_boxes
            .resize(layers + 1, (Size::default(), (0.0, 0.0)));
        let (size, offset) = self.measure_layer(id, layers, c);
        let node = self.node_mut(id);
        node.measured_pass = pass;
        node.dirty = false;
        node.child_dirty = false;
        node.layout.constraints = Some(c);
        node.layout.size = size;
        node.layout.content_offset = offset;
        size
    }

    /// Measures layer `layer` (1 = innermost modifier, `len` = outermost);
    /// layer 0 is the control itself. Returns the layer's size and the offset
    /// of the content origin inside it, and records the layer's box for
    /// painting (see `Node::layer_boxes`).
    fn measure_layer(&mut self, id: NodeId, layer: usize, c: Constraints) -> (Size, (f32, f32)) {
        let (size, content_offset, inner_offset) = self.measure_layer_inner(id, layer, c);
        self.node_mut(id).layer_boxes[layer] = (size, inner_offset);
        (size, content_offset)
    }

    /// Like `measure_layer`, also returning where the next layer in sits.
    fn measure_layer_inner(
        &mut self,
        id: NodeId,
        layer: usize,
        c: Constraints,
    ) -> (Size, (f32, f32), (f32, f32)) {
        if layer == 0 {
            self.node_mut(id).layout.content_tight = c.is_tight();
            return (self.measure_content(id, c), (0.0, 0.0), (0.0, 0.0));
        }
        let modifier = self.node(id).modifiers[layer - 1];
        let (size, offset) = match modifier {
            Modifier::Padding(p) => {
                let (inner, off) =
                    self.measure_layer(id, layer - 1, c.deflate(p.horizontal(), p.vertical()));
                let size = c.constrain(Size::new(
                    inner.width + p.horizontal(),
                    inner.height + p.vertical(),
                ));
                return (size, (off.0 + p.left, off.1 + p.top), (p.left, p.top));
            }
            Modifier::SizeIn {
                min_w,
                max_w,
                min_h,
                max_h,
            } => {
                let (inner, off) =
                    self.measure_layer(id, layer - 1, size_in(c, min_w, max_w, min_h, max_h));
                (c.constrain(inner), off)
            }
            Modifier::FillMax { width, height } => {
                let mut nc = c;
                if let Some(f) = width {
                    if c.has_bounded_width() {
                        let w = (c.max_w * f).round().clamp(c.min_w, c.max_w);
                        nc.min_w = w;
                        nc.max_w = w;
                    } else {
                        self.errors.push(LayoutError::FillMaxOnUnboundedAxis {
                            node: id,
                            axis: Axis::Horizontal,
                        });
                    }
                }
                if let Some(f) = height {
                    if c.has_bounded_height() {
                        let h = (c.max_h * f).round().clamp(c.min_h, c.max_h);
                        nc.min_h = h;
                        nc.max_h = h;
                    } else {
                        self.errors.push(LayoutError::FillMaxOnUnboundedAxis {
                            node: id,
                            axis: Axis::Vertical,
                        });
                    }
                }
                let (inner, off) = self.measure_layer(id, layer - 1, nc);
                (c.constrain(inner), off)
            }
            Modifier::Offset { x, y } => {
                let (inner, off) = self.measure_layer(id, layer - 1, c);
                return (inner, (off.0 + x, off.1 + y), (x, y));
            }
            // Parent data is read by the parent, and drawing modifiers by the
            // paint pass; neither changes layout.
            Modifier::Weight(_)
            | Modifier::Align(_)
            | Modifier::MatchParentSize
            | Modifier::Background(_)
            | Modifier::Border { .. }
            | Modifier::CornerRadius(_)
            | Modifier::IgnoresSafeArea
            | Modifier::Ripple(_)
            | Modifier::Press(_)
            | Modifier::Elevation(_)
            | Modifier::Shadow(_)
            | Modifier::PressTarget
            | Modifier::Opacity(_)
            | Modifier::Scale(_)
            | Modifier::Rotation(_) => self.measure_layer(id, layer - 1, c),
        };
        (size, offset, (0.0, 0.0))
    }

    fn measure_content(&mut self, id: NodeId, c: Constraints) -> Size {
        match &self.node(id).kind {
            Kind::Leaf(m) => {
                let size = c.constrain(m.measure(c));
                // A text area taller than it shows scrolls itself.
                let overflow = match &self.node(id).content {
                    Some(super::Content::Field(f)) => Some(f.0.overflow.get()),
                    _ => None,
                };
                if let Some(max) = overflow {
                    let n = self.node_mut(id);
                    n.max_scroll = max;
                    n.scroll = n.scroll.min(max);
                    self.mirror_field_scroll(id);
                }
                size
            }
            Kind::Spacer => c.constrain(Size::default()),
            Kind::VStack(p) => {
                let p = *p;
                self.measure_stack(id, Axis::Vertical, p, c)
            }
            Kind::HStack(p) => {
                let p = *p;
                self.measure_stack(id, Axis::Horizontal, p, c)
            }
            Kind::ZStack { alignment } => {
                let a = *alignment;
                self.measure_zstack(id, a, c)
            }
            Kind::Scroll { axis } => {
                let axis = *axis;
                self.measure_scroll(id, axis, c)
            }
            Kind::Lazy(lazy) => {
                let lazy = lazy.clone();
                self.measure_lazy(id, &lazy, c)
            }
            Kind::Custom(policy) => {
                let policy = policy.clone();
                self.measure_custom(id, &*policy, c)
            }
        }
    }

    /// Measures the built items with unbounded main-axis space, then places
    /// every item (built or estimated) end to end. The stack is as long as
    /// all of them.
    fn measure_lazy(&mut self, id: NodeId, lazy: &RefCell<LazyLayout>, c: Constraints) -> Size {
        let axis = lazy.borrow().axis;
        let vertical = axis == Axis::Vertical;
        let inner = if vertical {
            Constraints::new(0.0, c.max_w, 0.0, f32::INFINITY)
        } else {
            Constraints::new(0.0, f32::INFINITY, 0.0, c.max_h)
        };
        let children = self.node(id).children.clone();
        let mut cross = 0.0f32;
        let mut measured = Vec::with_capacity(children.len());
        for &ch in &children {
            let s = self.measure_outer(ch, inner);
            measured.push(if vertical { s.height } else { s.width });
            cross = cross.max(if vertical { s.width } else { s.height });
        }

        let mut l = lazy.borrow_mut();
        debug_assert_eq!(l.built.len(), children.len(), "one built index per child");
        for (k, &main) in measured.iter().enumerate() {
            if let Some(&item) = l.built.get(k) {
                l.set_size(item, main);
            }
        }
        let total = l.total();
        for (k, &ch) in children.iter().enumerate() {
            let start = l.built.get(k).map(|&i| l.offset(i));
            self.node_mut(ch).layout.position = match (start, vertical) {
                (Some(s), true) => (0.0, s),
                (Some(s), false) => (s, 0.0),
                (None, _) => (0.0, 0.0),
            };
        }
        drop(l);
        c.constrain(if vertical {
            Size::new(cross, total)
        } else {
            Size::new(total, cross)
        })
    }

    /// The viewport takes all the space it is given (its content's size on an
    /// unbounded axis); the content gets unbounded space along the scroll
    /// axis.
    fn measure_scroll(&mut self, id: NodeId, axis: Axis, c: Constraints) -> Size {
        let vertical = axis == Axis::Vertical;
        let inner = if vertical {
            Constraints::new(c.min_w, c.max_w, 0.0, f32::INFINITY)
        } else {
            Constraints::new(0.0, f32::INFINITY, c.min_h, c.max_h)
        };
        let children = self.node(id).children.clone();
        let mut content = Size::default();
        for &ch in &children {
            let s = self.measure_outer(ch, inner);
            self.node_mut(ch).layout.position = (0.0, 0.0);
            content = Size::new(content.width.max(s.width), content.height.max(s.height));
        }
        let result = c.constrain(Size::new(
            if c.has_bounded_width() {
                c.max_w
            } else {
                content.width
            },
            if c.has_bounded_height() {
                c.max_h
            } else {
                content.height
            },
        ));
        let max = if vertical {
            content.height - result.height
        } else {
            content.width - result.width
        }
        .max(0.0);
        let n = self.node_mut(id);
        n.max_scroll = max;
        n.scroll = n.scroll.min(max);
        result
    }

    fn measure_stack(&mut self, id: NodeId, axis: Axis, props: StackProps, c: Constraints) -> Size {
        let vertical = axis == Axis::Vertical;
        let main = |s: Size| if vertical { s.height } else { s.width };
        let cross = |s: Size| if vertical { s.width } else { s.height };
        let make = |m: f32, x: f32| {
            if vertical {
                Size::new(x, m)
            } else {
                Size::new(m, x)
            }
        };
        let (main_min, main_max, cross_max) = if vertical {
            (c.min_h, c.max_h, c.max_w)
        } else {
            (c.min_w, c.max_w, c.max_h)
        };
        // Constraints for a child: cross axis loose, main axis as given.
        let child = |lo: f32, hi: f32| {
            if vertical {
                Constraints::new(0.0, cross_max, lo, hi)
            } else {
                Constraints::new(lo, hi, 0.0, cross_max)
            }
        };

        let children = std::mem::take(&mut self.node_mut(id).children);
        let n = children.len();
        let spaced = matches!(
            props.arrangement,
            Arrangement::Start | Arrangement::Center | Arrangement::End
        );
        let gap = if spaced { props.spacing } else { 0.0 };
        let gaps_total = gap * n.saturating_sub(1) as f32;

        let data: Vec<ParentData> = children.iter().map(|&ch| self.parent_data(ch)).collect();
        let mut sizes = vec![Size::default(); n];
        let mut used = 0.0;
        let mut weight_sum = 0.0;

        // 1. Children without weight, in order, each given the space left.
        for (i, &ch) in children.iter().enumerate() {
            if let Some(w) = data[i].weight {
                weight_sum += w;
                continue;
            }
            let remaining = if main_max.is_finite() {
                (main_max - used - gaps_total).max(0.0)
            } else {
                f32::INFINITY
            };
            sizes[i] = self.measure_outer(ch, child(0.0, remaining));
            used += main(sizes[i]);
        }

        // 2. Weighted children share what is left, each measured at its share.
        if weight_sum > 0.0 {
            let target = if main_max.is_finite() {
                main_max
            } else {
                main_min
            };
            let leftover = (target - used - gaps_total).max(0.0);
            for (i, &ch) in children.iter().enumerate() {
                if let Some(w) = data[i].weight {
                    // A spacer getting nothing there is expected.
                    if !main_max.is_finite() && !matches!(self.node(ch).kind, Kind::Spacer) {
                        self.errors.push(LayoutError::WeightOnUnboundedAxis {
                            node: ch,
                            axis: if vertical {
                                Axis::Vertical
                            } else {
                                Axis::Horizontal
                            },
                        });
                    }
                    let share = leftover * w / weight_sum;
                    sizes[i] = self.measure_outer(ch, child(share, share));
                    used += main(sizes[i]);
                }
            }
        }

        let content_cross = sizes.iter().map(|s| cross(*s)).fold(0.0, f32::max);
        let result = c.constrain(make(used + gaps_total, content_cross));
        let main_out = main(result);
        let cross_out = cross(result);

        // 3. Place along the main axis.
        let free = (main_out - used).max(0.0);
        let (start, between) = match props.arrangement {
            Arrangement::Start => (0.0, gap),
            Arrangement::Center => ((free - gaps_total) / 2.0, gap),
            Arrangement::End => (free - gaps_total, gap),
            Arrangement::SpaceBetween => (0.0, if n > 1 { free / (n - 1) as f32 } else { 0.0 }),
            Arrangement::SpaceAround => {
                let g = if n > 0 { free / n as f32 } else { 0.0 };
                (g / 2.0, g)
            }
            Arrangement::SpaceEvenly => {
                let g = free / (n + 1) as f32;
                (g, g)
            }
        };
        let mut cursor = start;
        for (i, &ch) in children.iter().enumerate() {
            let align = data[i]
                .align
                .map(|a| if vertical { a.x } else { a.y })
                .unwrap_or(props.cross);
            let cross_pos = align.offset(cross_out, cross(sizes[i]));
            self.node_mut(ch).layout.position = if vertical {
                (cross_pos, cursor)
            } else {
                (cursor, cross_pos)
            };
            cursor += main(sizes[i]) + between;
        }

        self.node_mut(id).children = children;
        result
    }

    fn measure_zstack(&mut self, id: NodeId, alignment: Alignment, c: Constraints) -> Size {
        let children = std::mem::take(&mut self.node_mut(id).children);
        let data: Vec<ParentData> = children.iter().map(|&ch| self.parent_data(ch)).collect();
        let mut sizes = vec![Size::default(); children.len()];
        let (mut w, mut h) = (0.0f32, 0.0f32);

        for (i, &ch) in children.iter().enumerate() {
            if data[i].match_parent {
                continue;
            }
            sizes[i] = self.measure_outer(ch, c.loosen());
            w = w.max(sizes[i].width);
            h = h.max(sizes[i].height);
        }
        let result = c.constrain(Size::new(w, h));

        for (i, &ch) in children.iter().enumerate() {
            if data[i].match_parent {
                sizes[i] = self.measure_outer(ch, Constraints::tight(result));
            }
            let a = data[i].align.unwrap_or(alignment);
            self.node_mut(ch).layout.position = (
                Align::offset(a.x, result.width, sizes[i].width),
                Align::offset(a.y, result.height, sizes[i].height),
            );
        }
        self.node_mut(id).children = children;
        result
    }
}
