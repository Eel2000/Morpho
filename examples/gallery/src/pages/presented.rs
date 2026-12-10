use morpho_core::prelude::*;

use crate::components::{primary_button, screen, tonal_button};
use crate::routes::Page;
use crate::theme::{accent, accent_light, muted};

/// A sheet, an alert and a confirmation dialog over the screen; each
/// reports what was chosen.
#[component]
pub fn presented() -> impl View {
    let sheet_open = state(false);
    let alert_open = state(false);
    let dialog_open = state(false);
    let outcome = state(String::from("Nothing presented yet"));
    let report = move |what: &'static str| move || outcome.set(what.to_string());
    screen(
        Page::Presented,
        vstack((
            primary_button("Open a sheet", move || sheet_open.set(true)).fill_max_width(),
            hstack((
                tonal_button("Alert", move || alert_open.set(true)).weight(1.0),
                tonal_button("Confirmation", move || dialog_open.set(true)).weight(1.0),
            ))
            .spacing(8.0),
            text(outcome).font_size(14.0).color(muted()),
        ))
        .spacing(8.0),
    )
    .sheet(sheet_open, move || {
        rating_sheet(sheet_open, outcome).padding_insets(Insets::new(20.0, 0.0, 20.0, 16.0))
    })
    .alert(
        alert_open,
        "Delete this photo?",
        [
            button("Cancel", report("Alert: cancelled")).role(Role::Cancel),
            button("Delete", report("Alert: deleted")).role(Role::Destructive),
        ],
    )
    .message("It will be removed from all your devices.")
    .confirmation_dialog(
        dialog_open,
        "Share the gallery",
        [
            button("Copy link", report("Dialog: link copied")),
            button("Send by email", report("Dialog: email chosen")),
            button("Cancel", report("Dialog: cancelled")).role(Role::Cancel),
        ],
    )
}

/// What the sheet shows: a star rating whose "Done" reports back.
#[component]
fn rating_sheet(open: State<bool>, outcome: State<String>) -> impl View {
    let rating = state(3u32);
    let stars = (1..=5u32)
        .map(|n| {
            let on = n <= rating.get();
            button(if on { "★" } else { "☆" }, move || rating.set(n))
                .background(if on { accent() } else { accent_light() })
                .color(if on { Color::WHITE } else { accent() })
                .corner_radius(8.0)
                .weight(1.0)
        })
        .collect::<Vec<_>>();
    vstack((
        text("A sheet").font_size(20.0).bold(),
        text(
            "It sizes itself to its content, slides up over a scrim and rises above \
             the keyboard. Sheets that move shows detents and drag to close.",
        )
        .font_size(15.0)
        .color(muted()),
        text("Rate the gallery").font_size(14.0).color(muted()),
        hstack(stars).spacing(6.0),
        hstack((
            tonal_button("Close", move || open.set(false)),
            spacer(),
            primary_button("Done", move || {
                outcome.set(format!("Sheet: rated {} of 5", rating.get()));
                open.set(false);
            }),
        ))
        .alignment(Align::Center),
    ))
    .spacing(10.0)
    .fill_max_width()
}
