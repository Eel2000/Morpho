use std::time::Duration;

use morpho_core::prelude::*;

use crate::components::{count, heading};
use crate::routes::Page;
use crate::theme::{accent, card, muted};

/// One message in the list.
#[derive(Clone, PartialEq)]
struct Message {
    id: u32,
    from: String,
    text: String,
    flagged: bool,
}

const SENDERS: [&str; 6] = ["Amani", "Bea", "Chidi", "Dana", "Eli", "Fatou"];

/// When the scrolls below can be pulled past their edges. Short titles:
/// a picked Material segment also shows a check mark.
const MODES: [(&str, Overscroll); 4] = [
    ("Auto", Overscroll::Automatic),
    ("If long", Overscroll::WhenScrollable),
    ("Always", Overscroll::Always),
    ("Never", Overscroll::Never),
];

fn message(id: u32) -> Message {
    Message {
        id,
        from: SENDERS[id as usize % SENDERS.len()].into(),
        text: format!("Message {id}: drag me to the left"),
        flagged: false,
    }
}

/// Lists: 40 rows with swipe actions, pull to refresh, and separators in
/// the Cupertino look; above them, three rows that fit in their scroll.
/// Both stretch (Material) or bounce (Cupertino) past their edges, as the
/// picker says. Not inside the page's usual scroll: the list is the scroll.
#[component]
pub fn lists() -> impl View {
    let messages = state((1..=40).map(message).collect::<Vec<_>>());
    let next = state(41u32);
    let refreshes = state(0u32);
    let mode = state(Overscroll::Automatic);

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
    .overscroll(mode.get())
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
            heading("Overscroll").padding_insets(Insets::new(0.0, 12.0, 0.0, 4.0)),
            picker(mode, MODES).picker_style(PickerStyle::Segmented),
            scroll(fitting_rows())
                .overscroll(mode.get())
                .height(140.0)
                .fill_max_width()
                .background(card())
                .corner_radius(10.0),
        ))
        .spacing(4.0)
        .padding(16.0)
        .fill_max_width(),
        rows,
    ))
    .fill_max_size()
    .navigation_title(Page::Lists.title())
}

/// Three rows, shorter than their scroll.
fn fitting_rows() -> impl View {
    let line = |s: &str| {
        text(s)
            .font_size(14.0)
            .padding_insets(Insets::symmetric(16.0, 10.0))
            .fill_max_width()
    };
    vstack((
        line("Three rows that fit: pull them down or up"),
        line("Automatic: they bounce on iOS"),
        line("and stay put on Android, as native lists do"),
    ))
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
