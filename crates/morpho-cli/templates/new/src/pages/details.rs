use morpho_ui::prelude::*;

use crate::theme::MARGIN;

/// The screen of item `n`, under a bar with a back button.
#[component]
pub fn details(n: u32) -> impl View {
    vstack((
        text(format!("Item {n}")).font_size(28.0).bold(),
        text("Go back with the bar's button, Android's back or a swipe from the left edge on iOS."),
    ))
    .spacing(8.0)
    .padding(MARGIN)
    .navigation_title(format!("Item {n}"))
}
