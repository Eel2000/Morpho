//! The text magnifier (text-ime.md §10): a loupe above the finger that
//! shows the text under it enlarged, while a selection handle is dragged
//! and, on iOS, while a long press moves the caret.

use super::select::FieldTouch;
use super::{App, TextGestures};
use crate::{DisplayList, DrawCmd, Rect};

/// The loupe's size, zoom and place for one platform, logical pixels.
struct Loupe {
    width: f32,
    height: f32,
    radius: f32,
    zoom: f32,
    /// How far the loupe's centre sits above the centre of the row it shows.
    lift: f32,
}

/// Android's text magnifier: 100 x 48 dp at 1.25x, its centre 42 dp above
/// the line (`Magnifier.Builder` defaults), with Material's round corners.
const ANDROID: Loupe = Loupe {
    width: 100.0,
    height: 48.0,
    radius: 24.0,
    zoom: 1.25,
    lift: 42.0,
};

/// A capsule like UIKit's text loupe, lifted clear of the start handle's
/// knob.
const IOS: Loupe = Loupe {
    width: 112.0,
    height: 44.0,
    radius: 22.0,
    zoom: 1.5,
    lift: 46.0,
};

impl App {
    /// Where the magnifier is: the part of the window it copies and where
    /// it draws that copy, enlarged. `None` while no gesture shows it.
    pub(super) fn magnifier(&self) -> Option<(Rect, Rect, f32)> {
        let (node, at) = match &self.ime.touch {
            Some(FieldTouch::Handle { at, .. }) => (self.ime.focus.as_ref()?.node.get(), *at),
            Some(FieldTouch::LongPress { node, at, .. })
                if self.ime.gestures == TextGestures::Ios =>
            {
                (*node, *at)
            }
            _ => return None,
        };
        let field = self.cx.fields.get(&node)?;
        if !self.cx.tree.contains(node) {
            return None;
        }
        let loupe = match self.ime.gestures {
            TextGestures::Android => &ANDROID,
            TextGestures::Ios => &IOS,
        };
        let content = self.cx.tree.content_box(node);
        // The row of text under the finger, whatever its height on the row.
        let pos = self.text_position(field, at.0, at.1);
        let caret = field.caret_rect(content, pos);
        let row_center = content.y + caret.y + caret.height / 2.0;
        // Along the row with the finger, never past the field's text.
        let x = at.0.clamp(content.x, content.x + content.width);
        let (w, h) = (loupe.width / loupe.zoom, loupe.height / loupe.zoom);
        let source = Rect::new(x - w / 2.0, row_center - h / 2.0, w, h);
        let max_x = (self.size.width - loupe.width).max(0.0);
        // Above the row; below it when the status bar or the window's top
        // is in the way, never over the row it shows.
        let above = row_center - loupe.lift - loupe.height / 2.0;
        let y = if above >= self.safe_area.top {
            above
        } else {
            row_center + loupe.lift - loupe.height / 2.0
        };
        let dest = Rect::new(
            (x - loupe.width / 2.0).clamp(0.0, max_x),
            y,
            loupe.width,
            loupe.height,
        );
        Some((source, dest, loupe.radius))
    }

    /// Draws the magnifier over what is painted so far: the tree, not the
    /// handles or the menu, which come after it.
    pub(super) fn paint_magnifier(&self, list: &mut DisplayList) {
        if let Some((source, dest, radius)) = self.magnifier() {
            list.push(DrawCmd::Magnifier {
                source,
                dest,
                radius,
            });
        }
    }
}
