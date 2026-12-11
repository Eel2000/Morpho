use morpho_core::prelude::*;

use crate::components::nav_row;
use crate::routes::Page;
use crate::theme::muted;

/// The root screen: which look the platform uses, then a row per section.
#[component]
pub fn home() -> impl View {
    let nav = use_navigator::<Page>();
    let look = match look() {
        Look::Material => "Material",
        Look::Cupertino => "Cupertino",
    };
    let rows: Vec<_> = Page::SECTIONS
        .iter()
        .map(|&page| nav_row(page.title(), page.note(), move || nav.push(page)))
        .collect();
    scroll(
        vstack((
            text(format!("Every Morpho control, {look} look"))
                .font_size(14.0)
                .color(muted())
                .padding_insets(Insets::new(4.0, 0.0, 4.0, 4.0)),
            vstack(rows).spacing(8.0),
        ))
        .spacing(8.0)
        .padding_insets(Insets::new(16.0, 12.0, 16.0, 24.0))
        .fill_max_width(),
    )
    .fill_max_size()
    .navigation_title("Gallery")
}
