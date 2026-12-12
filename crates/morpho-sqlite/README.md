# morpho-sqlite

SQLite for Morpho apps, through [rusqlite](https://crates.io/crates/rusqlite) with the SQLite library bundled. Each database runs on its own thread, and calls are awaited on the UI thread.

```rust
use morpho_ui::sqlite::Db;

const MIGRATIONS: &[&str] = &[
    "CREATE TABLE notes (id INTEGER PRIMARY KEY, text TEXT NOT NULL)",
];

// Provided once: app(root).provide(Db::open("notes.db").migrations(MIGRATIONS)).
let db = use_ctx::<Db>();
let count: i64 = db
    .call(|c| c.query_row("SELECT count(*) FROM notes", [], |row| row.get(0)))
    .await?;
```

- `Db::open(name)` opens a database in the app's data folder; `Db::memory()` opens one in memory, for previews and tests.
- Migrations are numbered by their position in the list and recorded in SQLite's `user_version`; add new ones at the end only.
- `db.call(..)` runs a closure on the database thread, in order, and returns its result.
- `db.watch(..)` is a live query: its state is updated when a table it read changes.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps use this crate through the `sqlite` feature of [`morpho-ui`](https://crates.io/crates/morpho-ui). The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
