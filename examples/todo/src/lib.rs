//! The Morpho todo sample: a list kept in memory, a `Vec<Todo>` inside one
//! `State`, shown in a lazy stack.
//!
//! - "Add task" appends a task (titles come from a short list until text
//!   input lands in M2); "Add 1,000" appends many, to scroll a long list.
//! - Each row marks its task done or deletes it.
//! - All / Active / Done filter the list; "Clear done" removes finished tasks.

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

/// One task.
#[derive(Clone, Debug, PartialEq)]
pub struct Todo {
    pub id: u32,
    pub title: String,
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
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Todo {
            id,
            title: title.into(),
            done: false,
        });
        id
    }

    /// Adds a task titled from [`TITLES`], in turn.
    pub fn add_next(&mut self) -> u32 {
        let title = TITLES[(self.next_id as usize - 1) % TITLES.len()];
        self.add(title)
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

    let (visible, left, total) = todos.with(|t| (t.visible(filter.get()), t.left(), t.items.len()));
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
        text("Todos")
            .font_size(28.0)
            .bold()
            .padding_insets(Insets::new(20.0, 16.0, 20.0, 4.0)),
        hstack((
            text(format!("{left} left of {total}")).color(MUTED),
            spacer(),
            button("Clear done", move || todos.update(Todos::clear_done))
                .background(DANGER_LIGHT)
                .color(DANGER)
                .corner_radius(8.0),
        ))
        .alignment(Align::Center)
        .padding_insets(Insets::new(20.0, 0.0, 16.0, 12.0)),
        hstack((
            button("Add task", move || {
                todos.update(|t| {
                    t.add_next();
                })
            })
            .background(ACCENT)
            .corner_radius(8.0)
            .weight(1.0),
            button("Add 1,000", move || {
                todos.update(|t| {
                    for _ in 0..1000 {
                        t.add_next();
                    }
                })
            })
            .background(ACCENT_LIGHT)
            .color(ACCENT)
            .corner_radius(8.0),
        ))
        .spacing(8.0)
        .padding_insets(Insets::symmetric(16.0, 0.0)),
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
    .fill_max_size()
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
    hstack((
        text(format!("#{id}  {}", todo.title))
            .font_size(17.0)
            .color(title)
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
    }
}
