use std::time::Duration;

use morpho_core::prelude::*;

use crate::components::count;
use crate::routes::Page;
use crate::theme::{accent, muted};

/// One message in the list.
#[derive(Clone, PartialEq)]
struct Message {
    id: u32,
    from: String,
    text: String,
    flagged: bool,
}

const SENDERS: [&str; 6] = ["Amani", "Bea", "Chidi", "Dana", "Eli", "Fatou"];

fn message(id: u32) -> Message {
    Message {
        id,
        from: SENDERS[id as usize % SENDERS.len()].into(),
        text: format!("Message {id}: drag me to the left"),
        flagged: false,
    }
}

/// Lists: 40 rows with swipe actions, pull to refresh, and separators in
/// the Cupertino look. Not inside the page's usual scroll: the list is the
/// scroll.
#[component]
pub fn lists() -> impl View {
    let messages = state((1..=40).map(message).collect::<Vec<_>>());
    let next = state(41u32);
    let refreshes = state(0u32);

    let rows = list(
        messages.get(),
        |m| m.id,
        move |m: Message| {
            let id = m.id;
            row(m).clickable(move || {
                messages.update(|v| {
                    if let Some(m) = v.iter_mut().find(|m| m.id == id) {
                        m.flagged = !m.flagged;
                    }
                })
            })
        },
    )
    .swipe_actions(move |m| {
        let id = m.id;
        let flag = if m.flagged { "Unflag" } else { "Flag" };
        [
            button("Delete", move || {
                messages.update(|v| v.retain(|m| m.id != id))
            })
            .role(Role::Destructive),
            button(flag, move || {
                messages.update(|v| {
                    if let Some(m) = v.iter_mut().find(|m| m.id == id) {
                        m.flagged = !m.flagged;
                    }
                })
            }),
        ]
    })
    .refreshable(move || async move {
        // Stands in for a network call.
        sleep(Duration::from_millis(1200)).await;
        let id = next.get();
        next.set(id + 1);
        messages.update(|v| v.insert(0, message(id)));
        refreshes.update(|n| *n += 1);
    })
    .weight(1.0);

    vstack((
        vstack((
            text(Page::Lists.note()).font_size(14.0).color(muted()),
            text(format!(
                "{} · {} · tap a row to flag it",
                count(messages.get().len(), "message", "messages"),
                count(refreshes.get() as usize, "refresh", "refreshes")
            ))
            .font_size(13.0)
            .color(accent()),
        ))
        .spacing(4.0)
        .padding(16.0)
        .fill_max_width(),
        rows,
    ))
    .fill_max_size()
    .navigation_title(Page::Lists.title())
}

fn row(m: Message) -> impl View {
    hstack((
        vstack((
            text(m.from).bold(),
            text(m.text).font_size(14.0).color(muted()),
        ))
        .spacing(2.0)
        .weight(1.0),
        text(if m.flagged { "⚑" } else { "" })
            .font_size(18.0)
            .color(accent()),
    ))
    .spacing(12.0)
    .padding_insets(Insets::symmetric(16.0, 12.0))
    .fill_max_width()
}
