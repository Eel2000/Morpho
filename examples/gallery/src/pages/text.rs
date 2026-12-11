use morpho_core::prelude::*;

use crate::components::screen;
use crate::routes::Page;
use crate::theme::{accent, muted};

/// Text styles: sizes, weight, colour and alignment.
#[component]
pub fn text() -> impl View {
    screen(
        Page::Text,
        vstack((
            morpho_core::view::text("Display").font_size(32.0).bold(),
            morpho_core::view::text("Title").font_size(22.0),
            morpho_core::view::text(
                "Body text wraps onto as many lines as it needs, breaking between \
                 words, and keeps its line height.",
            )
            .font_size(17.0),
            morpho_core::view::text("Caption in a muted colour")
                .font_size(13.0)
                .color(muted()),
            morpho_core::view::text("Centred")
                .text_align(TextAlign::Center)
                .fill_max_width(),
            morpho_core::view::text("Right aligned")
                .text_align(TextAlign::End)
                .fill_max_width(),
            morpho_core::view::text("Accent and bold")
                .color(accent())
                .bold(),
        ))
        .spacing(6.0),
    )
}
