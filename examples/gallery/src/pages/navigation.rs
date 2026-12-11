use morpho_core::prelude::*;

use crate::components::{primary_button, tonal_button};
use crate::routes::Page;
use crate::theme::muted;

/// A level of the navigation demo: push one deeper, pop, or go home from
/// the bar. Each level keeps its own counter while covered.
#[component]
pub fn navigation(level: u32) -> impl View {
    let nav = use_navigator::<Page>();
    let taps = state(0u32);
    let title = if level == 1 { "Navigation" } else { "Deeper" };
    vstack((
        text(format!("Level {level}")).font_size(32.0).bold(),
        text(format!(
            "Screens pushed: {}. Tap the counter, push a level and come back: \
             covered screens keep their state.",
            nav.depth()
        ))
        .font_size(15.0)
        .color(muted()),
        tonal_button(format!("Taps: {}", taps.get()), move || {
            taps.update(|n| *n += 1)
        })
        .fill_max_width(),
        primary_button(format!("Push level {}", level + 1), move || {
            nav.push(Page::Navigation(level + 1))
        })
        .fill_max_width(),
        tonal_button("Pop", move || {
            nav.pop();
        })
        .fill_max_width(),
        text(
            "Back also pops: Android's back button, the bar's arrow, or on iOS a \
             swipe from the left edge.",
        )
        .font_size(14.0)
        .color(muted()),
    ))
    .spacing(12.0)
    .padding(16.0)
    .fill_max_width()
    .navigation_title(title)
    .toolbar([button("Home", move || nav.pop_to_root())])
}
