use morpho_core::paths;
use morpho_core::prelude::*;

use crate::components::{primary_button, screen, tonal_button};
use crate::data::Notes;
use crate::routes::Page;
use crate::theme::{ACCENT, CARD, MUTED};

/// Services and files: a note saved to the app's data folder through the
/// `Notes` service the app provides, the same view under a fake service,
/// and the three folders.
#[component]
pub fn services() -> impl View {
    let notes = use_ctx::<Notes>();
    let note = state(notes.load());
    let status = state(format!("Kept in {}", notes.place()));
    // Bumped on each save, so the cards below read the note again.
    let saves = state(0u32);
    let save = {
        let notes = notes.clone();
        move || match notes.save(&note.get()) {
            Ok(()) => {
                status.set("Saved. Close the app and open it again: it stays.".into());
                saves.update(|n| *n += 1);
            }
            Err(e) => status.set(format!("Not saved: {e}")),
        }
    };
    let reload = move || {
        note.set(notes.load());
        status.set("Loaded what was saved".into());
    };

    screen(
        Page::Services,
        vstack((
            vstack((
                heading("A note the app keeps"),
                text_field(note)
                    .placeholder("Write something, then Save")
                    .multiline(3)
                    .fill_max_width(),
                hstack((
                    primary_button("Save", save).weight(1.0),
                    tonal_button("Load", reload).weight(1.0),
                ))
                .spacing(8.0),
                text(status.get()).font_size(14.0).color(ACCENT),
            ))
            .spacing(8.0),
            vstack((
                heading("The same view, two services"),
                text(
                    "Each card reads Notes with use_ctx. The second sits under .provide(Notes::memory(..)), as a preview or a test would.",
                )
                .font_size(14.0)
                .color(MUTED),
                note_card(saves.get()),
                note_card(saves.get()).provide(Notes::memory("A note that lives in memory")),
            ))
            .spacing(8.0),
            vstack((
                heading("The app's folders"),
                folder("data_dir: kept and backed up", paths::data_dir()),
                folder("cache_dir: the system may clear it", paths::cache_dir()),
                folder("temp_dir", paths::temp_dir()),
            ))
            .spacing(8.0),
        ))
        .spacing(20.0),
    )
}

fn heading(label: &str) -> impl View {
    text(label).font_size(17.0).bold()
}

/// What the nearest `Notes` holds, and where. `_saves` changes after each
/// save, so the card runs again and reads the note anew.
#[component]
fn note_card(_saves: u32) -> impl View {
    let notes = use_ctx::<Notes>();
    let saved = notes.load();
    let saved = if saved.is_empty() {
        "(nothing saved yet)".to_string()
    } else {
        saved
    };
    vstack((
        text(saved).font_size(15.0),
        text(notes.place()).font_size(12.0).color(MUTED),
    ))
    .spacing(4.0)
    .padding(12.0)
    .fill_max_width()
    .background(CARD)
    .corner_radius(12.0)
}

fn folder(label: &str, path: std::path::PathBuf) -> impl View {
    vstack((
        text(label).font_size(14.0),
        text(path.display().to_string())
            .font_size(12.0)
            .color(MUTED),
    ))
    .spacing(2.0)
}
