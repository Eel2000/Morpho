use morpho_core::prelude::*;

use crate::components::{heading, primary_button};
use crate::routes::Page;
use crate::theme::{card, muted};

/// Three tabs: a long feed that keeps its scroll position, a counter that
/// keeps its count, and an inbox whose badge follows its unread count.
#[component]
pub fn tabs() -> impl View {
    let unread = state(3u32);
    tab_view((
        tab("Feed", Icon::Home, feed()),
        tab("Count", Icon::Star, count()),
        tab("Inbox", Icon::Mail, inbox(unread)).badge(rx!(unread.get())),
    ))
    .navigation_title(Page::Tabs.title())
}

/// 60 rows: scroll, switch tabs, come back to the same place.
fn feed() -> impl View {
    scroll(
        vstack(
            (1..=60)
                .map(|n| {
                    text(format!("Post {n}"))
                        .padding(16.0)
                        .fill_max_width()
                        .background(card())
                        .corner_radius(12.0)
                })
                .collect::<Vec<_>>(),
        )
        .spacing(8.0)
        .padding(16.0),
    )
    .fill_max_size()
}

#[component]
fn count() -> impl View {
    let taps = state(0u32);
    vstack((
        heading("A screen keeps its state"),
        text(format!("Tapped {} times", taps.get())).color(muted()),
        primary_button("Tap", move || taps.update(|n| *n += 1)),
    ))
    .spacing(12.0)
    .padding(16.0)
}

#[component]
fn inbox(unread: State<u32>) -> impl View {
    vstack((
        heading("Badges"),
        text(format!("{} unread", unread.get())).color(muted()),
        primary_button("A new message", move || unread.update(|n| *n += 1)),
        primary_button("Read all", move || unread.set(0)),
    ))
    .spacing(12.0)
    .padding(16.0)
}
