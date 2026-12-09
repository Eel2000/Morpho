//! The Morpho todo sample: a list kept in memory, a `Vec<Todo>` inside one
//! `State`, shown in a lazy stack.
//!
//! - "New task" opens a sheet with a form: a title, a description and a
//!   category. "Add many" offers to append 100 or 1,000 sample tasks (a
//!   confirmation dialog), to scroll a long list.
//! - Each row marks its task done or deletes it.
//! - All / Active / Done filter the list; "Clear done" asks first (an
//!   alert), then removes finished tasks.

use morpho_core::prelude::*;

const ACCENT: Color = Color::rgb(0x51, 0x2B, 0xD4);
const ACCENT_LIGHT: Color = Color::rgb(0xEE, 0xE8, 0xFB);
const ROW: Color = Color::rgb(0xF6, 0xF5, 0xF8);
const MUTED: Color = Color::rgb(0x8A, 0x86, 0x93);
const INK: Color = Color::rgb(0x1C, 0x1B, 0x1F);
const DANGER: Color = Color::rgb(0xC6, 0x28, 0x28);
const DANGER_LIGHT: Color = Color::rgb(0xFB, 0xE9, 0xE9);

/// Titles for new tasks, used in turn.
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

/// What a task is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    Personal,
    Work,
    Shopping,
    Health,
}

impl Category {
    pub const ALL: [Category; 4] = [
        Category::Personal,
        Category::Work,
        Category::Shopping,
        Category::Health,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Personal => "Personal",
            Category::Work => "Work",
            Category::Shopping => "Shopping",
            Category::Health => "Health",
        }
    }

    /// Text colour and fill of its chip.
    fn colors(self) -> (Color, Color) {
        match self {
            Category::Personal => (Color::rgb(0x51, 0x2B, 0xD4), Color::rgb(0xEE, 0xE8, 0xFB)),
            Category::Work => (Color::rgb(0x0B, 0x57, 0xD0), Color::rgb(0xE3, 0xEE, 0xFD)),
            Category::Shopping => (Color::rgb(0x9A, 0x5B, 0x00), Color::rgb(0xFD, 0xF0, 0xDC)),
            Category::Health => (Color::rgb(0x1B, 0x7F, 0x3A), Color::rgb(0xE3, 0xF5, 0xE8)),
        }
    }
}

/// One task.
#[derive(Clone, Debug, PartialEq)]
pub struct Todo {
    pub id: u32,
    pub title: String,
    pub description: String,
    pub category: Category,
    pub done: bool,
}

/// Which tasks the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Active,
    Done,
}

impl Filter {
    fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Active => "Active",
            Filter::Done => "Done",
        }
    }

    fn shows(self, todo: &Todo) -> bool {
        match self {
            Filter::All => true,
            Filter::Active => !todo.done,
            Filter::Done => todo.done,
        }
    }
}

/// The whole list, kept in memory: a `Vec` and the next id to hand out.
#[derive(Clone, Debug, PartialEq)]
pub struct Todos {
    pub items: Vec<Todo>,
    next_id: u32,
}

impl Todos {
    pub fn new() -> Self {
        Todos {
            items: Vec::new(),
            next_id: 1,
        }
    }

    /// A few tasks to start with, the second one done.
    pub fn sample() -> Self {
        let mut todos = Todos::new();
        for _ in 0..4 {
            todos.add_next();
        }
        todos.toggle(2);
        todos
    }

    pub fn add(&mut self, title: impl Into<String>) -> u32 {
        self.add_task(title, "", Category::default())
    }

    /// Adds a task; the title and description are trimmed.
    pub fn add_task(
        &mut self,
        title: impl Into<String>,
        description: impl Into<String>,
        category: Category,
    ) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Todo {
            id,
            title: title.into().trim().to_owned(),
            description: description.into().trim().to_owned(),
            category,
            done: false,
        });
        id
    }

    /// Adds a task titled from [`TITLES`], in turn, with categories in turn.
    pub fn add_next(&mut self) -> u32 {
        let n = self.next_id as usize - 1;
        let title = TITLES[n % TITLES.len()];
        self.add_task(title, "", Category::ALL[n % Category::ALL.len()])
    }

    pub fn toggle(&mut self, id: u32) {
        if let Some(todo) = self.items.iter_mut().find(|t| t.id == id) {
            todo.done = !todo.done;
        }
    }

    pub fn remove(&mut self, id: u32) {
        self.items.retain(|t| t.id != id);
    }

    pub fn clear_done(&mut self) {
        self.items.retain(|t| !t.done);
    }

    pub fn left(&self) -> usize {
        self.items.iter().filter(|t| !t.done).count()
    }

    pub fn visible(&self, filter: Filter) -> Vec<Todo> {
        self.items
            .iter()
            .filter(|t| filter.shows(t))
            .cloned()
            .collect()
    }
}

impl Default for Todos {
    fn default() -> Self {
        Todos::new()
    }
}

#[component]
pub fn todo_app() -> impl View {
    let todos = state(Todos::sample());
    let filter = state(Filter::All);
    let adding = state(false);
    let clearing = state(false);
    let adding_many = state(false);

    let (left, total) = todos.with(|t| (t.left(), t.items.len()));
    let done = total - left;
    let add_many = move |n: usize| {
        move || {
            todos.update(|t| {
                for _ in 0..n {
                    t.add_next();
                }
            })
        }
    };

    vstack((
        text("Todos")
            .font_size(28.0)
            .bold()
            .padding_insets(Insets::new(20.0, 16.0, 20.0, 4.0)),
        hstack((
            text(format!("{left} left of {total}")).color(MUTED),
            spacer(),
            button("Clear done", move || clearing.set(true))
                .background(DANGER_LIGHT)
                .color(DANGER)
                .corner_radius(8.0),
        ))
        .alignment(Align::Center)
        .padding_insets(Insets::new(20.0, 0.0, 16.0, 12.0)),
        hstack((
            button("New task", move || adding.set(true))
                .background(ACCENT)
                .corner_radius(8.0)
                .weight(1.0),
            button("Add many", move || adding_many.set(true))
                .background(ACCENT_LIGHT)
                .color(ACCENT)
                .corner_radius(8.0),
        ))
        .spacing(8.0)
        .padding_insets(Insets::symmetric(16.0, 0.0)),
        list(todos, filter).weight(1.0),
    ))
    .fill_max_size()
    .sheet(adding, move || {
        new_task_form(todos, adding).padding_insets(Insets::new(20.0, 0.0, 20.0, 16.0))
    })
    .alert(
        clearing,
        "Clear done tasks?",
        [
            button("Cancel", || {}).role(Role::Cancel),
            button("Clear", move || todos.update(Todos::clear_done)).role(Role::Destructive),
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

/// The filters and the list.
fn list(todos: State<Todos>, filter: State<Filter>) -> impl View {
    let visible = todos.with(|t| t.visible(filter.get()));
    let empty = visible.is_empty().then(|| {
        text(match filter.get() {
            Filter::Done => "Nothing done yet",
            _ => "Nothing to do",
        })
        .color(MUTED)
        .text_align(TextAlign::Center)
        .padding(32.0)
        .fill_max_width()
    });
    vstack((
        hstack((
            filter_button(Filter::All, filter.get(), move || filter.set(Filter::All)),
            filter_button(Filter::Active, filter.get(), move || {
                filter.set(Filter::Active)
            }),
            filter_button(Filter::Done, filter.get(), move || filter.set(Filter::Done)),
        ))
        .spacing(6.0)
        .padding_insets(Insets::new(16.0, 12.0, 16.0, 12.0)),
        empty,
        scroll(
            lazy_vstack(visible, |t| t.id, move |t| todo_row(t, todos))
                .spacing(8.0)
                .padding_insets(Insets::new(16.0, 0.0, 16.0, 16.0)),
        )
        .weight(1.0),
    ))
}

/// The form for a new task, in a sheet: title, description and category.
/// "Add" adds the task and closes the sheet.
#[component]
fn new_task_form(todos: State<Todos>, adding: State<bool>) -> impl View {
    let title = state(String::new());
    let description = state(String::new());
    let category = state(Category::default());
    let tried = state(false);

    let save = move || {
        let t = title.get();
        if t.trim().is_empty() {
            tried.set(true);
            return;
        }
        todos.update(|list| {
            list.add_task(t, description.get(), category.get());
        });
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
    let (ink, fill) = this.colors();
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

/// One task: its title, a button that marks it done (or not) and one that
/// deletes it. A lazy row: its body runs again only when its task changes.
fn todo_row(todo: Todo, todos: State<Todos>) -> impl View {
    let id = todo.id;
    let (title, toggle, toggle_fill, toggle_label) = if todo.done {
        (MUTED, "Undo", ACCENT_LIGHT, ACCENT)
    } else {
        (INK, "Done", ACCENT, Color::WHITE)
    };
    let (chip_ink, chip_fill) = todo.category.colors();
    let description = (!todo.description.is_empty())
        .then(|| text(todo.description.clone()).font_size(14.0).color(MUTED));
    hstack((
        vstack((
            text(format!("#{id}  {}", todo.title))
                .font_size(17.0)
                .color(title),
            description,
            text(todo.category.label())
                .font_size(12.0)
                .bold()
                .color(chip_ink)
                .padding_insets(Insets::symmetric(8.0, 3.0))
                .background(chip_fill)
                .corner_radius(10.0),
        ))
        .spacing(4.0)
        .weight(1.0),
        button(toggle, move || todos.update(|t| t.toggle(id)))
            .background(toggle_fill)
            .color(toggle_label)
            .corner_radius(8.0),
        button("Delete", move || todos.update(|t| t.remove(id)))
            .background(DANGER_LIGHT)
            .color(DANGER)
            .corner_radius(8.0),
    ))
    .spacing(8.0)
    .alignment(Align::Center)
    .padding_insets(Insets::new(14.0, 8.0, 8.0, 8.0))
    .background(ROW)
    .corner_radius(10.0)
    .fill_max_width()
}

// The Android and iOS entry points. Desktop uses src/main.rs.
#[cfg(target_os = "android")]
morpho_android::main!(todo_app);
#[cfg(target_os = "ios")]
morpho_ios::main!(todo_app);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_toggling_and_removing() {
        let mut todos = Todos::new();
        let a = todos.add("a");
        let b = todos.add("b");
        assert_eq!((a, b), (1, 2));
        todos.toggle(a);
        assert_eq!(todos.left(), 1);
        assert_eq!(todos.visible(Filter::Done).len(), 1);
        assert_eq!(todos.visible(Filter::Active)[0].id, b);
        todos.remove(b);
        assert_eq!(todos.items.len(), 1);
        todos.clear_done();
        assert!(todos.items.is_empty());
        // Ids are never reused, so lazy rows keep unique keys.
        assert_eq!(todos.add("c"), 3);
    }

    #[test]
    fn the_sample_has_one_task_done() {
        let todos = Todos::sample();
        assert_eq!(todos.items.len(), 4);
        assert_eq!(todos.left(), 3);
        assert_eq!(todos.items[1].title, "Call the bank");
        assert_eq!(todos.items[1].category, Category::Work);
    }

    #[test]
    fn tasks_from_the_form_are_trimmed() {
        let mut todos = Todos::new();
        let id = todos.add_task("  Dentist ", " Tuesday 10:00\n", Category::Health);
        let task = &todos.items[0];
        assert_eq!(task.id, id);
        assert_eq!(task.title, "Dentist");
        assert_eq!(task.description, "Tuesday 10:00");
        assert_eq!(task.category, Category::Health);
    }
}
