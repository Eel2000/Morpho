use morpho_core::prelude::*;

use crate::components::{primary_button, screen, tonal_button};
use crate::routes::Page;
use crate::theme::{CARD, DANGER, DANGER_LIGHT, INK, MUTED};

/// Button styles and a `.clickable` row; every tap counts.
#[component]
pub fn buttons() -> impl View {
    let taps = state(0u32);
    let tap = move || taps.update(|n| *n += 1);
    screen(
        Page::Buttons,
        vstack((
            // The built-in styles, drawn the platform's way.
            hstack((
                button("Filled", tap),
                button("Tonal", tap).button_style(ButtonStyle::Tonal),
                button("Outlined", tap).button_style(ButtonStyle::Outlined),
            ))
            .spacing(8.0),
            hstack((
                button("Text", tap).button_style(ButtonStyle::Text),
                button("Plain", tap).button_style(ButtonStyle::Plain),
                button("Off", tap).disabled(true),
                button("Delete", tap)
                    .role(Role::Destructive)
                    .button_size(ButtonSize::Small),
            ))
            .spacing(8.0)
            .alignment(Align::Center),
            hstack((
                primary_button("Filled", tap).weight(1.0),
                tonal_button("Tonal", tap).weight(1.0),
                button("Delete", tap)
                    .background(DANGER_LIGHT)
                    .color(DANGER)
                    .corner_radius(8.0)
                    .weight(1.0),
            ))
            .spacing(8.0),
            button("A pill across the width", tap)
                .background(INK)
                .corner_radius(24.0)
                .fill_max_width(),
            hstack((
                vstack((
                    text("A clickable row").font_size(17.0),
                    text("The whole row ripples").font_size(13.0).color(MUTED),
                ))
                .spacing(2.0)
                .weight(1.0),
                text("›").font_size(24.0).color(MUTED),
            ))
            .alignment(Align::Center)
            .padding_insets(Insets::symmetric(14.0, 10.0))
            .fill_max_width()
            .background(CARD)
            .corner_radius(10.0)
            .clickable(tap),
            text(rx!("{taps} taps so far")).font_size(14.0).color(MUTED),
        ))
        .spacing(8.0),
    )
}
