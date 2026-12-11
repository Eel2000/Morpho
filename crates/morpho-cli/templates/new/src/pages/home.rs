use morpho_ui::prelude::*;

use crate::components::card;
use crate::routes::Route;
use crate::theme::{GAP, MARGIN};

/// The first screen: a counter and a list of items, each opening its own
/// screen.
#[component]
pub fn home() -> impl View {
    let nav = use_navigator::<Route>();
    let taps = state(0);

    scroll(
        vstack((
            text(rx!("Tapped {taps} times")).font_size(22.0).bold(),
            button("Tap", move || taps.update(|n| *n += 1)),
            vstack(for_each(
                1..=5,
                |n| *n,
                move |n| card(format!("Item {n}"), move || nav.push(Route::Details(n))),
            ))
            .spacing(GAP),
        ))
        .spacing(GAP)
        .padding(MARGIN),
    )
    .navigation_title("{title}")
}
