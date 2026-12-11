use morpho_core::prelude::*;

use crate::routes::Page;
use crate::theme::{muted, TILES};

/// 2,000 tiles in as many columns as fit at least 96 wide: only the rows
/// near the screen are built. Turn the phone to see the columns change.
#[component]
pub fn grid() -> impl View {
    scroll(
        vstack((
            text(Page::Grid.note()).font_size(14.0).color(muted()),
            lazy_vgrid(1..=2000u32, |n| *n, tile)
                .columns(Columns::Adaptive(96.0))
                .spacing(8.0),
        ))
        .spacing(12.0)
        .padding(16.0),
    )
    .fill_max_size()
    .navigation_title(Page::Grid.title())
}

/// One numbered square tile, coloured in turn.
fn tile(n: u32) -> impl View {
    text(format!("{n}"))
        .bold()
        .color(Color::WHITE)
        .text_align(TextAlign::Center)
        .padding_insets(Insets::symmetric(0.0, 38.0))
        .fill_max_width()
        .background(TILES[(n as usize - 1) % TILES.len()])
        .corner_radius(12.0)
}
