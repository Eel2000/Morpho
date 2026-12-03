//! Frame times while scrolling a lazy stack, without a window:
//!
//! ```text
//! cargo run -p morpho-skia --release --example lazy_bench
//! ```
//!
//! Scrolls the `lazy_list` page (10,000 rows) 15 logical px per frame and
//! times `App::frame` (recompose, layout, lazy rows, paint into a display
//! list) and the Skia raster separately, for frames that built rows and
//! frames that did not.

use std::cell::Cell;
use std::time::{Duration, Instant};

use morpho_core::prelude::*;
use morpho_skia::{PixelFormat, Renderer};

const ACCENT: Color = Color::rgb(0x51, 0x2B, 0xD4);
const CARD: Color = Color::rgb(0xEE, 0xE8, 0xFB);

thread_local! {
    static BUILT: Cell<u32> = const { Cell::new(0) };
}

#[component]
fn row(n: u32) -> impl View {
    BUILT.with(|b| b.set(b.get() + 1));
    let taps = state(0u32);
    hstack((
        text(format!("Row {n}")).font_size(17.0),
        spacer(),
        button(format!("{}", taps.get()), move || taps.update(|t| *t += 1))
            .background(ACCENT)
            .corner_radius(6.0),
    ))
    .alignment(Align::Center)
    .padding_insets(Insets::symmetric(16.0, 6.0))
    .height(if n.is_multiple_of(5) { 72.0 } else { 52.0 })
    .fill_max_width()
}

#[component]
fn card(n: u32) -> impl View {
    text(format!("Card {n}"))
        .bold()
        .padding(12.0)
        .background(CARD)
        .corner_radius(10.0)
        .width(120.0)
        .height(80.0)
}

#[component]
fn page() -> impl View {
    vstack((
        text("Lazy stacks").font_size(20.0).bold().padding(16.0),
        scroll(lazy_hstack(0..1000u32, |n| *n, card).spacing(8.0))
            .axis(Axis::Horizontal)
            .height(96.0)
            .padding_insets(Insets::symmetric(8.0, 0.0)),
        scroll(lazy_vstack(0..10_000u32, |n| *n, row)),
    ))
    .fill_max_size()
}

#[derive(Default)]
struct Stats {
    frames: u32,
    frame: Duration,
    frame_max: Duration,
    raster: Duration,
    raster_max: Duration,
    rows: u32,
}

impl Stats {
    fn add(&mut self, frame: Duration, raster: Duration, rows: u32) {
        self.frames += 1;
        self.frame += frame;
        self.frame_max = self.frame_max.max(frame);
        self.raster += raster;
        self.raster_max = self.raster_max.max(raster);
        self.rows += rows;
    }

    fn print(&self, name: &str) {
        if self.frames == 0 {
            println!("{name}: none");
            return;
        }
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let n = self.frames as f64;
        println!(
            "{name}: {} frames, frame avg {:.2} ms max {:.2} ms, raster avg {:.2} ms max {:.2} ms, {:.1} rows built per frame",
            self.frames,
            ms(self.frame) / n,
            ms(self.frame_max),
            ms(self.raster) / n,
            ms(self.raster_max),
            self.rows as f64 / n,
        );
    }
}

fn main() {
    let (w, h, scale) = (390.0f32, 760.0f32, 2.0f32);
    let renderer = Renderer::new();
    let mut app = App::new(page(), renderer.text());
    app.resize(Size::new(w, h));
    let list = app.frame();
    renderer.render_bgra(&list, (w * scale) as i32, (h * scale) as i32, scale);

    // One buffer for every frame, as the hosts do.
    let (pw, ph) = ((w * scale) as i32, (h * scale) as i32);
    let mut buffer = vec![0u8; (pw * ph * 4) as usize];
    let mut raster = |list: &morpho_core::DisplayList| {
        renderer.render_into(
            list,
            pw,
            ph,
            scale,
            PixelFormat::Bgra8,
            &mut buffer,
            pw as usize * 4,
        )
    };
    let (mut building, mut idle) = (Stats::default(), Stats::default());
    for _ in 0..600 {
        app.wheel(200.0, 400.0, (0.0, 0.0), (0.0, -15.0));
        let before = BUILT.with(Cell::get);
        let t = Instant::now();
        let list = app.frame();
        let frame = t.elapsed();
        let rows = BUILT.with(Cell::get) - before;
        let t = Instant::now();
        raster(&list);
        let raster_time = t.elapsed();
        if rows > 0 {
            building.add(frame, raster_time, rows);
        } else {
            idle.add(frame, raster_time, 0);
        }
    }
    // The fixed cost of a frame's raster: a list that only clears.
    let mut empty = morpho_core::DisplayList::new();
    empty.push(morpho_core::DrawCmd::Clear(Color::WHITE));
    let t = Instant::now();
    for _ in 0..100 {
        raster(&empty);
    }
    println!(
        "clear-only raster: {:.2} ms",
        t.elapsed().as_secs_f64() * 1000.0 / 100.0
    );
    building.print("frames that built rows");
    idle.print("frames that built none");
}
