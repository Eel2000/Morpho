//! The M0 demo scene: a rounded orange rectangle on white. Shared by every host
//! so that desktop, iOS and Android show the same picture.

use crate::{Color, DisplayList, DrawCmd, Rect};

/// The M0 picture, `width` by `height` logical pixels.
pub fn m0_scene(width: f32, height: f32) -> DisplayList {
    let mut list = DisplayList::new();
    list.push(DrawCmd::Clear(Color::WHITE))
        .push(DrawCmd::FillRoundRect {
            rect: Rect::new(width * 0.2, height * 0.3, width * 0.6, height * 0.4),
            radius: 24.0,
            color: Color::ORANGE,
        });
    list
}
