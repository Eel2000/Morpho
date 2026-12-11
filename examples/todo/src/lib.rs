//! The Morpho todo sample, M3's goal (docs/app-basics.md §1): tasks kept in
//! SQLite, so they are still there when the app opens again.
//!
//! - The list is a `list`: drag a row to the left for Done and Delete (a
//!   full swipe deletes), pull it down to read the database again.
//! - Tap a task to open it on its own screen, in a `navigation_stack`.
//! - "New" in the bar opens a sheet with a form; "Add many" appends 100 or
//!   1,000 sample tasks (a confirmation dialog), to scroll a long list.
//! - All / Active / Done filter the list; "Clear done" asks first (an
//!   alert).
//!
//! Every change is a `db.call(..)` on the database's thread; the list reads
//! the table again after each one.

mod store;

use morpho_core::prelude::*;
use morpho_core::view::IntoRoot;
use morpho_sqlite::{Connection, Db};

pub use store::{Category, Filter, Todo};

const ACCENT: Color = Color::rgb(0x51, 0x2B, 0xD4);
const ACCENT_LIGHT: Color = Color::rgb(0xEE, 0xE8, 0xFB);
const MUTED: Color = Color::rgb(0x8A, 0x86, 0x93);
const INK: Color = Color::rgb(0x1C, 0x1B, 0x1F);
const DANGER: Color = Color::rgb(0xC6, 0x28, 0x28);
const DANGER_LIGHT: Color = Color::rgb(0xFB, 0xE9, 0xE9);

/// Text colour and fill of a category's chip.
fn chip_colors(category: Category) -> (Color, Color) {
    match category {
        Category::Personal => (Color::rgb(0x51, 0x2B, 0xD4), Color::rgb(0xEE, 0xE8, 0xFB)),
        Category::Work => (Color::rgb(0x0B, 0x57, 0xD0), Color::rgb(0xE3, 0xEE, 0xFD)),
        Category::Shopping => (Color::rgb(0x9A, 0x5B, 0x00), Color::rgb(0xFD, 0xF0, 0xDC)),
        Category::Health => (Color::rgb(0x1B, 0x7F, 0x3A), Color::rgb(0xE3, 0xF5, 0xE8)),
    }
}

/// What the navigation stack can push.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// The task with this id.
    Task(i64),
}

/// The tasks as last read from the database.
#[derive(Clone, Debug, PartialEq)]
pub enum Loaded {
    /// Not read yet.
    Waiting,
    /// The tasks, in order.
    Ready(Vec<Todo>),
    /// The database could not be read: what went wrong.
    Failed(String),
}

/// The screens' shared view of the database: what was last read, and a
/// counter bumped after each change so it is read again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tasks {
    loaded: State<Loaded>,
    changes: State<u32>,
}

impl Tasks {
    /// Runs `f` on the database's thread, then reads the tasks again. A
    /// failure shows where the list is.
    fn change<T: Send + 'static>(
        self,
        db: &Db,
        f: impl FnOnce(&mut Connection) -> morpho_sqlite::rusqlite::Result<T> + Send + 'static,
    ) {
        let call = db.call(f);
        spawn(async move {
            match call.await {
                Ok(_) => self.changes.update(|n| *n += 1),
                Err(e) => self.loaded.set(Loaded::Failed(e.to_string())),
            }
        });
    }

    /// Reads every task now.
    async fn load(self, db: Db) {
        self.loaded.set(match db.call(|c| Todo::all(c)).await {
            Ok(all) => Loaded::Ready(all),
            Err(e) => Loaded::Failed(e.to_string()),
        });
    }

    fn todos(self) -> Vec<Todo> {
        match self.loaded.get() {
            Loaded::Ready(all) => all,
            _ => Vec::new(),
        }
    }
}

/// The app with its database: what the platforms start.
pub fn todo() -> impl IntoRoot {
    app(todo_app).provide(store::open())
}

/// The list at the root of a navigation stack; a task opens on its own
/// screen. The tasks are read here, so both screens show the same ones.
#[component]
pub fn todo_app() -> impl View {
    let db = use_ctx::<Db>();
    let tasks = Tasks {
        loaded: state(Loaded::Waiting),
        changes: state(0u32),
    };
    navigation_stack(todo_screen(tasks))
        .destination(move |route: Route| match route {
            Route::Task(id) => task_screen(id, tasks),
        })
        .task_id(tasks.changes.get(), tasks.load(db))
}

/// The list, its filters and counts.
#[component]
fn todo_screen(tasks: Tasks) -> impl View {
    let db = use_ctx::<Db>();
    let nav = use_navigator::<Route>();
    let filter = state(Filter::All);
    let adding = state(false);
    let clearing = state(false);
    let adding_many = state(false);

    let all = tasks.todos();
    let left = all.iter().filter(|t| !t.done).count();
    let done = all.len() - left;
    let visible: Vec<Todo> = all
        .iter()
        .filter(|t| filter.get().shows(t))
        .cloned()
        .collect();

    let note = match tasks.loaded.get() {
        Loaded::Waiting => Some("Loading…".to_owned()),
        Loaded::Failed(e) => Some(e),
        Loaded::Ready(_) if visible.is_empty() => Some(match filter.get() {
            Filter::Done => "Nothing done yet".to_owned(),
            _ => "Nothing to do".to_owned(),
        }),
        Loaded::Ready(_) => None,
    }
    .map(|line| {
        text(line)
            .color(MUTED)
            .text_align(TextAlign::Center)
            .padding(32.0)
            .fill_max_width()
    });

    let (swipe_db, refresh_db, clear_db, many_db) =
        (db.clone(), db.clone(), db.clone(), db.clone());
    let rows = list(
        visible,
        |t| t.id,
        move |t: Todo| {
            let id = t.id;
            todo_row(t).clickable(move || nav.push(Route::Task(id)))
        },
    )
    .swipe_actions(move |t: &Todo| {
        let id = t.id;
        let (delete_db, toggle_db) = (swipe_db.clone(), swipe_db.clone());
        [
            button("Delete", move || {
                tasks.change(&delete_db, move |c| Todo::delete(c, id))
            })
            .role(Role::Destructive),
            button(if t.done { "Undo" } else { "Done" }, move || {
                tasks.change(&toggle_db, move |c| Todo::toggle(c, id))
            }),
        ]
    })
    .refreshable(move || tasks.load(refresh_db.clone()))
    .weight(1.0);

    let add_many = move |n: usize| {
        let db = many_db.clone();
        move || tasks.change(&db, move |c| Todo::add_samples(c, n))
    };

    vstack((
        hstack((
            text(format!("{left} left of {}", all.len())).color(MUTED),
            spacer(),
            button("Clear done", move || clearing.set(true))
                .background(DANGER_LIGHT)
                .color(DANGER)
                .corner_radius(8.0),
        ))
        .alignment(Align::Center)
        .padding_insets(Insets::new(16.0, 12.0, 16.0, 4.0)),
        hstack(
            Filter::ALL
                .iter()
                .map(|&f| filter_button(f, filter.get(), move || filter.set(f)))
                .collect::<Vec<_>>(),
        )
        .spacing(6.0)
        .padding_insets(Insets::new(16.0, 8.0, 16.0, 8.0)),
        note,
        rows,
    ))
    .fill_max_size()
    .navigation_title("Todos")
    .toolbar([
        button("New", move || adding.set(true)),
        button("Add many", move || adding_many.set(true)),
    ])
    .sheet(adding, move || {
        new_task_form(tasks, adding).padding_insets(Insets::new(20.0, 0.0, 20.0, 16.0))
    })
    .alert(
        clearing,
        "Clear done tasks?",
        [
            button("Cancel", || {}).role(Role::Cancel),
            button("Clear", move || {
                tasks.change(&clear_db, |c| Todo::clear_done(c))
            })
            .role(Role::Destructive),
        ],
    )
    .message(match done {
        1 => "The finished task will be removed.".to_owned(),
        n => format!("{n} finished tasks will be removed."),
    })
    .confirmation_dialog(
        adding_many,
        "Add sample tasks",
        [
            button("Add 100", add_many(100)),
            button("Add 1,000", add_many(1000)),
            button("Cancel", || {}).role(Role::Cancel),
        ],
    )
}

/// One task on its own screen: its details, and buttons to mark it done or
/// delete it. Deleting goes back to the list.
#[component]
fn task_screen(id: i64, tasks: Tasks) -> impl View {
    let db = use_ctx::<Db>();
    let nav = use_navigator::<Route>();
    let Some(todo) = tasks.todos().into_iter().find(|t| t.id == id) else {
        return text("This task was deleted.")
            .color(MUTED)
            .padding(32.0)
            .fill_max_size()
            .navigation_title("Task")
            .any();
    };
    let (ink, fill) = chip_colors(todo.category);
    let (toggle_db, delete_db) = (db.clone(), db.clone());
    let description = (!todo.description.is_empty()).then(|| text(todo.description.clone()));
    vstack((
        text(todo.title.clone()).font_size(24.0).bold().color(INK),
        description,
        hstack((
            category_chip_label(todo.category, ink, fill),
            text(if todo.done { "Done" } else { "To do" }).color(MUTED),
        ))
        .spacing(8.0)
        .alignment(Align::Center),
        hstack((
            button(
                if todo.done {
                    "Mark as not done"
                } else {
                    "Mark as done"
                },
                move || tasks.change(&toggle_db, move |c| Todo::toggle(c, id)),
            )
            .background(ACCENT)
            .corner_radius(8.0)
            .weight(1.0),
            button("Delete", move || {
                tasks.change(&delete_db, move |c| Todo::delete(c, id));
                nav.pop();
            })
            .background(DANGER_LIGHT)
            .color(DANGER)
            .corner_radius(8.0),
        ))
        .spacing(8.0),
    ))
    .spacing(14.0)
    .padding(20.0)
    .fill_max_size()
    .navigation_title("Task")
    .any()
}

/// The form for a new task, in a sheet: title, description and category.
/// "Add" saves the task and closes the sheet.
#[component]
fn new_task_form(tasks: Tasks, adding: State<bool>) -> impl View {
    let db = use_ctx::<Db>();
    let title = state(String::new());
    let description = state(String::new());
    let category = state(Category::default());
    let tried = state(false);

    let save = move || {
        let (t, d, cat) = (title.get(), description.get(), category.get());
        if t.trim().is_empty() {
            tried.set(true);
            return;
        }
        tasks.change(&db, move |c| Todo::add(c, &t, &d, cat));
        adding.set(false);
    };
    let missing = (tried.get() && title.with(|t| t.trim().is_empty()))
        .then(|| text("Give the task a title").color(DANGER).font_size(14.0));

    vstack((
        text("New task").font_size(20.0).bold(),
        text("Title").color(MUTED).font_size(14.0),
        text_field(title)
            .placeholder("What needs doing?")
            .capitalization(Capitalization::Sentences)
            .max_length(80)
            .submit_label(Submit::Next)
            .fill_max_width(),
        missing,
        text("Description").color(MUTED).font_size(14.0),
        text_field(description)
            .placeholder("Details (optional)")
            .multiline(3)
            .max_lines(8)
            .fill_max_width(),
        text("Category").color(MUTED).font_size(14.0),
        flow(
            Category::ALL
                .iter()
                .map(|&c| category_chip(c, category.get() == c, move || category.set(c)))
                .collect::<Vec<_>>(),
        )
        .spacing(8.0),
        hstack((
            button("Cancel", move || adding.set(false))
                .background(ACCENT_LIGHT)
                .color(ACCENT)
                .corner_radius(8.0),
            spacer(),
            button("Add", save).background(ACCENT).corner_radius(8.0),
        ))
        .alignment(Align::Center),
    ))
    .spacing(10.0)
    .fill_max_width()
}

/// One choice of category; the chosen one is filled.
#[component]
fn category_chip(this: Category, chosen: bool, on_tap: impl Fn() + 'static) -> impl View {
    let (ink, fill) = chip_colors(this);
    let (fill, label) = if chosen {
        (ink, Color::WHITE)
    } else {
        (fill, ink)
    };
    button(this.label(), on_tap)
        .background(fill)
        .color(label)
        .corner_radius(16.0)
}

/// A category as a small label.
fn category_chip_label(category: Category, ink: Color, fill: Color) -> impl View {
    text(category.label())
        .font_size(12.0)
        .bold()
        .color(ink)
        .padding_insets(Insets::symmetric(8.0, 3.0))
        .background(fill)
        .corner_radius(10.0)
}

#[component]
fn filter_button(this: Filter, selected: Filter, on_tap: impl Fn() + 'static) -> impl View {
    let (fill, label) = if this == selected {
        (ACCENT, Color::WHITE)
    } else {
        (ACCENT_LIGHT, ACCENT)
    };
    button(this.label(), on_tap)
        .background(fill)
        .color(label)
        .corner_radius(8.0)
}

/// One task in the list: its title, description and category. A lazy row:
/// its body runs again only when its task changes.
#[component]
fn todo_row(todo: Todo) -> impl View {
    let (ink, fill) = chip_colors(todo.category);
    let description = (!todo.description.is_empty())
        .then(|| text(todo.description.clone()).font_size(14.0).color(MUTED));
    hstack((
        text(if todo.done { "✓" } else { "○" })
            .font_size(18.0)
            .color(ACCENT)
            // ✓ and ○ differ in width; the titles line up.
            .width(22.0),
        vstack((
            text(todo.title.clone())
                .font_size(17.0)
                .color(if todo.done { MUTED } else { INK }),
            description,
            category_chip_label(todo.category, ink, fill),
        ))
        .spacing(4.0)
        .weight(1.0),
    ))
    .spacing(10.0)
    .alignment(Align::Center)
    .padding_insets(Insets::new(16.0, 10.0, 16.0, 10.0))
    .fill_max_width()
}

// The Android and iOS entry points. Desktop uses src/main.rs.
#[cfg(target_os = "android")]
morpho_android::main!(todo());
#[cfg(target_os = "ios")]
morpho_ios::main!(todo());
