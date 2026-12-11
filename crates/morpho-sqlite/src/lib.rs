//! SQLite for Morpho apps (docs/app-basics.md §10).
//!
//! Each [`Db`] owns one thread, and that thread owns the connection.
//! [`Db::call`] sends a closure there and returns a future the UI thread
//! awaits. Calls run one at a time in the order they were made, so there is
//! a single writer and never `SQLITE_BUSY` from within the app.
//!
//! ```no_run
//! # use morpho_sqlite::{Db, Connection};
//! # async fn demo() -> morpho_sqlite::Result<()> {
//! let db = Db::open("todos.db").migrations(&[
//!     "CREATE TABLE todos (id INTEGER PRIMARY KEY, title TEXT NOT NULL, done INTEGER NOT NULL DEFAULT 0)",
//! ]);
//! let titles: Vec<String> = db
//!     .call(|c| {
//!         let mut q = c.prepare("SELECT title FROM todos ORDER BY id")?;
//!         let rows = q.query_map([], |row| row.get(0))?.collect();
//!         rows
//!     })
//!     .await?;
//! # Ok(()) }
//! ```
//!
//! [`Db::watch`] keeps a query's result in a `State` and runs it again
//! whenever a table it read changes: a live query.

use std::cell::RefCell;
use std::collections::HashSet;
use std::fmt;
use std::future::Future;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::thread;

use morpho_core::runtime::{remember, state, State, StateSender};
use rusqlite::hooks::{Action, AuthAction, AuthContext, Authorization};

pub use rusqlite::{
    self, named_params, params, Connection, OptionalExtension, Params, Row, Transaction,
};

/// What can go wrong with a database.
#[derive(Debug)]
pub enum Error {
    /// A call's closure returned an error.
    Sqlite(rusqlite::Error),
    /// The database could not be opened, or set up (WAL, foreign keys).
    /// Every call returns this error.
    Open {
        /// The database file.
        path: String,
        /// Why: an I/O error making its folder, or SQLite's error. Shared,
        /// since every call returns it again.
        source: Arc<dyn std::error::Error + Send + Sync>,
    },
    /// Migration `number` (counted from 1) failed and was rolled back.
    /// The database stays at the version before it, and every call returns
    /// this error.
    Migration {
        /// The migration, counted from 1 (0: reading the version failed).
        number: usize,
        /// SQLite's error. Shared, since every call returns it again.
        source: Arc<rusqlite::Error>,
    },
    /// The database records more migrations than this app has: it was
    /// written by a newer version of the app.
    TooNew {
        /// The migrations the database records.
        version: usize,
        /// The migrations this app has.
        known: usize,
    },
    /// A [`Db::watch`] query panicked. It runs again on the next change.
    WatchPanicked,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Sqlite(e) => write!(f, "{e}"),
            Error::Open { path, source } => write!(f, "could not open {path}: {source}"),
            Error::Migration { number, source } => {
                write!(f, "migration {number} failed: {source}")
            }
            Error::TooNew { version, known } => write!(
                f,
                "the database is at version {version}, newer than this app's {known} migrations"
            ),
            Error::WatchPanicked => write!(f, "the live query panicked"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Sqlite(e) => Some(e),
            Error::Open { source, .. } => Some(&**source),
            Error::Migration { source, .. } => Some(&**source),
            Error::TooNew { .. } | Error::WatchPanicked => None,
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Sqlite(e)
    }
}

impl Error {
    /// The same error again, for each call after the database failed to
    /// open or migrate. (`rusqlite::Error` is not `Clone`, and is never
    /// what is kept.)
    fn again(&self) -> Self {
        match self {
            Error::Sqlite(e) => Error::Open {
                path: String::new(),
                source: Arc::new(std::io::Error::other(e.to_string())),
            },
            Error::Open { path, source } => Error::Open {
                path: path.clone(),
                source: Arc::clone(source),
            },
            Error::Migration { number, source } => Error::Migration {
                number: *number,
                source: Arc::clone(source),
            },
            Error::TooNew { version, known } => Error::TooNew {
                version: *version,
                known: *known,
            },
            Error::WatchPanicked => Error::WatchPanicked,
        }
    }
}

/// A `Result` whose error is this crate's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// The connection, or why there is none.
type Conn = Result<Connection, Error>;
/// Why a database could not be opened: any error.
type BoxError = Box<dyn std::error::Error + Send + Sync>;
type Job = Box<dyn FnOnce(&mut Conn) + Send>;

/// A database, owned by its own thread. Cheap to clone: clones share the
/// thread and the connection. When the last clone is dropped, the thread
/// finishes the calls already made, then closes the connection; the drop
/// itself does not wait for them.
#[derive(Clone)]
pub struct Db {
    jobs: mpsc::Sender<Job>,
    path: Arc<str>,
}

impl Db {
    /// Opens (or creates) a database file. A relative path is inside
    /// [`morpho_core::paths::data_dir`]; missing folders are created.
    /// WAL mode and foreign keys are turned on.
    ///
    /// Opening happens on the database's thread, so this returns at once;
    /// if it fails, every call returns [`Error::Open`].
    pub fn open(path: impl AsRef<Path>) -> Db {
        let path = path.as_ref();
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            morpho_core::paths::data_dir().join(path)
        };
        Db::start(path.display().to_string(), move || {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            Ok(Connection::open(&path)?)
        })
    }

    /// A database in memory, gone when the last clone is dropped: for
    /// previews and tests, as in `.provide(Db::memory())`.
    pub fn memory() -> Db {
        Db::start(":memory:".into(), || Ok(Connection::open_in_memory()?))
    }

    fn start(
        path: String,
        connect: impl FnOnce() -> std::result::Result<Connection, BoxError> + Send + 'static,
    ) -> Db {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let name = format!(
            "morpho-sqlite {}",
            Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone())
        );
        let shown = path.clone();
        thread::Builder::new()
            .name(name)
            .spawn(move || {
                let changed = Arc::new(Mutex::new(HashSet::new()));
                let mut conn = connect()
                    .and_then(|mut c| {
                        setup(&c)
                            .and_then(|()| track_changes(&mut c, &changed))
                            .map(|()| c)
                            .map_err(BoxError::from)
                    })
                    .map_err(|e| Error::Open {
                        path: shown,
                        source: Arc::from(e),
                    });
                // Ends when every `Db` is dropped; the connection closes then.
                for job in inbox {
                    job(&mut conn);
                    if let Ok(c) = &mut conn {
                        refresh_watchers(c, &changed);
                    }
                }
            })
            .expect("could not start a database thread");
        Db {
            jobs,
            path: path.into(),
        }
    }

    /// Runs the migrations this database has not run yet, before any later
    /// call. Migration `n` is `list[n - 1]`; `PRAGMA user_version` records
    /// how many have run. Each runs in its own transaction and may hold
    /// several statements. Only ever add to the end of the list.
    ///
    /// If one fails, it is rolled back and every call returns
    /// [`Error::Migration`].
    pub fn migrations(self, list: &[&str]) -> Db {
        let list: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        self.send(Box::new(move |conn: &mut Conn| {
            if let Ok(c) = conn {
                if let Err(e) = migrate(c, &list) {
                    *conn = Err(e);
                }
            }
        }));
        self
    }

    /// Runs `f` on the database's thread, after every call made before it,
    /// and resolves with its result where it is awaited. Use
    /// `c.transaction()` to make several statements one change.
    ///
    /// A panic in `f` is raised again where the call is awaited; the
    /// database stays usable (an open transaction is rolled back).
    pub fn call<T, F>(&self, f: F) -> Call<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    {
        let slot = Arc::new(Mutex::new(Slot::Waiting(None)));
        let filled = slot.clone();
        self.send(Box::new(move |conn: &mut Conn| {
            let result = match conn {
                Ok(c) => panic::catch_unwind(AssertUnwindSafe(|| f(c).map_err(Error::Sqlite))),
                Err(e) => Ok(Err(e.again())),
            };
            let previous = std::mem::replace(&mut *filled.lock().unwrap(), Slot::Done(result));
            if let Slot::Waiting(Some(waker)) = previous {
                waker.wake();
            }
        }));
        Call { slot }
    }

    /// A live query: runs `query` on the database's thread, keeps its result
    /// in the returned state, and runs it again each time a table it read
    /// changes (once per committed change: a transaction of 1,000 inserts
    /// runs it once). Call it in a component body: the query lives as long
    /// as the component.
    ///
    /// The state is `None` until the first run ends. Read it with `with`:
    ///
    /// ```ignore
    /// let todos = db.watch(|c| Todo::all(c));
    /// let rows = todos.with(|t| match t {
    ///     Some(Ok(all)) => all.clone(),
    ///     _ => Vec::new(),
    /// });
    /// ```
    ///
    /// Which tables it read is recorded on each run, so a query that reads
    /// other tables depending on its data stays correct. Changes made by
    /// another process or connection are not seen.
    pub fn watch<T, F>(&self, query: F) -> State<Watched<T>>
    where
        T: Send + 'static,
        F: Fn(&Connection) -> rusqlite::Result<T> + Send + 'static,
    {
        let db = self.clone();
        let (value, _unwatch) = remember(move || {
            let value = state(None);
            let id = db.start_watch(query, value.sender());
            (value, Rc::new(Unwatch { db, id }))
        });
        value
    }

    fn start_watch<T, F>(&self, query: F, sender: StateSender<Watched<T>>) -> u64
    where
        T: Send + 'static,
        F: Fn(&Connection) -> rusqlite::Result<T> + Send + 'static,
    {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let mut run: Rerun = Box::new(move |conn| match conn {
            Ok(c) => {
                let (result, read) = run_recording_reads(c, &query);
                sender.set(Some(result));
                read
            }
            Err(e) => {
                sender.set(Some(Err(e.again())));
                HashSet::new()
            }
        });
        self.send(Box::new(move |conn: &mut Conn| {
            let read = run(conn.as_mut().map_err(|e| &*e));
            WATCHERS.with(|w| w.borrow_mut().push(Watcher { id, read, run }));
        }));
        id
    }

    /// Where the database is: its file, or `:memory:`.
    pub fn path(&self) -> &str {
        &self.path
    }

    fn send(&self, job: Job) {
        // The thread only stops once every sender is gone, so this cannot fail.
        let _ = self.jobs.send(job);
    }
}

impl fmt::Debug for Db {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Db").field("path", &self.path).finish()
    }
}

/// What a [`Db::watch`] state holds: `None` until the query first ends,
/// then its latest result.
pub type Watched<T> = Option<Result<T>>;

/// Runs a watched query again; returns the tables it read.
type Rerun = Box<dyn FnMut(std::result::Result<&mut Connection, &Error>) -> HashSet<String> + Send>;

/// A live query, on its database's thread.
struct Watcher {
    id: u64,
    /// The tables its last run read.
    read: HashSet<String>,
    run: Rerun,
}

thread_local! {
    /// The live queries of the database whose thread this is.
    static WATCHERS: RefCell<Vec<Watcher>> = const { RefCell::new(Vec::new()) };
}

/// Ends a live query when the component that started it goes.
struct Unwatch {
    db: Db,
    id: u64,
}

impl Drop for Unwatch {
    fn drop(&mut self) {
        let id = self.id;
        self.db.send(Box::new(move |_: &mut Conn| {
            WATCHERS.with(|w| w.borrow_mut().retain(|x| x.id != id));
        }));
    }
}

/// Records the tables each statement writes to, and forgets them when a
/// transaction is rolled back.
fn track_changes(
    c: &mut Connection,
    changed: &Arc<Mutex<HashSet<String>>>,
) -> rusqlite::Result<()> {
    let written = changed.clone();
    c.update_hook(Some(move |_: Action, _: &str, table: &str, _: i64| {
        written.lock().unwrap().insert(table.to_owned());
    }))?;
    let undone = changed.clone();
    c.rollback_hook(Some(move || undone.lock().unwrap().clear()))?;
    Ok(())
}

/// After a call: once nothing is left uncommitted, runs again the live
/// queries that read a table it changed.
fn refresh_watchers(c: &mut Connection, changed: &Mutex<HashSet<String>>) {
    if !c.is_autocommit() {
        return;
    }
    let changed = std::mem::take(&mut *changed.lock().unwrap());
    if changed.is_empty() {
        return;
    }
    WATCHERS.with(|w| {
        for watcher in w.borrow_mut().iter_mut() {
            if !watcher.read.is_disjoint(&changed) {
                watcher.read = (watcher.run)(Ok(&mut *c));
            }
        }
    });
}

/// Runs `query`, recording which tables it reads.
fn run_recording_reads<T>(
    c: &mut Connection,
    query: &impl Fn(&Connection) -> rusqlite::Result<T>,
) -> (Result<T>, HashSet<String>) {
    let read = Arc::new(Mutex::new(HashSet::new()));
    let reads = read.clone();
    // SQLite asks the authorizer while compiling a statement: cached ones
    // were compiled without it, so compile them again.
    c.flush_prepared_statement_cache();
    if let Err(e) = c.authorizer(Some(move |ctx: AuthContext<'_>| {
        if let AuthAction::Read { table_name, .. } = ctx.action {
            reads.lock().unwrap().insert(table_name.to_owned());
        }
        Authorization::Allow
    })) {
        return (Err(Error::Sqlite(e)), HashSet::new());
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| query(&*c)));
    let removed = c.authorizer(None::<fn(AuthContext<'_>) -> Authorization>);
    let result = match (result, removed) {
        (Err(_), _) => Err(Error::WatchPanicked),
        (Ok(r), removed) => r.and_then(|v| removed.map(|()| v)).map_err(Error::Sqlite),
    };
    let read = std::mem::take(&mut *read.lock().unwrap());
    (result, read)
}

fn setup(c: &Connection) -> rusqlite::Result<()> {
    // `journal_mode` answers with the mode it set (`memory` in memory).
    c.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
    c.pragma_update(None, "foreign_keys", true)?;
    Ok(())
}

fn migrate(c: &mut Connection, list: &[String]) -> Result<()> {
    let version: usize = c
        .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
        .map_err(|e| Error::Migration {
            number: 0,
            source: Arc::new(e),
        })? as usize;
    if version > list.len() {
        return Err(Error::TooNew {
            version,
            known: list.len(),
        });
    }
    for (i, sql) in list.iter().enumerate().skip(version) {
        let number = i + 1;
        let mut run = || -> rusqlite::Result<()> {
            let tx = c.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", number as i64)?;
            tx.commit()
        };
        run().map_err(|e| Error::Migration {
            number,
            source: Arc::new(e),
        })?;
    }
    Ok(())
}

enum Slot<T> {
    Waiting(Option<Waker>),
    Done(thread::Result<Result<T>>),
    Taken,
}

/// The future [`Db::call`] returns. Dropping it does not cancel the call:
/// the closure still runs, and its result is dropped.
#[must_use = "a call's result arrives only when it is awaited"]
pub struct Call<T> {
    slot: Arc<Mutex<Slot<T>>>,
}

impl<T> std::fmt::Debug for Call<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Call").finish_non_exhaustive()
    }
}

impl<T> Future for Call<T> {
    type Output = Result<T>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut slot = self.slot.lock().unwrap();
        match std::mem::replace(&mut *slot, Slot::Taken) {
            Slot::Done(Ok(result)) => Poll::Ready(result),
            Slot::Done(Err(panic)) => {
                drop(slot);
                panic::resume_unwind(panic)
            }
            Slot::Waiting(_) => {
                *slot = Slot::Waiting(Some(cx.waker().clone()));
                Poll::Pending
            }
            Slot::Taken => panic!("a database call was polled after it finished"),
        }
    }
}
