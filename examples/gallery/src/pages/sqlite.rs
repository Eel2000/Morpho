use morpho_core::prelude::*;
use morpho_sqlite::{Connection, Db};

use crate::components::{count, heading, primary_button, screen, tonal_button};
use crate::data::items::{self, Item};
use crate::routes::Page;
use crate::theme::{accent, card, danger, muted};

/// What the list shows after each change.
#[derive(Clone, PartialEq)]
enum Loaded {
    Waiting,
    Items { items: Vec<Item>, version: i64 },
    Failed(String),
}

/// SQLite: a list kept in `gallery.db`. Every change is a `db.call` on the
/// database's thread; the list reads the table again after each one.
#[component]
pub fn sqlite() -> impl View {
    let db = use_ctx::<Db>();
    let title = state(String::new());
    // Bumped after each change, so the list loads again.
    let changes = state(0u32);
    let loaded = state(Loaded::Waiting);

    let add = {
        let db = db.clone();
        move || {
            let new = title.get().trim().to_string();
            if new.is_empty() {
                return;
            }
            title.set(String::new());
            change(&db, changes, loaded, move |c| Item::add(c, &new));
        }
    };
    let clear_done = {
        let db = db.clone();
        move || change(&db, changes, loaded, |c| Item::clear_done(c))
    };

    let reader = db.clone();
    let list = list(&db, changes, loaded).task_id(changes.get(), async move {
        let result = reader
            .call(|c| Ok((Item::all(c)?, items::version(c)?)))
            .await;
        loaded.set(match result {
            Ok((items, version)) => Loaded::Items { items, version },
            Err(e) => Loaded::Failed(e.to_string()),
        });
    });

    screen(
        Page::Sqlite,
        vstack((
            vstack((
                heading("A list kept in SQLite"),
                text("Add, tick and delete: each change runs on the database's own thread. Close the app and open it again: the list stays.")
                    .font_size(14.0)
                    .color(muted()),
                text_field(title)
                    .placeholder("Something to do")
                    .submit_label(Submit::Done)
                    .on_submit(add.clone())
                    .fill_max_width(),
                hstack((
                    primary_button("Add", add).weight(1.0),
                    tonal_button("Clear done", clear_done).weight(1.0),
                ))
                .spacing(8.0),
            ))
            .spacing(8.0),
            list,
            summary(loaded.get(), db.path().to_string()),
        ))
        .spacing(20.0),
    )
}

/// Runs `f` on the database's thread, then has the list load again.
fn change(
    db: &Db,
    changes: State<u32>,
    loaded: State<Loaded>,
    f: impl FnOnce(&mut Connection) -> morpho_sqlite::rusqlite::Result<()> + Send + 'static,
) {
    let call = db.call(f);
    spawn(async move {
        match call.await {
            Ok(()) => changes.update(|n| *n += 1),
            Err(e) => loaded.set(Loaded::Failed(e.to_string())),
        }
    });
}

/// The rows: tap one to tick it, or delete it.
fn list(db: &Db, changes: State<u32>, loaded: State<Loaded>) -> impl View {
    let items = match loaded.get() {
        Loaded::Items { items, .. } => items,
        Loaded::Waiting => return note("Loading…").any(),
        Loaded::Failed(e) => return text(e).font_size(14.0).color(danger()).any(),
    };
    if items.is_empty() {
        return note("Nothing yet: add something above.").any();
    }
    vstack(
        items
            .into_iter()
            .map(|item| {
                let id = item.id;
                let (db_toggle, db_delete) = (db.clone(), db.clone());
                hstack((
                    hstack((
                        text(if item.done { "✓" } else { "○" })
                            .font_size(18.0)
                            .color(accent())
                            // ✓ and ○ differ in width; the titles line up.
                            .width(20.0),
                        text(item.title).font_size(15.0).color(if item.done {
                            muted()
                        } else {
                            Color::BLACK
                        }),
                    ))
                    .spacing(12.0)
                    .padding(8.0)
                    .clickable(move || {
                        change(&db_toggle, changes, loaded, move |c| Item::toggle(c, id))
                    })
                    .weight(1.0),
                    tonal_button("Delete", move || {
                        change(&db_delete, changes, loaded, move |c| Item::delete(c, id))
                    }),
                ))
                .spacing(8.0)
                .padding(4.0)
                .fill_max_width()
                .background(card())
                .corner_radius(12.0)
            })
            .collect::<Vec<_>>(),
    )
    .spacing(6.0)
    .any()
}

/// The database's version, the counts, and where the file is.
fn summary(loaded: Loaded, path: String) -> impl View {
    let line = match loaded {
        Loaded::Items { items, version } => format!(
            "Version {version} (migrations run)  ·  {}, {} done",
            count(items.len(), "item", "items"),
            items.iter().filter(|i| i.done).count()
        ),
        _ => String::new(),
    };
    vstack((
        text(line).font_size(13.0).color(muted()),
        text(path).font_size(12.0).color(muted()),
    ))
    .spacing(2.0)
}

fn note(label: &str) -> impl View {
    text(label).font_size(14.0).color(muted())
}
