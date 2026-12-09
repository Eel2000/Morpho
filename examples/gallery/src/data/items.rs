use morpho_sqlite::rusqlite::Result;
use morpho_sqlite::{params, Connection, Db};

/// The "SQLite" screen's list, in `gallery.db` in the app's data folder.
/// Numbered by position: only ever add to the end.
pub const MIGRATIONS: &[&str] = &[
    "CREATE TABLE items (id INTEGER PRIMARY KEY, title TEXT NOT NULL, done INTEGER NOT NULL DEFAULT 0)",
    "CREATE INDEX items_done ON items (done)",
];

/// The gallery's database, opened on its own thread.
pub fn open() -> Db {
    Db::open("gallery.db").migrations(MIGRATIONS)
}

/// One row of `items`.
#[derive(Clone, PartialEq)]
pub struct Item {
    pub id: i64,
    pub title: String,
    pub done: bool,
}

// The queries run on the database's thread, inside `db.call(..)`.
impl Item {
    pub fn all(c: &Connection) -> Result<Vec<Item>> {
        let mut q = c.prepare_cached("SELECT id, title, done FROM items ORDER BY id")?;
        let rows = q
            .query_map([], |r| {
                Ok(Item {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    done: r.get(2)?,
                })
            })?
            .collect();
        rows
    }

    pub fn add(c: &Connection, title: &str) -> Result<()> {
        c.execute("INSERT INTO items (title) VALUES (?1)", [title])?;
        Ok(())
    }

    pub fn toggle(c: &Connection, id: i64) -> Result<()> {
        c.execute(
            "UPDATE items SET done = NOT done WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn delete(c: &Connection, id: i64) -> Result<()> {
        c.execute("DELETE FROM items WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_done(c: &Connection) -> Result<()> {
        c.execute("DELETE FROM items WHERE done", [])?;
        Ok(())
    }
}

/// How many migrations have run.
pub fn version(c: &Connection) -> Result<i64> {
    c.pragma_query_value(None, "user_version", |r| r.get(0))
}
