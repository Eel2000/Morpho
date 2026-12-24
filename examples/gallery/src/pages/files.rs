use morpho_core::paths;
use morpho_core::prelude::*;
use morpho_files::{FileError, FileFilter, FolderEntry, PickedFile, PickedFolder};

use crate::components::{heading, primary_button, screen, tonal_button};
use crate::routes::Page;
use crate::theme::{accent, card, danger, muted};

/// The system's pickers: files to read, a file to save, and a folder that
/// is still there after a restart.
#[component]
pub fn files() -> impl View {
    screen(
        Page::Files,
        vstack((open_section(), save_section(), folder_section())).spacing(24.0),
    )
}

fn note(label: &str) -> impl View {
    text(label).font_size(14.0).color(muted())
}

/// `cat.png · 24.1 KB · image/png`.
fn details(file: &PickedFile) -> String {
    let size = match file.size() {
        Some(n) if n < 1024 => format!("{n} bytes"),
        Some(n) if n < 1024 * 1024 => format!("{:.1} KB", n as f64 / 1024.0),
        Some(n) => format!("{:.1} MB", n as f64 / (1024.0 * 1024.0)),
        None => "size unknown".into(),
    };
    let kind = file.mime_type().unwrap_or("type unknown");
    format!("{} · {size} · {kind}", file.name())
}

/// What a picked file holds, read to show that it can be.
#[derive(Clone)]
enum Contents {
    Picture(ImageData),
    Text(String),
    Refused(String),
}

async fn contents_of(file: &PickedFile) -> Contents {
    let bytes = match file.read().await {
        Ok(bytes) => bytes,
        Err(e) => return Contents::Refused(e.to_string()),
    };
    if let Ok(picture) = ImageData::decode(&bytes) {
        return Contents::Picture(picture);
    }
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(80)]);
    let line = start.lines().next().unwrap_or_default();
    Contents::Text(format!(
        "Read {} bytes, starting with {line:?}",
        bytes.len()
    ))
}

/// Picks files and reads each one.
#[component]
fn open_section() -> impl View {
    let files = morpho_files::files();
    let picked = state(Vec::<(String, Contents)>::new());
    let message = state(String::from("Nothing picked yet"));

    let pick = move |filter: FileFilter, several: bool| {
        let files = files.clone();
        move || {
            let (files, filter) = (files.clone(), filter.clone());
            spawn(async move {
                let chosen = if several {
                    files.pick_files(filter).await
                } else {
                    files.pick_file(filter).await.into_iter().collect()
                };
                if chosen.is_empty() {
                    message.set("The picker was closed".into());
                    return;
                }
                message.set(format!("Picked {}", chosen.len()));
                let mut read = Vec::new();
                for file in &chosen {
                    read.push((details(file), contents_of(file).await));
                }
                picked.set(read);
            });
        }
    };
    let notes = FileFilter::new().extensions(["md", "csv"]);

    vstack((
        heading("Open"),
        note("pick_file(filter).await: the system's picker, with the files the filter lets through. No permission to ask for."),
        hstack((
            primary_button("Image", pick(FileFilter::images(), false)).weight(1.0),
            primary_button("PDF", pick(FileFilter::pdf(), false)).weight(1.0),
        ))
        .spacing(8.0),
        hstack((
            tonal_button("Only .md or .csv", pick(notes, false)).weight(1.0),
            tonal_button("Several", pick(FileFilter::new(), true)).weight(1.0),
        ))
        .spacing(8.0),
        text(message.get()).font_size(14.0).color(accent()),
        vstack(picked.get().into_iter().map(opened).collect::<Vec<_>>()).spacing(8.0),
    ))
    .spacing(8.0)
}

fn opened((details, contents): (String, Contents)) -> impl View {
    let shown = match contents {
        Contents::Picture(picture) => morpho_core::view::image(picture)
            .height(160.0)
            .fill_max_width()
            .any(),
        Contents::Text(start) => text(start).font_size(13.0).color(muted()).any(),
        Contents::Refused(why) => text(why).font_size(13.0).color(danger()).any(),
    };
    vstack((text(details).font_size(15.0), shown))
        .spacing(6.0)
        .padding(12.0)
        .fill_max_width()
        .background(card())
        .corner_radius(12.0)
}

/// Saves a text file where the user says, and reads it back.
#[component]
fn save_section() -> impl View {
    let files = morpho_files::files();
    let message = state(String::from("Nothing saved yet"));
    let save = move || {
        let files = files.clone();
        spawn(async move {
            let filter = FileFilter::new().extensions(["txt"]);
            let Some(file) = files.save_file("morpho-report.txt", filter).await else {
                message.set("The picker was closed".into());
                return;
            };
            let saved = async {
                file.write("Saved by the Morpho gallery.\n").await?;
                file.read().await
            };
            message.set(match saved.await {
                Ok(bytes) => format!("Saved {}, {} bytes", file.name(), bytes.len()),
                Err(e) => format!("Not saved: {e}"),
            });
        });
    };
    vstack((
        heading("Save"),
        note("save_file(name, filter).await gives a file to write to, where the user chose."),
        primary_button("Save a report", save).fill_max_width(),
        text(message.get()).font_size(14.0).color(accent()),
    ))
    .spacing(8.0)
}

/// Where the string `keep` returned is stored.
fn kept_path() -> std::path::PathBuf {
    paths::data_dir().join("kept-folder.txt")
}

/// A folder the app may use, kept across restarts.
#[component]
fn folder_section() -> impl View {
    let files = morpho_files::files();
    let folder = state(None::<PickedFolder>);
    let entries = state(Vec::<FolderEntry>::new());
    let message = state(String::from("No folder yet"));
    // The notes added here: only these can be deleted, as every other file
    // is the user's.
    let added = state(Vec::<String>::new());

    let show = move |opened: PickedFolder, how: &'static str| async move {
        match opened.list(FileFilter::new()).await {
            Ok(list) => {
                message.set(format!("{how} {}: {} inside", opened.name(), list.len()));
                entries.set(list);
            }
            Err(e) => message.set(e.to_string()),
        }
        folder.set(Some(opened));
    };

    // After a restart: the folder kept last time.
    let reopen = {
        let files = files.clone();
        async move {
            let Ok(kept) = std::fs::read_to_string(kept_path()) else {
                return;
            };
            match files.reopen(&kept).await {
                Some(opened) => show(opened, "Reopened").await,
                None => message.set("The kept folder is gone, or access was withdrawn".into()),
            }
        }
    };
    let pick = move || {
        let files = files.clone();
        spawn(async move {
            let Some(picked) = files.pick_folder().await else {
                message.set("The picker was closed".into());
                return;
            };
            let kept = picked.keep().await;
            added.set(Vec::new());
            show(picked, "Picked").await;
            let stored = kept.and_then(|kept| Ok(std::fs::write(kept_path(), kept)?));
            if let Err(e) = stored {
                message.set(format!("Not kept: {e}"));
            }
        });
    };
    // Creates `note.txt`, or `note 2.txt` and so on when it is taken.
    let add = move || {
        let Some(open) = folder.get() else { return };
        spawn(async move {
            let mut created = open.create("note.txt").await;
            let mut n = 2;
            while matches!(created, Err(FileError::Exists(_))) {
                created = open.create(&format!("note {n}.txt")).await;
                n += 1;
            }
            let written = match created {
                Ok(file) => {
                    added.update(|names| names.push(file.name().to_owned()));
                    file.write("A note from the gallery.\n").await
                }
                Err(e) => Err(e),
            };
            match written {
                Ok(()) => show(open, "Added a note to").await,
                Err(e) => message.set(e.to_string()),
            }
        });
    };
    let delete = move |file: PickedFile| {
        move || {
            let (Some(open), file) = (folder.get(), file.clone()) else {
                return;
            };
            spawn(async move {
                match open.delete(&file).await {
                    Ok(()) => show(open, "Deleted a file from").await,
                    Err(e) => message.set(e.to_string()),
                }
            });
        }
    };

    let rows: Vec<_> = entries
        .get()
        .into_iter()
        .take(20)
        .map(|entry| {
            let row = match entry {
                FolderEntry::Folder(folder) => text(format!("{}/", folder.name())).any(),
                FolderEntry::File(file) => {
                    let name = text(details(&file)).font_size(14.0);
                    if added.get().iter().any(|added| added == file.name()) {
                        hstack((name.weight(1.0), tonal_button("Delete", delete(file))))
                            .spacing(8.0)
                            .alignment(Align::Center)
                            .any()
                    } else {
                        name.any()
                    }
                }
            };
            row.padding(8.0).fill_max_width()
        })
        .collect();

    vstack((
        heading("A folder"),
        note("pick_folder().await, then keep(): close the app, open it again, and the folder is still there."),
        hstack((
            primary_button("Pick a folder", pick).weight(1.0),
            tonal_button("Add a note", add).weight(1.0),
        ))
        .spacing(8.0),
        text(message.get()).font_size(14.0).color(accent()),
        vstack(rows),
    ))
    .spacing(8.0)
    .task(reopen)
}
