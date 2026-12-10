use std::time::Duration;

use morpho_core::prelude::*;

use crate::components::{heading, primary_button, screen};
use crate::routes::Page;
use crate::theme::{danger, muted};

/// An order to pick with the pickers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sort {
    Newest,
    Oldest,
    Popular,
}

const SORTS: [(&str, Sort); 3] = [
    ("Newest", Sort::Newest),
    ("Oldest", Sort::Oldest),
    ("Popular", Sort::Popular),
];

/// A size to pick in the radio group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cup {
    Small,
    Medium,
    Large,
}

/// Toggles in both styles, a radio group, a slider, labels, menus,
/// pickers, a spinner and a progress bar that fills over a few seconds.
#[component]
pub fn controls() -> impl View {
    let wifi = state(true);
    let sounds = state(false);
    let terms = state(false);
    let cup = state(Cup::Medium);
    let level = state(40.0f32);
    let last = state(String::from("Nothing picked yet"));
    let sort = state(Sort::Newest);
    let done = state(0.0f32);
    let running = state(false);

    let start = move || {
        if running.get() {
            return;
        }
        running.set(true);
        done.set(0.0);
        spawn(async move {
            for step in 1..=20 {
                sleep(Duration::from_millis(150)).await;
                done.set(step as f32 / 20.0);
            }
            running.set(false);
        });
    };

    screen(
        Page::Controls,
        vstack((
            vstack((
                heading("Switches"),
                toggle("Wi-Fi", wifi),
                toggle("Sounds", sounds),
                heading("A checkbox"),
                toggle("I accept the terms", terms).toggle_style(ToggleStyle::Checkbox),
            ))
            .spacing(8.0),
            vstack((
                heading("A radio group"),
                radio_group(
                    cup,
                    [
                        ("Small", Cup::Small),
                        ("Medium", Cup::Medium),
                        ("Large", Cup::Large),
                    ],
                ),
                text(format!(
                    "Wi-Fi {}, sounds {}, terms {}, {:?} cup",
                    on_off(wifi.get()),
                    on_off(sounds.get()),
                    if terms.get() {
                        "accepted"
                    } else {
                        "not accepted"
                    },
                    cup.get()
                ))
                .font_size(13.0)
                .color(muted()),
            ))
            .spacing(8.0),
            vstack((
                heading("A slider"),
                slider(level, 0.0..=100.0).step(1.0),
                text(format!("Level {}", level.get()))
                    .font_size(13.0)
                    .color(muted()),
            ))
            .spacing(8.0),
            vstack((
                heading("Labels"),
                label("Settings", Icon::Settings),
                label("Edit", Icon::Edit),
                label("Delete", Icon::Delete).color(danger()),
                label("Add", Icon::Add),
            ))
            .spacing(12.0),
            vstack((
                heading("Menus"),
                hstack((
                    text("A note").weight(1.0),
                    menu(
                        Icon::MoreVert,
                        [
                            button("Edit", move || last.set("Edit".into())),
                            button("Share", move || last.set("Share".into())),
                            button("Delete", move || last.set("Delete".into()))
                                .role(Role::Destructive),
                        ],
                    ),
                ))
                .alignment(Align::Center),
                hstack((
                    text("Sort by").weight(1.0),
                    menu(
                        "Sort",
                        [
                            button("Newest", move || last.set("Newest".into())),
                            button("Oldest", move || last.set("Oldest".into())),
                        ],
                    ),
                ))
                .alignment(Align::Center),
                text(last.get()).font_size(13.0).color(muted()),
            ))
            .spacing(8.0),
            vstack((
                heading("Pickers"),
                picker(sort, SORTS),
                picker(sort, SORTS).picker_style(PickerStyle::Segmented),
                text(format!("Sorted by {:?}", sort.get()))
                    .font_size(13.0)
                    .color(muted()),
            ))
            .spacing(12.0),
            vstack((
                heading("Progress"),
                hstack((
                    running.get().then(progress),
                    text(if running.get() { "Working…" } else { "Idle" }).color(muted()),
                ))
                .spacing(12.0)
                .alignment(Align::Center),
                progress_value(done),
                primary_button("Run for 3 seconds", start),
            ))
            .spacing(8.0),
        ))
        .spacing(8.0),
    )
}

fn on_off(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}
