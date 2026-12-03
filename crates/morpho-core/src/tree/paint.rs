//! Paint pass: turns a laid-out tree into a display list.

use super::{Content, NodeId, Tree};
use crate::layout::Modifier;
use crate::{DisplayList, DrawCmd, Rect};

impl Tree {
    /// Appends draw commands for `root` and its subtree, in logical pixels.
    /// Run [`Tree::layout`] first.
    pub fn paint(&self, root: NodeId, list: &mut DisplayList) {
        let origin = self.frame(root);
        self.paint_node(root, origin.x, origin.y, list);
    }

    fn paint_node(&self, id: NodeId, x: f32, y: f32, list: &mut DisplayList) {
        let node = self.node(id);
        let size = node.layout.size;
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

        // Children are positioned inside the content origin.
        let (cx, cy) = (
            x + node.layout.content_offset.0,
            y + node.layout.content_offset.1,
        );
        for &child in &node.children {
            let (px, py) = self.node(child).layout.position;
            self.paint_node(child, cx + px, cy + py, list);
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
        let (cx, cy) = (
            nx + node.layout.content_offset.0,
            ny + node.layout.content_offset.1,
        );
        for &child in node.children.iter().rev() {
            let (px, py) = self.node(child).layout.position;
            if let Some(hit) = self.hit_node(child, cx + px, cy + py, x, y, accept) {
                return Some(hit);
            }
        }
        (frame.contains(x, y) && accept(id)).then_some(id)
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
