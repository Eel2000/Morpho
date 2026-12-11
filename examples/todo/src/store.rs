//! The tasks, kept in `todos.db` in the app's data folder. Every query runs
//! on the database's own thread, inside `db.call(..)`.

use morpho_sqlite::rusqlite::{Result, Row};
use morpho_sqlite::{params, Connection, Db};

/// Numbered by position: only ever add to the end.
pub const MIGRATIONS: &[&str] = &[
    "CREATE TABLE todos (
        id INTEGER PRIMARY KEY,
        title TEXT NOT NULL,
        description TEXT NOT NULL DEFAULT '',
        category INTEGER NOT NULL DEFAULT 0,
        done INTEGER NOT NULL DEFAULT 0
    )",
    // A few tasks the first time the app opens.
    "INSERT INTO todos (title, category, done) VALUES
        ('Buy milk', 2, 0),
        ('Call the bank', 1, 1),
        ('Water the plants', 0, 0),
        ('Book flights', 1, 0)",
];

/// The app's database, opened on its own thread.
pub fn open() -> Db {
    Db::open("todos.db").migrations(MIGRATIONS)
}

/// Titles for the sample tasks "Add many" makes, used in turn.
const TITLES: [&str; 8] = [
    "Buy milk",
    "Call the bank",
    "Water the plants",
    "Book flights",
    "Pay the rent",
    "Read a chapter",
    "Go for a run",
    "Reply to emails",
];

/// What a task is about. Stored as its position in [`Category::ALL`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Category {
    /// Personal matters.
    #[default]
    Personal,
    /// Work.
    Work,
    /// Things to buy.
    Shopping,
    /// Health.
    Health,
}

impl Category {
    /// Every category, in the order the picker shows them.
    pub const ALL: [Category; 4] = [
        Category::Personal,
        Category::Work,
        Category::Shopping,
        Category::Health,
    ];

    /// Its name, for people.
    pub fn label(self) -> &'static str {
        match self {
            Category::Personal => "Personal",
            Category::Work => "Work",
            Category::Shopping => "Shopping",
            Category::Health => "Health",
        }
    }

    fn number(self) -> i64 {
        Category::ALL.iter().position(|&c| c == self).unwrap_or(0) as i64
    }

    /// An unknown number (a newer app's category) reads as the default.
    fn from_number(n: i64) -> Category {
        usize::try_from(n)
            .ok()
            .and_then(|i| Category::ALL.get(i).copied())
            .unwrap_or_default()
    }
}

/// One task.
#[derive(Clone, Debug, PartialEq)]
pub struct Todo {
    /// Its database id.
    pub id: i64,
    /// Its title.
    pub title: String,
    /// More about it; may be empty.
    pub description: String,
    /// Its category.
    pub category: Category,
    /// Whether it is done.
    pub done: bool,
}

/// Which tasks the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Every task.
    All,
    /// The tasks left to do.
    Active,
    /// The tasks done.
    Done,
}

impl Filter {
    /// Every filter, in the order the tabs show them.
    pub const ALL: [Filter; 3] = [Filter::All, Filter::Active, Filter::Done];

    /// Its name, for people.
    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Active => "Active",
            Filter::Done => "Done",
        }
    }

    /// Whether the filter shows `todo`.
    pub fn shows(self, todo: &Todo) -> bool {
        match self {
            Filter::All => true,
            Filter::Active => !todo.done,
            Filter::Done => todo.done,
        }
    }
}

fn from_row(r: &Row<'_>) -> Result<Todo> {
    Ok(Todo {
        id: r.get(0)?,
        title: r.get(1)?,
        description: r.get(2)?,
        category: Category::from_number(r.get(3)?),
        done: r.get(4)?,
    })
}

// The queries. An id is unique while its task exists, which is what the
// list's keys need.
impl Todo {
    /// Every task, oldest first.
    pub fn all(c: &Connection) -> Result<Vec<Todo>> {
        let mut q = c.prepare_cached(
            "SELECT id, title, description, category, done FROM todos ORDER BY id",
        )?;
        let rows = q.query_map([], from_row)?.collect();
        rows
    }

    /// The task with this id, if it exists.
    pub fn get(c: &Connection, id: i64) -> Result<Option<Todo>> {
        let mut q = c.prepare_cached(
            "SELECT id, title, description, category, done FROM todos WHERE id = ?1",
        )?;
        let mut rows = q.query_map(params![id], from_row)?;
        rows.next().transpose()
    }

    /// Adds a task; the title and description are trimmed. Returns its id.
    pub fn add(c: &Connection, title: &str, description: &str, category: Category) -> Result<i64> {
        c.execute(
            "INSERT INTO todos (title, description, category) VALUES (?1, ?2, ?3)",
            params![title.trim(), description.trim(), category.number()],
        )?;
        Ok(c.last_insert_rowid())
    }

    /// Adds `n` sample tasks in one transaction, titles and categories in
    /// turn.
    pub fn add_samples(c: &mut Connection, n: usize) -> Result<()> {
        let tx = c.transaction()?;
        {
            let mut q = tx.prepare_cached("INSERT INTO todos (title, category) VALUES (?1, ?2)")?;
            for i in 0..n {
                q.execute(params![
                    TITLES[i % TITLES.len()],
                    Category::ALL[i % Category::ALL.len()].number()
                ])?;
            }
        }
        tx.commit()
    }

    /// Marks the task done, or not done any more.
    pub fn toggle(c: &Connection, id: i64) -> Result<()> {
        c.execute(
            "UPDATE todos SET done = NOT done WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    /// Deletes the task.
    pub fn delete(c: &Connection, id: i64) -> Result<()> {
        c.execute("DELETE FROM todos WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Removes finished tasks; returns how many.
    pub fn clear_done(c: &Connection) -> Result<usize> {
        c.execute("DELETE FROM todos WHERE done", [])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An in-memory database with every migration run, as `Db` would.
    fn db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        for m in MIGRATIONS {
            c.execute_batch(m).unwrap();
        }
        c
    }

    #[test]
    fn the_first_open_has_the_sample_tasks() {
        let all = Todo::all(&db()).unwrap();
        assert_eq!(all.len(), 4);
        assert_eq!(all[1].title, "Call the bank");
        assert_eq!(all[1].category, Category::Work);
        assert_eq!(all.iter().filter(|t| t.done).count(), 1);
    }

    #[test]
    fn adding_toggling_deleting_and_clearing() {
        let c = db();
        let id = Todo::add(&c, "  Dentist ", " Tuesday 10:00\n", Category::Health).unwrap();
        let task = Todo::get(&c, id).unwrap().unwrap();
        assert_eq!(task.title, "Dentist");
        assert_eq!(task.description, "Tuesday 10:00");
        assert_eq!(task.category, Category::Health);
        assert!(!task.done);

        Todo::toggle(&c, id).unwrap();
        assert!(Todo::get(&c, id).unwrap().unwrap().done);
        assert_eq!(
            Todo::clear_done(&c).unwrap(),
            2,
            "the sample's done task too"
        );
        assert_eq!(Todo::get(&c, id).unwrap(), None);

        let first = Todo::all(&c).unwrap()[0].id;
        Todo::delete(&c, first).unwrap();
        assert_eq!(Todo::all(&c).unwrap().len(), 2);
    }

    #[test]
    fn samples_are_added_in_one_go() {
        let mut c = db();
        Todo::add_samples(&mut c, 100).unwrap();
        let all = Todo::all(&c).unwrap();
        assert_eq!(all.len(), 104);
        assert_eq!(all[4].title, "Buy milk");
        assert_eq!(all[5].category, Category::Work);
    }

    #[test]
    fn filters() {
        let all = Todo::all(&db()).unwrap();
        let count = |f: Filter| all.iter().filter(|t| f.shows(t)).count();
        assert_eq!(
            (
                count(Filter::All),
                count(Filter::Active),
                count(Filter::Done)
            ),
            (4, 3, 1)
        );
    }

    #[test]
    fn an_unknown_category_reads_as_personal() {
        let c = db();
        c.execute("INSERT INTO todos (title, category) VALUES ('x', 9)", [])
            .unwrap();
        let x = Todo::all(&c).unwrap().pop().unwrap();
        assert_eq!(x.category, Category::Personal);
    }
}
