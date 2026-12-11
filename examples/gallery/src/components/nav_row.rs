use morpho_core::prelude::*;

use crate::theme::{card, muted};

/// A tappable row with a title, a note under it and a chevron: the whole
/// row runs `on_tap`.
pub fn nav_row(
    title: impl Into<String>,
    note: impl Into<String>,
    on_tap: impl FnMut() + 'static,
) -> impl View {
    hstack((
        vstack((
            text(title.into()).font_size(17.0).bold(),
            text(note.into()).font_size(13.0).color(muted()),
        ))
        .spacing(2.0)
        .weight(1.0),
        text("›").font_size(24.0).color(muted()),
    ))
    .spacing(8.0)
    .alignment(Align::Center)
    .padding_insets(Insets::symmetric(16.0, 12.0))
    .fill_max_width()
    .background(card())
    .corner_radius(14.0)
    .clickable(on_tap)
}

#[preview(width = 390, height = 80)]
#[preview(name = "Dark", width = 390, height = 80, dark)]
fn nav_row_preview() -> impl View {
    nav_row("Buttons", "Styles, sizes and press effects", || {})
}
