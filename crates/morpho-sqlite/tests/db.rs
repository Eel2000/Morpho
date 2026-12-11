//! `morpho-sqlite`: calls, migrations, errors, and a call awaited by a view.

use std::future::Future;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};

use morpho_core::prelude::*;
use morpho_core::text::FixedWidthText;
use morpho_core::DrawCmd;
use morpho_sqlite::{params, Db, Error};

struct Unpark(std::thread::Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park_timeout(Duration::from_millis(50));
    }
}

/// A fresh file path for one test.
fn temp_db(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "morpho-sqlite-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join(name)
}

const TODOS: &[&str] = &[
    "CREATE TABLE todos (id INTEGER PRIMARY KEY, title TEXT NOT NULL, done INTEGER NOT NULL DEFAULT 0)",
];

fn version(db: &Db) -> i64 {
    block_on(db.call(|c| c.pragma_query_value(None, "user_version", |r| r.get(0)))).unwrap()
}

fn titles(db: &Db) -> Vec<String> {
    block_on(db.call(|c| {
        let mut q = c.prepare("SELECT title FROM todos ORDER BY id")?;
        let rows = q.query_map([], |r| r.get(0))?.collect();
        rows
    }))
    .unwrap()
}

#[test]
fn a_call_runs_on_the_database_thread_and_returns_its_result() {
    let db = Db::memory().migrations(TODOS);
    let thread = block_on(db.call(|c| {
        c.execute("INSERT INTO todos (title) VALUES (?1)", ["Buy milk"])?;
        Ok(std::thread::current().name().map(String::from))
    }))
    .unwrap();
    assert_eq!(thread.as_deref(), Some("morpho-sqlite :memory:"));
    assert_eq!(titles(&db), ["Buy milk"]);
    assert_eq!(db.path(), ":memory:");
}

#[test]
fn calls_run_in_the_order_they_were_made() {
    let db = Db::memory().migrations(TODOS);
    // Made from two clones without awaiting in between.
    let calls: Vec<_> = (0..50)
        .map(|i| {
            let db = db.clone();
            db.call(move |c| c.execute("INSERT INTO todos (title) VALUES (?1)", [i.to_string()]))
        })
        .collect();
    for call in calls.into_iter().rev() {
        assert_eq!(block_on(call).unwrap(), 1);
    }
    let expected: Vec<String> = (0..50).map(|i| i.to_string()).collect();
    assert_eq!(titles(&db), expected);
}

#[test]
fn migrations_run_once_and_new_ones_run_on_the_next_open() {
    let path = temp_db("app.db");
    {
        let db = Db::open(&path).migrations(TODOS);
        assert_eq!(version(&db), 1);
        block_on(db.call(|c| c.execute("INSERT INTO todos (title) VALUES ('kept')", []))).unwrap();
    }
    // The same list again: nothing runs (CREATE TABLE twice would fail).
    let db = Db::open(&path).migrations(TODOS);
    assert_eq!(version(&db), 1);
    assert_eq!(titles(&db), ["kept"]);
    drop(db);

    // One more at the end, with two statements.
    let more = [
        TODOS[0],
        "ALTER TABLE todos ADD COLUMN note TEXT; UPDATE todos SET note = 'added';",
    ];
    let db = Db::open(&path).migrations(&more);
    assert_eq!(version(&db), 2);
    let note: String =
        block_on(db.call(|c| c.query_row("SELECT note FROM todos", [], |r| r.get(0)))).unwrap();
    assert_eq!(note, "added");
}

#[test]
fn a_failed_migration_is_rolled_back_and_every_call_reports_it() {
    let path = temp_db("broken.db");
    let list = [
        TODOS[0],
        "CREATE TABLE tags (name TEXT); INSERT INTO nowhere VALUES (1);",
    ];
    let db = Db::open(&path).migrations(&list);
    for _ in 0..2 {
        match block_on(db.call(|_| Ok(()))) {
            Err(Error::Migration { number: 2, source }) => {
                let message = source.to_string();
                assert!(message.contains("nowhere"), "{message}")
            }
            other => panic!("expected migration 2 to fail, got {other:?}"),
        }
    }
    drop(db);
    // Migration 1 stayed, migration 2 left nothing behind.
    let db = Db::open(&path);
    assert_eq!(version(&db), 1);
    let tags: i64 = block_on(db.call(|c| {
        c.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name = 'tags'",
            [],
            |r| r.get(0),
        )
    }))
    .unwrap();
    assert_eq!(tags, 0);
}

#[test]
fn a_database_from_a_newer_app_is_refused() {
    let path = temp_db("newer.db");
    let newer = Db::open(&path).migrations(&[TODOS[0], "CREATE TABLE tags (name TEXT)"]);
    // Dropping a `Db` does not wait for its queue: wait here, so the newer
    // app's migrations are in the file before it opens again.
    assert_eq!(version(&newer), 2);
    drop(newer);
    let db = Db::open(&path).migrations(TODOS);
    let e = block_on(db.call(|_| Ok(()))).unwrap_err();
    assert!(
        matches!(
            e,
            Error::TooNew {
                version: 2,
                known: 1
            }
        ),
        "{e:?}"
    );
    assert_eq!(
        e.to_string(),
        "the database is at version 2, newer than this app's 1 migrations"
    );
}

#[test]
fn wal_and_foreign_keys_are_on() {
    let db = Db::open(temp_db("pragmas.db")).migrations(&[
        "CREATE TABLE lists (id INTEGER PRIMARY KEY);
         CREATE TABLE items (id INTEGER PRIMARY KEY, list INTEGER NOT NULL REFERENCES lists(id));",
    ]);
    let mode: String =
        block_on(db.call(|c| c.pragma_query_value(None, "journal_mode", |r| r.get(0)))).unwrap();
    assert_eq!(mode, "wal");
    let e = block_on(db.call(|c| c.execute("INSERT INTO items (list) VALUES (?1)", params![7])))
        .unwrap_err();
    assert!(e.to_string().contains("FOREIGN KEY"), "{e}");
}

#[test]
fn a_relative_path_is_in_the_data_folder() {
    let db = Db::open("relative-test.db");
    let expected = morpho_core::paths::data_dir().join("relative-test.db");
    assert_eq!(db.path(), expected.display().to_string());
    block_on(db.call(|_| Ok(()))).unwrap();
    assert!(expected.exists());
}

#[test]
fn a_database_that_cannot_open_fails_every_call() {
    // A folder where the file should be.
    let path = temp_db("folder.db");
    std::fs::create_dir_all(&path).unwrap();
    let db = Db::open(&path).migrations(TODOS);
    let e = block_on(db.call(|_| Ok(()))).unwrap_err();
    assert!(matches!(e, Error::Open { .. }), "{e:?}");
    assert!(e.to_string().starts_with("could not open"), "{e}");
    // SQLite's own error, kept for the caller to inspect.
    let source = std::error::Error::source(&e).expect("a cause");
    assert!(
        source
            .downcast_ref::<morpho_sqlite::rusqlite::Error>()
            .is_some(),
        "{source:?}"
    );
}

#[test]
fn a_panic_is_raised_where_the_call_is_awaited_and_the_database_goes_on() {
    let db = Db::memory().migrations(TODOS);
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        block_on(db.call(|c| -> rusqlite_result::Result<()> {
            let tx = c.transaction()?;
            tx.execute("INSERT INTO todos (title) VALUES ('rolled back')", [])?;
            panic!("in the closure");
        }))
    }));
    let message = panicked.unwrap_err();
    assert_eq!(message.downcast_ref::<&str>(), Some(&"in the closure"));
    assert!(titles(&db).is_empty());
    block_on(db.call(|c| c.execute("INSERT INTO todos (title) VALUES ('after')", []))).unwrap();
    assert_eq!(titles(&db), ["after"]);
}

mod rusqlite_result {
    pub use morpho_sqlite::rusqlite::Result;
}

#[test]
fn a_view_awaits_a_call_in_a_task() {
    let db = Db::memory().migrations(TODOS);
    block_on(db.call(|c| c.execute("INSERT INTO todos (title) VALUES ('From SQLite')", [])))
        .unwrap();
    let root = component(move || {
        let title = state(String::from("loading"));
        let db = db.clone();
        text(title.get()).task(async move {
            let first: String = db
                .call(|c| c.query_row("SELECT title FROM todos", [], |r| r.get(0)))
                .await
                .unwrap();
            title.set(first);
        })
    });
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    let start = Instant::now();
    loop {
        let shown: Vec<String> = app
            .frame()
            .commands()
            .iter()
            .filter_map(|c| match c {
                DrawCmd::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        if shown == ["From SQLite"] {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "still {shown:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

// Live queries.

/// Frames until the app draws `want`, for up to 5 s.
fn shows(app: &mut App, want: &[&str]) {
    let start = Instant::now();
    loop {
        let shown: Vec<String> = app
            .frame()
            .commands()
            .iter()
            .filter_map(|c| match c {
                DrawCmd::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        if shown == want {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "still {shown:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Waits for every call made so far (and the refresh after each).
fn settle(db: &Db) {
    block_on(db.call(|_| Ok(()))).unwrap();
}

fn insert(db: &Db, title: &'static str) {
    block_on(db.call(move |c| c.execute("INSERT INTO todos (title) VALUES (?1)", [title])))
        .unwrap();
}

/// A view that lists the titles from a live query, counting its runs.
fn watching(db: &Db, runs: Arc<AtomicU32>, shown: State<bool>) -> App {
    let db = db.clone();
    let root = component(move || {
        let db = db.clone();
        let runs = runs.clone();
        shown.get().then(move || {
            component(move || {
                let runs = runs.clone();
                let titles = db.watch(move |c| {
                    runs.fetch_add(1, Ordering::SeqCst);
                    let mut q = c.prepare_cached("SELECT title FROM todos ORDER BY id")?;
                    let rows: morpho_sqlite::rusqlite::Result<Vec<String>> =
                        q.query_map([], |r| r.get(0))?.collect();
                    rows
                });
                let line = titles.with(|t| match t {
                    None => "loading".to_owned(),
                    Some(Ok(all)) if all.is_empty() => "(none)".to_owned(),
                    Some(Ok(all)) => all.join(", "),
                    Some(Err(e)) => e.to_string(),
                });
                text(line)
            })
        })
    });
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app
}

const WITH_OTHER: &[&str] = &[
    "CREATE TABLE todos (id INTEGER PRIMARY KEY, title TEXT NOT NULL, done INTEGER NOT NULL DEFAULT 0);
     CREATE TABLE other (id INTEGER PRIMARY KEY)",
];

#[test]
fn a_live_query_runs_again_when_its_table_changes() {
    let db = Db::memory().migrations(WITH_OTHER);
    insert(&db, "a");
    let runs = Arc::new(AtomicU32::new(0));
    let mut app = watching(&db, runs.clone(), State::new(true));
    shows(&mut app, &["a"]);

    insert(&db, "b");
    shows(&mut app, &["a, b"]);
    assert_eq!(runs.load(Ordering::SeqCst), 2);

    // Another table: not run again.
    block_on(db.call(|c| c.execute("INSERT INTO other DEFAULT VALUES", []))).unwrap();
    settle(&db);
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[test]
fn a_transaction_runs_it_once_and_a_rollback_not_at_all() {
    let db = Db::memory().migrations(WITH_OTHER);
    let runs = Arc::new(AtomicU32::new(0));
    let mut app = watching(&db, runs.clone(), State::new(true));
    shows(&mut app, &["(none)"]);

    block_on(db.call(|c| {
        let tx = c.transaction()?;
        for i in 0..100 {
            tx.execute("INSERT INTO todos (title) VALUES (?1)", [i.to_string()])?;
        }
        tx.commit()
    }))
    .unwrap();
    settle(&db);
    assert_eq!(runs.load(Ordering::SeqCst), 2);

    block_on(db.call(|c| {
        let tx = c.transaction()?;
        tx.execute("DELETE FROM todos", [])?;
        tx.rollback()
    }))
    .unwrap();
    settle(&db);
    assert_eq!(
        runs.load(Ordering::SeqCst),
        2,
        "rolled back: nothing changed"
    );
}

#[test]
fn a_live_query_ends_with_its_component() {
    let db = Db::memory().migrations(WITH_OTHER);
    let runs = Arc::new(AtomicU32::new(0));
    let shown = State::new(true);
    let mut app = watching(&db, runs.clone(), shown);
    shows(&mut app, &["(none)"]);
    shown.set(false);
    shows(&mut app, &[]);
    settle(&db);

    insert(&db, "after");
    settle(&db);
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

#[test]
fn a_live_query_on_a_failed_database_shows_the_error() {
    let db = Db::memory().migrations(&["NOT SQL"]);
    let runs = Arc::new(AtomicU32::new(0));
    let mut app = watching(&db, runs.clone(), State::new(true));
    let start = Instant::now();
    loop {
        let shown: Vec<String> = app
            .frame()
            .commands()
            .iter()
            .filter_map(|c| match c {
                DrawCmd::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        if shown.len() == 1 && shown[0] != "loading" {
            assert!(shown[0].contains("migration 1"), "{shown:?}");
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "still {shown:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(runs.load(Ordering::SeqCst), 0);
}
