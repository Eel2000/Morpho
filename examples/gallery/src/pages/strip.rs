use morpho_core::prelude::*;

use crate::components::screen;
use crate::routes::Page;
use crate::theme::TILES;

/// A sideways lazy stack of 1,000 tiles: only those near the screen are
/// built.
#[component]
pub fn strip() -> impl View {
    screen(
        Page::Strip,
        scroll(
            lazy_hstack(1..=1000u32, |n| *n, tile)
                .spacing(8.0)
                .padding_insets(Insets::symmetric(0.0, 2.0)),
        )
        .axis(Axis::Horizontal)
        .fill_max_width(),
    )
}

/// One numbered tile, coloured in turn.
fn tile(n: u32) -> impl View {
    text(format!("{n}"))
        .bold()
        .color(Color::WHITE)
        .text_align(TextAlign::Center)
        .padding_insets(Insets::symmetric(0.0, 22.0))
        .width(64.0)
        .background(TILES[(n as usize - 1) % TILES.len()])
        .corner_radius(12.0)
}
