use morpho_ui::prelude::*;

use crate::theme::RADIUS;

/// A tappable card: a title on the theme's container colour.
pub fn card(title: String, on_tap: impl FnMut() + 'static) -> impl View {
    text(title)
        .font_size(17.0)
        .padding(16.0)
        .fill_max_width()
        .background(colors().surface_container_low)
        .corner_radius(RADIUS)
        .clickable(on_tap)
}
