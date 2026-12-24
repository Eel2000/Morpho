//! Paint pass: turns a laid-out tree into a display list.

use super::{Axis, Content, Kind, NodeId, SegmentId, Tree};
use crate::env::Look;
use crate::layout::Modifier;
use crate::view::{RippleKind, Shadow};
use crate::{Color, DisplayList, DrawCmd, Rect, Size};

/// Opacity of the pressed ripple (Material 3 pressed state layer).
const PRESSED_ALPHA: f32 = 0.10;
/// A bounded ripple ends this far past the corners of its box (Compose's
/// `BoundedRippleExtraRadius`).
const RIPPLE_EXTRA_RADIUS: f32 = 10.0;

/// One ripple at one moment of its animation, for the paint pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ink {
    /// Where the effect draws (the node, or its `.press_target()`).
    pub target: NodeId,
    /// Where the finger went down, from the node's top-left corner.
    pub origin: (f32, f32),
    /// Growth from the start radius to the end radius, eased, 0 to 1.
    pub grow: f32,
    /// Travel of the centre from `origin` to the middle of the box, 0 to 1.
    pub travel: f32,
    /// Fade in and out, 0 to 1.
    pub alpha: f32,
    /// How far the press went in, on a spring (overshoots coming back).
    pub amount: f32,
    pub effect: crate::view::PressEffect,
    /// The ripple's colour.
    pub color: Color,
}

impl Tree {
    /// Appends draw commands for `root` and its subtree, in logical pixels.
    /// Run [`Tree::layout`] first.
    pub fn paint(&self, root: NodeId, list: &mut DisplayList) {
        let origin = self.frame(root);
        self.paint_node(root, origin.x, origin.y, None, list);
    }

    /// `clip` is the area left visible by scroll viewports above this node;
    /// subtrees outside it are skipped.
    fn paint_node(&self, id: NodeId, x: f32, y: f32, clip: Option<Rect>, list: &mut DisplayList) {
        let node = self.node(id);
        let size = node.layout.size;
        if let (Some(ghost), Some(run)) = (&node.ghost, &node.transition) {
            if !node.hidden {
                self.paint_ghost(node.parent, ghost, run, list);
            }
            return;
        }
        // `.opacity/.scale/.rotation` multiply with what the app set.
        let (mut opacity, mut scale, mut rotation) = (node.opacity, node.scale, 0.0);
        let mut offset = (0.0, 0.0);
        if let Some(run) = &node.transition {
            let (o, s, d) = run.effect(size);
            opacity *= o;
            scale *= s;
            offset = d;
        }
        for m in &node.modifiers {
            match *m {
                Modifier::Opacity(o) => opacity *= o.clamp(0.0, 1.0),
                Modifier::Scale(s) => scale *= s.max(0.0),
                Modifier::Rotation(r) => rotation += r,
                _ => {}
            }
        }
        // `.scroll_effect(..)` and `.parallax(..)`: from where the view sits
        // in its scroll, read at each paint, so scrolling never recomposes.
        if let Some(effect) = &node.scroll_effect {
            if let Some(phase) = self.scroll_phase(id, x, y) {
                let e = effect(phase);
                opacity *= e.opacity.clamp(0.0, 1.0);
                scale *= e.scale.max(0.0);
                rotation += e.rotation;
                offset = (offset.0 + e.offset.0, offset.1 + e.offset.1);
            }
        }
        // A press dims or scales the view it shows on.
        for ink in self.ink.iter().filter(|ink| ink.target == id) {
            if let Some(dim) = ink.effect.dim {
                opacity *= 1.0 - dim * ink.alpha.clamp(0.0, 1.0);
            }
            if let Some(s) = ink.effect.scale {
                scale *= 1.0 + (s - 1.0) * ink.amount;
            }
        }
        if node.hidden
            || opacity <= 0.0
            || scale <= 0.0
            || clip.is_some_and(|c| {
                !c.intersects(&Rect::new(
                    x + offset.0,
                    y + offset.1,
                    size.width,
                    size.height,
                ))
            })
        {
            return;
        }
        if opacity < 1.0 || scale != 1.0 || rotation != 0.0 || offset != (0.0, 0.0) {
            list.push(DrawCmd::PushLayer {
                opacity,
                scale: (scale, scale),
                rotation,
                offset,
                pivot: (x + size.width / 2.0, y + size.height / 2.0),
            });
            self.paint_contents(id, x, y, clip, list);
            list.push(DrawCmd::PopLayer);
        } else {
            self.paint_contents(id, x, y, clip, list);
        }
    }

    /// A view that went out, drawn where it was (moved along with its
    /// parent) with its transition's effect.
    fn paint_ghost(
        &self,
        parent: Option<NodeId>,
        ghost: &super::Ghost,
        run: &crate::animation::TransitionRun,
        list: &mut DisplayList,
    ) {
        let now = parent.map_or(ghost.parent, |p| self.frame(p));
        let (opacity, scale, (dx, dy)) =
            run.effect(Size::new(ghost.frame.width, ghost.frame.height));
        if opacity <= 0.0 || scale <= 0.0 {
            return;
        }
        let f = ghost.frame;
        list.push(DrawCmd::PushLayer {
            opacity,
            scale: (scale, scale),
            rotation: 0.0,
            offset: (now.x - ghost.parent.x + dx, now.y - ghost.parent.y + dy),
            pivot: (f.x + f.width / 2.0, f.y + f.height / 2.0),
        });
        for cmd in ghost.list.commands() {
            list.push(cmd.clone());
        }
        list.push(DrawCmd::PopLayer);
    }

    fn paint_contents(
        &self,
        id: NodeId,
        x: f32,
        y: f32,
        clip: Option<Rect>,
        list: &mut DisplayList,
    ) {
        let node = self.node(id);
        let layers = node.modifiers.len();
        let boxes = self.layer_rects(id, x, y);

        let radius = node
            .modifiers
            .iter()
            .rev()
            .find_map(|m| match *m {
                Modifier::CornerRadius(r) => Some(r),
                _ => None,
            })
            .unwrap_or(0.0);
        // A press that changes the shape (Material 3 Expressive).
        let presses: Vec<&Ink> = self.ink.iter().filter(|ink| ink.target == id).collect();
        let radius = presses
            .iter()
            .fold(radius, |r, ink| match ink.effect.corner {
                Some(to) => (r + (to - r) * ink.amount).max(0.0),
                None => r,
            });
        // The box a press covers: inside the outermost `Ripple`, or all.
        let ripple_at = node
            .modifiers
            .iter()
            .rposition(|m| matches!(m, Modifier::Ripple(_)));
        let press_box = ripple_at.map_or(boxes[layers], |i| boxes[i]);

        // A press that lifts the view: its elevation grows on the spring.
        let lift: f32 = presses
            .iter()
            .filter_map(|ink| ink.effect.lift.map(|dp| dp * ink.amount.max(0.0)))
            .sum();
        let elevated = node
            .modifiers
            .iter()
            .any(|m| matches!(m, Modifier::Elevation(_)));
        if lift > 0.0 && !elevated {
            push_shadows(&Shadow::material(lift), press_box, radius, list);
        }

        // Outer decorations first, so inner ones draw on top of them.
        for k in (1..=layers).rev() {
            let rect = boxes[k - 1];
            match node.modifiers[k - 1] {
                Modifier::Background(color) if radius > 0.0 => {
                    list.push(DrawCmd::FillRoundRect {
                        rect,
                        radius,
                        color,
                    });
                }
                Modifier::Background(color) => {
                    list.push(DrawCmd::FillRect { rect, color });
                }
                Modifier::Elevation(dp) => {
                    push_shadows(&Shadow::material(dp + lift), rect, radius, list);
                }
                Modifier::Shadow(shadow) => push_shadows(&[shadow], rect, radius, list),
                // Skia draws a stroke of width 0 one pixel wide.
                Modifier::Border { width, color } if width > 0.0 => {
                    list.push(DrawCmd::StrokeRoundRect {
                        rect,
                        radius,
                        width,
                        color,
                    });
                }
                _ => {}
            }
        }

        // A colour shown while pressed, behind the content.
        for ink in &presses {
            if let Some(color) = ink.effect.highlight {
                let a = f32::from(color.a) * ink.alpha.clamp(0.0, 1.0);
                if a >= 0.5 {
                    list.push(DrawCmd::FillRoundRect {
                        rect: press_box,
                        radius,
                        color: Color {
                            a: a.round() as u8,
                            ..color
                        },
                    });
                }
            }
        }

        let content_box = boxes[0];
        match &node.content {
            Some(Content::Text { text, style }) => {
                let mut style = *style;
                // Unstyled text takes the theme's text colour, light or dark.
                if style.color == Color::TEXT {
                    style.color = crate::theme::app_colors().on_surface;
                }
                list.push(DrawCmd::Text {
                    text: text.clone(),
                    rect: content_box,
                    style,
                });
            }
            Some(Content::Image(image)) => {
                list.push(DrawCmd::Image {
                    image: image.clone(),
                    rect: fit(content_box, image.width() as f32, image.height() as f32),
                });
            }
            Some(Content::Field(field)) => field.0.paint(content_box, list),
            Some(Content::Svg { svg, view, color }) => {
                let [vx, vy, vw, vh] = *view;
                let s = (content_box.width / vw).min(content_box.height / vh);
                list.push(DrawCmd::FillPath {
                    svg: svg.clone(),
                    x: content_box.x + (content_box.width - vw * s) / 2.0 - vx * s,
                    y: content_box.y + (content_box.height - vh * s) / 2.0 - vy * s,
                    scale: s,
                    color: *color,
                });
            }
            Some(Content::Icon(glyph)) => {
                let (vw, vh) = glyph.view;
                let s = (content_box.width / vw).min(content_box.height / vh);
                let x = content_box.x + (content_box.width - vw * s) / 2.0;
                let y = content_box.y + (content_box.height - vh * s) / 2.0;
                list.push(DrawCmd::StrokePath {
                    paths: glyph
                        .paths
                        .iter()
                        .map(|path| {
                            path.iter()
                                .map(|&(px, py)| (x + px * s, y + py * s))
                                .collect()
                        })
                        .collect(),
                    width: glyph.width * s,
                    color: glyph.color,
                    round: glyph.round,
                });
            }
            Some(Content::Spinner(spinner)) => spinner.paint(content_box, list),
            None => {}
        }

        // A scroll viewport clips its content to its content box.
        let scrolls = matches!(node.kind, Kind::Scroll { .. });
        let clip = if scrolls {
            list.push(DrawCmd::PushClip {
                rect: content_box,
                radius: 0.0,
            });
            Some(clip.map_or(content_box, |c| c.intersection(&content_box)))
        } else {
            clip
        };

        // Children are positioned inside the content origin.
        let (ox, oy) = self.child_origin(id);
        let (cx, cy) = (x + ox, y + oy);
        // Material's overscroll: the content stretched along the axis from
        // the edge it is pulled past.
        let stretch = match node.kind {
            Kind::Scroll { axis }
                if node.overscroll != 0.0 && node.overscroll_look == Look::Material =>
            {
                Some(stretch_layer(axis, content_box, node.overscroll))
            }
            _ => None,
        };
        let stretched = stretch.is_some();
        if let Some(layer) = stretch {
            list.push(layer);
        }
        for &child in &node.children {
            let (px, py) = self.placed(child);
            self.paint_node(child, cx + px, cy + py, clip, list);
        }
        if stretched {
            list.push(DrawCmd::PopLayer);
        }
        if scrolls {
            list.push(DrawCmd::PopClip);
        }

        // Ripples draw over the content and children, like Compose's
        // indication.
        for ink in &presses {
            match ink.effect.ripple {
                Some(RippleKind::Bounded) => {
                    paint_ink(ink, press_box, radius, (x, y), ink.color, list)
                }
                Some(RippleKind::Unbounded) => paint_round_ink(ink, press_box, list),
                None => {}
            }
        }
    }

    /// The box of every layer of a node whose frame is at (`x`, `y`):
    /// `[k]` wraps the control and its first `k` modifiers, so the last one
    /// is the frame.
    fn layer_rects(&self, id: NodeId, x: f32, y: f32) -> Vec<Rect> {
        let node = self.node(id);
        let layers = node.modifiers.len();
        let mut boxes = vec![Rect::default(); layers + 1];
        boxes[layers] = Rect::new(x, y, node.layout.size.width, node.layout.size.height);
        for k in (1..=layers).rev() {
            let (_, (dx, dy)) = node.layer_boxes[k];
            let (inner, _) = node.layer_boxes[k - 1];
            let outer = boxes[k];
            boxes[k - 1] = Rect::new(outer.x + dx, outer.y + dy, inner.width, inner.height);
        }
        boxes
    }

    /// A node's content box (inside its padding) in window coordinates.
    pub(crate) fn content_box(&self, id: NodeId) -> Rect {
        let frame = self.frame(id);
        self.layer_rects(id, frame.x, frame.y)[0]
    }

    /// The box of what was written before `segment`, in window coordinates:
    /// the frame when the modifiers changed and no layout followed yet.
    pub(crate) fn segment_area(&self, id: NodeId, segment: SegmentId) -> Rect {
        let frame = self.frame(id);
        let node = self.node(id);
        if node.layer_boxes.len() != node.modifiers.len() + 1 {
            return frame;
        }
        self.layer_rects(id, frame.x, frame.y)[self.segment_start(id, segment)]
    }

    /// Where a `.clickable(..)` node takes taps and ripples, absolute: the
    /// box inside its outermost `Ripple` modifier, or its frame.
    pub(crate) fn press_area(&self, id: NodeId) -> Rect {
        let frame = self.frame(id);
        match self
            .node(id)
            .modifiers
            .iter()
            .rposition(|m| matches!(m, Modifier::Ripple(_)))
        {
            Some(i) => self.layer_rects(id, frame.x, frame.y)[i],
            None => frame,
        }
    }

    /// The deepest node under the point (logical pixels) for which `accept`
    /// returns true, searching children drawn last first.
    pub fn hit_test(
        &self,
        root: NodeId,
        x: f32,
        y: f32,
        accept: impl Fn(NodeId) -> bool,
    ) -> Option<NodeId> {
        let origin = self.frame(root);
        self.hit_node(root, origin.x, origin.y, x, y, &accept)
    }

    fn hit_node(
        &self,
        id: NodeId,
        nx: f32,
        ny: f32,
        x: f32,
        y: f32,
        accept: &dyn Fn(NodeId) -> bool,
    ) -> Option<NodeId> {
        let node = self.node(id);
        if node.hidden || node.inert {
            return None;
        }
        let frame = Rect::new(nx, ny, node.layout.size.width, node.layout.size.height);
        let (ox, oy) = self.child_origin(id);
        let (cx, cy) = (nx + ox, ny + oy);
        // Scrolled-away content cannot be hit outside the viewport.
        let inside = !matches!(node.kind, Kind::Scroll { .. }) || frame.contains(x, y);
        for &child in node.children.iter().rev().filter(|_| inside) {
            let (px, py) = self.placed(child);
            if let Some(hit) = self.hit_node(child, cx + px, cy + py, x, y, accept) {
                return Some(hit);
            }
        }
        // `offset` moves what is drawn without moving the frame: the moved
        // box takes touches too.
        // A node not laid out since its modifiers changed has no layer boxes.
        let moved = node.layer_boxes.len() == node.modifiers.len() + 1
            && self.layer_rects(id, nx, ny)[0].contains(x, y);
        ((frame.contains(x, y) || moved) && accept(id)).then_some(id)
    }
}

impl Tree {
    /// The scroll nodes under the point (logical pixels), innermost first.
    pub fn scrolls_at(&self, root: NodeId, x: f32, y: f32) -> Vec<NodeId> {
        let mut found = Vec::new();
        let origin = self.frame(root);
        self.collect_scrolls(root, origin.x, origin.y, x, y, &mut found);
        found.reverse();
        found
    }

    fn collect_scrolls(&self, id: NodeId, nx: f32, ny: f32, x: f32, y: f32, out: &mut Vec<NodeId>) {
        let node = self.node(id);
        let frame = Rect::new(nx, ny, node.layout.size.width, node.layout.size.height);
        if node.hidden || node.inert || !frame.contains(x, y) {
            return;
        }
        if matches!(node.kind, Kind::Scroll { .. }) || self.scrolls_itself(id) {
            out.push(id);
        }
        let (ox, oy) = self.child_origin(id);
        // The topmost child under the point, as for taps.
        for &child in node.children.iter().rev() {
            let (px, py) = self.placed(child);
            let c = self.node(child);
            if c.hidden || c.inert {
                continue;
            }
            let child_frame = Rect::new(
                nx + ox + px,
                ny + oy + py,
                c.layout.size.width,
                c.layout.size.height,
            );
            if child_frame.contains(x, y) {
                self.collect_scrolls(child, child_frame.x, child_frame.y, x, y, out);
                return;
            }
        }
    }
}

/// A Material ripple: starts at 30% of the box's longer side around the
/// touch, grows to cover the box while its centre moves to the middle.
/// Material's overscroll: the content scaled along `axis` from the edge it
/// is pulled past (below zero: the start edge), so that the viewport's far
/// side moves by `amount`. Android warps the content instead (polish.md
/// §15).
fn stretch_layer(axis: Axis, viewport: Rect, amount: f32) -> DrawCmd {
    let length = match axis {
        Axis::Vertical => viewport.height,
        Axis::Horizontal => viewport.width,
    };
    let factor = 1.0 + amount.abs() / length.max(1.0);
    let start = amount < 0.0;
    let (scale, pivot) = match axis {
        Axis::Vertical => (
            (1.0, factor),
            (
                viewport.x,
                if start {
                    viewport.y
                } else {
                    viewport.y + viewport.height
                },
            ),
        ),
        Axis::Horizontal => (
            (factor, 1.0),
            (
                if start {
                    viewport.x
                } else {
                    viewport.x + viewport.width
                },
                viewport.y,
            ),
        ),
    };
    DrawCmd::PushLayer {
        opacity: 1.0,
        scale,
        rotation: 0.0,
        offset: (0.0, 0.0),
        pivot,
    }
}

fn paint_ink(
    ink: &Ink,
    bounds: Rect,
    corner: f32,
    node_origin: (f32, f32),
    color: Color,
    list: &mut DisplayList,
) {
    let (w, h) = (bounds.width, bounds.height);
    let start = w.max(h) * 0.3;
    let end = w.hypot(h) / 2.0 + RIPPLE_EXTRA_RADIUS;
    let radius = start + (end - start) * ink.grow;
    let (ox, oy) = (node_origin.0 + ink.origin.0, node_origin.1 + ink.origin.1);
    let (mx, my) = (bounds.x + w / 2.0, bounds.y + h / 2.0);
    let alpha = f32::from(color.a) * PRESSED_ALPHA * ink.alpha.clamp(0.0, 1.0);
    if alpha < 0.5 {
        return;
    }
    list.push(DrawCmd::PushClip {
        rect: bounds,
        radius: corner,
    });
    list.push(DrawCmd::FillCircle {
        x: ox + (mx - ox) * ink.travel,
        y: oy + (my - oy) * ink.travel,
        radius,
        color: Color {
            a: alpha.round() as u8,
            ..color
        },
    });
    list.push(DrawCmd::PopClip);
}

/// Shadows under the rounded `rect`, skipping any that would not show.
fn push_shadows(shadows: &[Shadow], rect: Rect, radius: f32, list: &mut DisplayList) {
    for s in shadows.iter().filter(|s| s.color.a > 0) {
        list.push(DrawCmd::Shadow {
            rect,
            radius,
            offset: s.offset,
            blur: s.blur,
            spread: s.spread,
            color: s.color,
        });
    }
}

/// An unbounded ripple: a disc from the centre of `bounds`, growing to
/// just past its longer side, not clipped (icon buttons).
fn paint_round_ink(ink: &Ink, bounds: Rect, list: &mut DisplayList) {
    let end = bounds.width.max(bounds.height) / 2.0 + RIPPLE_EXTRA_RADIUS;
    let radius = end * (0.3 + 0.7 * ink.grow);
    let alpha = f32::from(ink.color.a) * PRESSED_ALPHA * ink.alpha.clamp(0.0, 1.0);
    if alpha < 0.5 {
        return;
    }
    list.push(DrawCmd::FillCircle {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
        radius,
        color: Color {
            a: alpha.round() as u8,
            ..ink.color
        },
    });
}

/// The largest rectangle with the aspect ratio `w : h` inside `area`, centred.
fn fit(area: Rect, w: f32, h: f32) -> Rect {
    let scale = (area.width / w).min(area.height / h);
    let (fw, fh) = (w * scale, h * scale);
    Rect::new(
        area.x + (area.width - fw) / 2.0,
        area.y + (area.height - fh) / 2.0,
        fw,
        fh,
    )
}
