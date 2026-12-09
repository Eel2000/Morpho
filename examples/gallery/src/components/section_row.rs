use morpho_core::prelude::*;

use crate::routes::Page;
use crate::theme::{CARD, MUTED};

/// A row naming a section, with its note; the whole row opens it.
pub fn section_row(page: Page, open: impl FnMut() + 'static) -> impl View {
    hstack((
        vstack((
            text(page.title()).font_size(17.0).bold(),
            text(page.note()).font_size(13.0).color(MUTED),
        ))
        .spacing(2.0)
        .weight(1.0),
        text("›").font_size(24.0).color(MUTED),
    ))
    .spacing(8.0)
    .alignment(Align::Center)
    .padding_insets(Insets::symmetric(16.0, 12.0))
    .fill_max_width()
    .background(CARD)
    .corner_radius(14.0)
    .clickable(open)
}
