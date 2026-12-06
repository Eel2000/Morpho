//! `flow(..)`: chips that wrap onto new lines, each keeping its own state
//! with `key(..)`. Tap a chip to select it; add and remove chips.
//!
//! ```text
//! cargo run -p morpho-desktop --example flow
//! ```

use morpho_core::prelude::*;

const ACCENT: Color = Color::rgb(0x51, 0x2B, 0xD4);
const CHIP: Color = Color::rgb(0xEC, 0xE8, 0xF8);

const WORDS: &[&str] = &[
    "Rust", "Android", "iOS", "Desktop", "Skia", "Layout", "State", "Async", "Keys", "Flow",
    "Scroll", "Text", "Images", "Gestures",
];

#[component]
fn chips() -> impl View {
    let count = state(8usize);
    vstack((
        text("Flow layout").font_size(24.0).bold(),
        text(rx!("{count} chips; tap one to select it")),
        flow(
            WORDS[..count.get()]
                .iter()
                .map(|&word| {
                    key(word, move || {
                        // Belongs to this word, wherever it ends up.
                        let selected = state(false);
                        let on = selected.get();
                        button(word, move || selected.update(|s| *s = !*s))
                            .background(if on { ACCENT } else { CHIP })
                            .color(if on { Color::WHITE } else { ACCENT })
                            .corner_radius(16.0)
                    })
                })
                .collect::<Vec<_>>(),
        )
        .spacing(8.0)
        .line_spacing(8.0),
        hstack((
            button("Add", move || {
                count.update(|c| *c = (*c + 1).min(WORDS.len()))
            })
            .background(ACCENT)
            .corner_radius(8.0),
            button("Remove", move || count.update(|c| *c = c.saturating_sub(1)))
                .background(ACCENT)
                .corner_radius(8.0),
        ))
        .spacing(12.0),
    ))
    .spacing(16.0)
    .padding(24.0)
    .fill_max_size()
}

fn main() {
    morpho_desktop::run(chips);
}
