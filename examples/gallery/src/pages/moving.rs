use morpho_core::prelude::*;

use crate::components::{nav_row, primary_button, screen, tonal_button};
use crate::routes::Page;
use crate::theme::muted;

/// Fruit for the "sheet per item" demo.
const FRUIT: [&str; 4] = ["Apples", "Mangoes", "Passion fruit", "Bananas"];

/// Sheets the finger moves: detents, one that cannot be swiped away, a
/// sheet per item and a full-screen cover.
#[component]
pub fn moving() -> impl View {
    let detents = state(false);
    let form = state(false);
    let cover = state(false);
    let picked = state(None::<usize>);
    let rows: Vec<_> = FRUIT
        .iter()
        .enumerate()
        .map(|(i, &name)| {
            nav_row(name, "Opens a sheet for this item", move || {
                picked.set(Some(i))
            })
        })
        .collect();

    screen(
        Page::Moving,
        vstack((
            primary_button("Medium and large", move || detents.set(true)).fill_max_width(),
            text("Opens at half height. Drag it up to full height, down to half, or down again to close it; a quick flick goes one step.")
                .font_size(14.0)
                .color(muted()),
            tonal_button("A sheet that stays", move || form.set(true)).fill_max_width(),
            text("A drag down springs back, and a tap outside or back does nothing: only its buttons close it.")
                .font_size(14.0)
                .color(muted()),
            tonal_button("Full-screen cover", move || cover.set(true)).fill_max_width(),
            text("A sheet per item").font_size(17.0).bold(),
            vstack(rows).spacing(8.0),
        ))
        .spacing(10.0),
    )
    .sheet(detents, long_list)
    .detents([Detent::Medium, Detent::Large])
    .sheet(form, move || staying_form(form))
    .interactive_dismiss(false)
    .sheet_item(picked, move |i| item_sheet(FRUIT[i], picked))
    .full_screen_cover(cover, move || cover_page(cover))
}

/// A list longer than the sheet: it scrolls once the sheet is at full
/// height, and a drag down at its top moves the sheet.
fn long_list() -> impl View {
    scroll(
        vstack(
            (1..=30)
                .map(|n| {
                    text(format!("Row {n}"))
                        .font_size(16.0)
                        .padding_insets(Insets::symmetric(20.0, 12.0))
                        .fill_max_width()
                })
                .collect::<Vec<_>>(),
        )
        .fill_max_width(),
    )
    .fill_max_size()
}

/// A form that only its buttons close.
#[component]
fn staying_form(open: State<bool>) -> impl View {
    let name = state(String::new());
    vstack((
        text("A sheet that stays").font_size(20.0).bold(),
        text("Try to swipe it away.").font_size(15.0).color(muted()),
        text_field(name).placeholder("Your name").fill_max_width(),
        hstack((
            tonal_button("Cancel", move || open.set(false)),
            spacer(),
            primary_button("Save", move || open.set(false)),
        ))
        .alignment(Align::Center),
    ))
    .spacing(12.0)
    .padding_insets(Insets::new(20.0, 0.0, 20.0, 16.0))
    .fill_max_width()
}

/// The sheet `sheet_item` builds for one fruit.
fn item_sheet(name: &'static str, picked: State<Option<usize>>) -> impl View {
    vstack((
        text(name).font_size(22.0).bold(),
        text("Built from the item that was tapped. Closing it sets the item back to None.")
            .font_size(15.0)
            .color(muted()),
        primary_button("Done", move || picked.set(None)).fill_max_width(),
    ))
    .spacing(12.0)
    .padding_insets(Insets::new(20.0, 0.0, 20.0, 16.0))
    .fill_max_width()
}

/// What the full-screen cover shows.
fn cover_page(open: State<bool>) -> impl View {
    vstack((
        text("Full-screen cover").font_size(28.0).bold(),
        text("It slides up over everything, with no scrim. Back closes it, or this button.")
            .font_size(15.0)
            .color(muted()),
        spacer(),
        primary_button("Close", move || open.set(false)).fill_max_width(),
    ))
    .spacing(12.0)
    .padding(20.0)
    .fill_max_size()
}
