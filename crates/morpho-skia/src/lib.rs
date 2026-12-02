//! Skia backend: replays a core `DisplayList` onto a Skia surface.

use morpho_core::{Color, DisplayList, DrawCmd, Rect};
use skia_safe::{
    surfaces, AlphaType, Canvas, Color as SkColor, ColorType, ImageInfo, Paint, PaintStyle,
    Rect as SkRect,
};

fn sk_color(c: Color) -> SkColor {
    SkColor::from_argb(c.a, c.r, c.g, c.b)
}

fn sk_rect(r: Rect) -> SkRect {
    SkRect::from_xywh(r.x, r.y, r.width, r.height)
}

/// Draw a display list onto any Skia canvas.
pub fn replay(list: &DisplayList, canvas: &Canvas) {
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    paint.set_style(PaintStyle::Fill);
    for cmd in list.commands() {
        match *cmd {
            DrawCmd::Clear(c) => {
                canvas.clear(sk_color(c));
            }
            DrawCmd::FillRect { rect, color } => {
                paint.set_color(sk_color(color));
                canvas.draw_rect(sk_rect(rect), &paint);
            }
            DrawCmd::FillRoundRect {
                rect,
                radius,
                color,
            } => {
                paint.set_color(sk_color(color));
                canvas.draw_round_rect(sk_rect(rect), radius, radius, &paint);
            }
        }
    }
}

/// Render to a CPU raster surface and return tightly packed BGRA8 pixels
/// (premultiplied alpha), `width * height * 4` bytes. Used for headless
/// snapshots and by the desktop preview window.
pub fn render_bgra(list: &DisplayList, width: i32, height: i32) -> Option<Vec<u8>> {
    let info = ImageInfo::new(
        (width, height),
        ColorType::BGRA8888,
        AlphaType::Premul,
        None,
    );
    let mut surface = surfaces::raster(&info, None, None)?;
    replay(list, surface.canvas());
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    if surface.read_pixels(&info, &mut pixels, (width * 4) as usize, (0, 0)) {
        Some(pixels)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(buf: &[u8], w: i32, x: i32, y: i32) -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]] // B, G, R, A
    }

    #[test]
    fn coloured_rectangle_renders() {
        let mut list = DisplayList::new();
        list.push(DrawCmd::Clear(Color::WHITE))
            .push(DrawCmd::FillRect {
                rect: Rect::new(10.0, 10.0, 40.0, 40.0),
                color: Color::VIOLET,
            });
        let buf = render_bgra(&list, 64, 64).expect("render");
        assert_eq!(pixel(&buf, 64, 30, 30), [0xF2, 0x3F, 0x7B, 0xFF]); // inside: violet
        assert_eq!(pixel(&buf, 64, 2, 2), [0xFF, 0xFF, 0xFF, 0xFF]); // outside: white
    }
}
