//! Paint pass: turns a laid-out tree into a display list.

use super::{Content, Kind, NodeId, Tree};
use crate::layout::Modifier;
use crate::{DisplayList, DrawCmd, Rect};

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
        if clip.is_some_and(|c| !c.intersects(&Rect::new(x, y, size.width, size.height))) {
            return;
        }
        let layers = node.modifiers.len();

        // Box of every layer, from the outermost (the node's frame) inwards.
        let mut boxes = vec![Rect::default(); layers + 1];
        boxes[layers] = Rect::new(x, y, size.width, size.height);
        for k in (1..=layers).rev() {
            let (_, (dx, dy)) = node.layer_boxes[k];
            let (inner, _) = node.layer_boxes[k - 1];
            let outer = boxes[k];
            boxes[k - 1] = Rect::new(outer.x + dx, outer.y + dy, inner.width, inner.height);
        }

        let radius = node
            .modifiers
            .iter()
            .rev()
            .find_map(|m| match *m {
                Modifier::CornerRadius(r) => Some(r),
                _ => None,
            })
            .unwrap_or(0.0);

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
                Modifier::Border { width, color } => {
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

        let content_box = boxes[0];
        match &node.content {
            Some(Content::Text { text, style }) => {
                list.push(DrawCmd::Text {
                    text: text.clone(),
                    rect: content_box,
                    style: *style,
                });
            }
            Some(Content::Image(image)) => {
                list.push(DrawCmd::Image {
                    image: image.clone(),
                    rect: fit(content_box, image.width() as f32, image.height() as f32),
                });
            }
            None => {}
        }

        // A scroll viewport clips its content to its content box.
        let scrolls = matches!(node.kind, Kind::Scroll { .. });
        let clip = if scrolls {
            list.push(DrawCmd::PushClip { rect: content_box });
            Some(clip.map_or(content_box, |c| c.intersection(&content_box)))
        } else {
            clip
        };

        // Children are positioned inside the content origin.
        let (ox, oy) = self.child_origin(id);
        let (cx, cy) = (x + ox, y + oy);
        for &child in &node.children {
            let (px, py) = self.node(child).layout.position;
            self.paint_node(child, cx + px, cy + py, clip, list);
        }
        if scrolls {
            list.push(DrawCmd::PopClip);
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
        let frame = Rect::new(nx, ny, node.layout.size.width, node.layout.size.height);
        let (ox, oy) = self.child_origin(id);
        let (cx, cy) = (nx + ox, ny + oy);
        // Scrolled-away content cannot be hit outside the viewport.
        let inside = !matches!(node.kind, Kind::Scroll { .. }) || frame.contains(x, y);
        for &child in node.children.iter().rev().filter(|_| inside) {
            let (px, py) = self.node(child).layout.position;
            if let Some(hit) = self.hit_node(child, cx + px, cy + py, x, y, accept) {
                return Some(hit);
            }
        }
        (frame.contains(x, y) && accept(id)).then_some(id)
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
        if !frame.contains(x, y) {
            return;
        }
        if matches!(node.kind, Kind::Scroll { .. }) {
            out.push(id);
        }
        let (ox, oy) = self.child_origin(id);
        // The topmost child under the point, as for taps.
        for &child in node.children.iter().rev() {
            let (px, py) = self.node(child).layout.position;
            let c = self.node(child);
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
