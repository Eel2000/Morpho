//! Renders the Morpho logo (assets/logo.svg) to a PNG with Skia, for apps
//! that show it through `image(..)`:
//!
//! ```text
//! cargo run -p morpho-skia --example render_logo -- examples/counter/assets/logo.png 555
//! ```
//!
//! A third argument, `icon`, draws an app icon instead: the logo at 70% on an
//! opaque white square, as iOS icons must be opaque.
//!
//! The shapes are copied from assets/logo.svg; keep them in step.

use skia_safe::gradient::{shaders, Colors, Gradient, Interpolation};
use skia_safe::{
    surfaces, utils::parse_path, Color, Color4f, EncodedImageFormat, Paint, PaintCap, PaintJoin,
    PaintStyle, PathFillType, Point, TileMode,
};

const GEAR: &str = "M28.67 8.23 L29.53 3.11 L34.47 3.11 L35.33 8.23 L39.31 9.14 L42.31 4.90 \
L46.76 7.04 L45.31 12.03 L48.51 14.58 L53.05 12.05 L56.13 15.92 L52.66 19.78 L54.43 23.47 \
L59.62 23.16 L60.72 27.98 L55.91 29.96 L55.91 34.04 L60.72 36.02 L59.62 40.84 L54.43 40.53 \
L52.66 44.22 L56.13 48.08 L53.05 51.95 L48.51 49.42 L45.31 51.97 L46.76 56.96 L42.31 59.10 \
L39.31 54.86 L35.33 55.77 L34.47 60.89 L29.53 60.89 L28.67 55.77 L24.69 54.86 L21.69 59.10 \
L17.24 56.96 L18.69 51.97 L15.49 49.42 L10.95 51.95 L7.87 48.08 L11.34 44.22 L9.57 40.53 \
L4.38 40.84 L3.28 36.02 L8.09 34.04 L8.09 29.96 L3.28 27.98 L4.38 23.16 L9.57 23.47 \
L11.34 19.78 L7.87 15.92 L10.95 12.05 L15.49 14.58 L18.69 12.03 L17.24 7.04 L21.69 4.90 \
L24.69 9.14Z";
const M_STROKE: &str = "M22 41V24L32 35L42 24V41";

const ORANGE: Color = Color::from_rgb(0xF7, 0x6B, 0x1C);
const VIOLET: Color = Color::from_rgb(0x7B, 0x3F, 0xF2);

/// The SVG's `linearGradient x1=0 y1=0 x2=1 y2=1` over a shape's bounding box.
fn gradient(path: &skia_safe::Path) -> Paint {
    let b = path.bounds();
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    let colors = [Color4f::from(ORANGE), Color4f::from(VIOLET)];
    let gradient = Gradient::new(
        Colors::new_evenly_spaced(&colors, TileMode::Clamp, None),
        Interpolation::default(),
    );
    paint.set_shader(shaders::linear_gradient(
        (Point::new(b.left, b.top), Point::new(b.right, b.bottom)),
        &gradient,
        None,
    ));
    paint
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "logo.png".into());
    let size: i32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(512);
    let icon = args.next().as_deref() == Some("icon");

    let mut surface = surfaces::raster_n32_premul((size, size)).expect("a raster surface");
    let canvas = surface.canvas();
    if icon {
        canvas.clear(Color::WHITE);
        let inset = size as f32 * 0.15;
        canvas.translate((inset, inset));
        canvas.scale((size as f32 * 0.7 / 64.0, size as f32 * 0.7 / 64.0));
    } else {
        canvas.clear(Color::TRANSPARENT);
        canvas.scale((size as f32 / 64.0, size as f32 / 64.0));
    }

    let mut gear = parse_path::from_svg(GEAR).expect("gear path");
    gear.set_fill_type(PathFillType::EvenOdd);
    canvas.draw_path(&gear, &gradient(&gear));

    let mut white = Paint::default();
    white.set_anti_alias(true);
    white.set_color(Color::WHITE);
    canvas.draw_circle((32.0, 32.0), 17.5, &white);

    let m = parse_path::from_svg(M_STROKE).expect("M path");
    let mut stroke = gradient(&m);
    stroke.set_style(PaintStyle::Stroke);
    stroke.set_stroke_width(5.0);
    stroke.set_stroke_cap(PaintCap::Round);
    stroke.set_stroke_join(PaintJoin::Round);
    canvas.draw_path(&m, &stroke);

    let png = surface
        .image_snapshot()
        .encode(None, EncodedImageFormat::PNG, None)
        .expect("PNG encoding");
    std::fs::write(&out, png.as_bytes()).expect("write the PNG");
    println!("wrote {out} ({size}x{size})");
}
