//! 10,000 rows in a lazy vstack and 1,000 cards in a lazy hstack: only the
//! ones near the window are built.
//!
//! ```text
//! cargo run -p morpho-desktop --example lazy_list
//! ```

use morpho_core::prelude::*;

const ACCENT: Color = Color::rgb(0x51, 0x2B, 0xD4);
const CARD: Color = Color::rgb(0xEE, 0xE8, 0xFB);

#[component]
fn row(n: u32) -> impl View {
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
    // Every fifth row is taller, so the list has uneven heights.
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
fn lazy_list() -> impl View {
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

fn main() {
    morpho_desktop::run(lazy_list);
}
