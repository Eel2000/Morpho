//! Skia backend: measures text for layout and replays a core `DisplayList`
//! onto a Skia surface.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use morpho_core::image::ImageData;
use morpho_core::text::{TextAlign, TextStyle, TextSystem};
use morpho_core::{Color, DisplayList, DrawCmd, Rect, Size};
use skia_safe::textlayout::{
    FontCollection, Paragraph, ParagraphBuilder, ParagraphStyle, TextAlign as SkTextAlign,
    TextStyle as SkTextStyle,
};
use skia_safe::{
    surfaces, AlphaType, Canvas, Color as SkColor, ColorType, CubicResampler, Data, FontMgr,
    FontStyle, Image as SkImage, ImageInfo, Paint, PaintStyle, RRect, Rect as SkRect,
    SamplingOptions,
};

fn sk_color(c: Color) -> SkColor {
    SkColor::from_argb(c.a, c.r, c.g, c.b)
}

fn sk_rect(r: Rect) -> SkRect {
    SkRect::from_xywh(r.x, r.y, r.width, r.height)
}

/// Font families tried in order; missing ones are skipped and Skia falls
/// back to the platform default (and to emoji fonts for emoji).
const FAMILIES: [&str; 5] = [
    "Roboto",
    "Segoe UI",
    "SF Pro Text",
    "Helvetica Neue",
    "sans-serif",
];

/// Text measurement and shaping with Skia's paragraph layout (SkParagraph).
pub struct SkiaText {
    fonts: FontCollection,
}

impl Default for SkiaText {
    fn default() -> Self {
        Self::new()
    }
}

impl SkiaText {
    pub fn new() -> Self {
        let mut fonts = FontCollection::new();
        fonts.set_default_font_manager(FontMgr::new(), None);
        Self { fonts }
    }

    fn paragraph(&self, text: &str, style: &TextStyle, width: f32) -> Paragraph {
        let mut sk_style = SkTextStyle::new();
        sk_style.set_font_size(style.size);
        sk_style.set_color(sk_color(style.color));
        sk_style.set_font_families(&FAMILIES);
        if style.bold {
            sk_style.set_font_style(FontStyle::bold());
        }
        let mut paragraph_style = ParagraphStyle::new();
        paragraph_style.set_text_align(match style.align {
            TextAlign::Start => SkTextAlign::Start,
            TextAlign::Center => SkTextAlign::Center,
            TextAlign::End => SkTextAlign::End,
        });
        let mut builder = ParagraphBuilder::new(&paragraph_style, self.fonts.clone());
        builder.push_style(&sk_style);
        builder.add_text(text);
        let mut paragraph = builder.build();
        // Skia needs a finite width; this is wide enough for "no wrapping".
        paragraph.layout(if width.is_finite() { width } else { 1.0e6 });
        paragraph
    }
}

impl TextSystem for SkiaText {
    fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> Size {
        let paragraph = self.paragraph(text, style, max_width);
        Size::new(paragraph.longest_line().ceil(), paragraph.height().ceil())
    }
}

/// Draws display lists. Share its [`SkiaText`] with the app so layout and
/// drawing measure text the same way.
pub struct Renderer {
    text: Rc<SkiaText>,
    /// Decoded images by [`ImageData::key`]. The `ImageData` is kept so its
    /// key stays unique while cached.
    images: RefCell<HashMap<usize, (ImageData, Option<SkImage>)>>,
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    pub fn new() -> Self {
        Self {
            text: Rc::new(SkiaText::new()),
            images: RefCell::new(HashMap::new()),
        }
    }

    /// The text system to give to `morpho_core::app::App`.
    pub fn text(&self) -> Rc<SkiaText> {
        self.text.clone()
    }

    /// The decoded image, decoding it the first time. `None` if Skia cannot
    /// decode the bytes (nothing is drawn then).
    fn decoded(&self, image: &ImageData) -> Option<SkImage> {
        let mut images = self.images.borrow_mut();
        let entry = images.entry(image.key()).or_insert_with(|| {
            let decoded = SkImage::from_encoded(Data::new_copy(image.bytes()));
            (image.clone(), decoded)
        });
        entry.1.clone()
    }

    /// Draw a display list (logical pixels) onto any Skia canvas.
    pub fn replay(&self, list: &DisplayList, canvas: &Canvas) {
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        for cmd in list.commands() {
            paint.set_style(PaintStyle::Fill);
            match cmd {
                DrawCmd::Clear(c) => {
                    canvas.clear(sk_color(*c));
                }
                DrawCmd::FillRect { rect, color } => {
                    paint.set_color(sk_color(*color));
                    canvas.draw_rect(sk_rect(*rect), &paint);
                }
                DrawCmd::FillRoundRect {
                    rect,
                    radius,
                    color,
                } => {
                    paint.set_color(sk_color(*color));
                    canvas.draw_round_rect(sk_rect(*rect), *radius, *radius, &paint);
                }
                DrawCmd::StrokeRoundRect {
                    rect,
                    radius,
                    width,
                    color,
                } => {
                    // Centre the stroke half a width inside, so it stays within `rect`.
                    let inner = rect.inset(width / 2.0);
                    let r = (radius - width / 2.0).max(0.0);
                    paint.set_style(PaintStyle::Stroke);
                    paint.set_stroke_width(*width);
                    paint.set_color(sk_color(*color));
                    canvas.draw_rrect(RRect::new_rect_xy(sk_rect(inner), r, r), &paint);
                }
                DrawCmd::Text { text, rect, style } => {
                    // Lay out slightly wider than measured so rounding never wraps a line.
                    let paragraph = self.text.paragraph(text, style, rect.width + 1.0);
                    paragraph.paint(canvas, (rect.x, rect.y));
                }
                DrawCmd::Image { image, rect } => {
                    if let Some(decoded) = self.decoded(image) {
                        // Images are usually larger than drawn: smooth downscaling.
                        let sampling = SamplingOptions::from(CubicResampler::mitchell());
                        canvas.draw_image_rect_with_sampling_options(
                            &decoded,
                            None,
                            sk_rect(*rect),
                            sampling,
                            &paint,
                        );
                    }
                }
                DrawCmd::PushClip { rect } => {
                    canvas.save();
                    canvas.clip_rect(sk_rect(*rect), None, Some(true));
                }
                DrawCmd::PopClip => {
                    canvas.restore();
                }
            }
        }
    }

    /// Render to a CPU raster surface of `width` x `height` device pixels,
    /// `scale` device pixels per logical pixel, and return tightly packed
    /// BGRA8 pixels (premultiplied alpha), `width * height * 4` bytes.
    pub fn render_bgra(
        &self,
        list: &DisplayList,
        width: i32,
        height: i32,
        scale: f32,
    ) -> Option<Vec<u8>> {
        let info = ImageInfo::new(
            (width, height),
            ColorType::BGRA8888,
            AlphaType::Premul,
            None,
        );
        let mut surface = surfaces::raster(&info, None, None)?;
        let canvas = surface.canvas();
        canvas.scale((scale, scale));
        self.replay(list, canvas);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        if surface.read_pixels(&info, &mut pixels, (width * 4) as usize, (0, 0)) {
            Some(pixels)
        } else {
            None
        }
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
        let buf = Renderer::new()
            .render_bgra(&list, 64, 64, 1.0)
            .expect("render");
        assert_eq!(pixel(&buf, 64, 30, 30), [0xF2, 0x3F, 0x7B, 0xFF]); // inside: violet
        assert_eq!(pixel(&buf, 64, 2, 2), [0xFF, 0xFF, 0xFF, 0xFF]); // outside: white
    }

    #[test]
    fn scale_maps_logical_to_device_pixels() {
        let mut list = DisplayList::new();
        list.push(DrawCmd::Clear(Color::WHITE))
            .push(DrawCmd::FillRect {
                rect: Rect::new(0.0, 0.0, 10.0, 10.0),
                color: Color::VIOLET,
            });
        let buf = Renderer::new()
            .render_bgra(&list, 64, 64, 3.0)
            .expect("render");
        assert_eq!(pixel(&buf, 64, 25, 25), [0xF2, 0x3F, 0x7B, 0xFF]); // 10 logical = 30 device
        assert_eq!(pixel(&buf, 64, 35, 35), [0xFF, 0xFF, 0xFF, 0xFF]);
    }

    #[test]
    fn text_is_measured_and_drawn() {
        let renderer = Renderer::new();
        let style = TextStyle {
            size: 20.0,
            color: Color::BLACK,
            bold: false,
            align: TextAlign::Start,
        };
        let size = renderer.text().measure("Hello", &style, f32::INFINITY);
        assert!(
            size.width > 20.0 && size.height >= 20.0,
            "measured {size:?}"
        );
        let longer = renderer
            .text()
            .measure("Hello, world", &style, f32::INFINITY);
        assert!(longer.width > size.width);

        let mut list = DisplayList::new();
        list.push(DrawCmd::Clear(Color::WHITE)).push(DrawCmd::Text {
            text: "Hello".into(),
            rect: Rect::new(0.0, 0.0, size.width, size.height),
            style,
        });
        let (w, h) = (size.width as i32, size.height as i32);
        let buf = renderer.render_bgra(&list, w, h, 1.0).expect("render");
        let dark = buf.chunks(4).filter(|px| px[0] < 128).count();
        assert!(dark > 20, "some pixels are inked ({dark})");
    }
}
