//! Skia backend: measures text for layout and replays a core `DisplayList`
//! onto a Skia surface.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use morpho_core::image::ImageData;
use morpho_core::text::{TextAlign, TextStyle, TextSystem};
use morpho_core::{Color, DisplayList, DrawCmd, Rect, Size};
use skia_safe::font_style::{Slant, Weight, Width};
use skia_safe::textlayout::{
    FontCollection, Paragraph, ParagraphBuilder, ParagraphStyle, RectHeightStyle, RectWidthStyle,
    TextAlign as SkTextAlign, TextStyle as SkTextStyle, TypefaceFontProvider,
};
use skia_safe::{
    surfaces, AlphaType, BlurStyle, Canvas, Color as SkColor, ColorType, CubicResampler, Data,
    FilterMode, FontMgr, FontStyle, IRect, Image as SkImage, ImageInfo, MaskFilter, MipmapMode,
    Paint, PaintStyle, PathBuilder, RRect, Rect as SkRect, SamplingOptions,
};

fn sk_color(c: Color) -> SkColor {
    SkColor::from_argb(c.a, c.r, c.g, c.b)
}

fn sk_rect(r: Rect) -> SkRect {
    SkRect::from_xywh(r.x, r.y, r.width, r.height)
}

/// Draws the pixels already on `canvas` inside `source` (logical pixels)
/// enlarged into a rounded `dest`, over a soft shadow, with a hairline edge.
fn magnify(canvas: &Canvas, source: Rect, dest: Rect, radius: f32) {
    // The copy comes first, before the shadow can land in it.
    let (device, _) = canvas.local_to_device_as_3x3().map_rect(sk_rect(source));
    let bounds = canvas.image_info().bounds();
    let outer = IRect::from_ltrb(
        device.left.floor() as i32,
        device.top.floor() as i32,
        device.right.ceil() as i32,
        device.bottom.ceil() as i32,
    );
    let Some(area) = IRect::intersect(&outer, &bounds) else {
        return;
    };
    let info = canvas.image_info().with_dimensions(area.size());
    let row_bytes = info.min_row_bytes();
    let mut pixels = vec![0u8; row_bytes * area.height() as usize];
    if !canvas.read_pixels(&info, &mut pixels, row_bytes, (area.left, area.top)) {
        return;
    }
    let Some(copy) = skia_safe::images::raster_from_data(&info, Data::new_copy(&pixels), row_bytes)
    else {
        return;
    };
    let rrect = RRect::new_rect_xy(sk_rect(dest), radius, radius);
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    // Shadow: about 4 dp of elevation, falling slightly down.
    paint.set_color(SkColor::from_argb(0x50, 0, 0, 0));
    paint.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, 3.0, false));
    canvas.save();
    canvas.translate((0.0, 2.0));
    canvas.draw_rrect(rrect, &paint);
    canvas.restore();
    paint.set_mask_filter(None);
    // The copy, mapped back from the device pixels it was read from, so
    // the part clipped off at the window's edge stays where it was.
    let inverse = canvas.local_to_device_as_3x3().invert().unwrap_or_default();
    let (read, _) = inverse.map_rect(SkRect::from(area));
    let zoom_x = dest.width / source.width.max(1e-3);
    let zoom_y = dest.height / source.height.max(1e-3);
    let target = SkRect::from_xywh(
        dest.x + (read.left - source.x) * zoom_x,
        dest.y + (read.top - source.y) * zoom_y,
        read.width() * zoom_x,
        read.height() * zoom_y,
    );
    canvas.save();
    canvas.clip_rrect(rrect, None, Some(true));
    // White under the copy, for any part outside the window.
    paint.set_color(SkColor::WHITE);
    canvas.draw_rrect(rrect, &paint);
    let sampling = SamplingOptions::new(FilterMode::Linear, MipmapMode::None);
    canvas.draw_image_rect_with_sampling_options(&copy, None, target, sampling, &paint);
    canvas.restore();
    paint.set_style(PaintStyle::Stroke);
    paint.set_stroke_width(1.0);
    paint.set_color(SkColor::from_argb(0x1f, 0, 0, 0));
    canvas.draw_rrect(rrect, &paint);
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

/// Byte order of a buffer to render into (see [`Renderer::render_into`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    /// Blue, green, red, alpha: Windows and softbuffer.
    Bgra8,
    /// Red, green, blue, alpha: Android windows.
    Rgba8,
}

/// Shaped paragraphs kept at most; the cache is emptied when it fills up.
const PARAGRAPH_CACHE: usize = 1024;

/// What a shaped paragraph depends on: text, style and layout width.
#[derive(Clone, PartialEq, Eq, Hash)]
struct ParagraphKey {
    text: String,
    size: u32,
    color: [u8; 4],
    weight: u16,
    italic: bool,
    family: Option<u16>,
    align: u8,
    max_lines: u16,
    width: u32,
}

impl ParagraphKey {
    fn new(text: &str, style: &TextStyle, width: f32) -> Self {
        let c = style.color;
        Self {
            text: text.to_owned(),
            size: style.size.to_bits(),
            color: [c.r, c.g, c.b, c.a],
            weight: style.font_weight(),
            italic: style.italic,
            family: style
                .family
                .or_else(morpho_core::font::default_family)
                .map(|f| f.0),
            align: style.align as u8,
            max_lines: style.max_lines,
            width: width.to_bits(),
        }
    }
}

/// Text measurement and shaping with Skia's paragraph layout (SkParagraph).
///
/// Shaped paragraphs are cached by text, style and width: layout measures a
/// text once, and every frame draws the same paragraph again instead of
/// shaping it anew.
pub struct SkiaText {
    fonts: RefCell<FontCollection>,
    cache: RefCell<HashMap<ParagraphKey, Rc<Paragraph>>>,
    /// `morpho_core::font::fonts_generation()` when the bundled fonts were
    /// last loaded.
    loaded: Cell<u64>,
}

impl std::fmt::Debug for SkiaText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SkiaText")
            .field("loaded", &self.loaded.get())
            .finish_non_exhaustive()
    }
}

impl Default for SkiaText {
    fn default() -> Self {
        Self::new()
    }
}

impl SkiaText {
    /// Text measured and drawn with the system's fonts.
    pub fn new() -> Self {
        let mut fonts = FontCollection::new();
        fonts.set_default_font_manager(FontMgr::new(), None);
        Self {
            fonts: RefCell::new(fonts),
            cache: RefCell::new(HashMap::new()),
            loaded: Cell::new(0),
        }
    }

    /// Loads the families the app bundled (`app(root).font(..)`) when they
    /// changed: in front of the system's fonts, which still supply what a
    /// bundled font lacks.
    fn load_fonts(&self) {
        let generation = morpho_core::font::fonts_generation();
        if self.loaded.get() == generation {
            return;
        }
        self.loaded.set(generation);
        let system = FontMgr::new();
        let mut provider = TypefaceFontProvider::new();
        for family in morpho_core::font::families() {
            for face in family.faces() {
                match system.new_from_data(Data::new_copy(face.data), None) {
                    Some(typeface) => {
                        provider.register_typeface(typeface, Some(family.name()));
                    }
                    None if cfg!(debug_assertions) => {
                        eprintln!("font: a file of {} could not be read", family.name())
                    }
                    None => {}
                }
            }
        }
        let mut fonts = self.fonts.borrow_mut();
        fonts.set_asset_font_manager(Some(provider.into()));
        fonts.clear_caches();
        self.cache.borrow_mut().clear();
    }

    /// The shaped paragraph, from the cache when it was shaped before.
    fn paragraph(&self, text: &str, style: &TextStyle, width: f32) -> Rc<Paragraph> {
        self.load_fonts();
        let key = ParagraphKey::new(text, style, width);
        if let Some(found) = self.cache.borrow().get(&key) {
            return found.clone();
        }
        let paragraph = Rc::new(self.shape(text, style, width));
        let mut cache = self.cache.borrow_mut();
        if cache.len() >= PARAGRAPH_CACHE {
            cache.clear();
        }
        cache.insert(key, paragraph.clone());
        paragraph
    }

    fn shape(&self, text: &str, style: &TextStyle, width: f32) -> Paragraph {
        let mut sk_style = SkTextStyle::new();
        sk_style.set_font_size(style.size);
        sk_style.set_color(sk_color(style.color));
        // The bundled family first, the system's after it for what it lacks.
        match style
            .family
            .or_else(morpho_core::font::default_family)
            .and_then(morpho_core::font::family_name)
        {
            Some(name) => {
                let mut families = vec![name.as_str()];
                families.extend(FAMILIES);
                sk_style.set_font_families(&families);
            }
            None => {
                sk_style.set_font_families(&FAMILIES);
            }
        }
        let slant = if style.italic {
            Slant::Italic
        } else {
            Slant::Upright
        };
        sk_style.set_font_style(FontStyle::new(
            Weight::from(style.font_weight() as i32),
            Width::NORMAL,
            slant,
        ));
        let mut paragraph_style = ParagraphStyle::new();
        paragraph_style.set_text_align(match style.align {
            TextAlign::Start => SkTextAlign::Start,
            TextAlign::Center => SkTextAlign::Center,
            TextAlign::End => SkTextAlign::End,
        });
        if style.max_lines > 0 {
            paragraph_style.set_max_lines(style.max_lines as usize);
            paragraph_style.set_ellipsis("\u{2026}");
        }
        let mut builder = ParagraphBuilder::new(&paragraph_style, self.fonts.borrow().clone());
        builder.push_style(&sk_style);
        builder.add_text(text);
        let mut paragraph = builder.build();
        // Skia needs a finite width; this is wide enough for "no wrapping".
        paragraph.layout(if width.is_finite() { width } else { 1.0e6 });
        paragraph
    }
}

/// A char and its length in UTF-16 units.
type Unit = Option<(char, usize)>;

/// The char starting at UTF-16 `offset`, and the one ending there.
fn chars_around(text: &str, offset: usize) -> (Unit, Unit) {
    let mut at = 0;
    let mut before = None;
    for c in text.chars() {
        if at == offset {
            return (Some((c, c.len_utf16())), before);
        }
        if at > offset {
            break;
        }
        at += c.len_utf16();
        before = Some((c, c.len_utf16()));
    }
    (None, if at == offset { before } else { None })
}

impl TextSystem for SkiaText {
    fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> Size {
        let paragraph = self.paragraph(text, style, max_width);
        Size::new(paragraph.longest_line().ceil(), paragraph.height().ceil())
    }

    fn hit_test(&self, text: &str, style: &TextStyle, max_width: f32, x: f32, y: f32) -> usize {
        let paragraph = self.paragraph(text, style, max_width);
        let found = paragraph.get_glyph_position_at_coordinate((x, y));
        let len = text.encode_utf16().count();
        (found.position.max(0) as usize).min(len)
    }

    fn caret_rect(&self, text: &str, style: &TextStyle, max_width: f32, offset: usize) -> Rect {
        let paragraph = self.paragraph(text, style, max_width);
        let rects = |range: std::ops::Range<usize>| {
            paragraph.get_rects_for_range(range, RectHeightStyle::Max, RectWidthStyle::Tight)
        };
        let (next, prev) = chars_around(text, offset);
        // Before the next character, or after the previous one, on its line.
        if let Some((_, n)) = next.filter(|(c, _)| *c != '\n') {
            if let Some(b) = rects(offset..offset + n).first() {
                return Rect::new(b.rect.left, b.rect.top, 0.0, b.rect.height());
            }
        }
        if let Some((_, n)) = prev.filter(|(c, _)| *c != '\n') {
            if let Some(b) = rects(offset - n..offset).last() {
                return Rect::new(b.rect.right, b.rect.top, 0.0, b.rect.height());
            }
        }
        // An empty line: the start of hard line number `line`.
        let line = text
            .encode_utf16()
            .take(offset)
            .filter(|&u| u == u16::from(b'\n'))
            .count();
        let metrics = paragraph.get_line_metrics();
        match metrics.get(line).or(metrics.last()) {
            Some(m) => {
                let top = (m.baseline - m.ascent) as f32;
                Rect::new(m.left as f32, top, 0.0, (m.ascent + m.descent) as f32)
            }
            None => Rect::new(0.0, 0.0, 0.0, paragraph.height()),
        }
    }

    fn selection_rects(
        &self,
        text: &str,
        style: &TextStyle,
        max_width: f32,
        range: std::ops::Range<usize>,
    ) -> Vec<Rect> {
        if range.is_empty() {
            return Vec::new();
        }
        let paragraph = self.paragraph(text, style, max_width);
        paragraph
            .get_rects_for_range(range, RectHeightStyle::Max, RectWidthStyle::Tight)
            .into_iter()
            .map(|b| Rect::new(b.rect.left, b.rect.top, b.rect.width(), b.rect.height()))
            .collect()
    }
}

/// Decoded image memory kept for images that are not drawn any more, in
/// bytes (4 per pixel). Images drawn in the current frame always stay.
const IMAGE_CACHE_BYTES: usize = 64 * 1024 * 1024;

/// A decoded image and when it was last drawn.
struct CachedImage {
    /// Kept so its key stays unique while cached.
    _data: ImageData,
    image: Option<SkImage>,
    /// Decoded size, 4 bytes per pixel.
    bytes: usize,
    /// The [`Renderer::frame`] it was last drawn in.
    used: u64,
}

/// Draws display lists. Share its [`SkiaText`] with the app so layout and
/// drawing measure text the same way.
pub struct Renderer {
    text: Rc<SkiaText>,
    /// Decoded images by [`ImageData::key`], least recently drawn dropped
    /// first once they take more than `image_budget` bytes.
    images: RefCell<HashMap<usize, CachedImage>>,
    image_bytes: Cell<usize>,
    image_budget: usize,
    /// Counts `replay` calls.
    frame: Cell<u64>,
}

impl std::fmt::Debug for Renderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Renderer")
            .field("frame", &self.frame.get())
            .field("image_bytes", &self.image_bytes.get())
            .field("image_budget", &self.image_budget)
            .finish_non_exhaustive()
    }
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    /// A renderer with no image decoded yet.
    pub fn new() -> Self {
        Self {
            text: Rc::new(SkiaText::new()),
            images: RefCell::new(HashMap::new()),
            image_bytes: Cell::new(0),
            image_budget: IMAGE_CACHE_BYTES,
            frame: Cell::new(0),
        }
    }

    /// The text system to give to `morpho_core::app::App`.
    pub fn text(&self) -> Rc<SkiaText> {
        self.text.clone()
    }

    /// The decoded image, decoding it the first time. `None` if Skia cannot
    /// decode the bytes (nothing is drawn then).
    fn decoded(&self, image: &ImageData) -> Option<SkImage> {
        let frame = self.frame.get();
        let mut images = self.images.borrow_mut();
        if let Some(entry) = images.get_mut(&image.key()) {
            entry.used = frame;
            return entry.image.clone();
        }
        let bytes = image.width() as usize * image.height() as usize * 4;
        let decoded = SkImage::from_encoded(Data::new_copy(image.bytes()));
        images.insert(
            image.key(),
            CachedImage {
                _data: image.clone(),
                image: decoded.clone(),
                bytes,
                used: frame,
            },
        );
        self.image_bytes.set(self.image_bytes.get() + bytes);
        decoded
    }

    /// Drops the images drawn longest ago until the cache fits its budget.
    /// Images drawn in this frame stay.
    fn trim_images(&self) {
        if self.image_bytes.get() <= self.image_budget {
            return;
        }
        let frame = self.frame.get();
        let mut images = self.images.borrow_mut();
        let mut old: Vec<(u64, usize)> = images
            .iter()
            .filter(|(_, e)| e.used < frame)
            .map(|(&k, e)| (e.used, k))
            .collect();
        old.sort_unstable();
        for (_, key) in old {
            if self.image_bytes.get() <= self.image_budget {
                break;
            }
            if let Some(entry) = images.remove(&key) {
                self.image_bytes.set(self.image_bytes.get() - entry.bytes);
            }
        }
    }

    /// Draw a display list (logical pixels) onto any Skia canvas.
    pub fn replay(&self, list: &DisplayList, canvas: &Canvas) {
        self.frame.set(self.frame.get() + 1);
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
                DrawCmd::Shadow {
                    rect,
                    radius,
                    offset,
                    blur,
                    spread,
                    color,
                } => {
                    let mut shadow = Paint::default();
                    shadow.set_anti_alias(true);
                    shadow.set_color(sk_color(*color));
                    // CSS blur radius = 2 sigma.
                    if *blur > 0.0 {
                        shadow.set_mask_filter(MaskFilter::blur(
                            BlurStyle::Normal,
                            *blur / 2.0,
                            false,
                        ));
                    }
                    let r = sk_rect(Rect::new(
                        rect.x - spread + offset.0,
                        rect.y - spread + offset.1,
                        rect.width + 2.0 * spread,
                        rect.height + 2.0 * spread,
                    ));
                    let corner = (radius + spread).max(0.0);
                    canvas.draw_round_rect(r, corner, corner, &shadow);
                }
                DrawCmd::FillPath {
                    svg,
                    x,
                    y,
                    scale,
                    color,
                } => {
                    if let Some(path) = skia_safe::Path::from_svg(svg.as_ref()) {
                        let mut fill = Paint::default();
                        fill.set_anti_alias(true);
                        fill.set_style(PaintStyle::Fill);
                        fill.set_color(sk_color(*color));
                        canvas.save();
                        canvas.translate((*x, *y));
                        canvas.scale((*scale, *scale));
                        canvas.draw_path(&path, &fill);
                        canvas.restore();
                    }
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
                DrawCmd::StrokePath {
                    paths,
                    width,
                    color,
                    round,
                } => {
                    let mut builder = PathBuilder::new();
                    for points in paths {
                        if let Some((first, rest)) = points.split_first() {
                            builder.move_to(*first);
                            for &p in rest {
                                builder.line_to(p);
                            }
                        }
                    }
                    let (cap, join) = if *round {
                        (skia_safe::paint::Cap::Round, skia_safe::paint::Join::Round)
                    } else {
                        (skia_safe::paint::Cap::Butt, skia_safe::paint::Join::Miter)
                    };
                    paint.set_style(PaintStyle::Stroke);
                    paint.set_stroke_width(*width);
                    paint.set_stroke_cap(cap);
                    paint.set_stroke_join(join);
                    paint.set_color(sk_color(*color));
                    canvas.draw_path(&builder.detach(), &paint);
                }
                DrawCmd::FillCircle {
                    x,
                    y,
                    radius,
                    color,
                } => {
                    paint.set_color(sk_color(*color));
                    canvas.draw_circle((*x, *y), *radius, &paint);
                }
                DrawCmd::PushClip { rect, radius } => {
                    canvas.save();
                    if *radius > 0.0 {
                        let rrect = RRect::new_rect_xy(sk_rect(*rect), *radius, *radius);
                        canvas.clip_rrect(rrect, None, Some(true));
                    } else {
                        canvas.clip_rect(sk_rect(*rect), None, Some(true));
                    }
                }
                DrawCmd::PopClip | DrawCmd::PopLayer => {
                    canvas.restore();
                }
                DrawCmd::PushLayer {
                    opacity,
                    scale,
                    rotation,
                    offset,
                    pivot,
                } => {
                    let opacity = opacity.clamp(0.0, 1.0);
                    if opacity < 1.0 {
                        canvas.save_layer_alpha_f(None, opacity);
                    } else {
                        canvas.save();
                    }
                    if *offset != (0.0, 0.0) {
                        canvas.translate(*offset);
                    }
                    if *scale != (1.0, 1.0) || *rotation != 0.0 {
                        canvas.translate(*pivot);
                        if *rotation != 0.0 {
                            canvas.rotate(*rotation, None);
                        }
                        if *scale != (1.0, 1.0) {
                            canvas.scale(*scale);
                        }
                        canvas.translate((-pivot.0, -pivot.1));
                    }
                }
                DrawCmd::Magnifier {
                    source,
                    dest,
                    radius,
                } => magnify(canvas, *source, *dest, *radius),
            }
        }
        self.trim_images();
    }

    /// Renders into `pixels`, a `width` x `height` buffer of device pixels
    /// in `format` (premultiplied alpha) whose rows are `row_bytes` apart,
    /// `scale` device pixels per logical pixel. Nothing is allocated, so
    /// hosts keep one buffer (or the window's) and draw every frame into it.
    /// Returns false if the buffer is too small for the size.
    #[allow(clippy::too_many_arguments)]
    pub fn render_into(
        &self,
        list: &DisplayList,
        width: i32,
        height: i32,
        scale: f32,
        format: PixelFormat,
        pixels: &mut [u8],
        row_bytes: usize,
    ) -> bool {
        let color_type = match format {
            PixelFormat::Bgra8 => ColorType::BGRA8888,
            PixelFormat::Rgba8 => ColorType::RGBA8888,
        };
        let info = ImageInfo::new((width, height), color_type, AlphaType::Premul, None);
        let Some(mut surface) = surfaces::wrap_pixels(&info, pixels, row_bytes, None) else {
            return false;
        };
        let canvas = surface.canvas();
        canvas.scale((scale, scale));
        self.replay(list, canvas);
        true
    }

    /// Render to a new buffer of `width` x `height` device pixels, `scale`
    /// device pixels per logical pixel, and return tightly packed BGRA8
    /// pixels (premultiplied alpha), `width * height * 4` bytes. Allocates
    /// every call: hosts drawing every frame use [`Renderer::render_into`].
    pub fn render_bgra(
        &self,
        list: &DisplayList,
        width: i32,
        height: i32,
        scale: f32,
    ) -> Option<Vec<u8>> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let row_bytes = (width * 4) as usize;
        self.render_into(
            list,
            width,
            height,
            scale,
            PixelFormat::Bgra8,
            &mut pixels,
            row_bytes,
        )
        .then_some(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_not_drawn_any_more_leave_the_cache_past_its_budget() {
        const PNG: &[u8] = include_bytes!("test-red-16.png"); // 16 x 16: 1 KiB decoded
        let mut renderer = Renderer::new();
        renderer.image_budget = 2048; // two images
        let images: Vec<_> = (0..4).map(|_| ImageData::png(PNG).unwrap()).collect();
        let draw = |which: &[usize]| {
            let mut list = DisplayList::new();
            for &i in which {
                list.push(DrawCmd::Image {
                    image: images[i].clone(),
                    rect: Rect::new(0.0, 0.0, 16.0, 16.0),
                });
            }
            renderer.render_bgra(&list, 16, 16, 1.0).expect("render");
        };
        // Drawn in one frame, all three stay, over the budget.
        draw(&[0, 1, 2]);
        assert_eq!(renderer.images.borrow().len(), 3);
        // Next frame: 0 and 3. The two drawn longest ago go first.
        draw(&[0, 3]);
        let mut kept: Vec<usize> = renderer.images.borrow().keys().copied().collect();
        kept.sort_unstable();
        let mut wanted = vec![images[0].key(), images[3].key()];
        wanted.sort_unstable();
        assert_eq!(kept, wanted);
        assert_eq!(renderer.image_bytes.get(), 2048);
    }

    fn pixel(buf: &[u8], w: i32, x: i32, y: i32) -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]] // B, G, R, A
    }

    #[test]
    fn a_shadow_falls_soft_under_its_shape() {
        // A 20 x 10 black shadow, 4 down and blurred over 4, on white.
        let mut list = DisplayList::new();
        list.push(DrawCmd::Clear(Color::WHITE))
            .push(DrawCmd::Shadow {
                rect: Rect::new(10.0, 10.0, 20.0, 10.0),
                radius: 2.0,
                offset: (0.0, 4.0),
                blur: 4.0,
                spread: 0.0,
                color: Color::BLACK,
            });
        let buf = Renderer::new()
            .render_bgra(&list, 40, 40, 1.0)
            .expect("render");
        let [b, ..] = pixel(&buf, 40, 20, 18);
        assert!(b < 40, "dark under the middle: {b}");
        let [b, ..] = pixel(&buf, 40, 20, 25);
        assert!(b > 40 && b < 250, "fading past the edge: {b}");
        assert_eq!(pixel(&buf, 40, 20, 36)[0], 255, "white further away");
        assert_eq!(pixel(&buf, 40, 20, 3)[0], 255, "nothing above");
    }

    #[test]
    fn the_magnifier_draws_an_enlarged_copy_of_what_is_drawn() {
        // Logical: a red square at the left, magnified 2x into (20, 0)-(40, 20).
        let mut list = DisplayList::new();
        list.push(DrawCmd::Clear(Color::WHITE))
            .push(DrawCmd::FillRect {
                rect: Rect::new(0.0, 0.0, 5.0, 10.0),
                color: Color::rgb(255, 0, 0),
            })
            .push(DrawCmd::Magnifier {
                source: Rect::new(0.0, 0.0, 10.0, 10.0),
                dest: Rect::new(20.0, 0.0, 20.0, 20.0),
                radius: 0.0,
            })
            // Drawn after: not in the copy.
            .push(DrawCmd::FillRect {
                rect: Rect::new(5.0, 0.0, 5.0, 10.0),
                color: Color::rgb(0, 0, 255),
            });
        // At 2 device pixels per logical pixel.
        let buf = Renderer::new()
            .render_bgra(&list, 100, 60, 2.0)
            .expect("render");
        let red = [0, 0, 255, 255];
        let white = [255, 255, 255, 255];
        // The copy's left half (logical x 20..30) is red, its right half white.
        assert_eq!(pixel(&buf, 100, 50, 20), red);
        assert_eq!(pixel(&buf, 100, 70, 20), white);
        // The source itself is untouched: still red, then the later blue.
        assert_eq!(pixel(&buf, 100, 4, 4), red);
        assert_eq!(pixel(&buf, 100, 14, 4), [255, 0, 0, 255]);
    }

    #[test]
    fn the_magnifier_keeps_the_window_edge_in_place() {
        // The source hangs off the left edge: that part of the loupe is
        // white, and the red stays at its own place in the copy.
        let mut list = DisplayList::new();
        list.push(DrawCmd::Clear(Color::WHITE))
            .push(DrawCmd::FillRect {
                rect: Rect::new(0.0, 0.0, 5.0, 10.0),
                color: Color::rgb(255, 0, 0),
            })
            .push(DrawCmd::Magnifier {
                source: Rect::new(-5.0, 0.0, 10.0, 10.0),
                dest: Rect::new(20.0, 0.0, 20.0, 20.0),
                radius: 0.0,
            });
        let buf = Renderer::new()
            .render_bgra(&list, 50, 30, 1.0)
            .expect("render");
        assert_eq!(
            pixel(&buf, 50, 25, 10),
            [255, 255, 255, 255],
            "off-window part"
        );
        assert_eq!(pixel(&buf, 50, 35, 10), [0, 0, 255, 255], "the red, 2x");
    }

    #[test]
    fn a_layer_group_is_scaled_round_its_pivot_and_faded() {
        // A red square over the whole 40x40 window, drawn at half size round
        // the centre and half opacity over white; then a later blue pixel,
        // outside the group, at full strength.
        let mut list = DisplayList::new();
        list.push(DrawCmd::Clear(Color::WHITE))
            .push(DrawCmd::PushLayer {
                opacity: 0.5,
                scale: (0.5, 0.5),
                rotation: 0.0,
                offset: (0.0, 0.0),
                pivot: (20.0, 20.0),
            })
            .push(DrawCmd::FillRect {
                rect: Rect::new(0.0, 0.0, 40.0, 40.0),
                color: Color::rgb(255, 0, 0),
            })
            .push(DrawCmd::PopLayer)
            .push(DrawCmd::FillRect {
                rect: Rect::new(0.0, 0.0, 1.0, 1.0),
                color: Color::rgb(0, 0, 255),
            });
        let buf = Renderer::new()
            .render_bgra(&list, 40, 40, 1.0)
            .expect("render");
        let [b, g, r, _] = pixel(&buf, 40, 20, 20);
        assert_eq!((b, r), (g, 255), "pink in the middle: {b} {g} {r}");
        assert!((120..=135).contains(&g), "half opacity: {g}");
        assert_eq!(
            pixel(&buf, 40, 5, 5),
            [255, 255, 255, 255],
            "outside the scaled square"
        );
        assert_eq!(
            pixel(&buf, 40, 0, 0),
            [255, 0, 0, 255],
            "after the group, unaffected"
        );
    }

    #[test]
    fn a_layer_group_scaled_along_one_axis_stretches_from_its_pivot() {
        // Material's overscroll: a red band 10 high at the top of a 40x40
        // window, scaled 2x vertically from the top edge, covers 20 rows
        // and keeps its width.
        let mut list = DisplayList::new();
        list.push(DrawCmd::Clear(Color::WHITE))
            .push(DrawCmd::PushLayer {
                opacity: 1.0,
                scale: (1.0, 2.0),
                rotation: 0.0,
                offset: (0.0, 0.0),
                pivot: (0.0, 0.0),
            })
            .push(DrawCmd::FillRect {
                rect: Rect::new(10.0, 0.0, 20.0, 10.0),
                color: Color::rgb(255, 0, 0),
            })
            .push(DrawCmd::PopLayer);
        let buf = Renderer::new()
            .render_bgra(&list, 40, 40, 1.0)
            .expect("render");
        assert_eq!(pixel(&buf, 40, 20, 15), [0, 0, 255, 255], "stretched down");
        assert_eq!(pixel(&buf, 40, 20, 25), [255, 255, 255, 255], "not past 20");
        assert_eq!(pixel(&buf, 40, 5, 5), [255, 255, 255, 255], "not wider");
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
            ..TextStyle::DEFAULT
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

    #[test]
    fn render_into_writes_rgba_rows_and_leaves_the_stride_padding() {
        let mut list = DisplayList::new();
        list.push(DrawCmd::Clear(Color::rgb(10, 20, 30)));
        // 2 x 2 pixels, rows 3 pixels apart, padding pre-filled.
        let mut buf = [7u8; 3 * 2 * 4];
        let ok = Renderer::new().render_into(&list, 2, 2, 1.0, PixelFormat::Rgba8, &mut buf, 12);
        assert!(ok);
        assert_eq!(&buf[0..4], &[10, 20, 30, 255], "R, G, B, A");
        assert_eq!(&buf[8..12], &[7, 7, 7, 7], "stride padding untouched");
        assert_eq!(&buf[12..16], &[10, 20, 30, 255]);
        assert!(!Renderer::new().render_into(&list, 4, 4, 1.0, PixelFormat::Rgba8, &mut buf, 16));
    }

    #[test]
    fn weights_italics_and_unknown_families_shape_apart() {
        let text = SkiaText::new();
        let style = TextStyle {
            size: 14.0,
            ..TextStyle::DEFAULT
        };
        let bold = TextStyle {
            weight: 700,
            ..style
        };
        let a = text.paragraph("Hello", &style, 100.0);
        let b = text.paragraph("Hello", &bold, 100.0);
        assert!(!Rc::ptr_eq(&a, &b), "a weight is part of the key");
        let missing = TextStyle {
            family: Some(morpho_core::font::family_id("Not A Font")),
            italic: true,
            ..style
        };
        let c = text.paragraph("Hello", &missing, 100.0);
        assert!(c.max_intrinsic_width() > 0.0, "the system's font stands in");
    }

    #[test]
    fn paragraphs_are_shaped_once() {
        let text = SkiaText::new();
        let style = TextStyle {
            size: 14.0,
            color: Color::BLACK,
            ..TextStyle::DEFAULT
        };
        let a = text.paragraph("Hello", &style, 100.0);
        let b = text.paragraph("Hello", &style, 100.0);
        assert!(Rc::ptr_eq(&a, &b));
        assert!(!Rc::ptr_eq(&a, &text.paragraph("Hello", &style, 50.0)));
    }
}
