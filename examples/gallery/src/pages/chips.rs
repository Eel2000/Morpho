use morpho_core::prelude::*;

use crate::components::{chip, screen};
use crate::routes::Page;
use crate::theme::muted;

/// Topics for the chips; each can be picked or not.
const TOPICS: [&str; 9] = [
    "Rust",
    "Android",
    "iOS",
    "Layout",
    "Animation",
    "Text",
    "Accessibility",
    "Networking",
    "Storage",
];

/// Chips in a `flow` that wraps them onto new lines; tapping one toggles it.
#[component]
pub fn chips() -> impl View {
    // Bit i set: topic i is picked.
    let picked = state(0b1_0000_0001u32);
    let count = picked.get().count_ones();
    screen(
        Page::Chips,
        vstack((
            flow(
                TOPICS
                    .iter()
                    .enumerate()
                    .map(|(i, &topic)| {
                        chip(topic, picked.get() & (1 << i) != 0, move || {
                            picked.update(|m| *m ^= 1 << i)
                        })
                    })
                    .collect::<Vec<_>>(),
            )
            .spacing(8.0)
            .line_spacing(8.0),
            text(match count {
                0 => "Nothing picked".to_string(),
                1 => "1 topic picked".to_string(),
                n => format!("{n} topics picked"),
            })
            .font_size(14.0)
            .color(muted()),
        ))
        .spacing(10.0),
    )
}
