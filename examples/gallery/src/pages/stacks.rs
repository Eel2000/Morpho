use morpho_core::prelude::*;

use crate::components::{block, screen};
use crate::routes::Page;
use crate::theme::{accent, accent_light, danger, TILES};

/// Stacks: weights sharing a row, a spaced-out row, and a `zstack` with
/// views pinned to its centre and corners.
#[component]
pub fn stacks() -> impl View {
    let label = |s: &'static str| text(s).font_size(13.0).bold().color(Color::WHITE);
    let tag =
        |s: &'static str, color: Color| label(s).padding(10.0).background(color).corner_radius(6.0);
    screen(
        Page::Stacks,
        vstack((
            hstack((
                tag("1", TILES[0]).weight(1.0),
                tag("2", TILES[1]).weight(2.0),
                tag("1", TILES[2]).weight(1.0),
            ))
            .spacing(4.0),
            hstack((
                tag("Start", TILES[3]),
                tag("Middle", TILES[4]),
                tag("End", TILES[5]),
            ))
            .arrangement(Arrangement::SpaceBetween)
            .fill_max_width(),
            zstack((
                block(accent_light()).height(96.0).fill_max_width(),
                text("Centre").bold().color(accent()),
                tag("Top start", accent()).align(Alignment::TOP_START),
                tag("Bottom end", danger()).align(Alignment::BOTTOM_END),
            ))
            .alignment(Alignment::CENTER)
            .corner_radius(12.0)
            .fill_max_width(),
        ))
        .spacing(10.0),
    )
}
