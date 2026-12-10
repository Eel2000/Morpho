use morpho_core::prelude::*;

use crate::components::{primary_button, screen, tonal_button};
use crate::routes::Page;
use crate::theme::{card, danger, danger_light, ink, muted, on_ink};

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
                button("Elevated", tap).button_style(ButtonStyle::Elevated),
                button("Raised 6", tap).elevation(6.0),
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
                    .background(danger_light())
                    .color(danger())
                    .corner_radius(8.0)
                    .weight(1.0),
            ))
            .spacing(8.0),
            button("A pill across the width", tap)
                .background(ink())
                .color(on_ink())
                .corner_radius(24.0)
                .fill_max_width(),
            hstack((
                vstack((
                    text("A clickable row").font_size(17.0),
                    text("The whole row ripples").font_size(13.0).color(muted()),
                ))
                .spacing(2.0)
                .weight(1.0),
                text("›").font_size(24.0).color(muted()),
            ))
            .alignment(Align::Center)
            .padding_insets(Insets::symmetric(14.0, 10.0))
            .fill_max_width()
            .background(card())
            .corner_radius(10.0)
            .clickable(tap),
            // Press effects: where a press shows and how.
            vstack((
                // The ripple only on the icon, as in a navigation bar.
                hstack((
                    text("Ripple on the icon only").font_size(17.0).weight(1.0),
                    text("★")
                        .font_size(20.0)
                        .padding(10.0)
                        .corner_radius(20.0)
                        .press_target(),
                ))
                .alignment(Align::Center)
                .padding_insets(Insets::symmetric(14.0, 4.0))
                .fill_max_width()
                .background(card())
                .corner_radius(10.0)
                .clickable(tap),
                // A card that shrinks and springs back.
                text("Shrinks and springs back")
                    .font_size(17.0)
                    .padding(16.0)
                    .fill_max_width()
                    .background(card())
                    .corner_radius(16.0)
                    .clickable(tap)
                    .press_effect(PressEffect::scale(0.95)),
                // A colour that shows while pressed, with no ripple.
                text("Turns blue while pressed")
                    .font_size(17.0)
                    .padding(16.0)
                    .fill_max_width()
                    .background(card())
                    .corner_radius(10.0)
                    .clickable(tap)
                    .press_effect(PressEffect::highlight(colors().primary.with_alpha(40))),
            ))
            .spacing(8.0),
            text(rx!("{taps} taps so far"))
                .font_size(14.0)
                .color(muted()),
        ))
        .spacing(8.0),
    )
}
