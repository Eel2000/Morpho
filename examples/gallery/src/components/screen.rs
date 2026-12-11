use morpho_core::prelude::*;

use crate::routes::Page;
use crate::theme::muted;

/// A section's screen: its note, then `body`, scrolling, with the section's
/// title in the bar.
pub fn screen(page: Page, body: impl View) -> impl View {
    scroll(
        vstack((text(page.note()).font_size(14.0).color(muted()), body))
            .spacing(12.0)
            .padding(16.0)
            .fill_max_width(),
    )
    .fill_max_size()
    .navigation_title(page.title())
}
