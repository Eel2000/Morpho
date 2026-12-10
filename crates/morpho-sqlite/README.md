# morpho-sqlite

SQLite for Morpho apps: one thread per database, calls awaited on the UI thread, numbered migrations, live queries (`db.watch`).

Part of **Morpho**, a Rust UI framework for Android and iOS. Apps depend on [`morpho-ui`](https://crates.io/crates/morpho-ui), which re-exports this crate where apps need it. Early alpha. https://github.com/Eel2000/Morpho
