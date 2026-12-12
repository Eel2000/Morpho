# API overview

This document describes the shape of Morpho's API: how views, state, modifiers, layout and asynchronous work fit together, and why they are designed this way. The [guide](guide.md) teaches the same API step by step, and the [API reference](https://docs.rs/morpho-ui) documents each item. How the API is implemented is described in [Architecture](architecture.md).

**Contents**

1. [Design principles](#1-design-principles)
2. [Components and state](#2-components-and-state)
3. [Deferred reads](#3-deferred-reads)
4. [Bindings](#4-bindings)
5. [Layout](#5-layout)
6. [Modifiers](#6-modifiers)
7. [Control flow](#7-control-flow)
8. [Lists](#8-lists)
9. [Events and gestures](#9-events-and-gestures)
10. [Services](#10-services)
11. [Asynchronous work and threads](#11-asynchronous-work-and-threads)
12. [Navigation and presentation](#12-navigation-and-presentation)
13. [Theming](#13-theming)
14. [Previews](#14-previews)
15. [A complete screen](#15-a-complete-screen)
16. [Trade-offs](#16-trade-offs)

## 1. Design principles

Morpho takes its vocabulary from SwiftUI and its layout and update model from Jetpack Compose.

| Aspect | Choice |
|---|---|
| Views | Values built by functions: `text`, `button`, `vstack`. Names follow SwiftUI |
| Children | Tuples: `vstack((a, b, c))`, so each child keeps its own type |
| Modifiers | Chained methods, as in SwiftUI, stored as one ordered list per control, as in Compose |
| Updates | Recomposition with skipping: a component runs again when state it read changes, and is skipped when its parameters are unchanged. Deferred reads (`rx!`) update a single property without running the component |
| Layout | Compose's model: constraints go down, sizes come up, each child is measured once |
| Styling | Material 3 on Android and Cupertino on iOS, chosen at run time |
| Rendering | Every control is drawn with Skia; a later version may host native controls for some of them |

Five rules guide the API:

1. **The user interface is a function of state.** A component is a plain Rust function marked `#[component]`. Ordinary Rust (`format!`, `if`, `match`, iterators) works in its body.
2. **Handles are `Copy`.** State, navigators and similar handles are small identifiers, so closures can capture them with `move` without cloning.
3. **Unchanged work is skipped.** Components whose parameters are equal are skipped, and only properties that changed reach the controls.
4. **Modifiers read in order.** `.padding(16.0).background(color).corner_radius(12.0)` describes a card from the inside out.
5. **The shortest code is correct.** Cancelling work when a view disappears, returning to the UI thread and avoiding the keyboard are the default behaviour, not extra code.

## 2. Components and state

```rust
#[component]
fn counter() -> impl View {
    let count = state(0);                               // kept across runs

    vstack((
        text(format!("Taps: {}", count.get())),         // read here: the component runs again on change
        button("Tap", move || count.update(|c| *c += 1)),
        (count.get() >= 10).then(|| text("Ten taps")),  // ordinary control flow
    ))
}

#[component]
fn todo_row(todo: Todo) -> impl View {                  // skipped while `todo` is unchanged
    hstack((text(todo.title), spacer()))
}
```

- **Recomposition.** A component's function runs again when state it read has changed, at most once per frame. Parents run before their children.
- **Skipping.** A component whose parameters all compare equal (`PartialEq`) to their previous values is skipped. Callback parameters (`impl Fn`) never prevent skipping; a call always reaches the most recent closure.
- **Minimal updates.** The new views are compared with the previous ones by type and property; properties that did not change cost nothing.
- **Plain functions.** A function without `#[component]` that returns a view is allowed. It belongs to the scope of the component that calls it.

### Remembered values

| Function | Meaning | Compose / SwiftUI equivalent |
|---|---|---|
| `state(initial)` | An observable value, kept across runs | `remember { mutableStateOf() }` / `@State` |
| `derived(\|\| ..)` | A cached value computed from other state; its readers run again only when the result changes | `derivedStateOf` |
| `remember(\|\| ..)` | Any value, kept across runs, not observable | `remember { }` |
| `key(id, \|\| view)` | Attaches remembered values to an item, so they follow it when a list is reordered | `key(id) { }` / `.id()` |

Remembered values are identified by the position of the call. In a loop whose items change, wrap each item in `key(..)` or use `for_each` or `list`, which are keyed.

### `State<T>`

`State<T>` is `Copy` and `!Send`: it lives on the UI thread.

| Method | Meaning |
|---|---|
| `get()` | Returns a clone of the value, and subscribes the reader |
| `with(\|v\| ..)` | Reads the value by reference, and subscribes the reader. For values that are expensive to clone |
| `with_untracked(\|v\| ..)` | Reads the value without subscribing |
| `set(v)` | Replaces the value and notifies its readers |
| `update(\|v\| ..)` | Changes the value in place and notifies its readers |
| `try_get()` | Like `get`, but returns `None` when the owning component has been removed |
| `sender()` | Returns a `StateSender<T>`, which other threads use to set or update the value |

## 3. Deferred reads

Reading state in a component's function makes the component run again when the state changes. For values that change often, such as a counter shown in one text, a property can instead take a closure: reading state inside the closure updates only that property, without running the component. This is Compose's *deferred state read*.

`text` accepts any `IntoReactive<String>`:

- a value: `text("Static")`, `text(format!(..))`;
- a `State<T>` or a `Derived<T>` whose `T` implements `Display`: `text(count)`;
- a closure: `text(move || ..)`.

`rx!` is shorthand for a formatting closure:

```rust
text(rx!("Taps: {count}"))          // move || format!("Taps: {count}")
```

`progress_value` accepts a fraction, a `State<f32>`, a `Derived<f32>` or a closure in the same way, and a tab's badge is a closure. Deferred reads are an optimisation: code that reads state in the component's function is also correct.

## 4. Bindings

A `State<T>` is its own binding, like `$value` in SwiftUI. Controls that edit a value take the state and write to it:

```rust
text_field(email).placeholder("Email").keyboard(Keyboard::Email)
secure_field(password)
toggle("Dark mode", dark)
slider(volume, 0.0..=1.0)
picker(sort, [("Newest", Sort::Newest), ("Oldest", Sort::Oldest)])
```

## 5. Layout

Names follow SwiftUI; layout follows Jetpack Compose. Details are in [Architecture](architecture.md).

```rust
vstack((a, b, c)).spacing(8.0).alignment(Align::Start)          // Compose: Column
hstack((a, spacer(), b))                                         // Compose: Row
zstack((background, foreground)).alignment(Alignment::CENTER)    // Compose: Box
```

Children are tuples of up to ten views; larger groups are written as nested tuples, which are flattened into the same container. A `Vec` of views and the rows of `for_each` are also accepted.

### Size and position

| Modifier | Effect | Compose equivalent |
|---|---|---|
| `.size(w, h)`, `.width(w)`, `.height(h)` | A fixed size | `Modifier.size`, `width`, `height` |
| `.fill_max_width()`, `.fill_max_height()`, `.fill_max_size()` | All the space the parent allows | `Modifier.fillMaxWidth()` and others |
| `.weight(w)` | A share of the space left in a stack | `Modifier.weight` |
| `.align(Alignment::..)` | Placement inside the parent | `Modifier.align` |
| `.offset(x, y)` | Moves the view without changing the layout | `Modifier.offset` |
| `.padding(all)`, `.padding_insets(insets)` | Space around the view | `Modifier.padding` |

### Inside stacks

```rust
hstack((
    icon(Icon::Person).icon_size(40.0),
    vstack((text(name).font(Font::Headline), text(status))).weight(1.0),   // the remaining width
    button("Follow", follow),
))
.spacing(12.0)
.alignment(Align::Center)
.padding(16.0)
.fill_max_width()
```

- `.weight(w)` gives a child a share of the space left along the stack's axis. `spacer()` is an empty child with a weight of 1.
- `.spacing(gap)` or `.arrangement(Arrangement::..)` (`Start`, `Center`, `End`, `SpaceBetween`, `SpaceAround`, `SpaceEvenly`) distribute the children along the main axis.
- `.alignment(Align::..)` on the stack aligns the children on the cross axis; `.align(..)` on one child overrides it.

### Custom layouts

A `LayoutPolicy` measures and places the children of a custom container. Each child may be measured only once per pass, as in Compose:

```rust
#[derive(Clone, PartialEq)]
struct EqualWidthRow;

impl LayoutPolicy for EqualWidthRow {
    fn layout(&self, children: &mut LayoutChildren<'_>, constraints: Constraints) -> Size {
        let n = children.len().max(1) as f32;
        let width = constraints.max_w / n;
        let mut height: f32 = 0.0;
        for i in 0..children.len() {
            let size = children.measure(i, Constraints::new(width, width, 0.0, constraints.max_h));
            children.place(i, i as f32 * width, 0.0);
            height = height.max(size.height);
        }
        Size::new(constraints.max_w, height)
    }
}

layout((text("A"), text("B"), text("C")), EqualWidthRow)
```

`flow(children)` is a ready-made layout that wraps its children onto new lines.

## 6. Modifiers

Modifiers are methods available on every view:

```rust
text("Hello")
    .font(Font::Title)
    .color(colors().primary)
    .padding(16.0)
    .background(colors().surface_container)
    .corner_radius(12.0)
```

- **Order matters**, and reads like SwiftUI: each modifier applies to everything written before it. `.padding(16.0).background(..)` draws the background behind the text and the padding, which makes a card; `.background(..).padding(16.0)` draws it behind the text only.
- **Storage.** Each control holds one ordered list of modifiers. Modifiers do not create additional nodes in the tree.
- **Reason.** A later version may host native controls. A native control would receive its modifier list, apply what the platform supports (padding, background, corner radius) to the native view, and draw the rest with Skia, so each modifier maps to one operation.

A reusable combination of modifiers is an ordinary function:

```rust
fn card(content: impl View) -> impl View {
    content
        .padding(16.0)
        .background(colors().surface_container_low)
        .corner_radius(12.0)
        .shadow(Shadow::soft())
}

card(text("Hello"))
```

## 7. Control flow

Control flow is ordinary Rust in the component's function:

```rust
#[component]
fn profile_screen(id: u64) -> impl View {
    let load = state(Load::Loading);

    vstack((
        show_banner.get().then(banner),               // `if` without `else`: Option<V>
        match load.get() {                            // several branches: .any()
            Load::Loading => progress().any(),
            Load::Ready(user) => profile_card(user).any(),
            Load::Failed(error) => error_view(error).any(),
        },
    ))
    .task(async move { load.set(fetch_profile(id).await.into()) })
}
```

- `condition.then(|| view)` returns an `Option<V>`, which shows the view or nothing.
- `.any()` erases a view's type, so that the arms of a `match` have the same type.
- When the branch changes, the previous view is removed, with its state and tasks, and the new one is built.

## 8. Lists

```rust
list(todos.get(), |t| t.id, todo_row)        // lazy: only the visible rows are built
for_each(tags.get(), |t| t.clone(), chip)    // every row is built: for short lists
```

Rows are keyed. Each row is a component: it is built when its key is new, rebuilt when its item changed, and skipped otherwise. In an ordinary loop, wrap each item in `key(id, || view)`.

## 9. Events and gestures

```rust
button("Save", save)
view.clickable(move || count.update(|c| *c += 1))   // any view, with the platform's press feedback
text_field(draft).on_submit(add).submit_label(Submit::Done)
list(..).swipe_actions(|t| [button("Delete", ..).role(Role::Destructive)])
list(..).refreshable(move || async move { reload().await })
```

Callbacks that capture only `Copy` handles are themselves `Copy`, and can be passed to several controls.

## 10. Services

Services play the role of SwiftUI's environment and Compose's `CompositionLocal`. They are provided once, where the app is built, and read by any screen:

```rust
pub fn my_app() -> impl IntoRoot {
    app(my_app_root)
        .provide(Db::open("app.db").migrations(MIGRATIONS))
        .provide(Http::new())
}

let db = use_ctx::<Db>();
```

A service is a value that implements `Clone`, and cloning it should be cheap. `view.provide(value)` provides a value to one part of the screen only.

## 11. Asynchronous work and threads

Morpho uses two executors:

1. **The UI executor**, on the main thread, driven by Android's main looper and iOS's main run loop. Code that reads or sets state runs here.
2. **The I/O thread** (`morpho-io`), a single-threaded Tokio runtime for network and file I/O. Each SQLite database has its own thread.

```rust
view.task(async move {
    let profile = background(api::fetch_profile(id)).await;   // runs on the I/O thread
    user.set(profile.into());                                 // back on the UI thread
})

spawn(async move { .. })                                      // a UI task owned by the current component
```

- `.task(future)` starts when the view appears and is cancelled when it disappears. `.task_id(id, future)` also restarts when `id` changes.
- `spawn(future)` in a component's function is cancelled when the component is removed. In a tap handler, the task runs to completion; setting state that no longer exists does nothing.
- `background(future)` runs a `Send` future on the I/O thread and returns a future the UI side can await.

CPU-heavy work and plain threads:

```rust
let thumbnails = compute(move || resize_all(&photos)).await;   // on another thread

let tx = progress.sender();                                     // a Send handle to the state
std::thread::spawn(move || {
    for p in import_files() {
        tx.set(p);                                              // applied on the UI thread; the latest value wins
    }
});
```

`State<T>` cannot leave the UI thread: moving it into another thread does not compile, and `.sender()` is the alternative.

**HTTP** (`morpho-http`) is reqwest with rustls, with certificates verified by the platform's trust store. **SQLite** (`morpho-sqlite`) is rusqlite with the library bundled, on one thread per database, behind an asynchronous API:

```rust
let todos: Vec<Todo> = db
    .call(|c| {
        c.prepare("SELECT id, title, done FROM todos")?
            .query_map([], Todo::from_row)?
            .collect()
    })
    .await?;
```

`paths::data_dir()` is Android's `getFilesDir()` and iOS's Application Support folder.

## 12. Navigation and presentation

```rust
navigation_stack(home()).destination(|route: Route| match route {
    Route::Detail(id) => detail(id).any(),
})

view.navigation_title("Todos")
view.toolbar([button("Add", add)])

let nav = use_navigator::<Route>();       // typed routes: push, pop, pop_to_root, set_path
nav.push(Route::Detail(id));

view.sheet(show_settings, settings_screen)
view.alert(confirm, "Delete this task?", [button("Cancel", || {}).role(Role::Cancel)])
```

The design of navigation, sheets, dialogs and back handling is described in [Navigation and app services](app-basics.md).

## 13. Theming

- App code uses roles rather than fixed colours: `colors().primary`, `colors().surface`, `colors().on_surface_variant`, and text styles such as `Font::Title` and `Font::Body`. Roles follow the platform's light and dark appearance.
- Each control is split into its behaviour (state, gestures, text editing) and a style that draws it. The theme chooses the style: Material 3 on Android and Cupertino on iOS by default, or one of them everywhere with `Theme::material()` or `Theme::cupertino()`.
- Text uses the system fonts through Skia's font manager (Roboto on Android, San Francisco on iOS), or families bundled with `app(..).font(..)`. Apple's fonts are never bundled into an app.

## 14. Previews

```rust
#[preview]
#[preview(name = "Dark, large text", dark, font_scale = 1.5)]
fn todo_row_preview() -> impl View {
    todo_row(Todo::sample())
}
```

Each `#[preview(..)]` attribute adds one preview of a component. Its options are `name`, `component`, `device`, `width` and `height`, `dark` or `light`, `look` and `font_scale`. The [Visual Studio Code extension](../editors/vscode) shows the previews of each component in a panel beside the code, refreshed on save, and `morpho preview --serve` serves them to it. The design is described in [Previews](preview.md).

## 15. A complete screen

A list of tasks kept in memory: a field to add one, a row that toggles it, a swipe to delete it.

```rust
use morpho_ui::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Todo {
    id: u32,
    title: String,
    done: bool,
}

#[component]
pub fn todo_screen() -> impl View {
    let todos = state(Vec::<Todo>::new());
    let next_id = state(1u32);
    let draft = state(String::new());

    let add = move || {
        let title = draft.get();
        if title.trim().is_empty() {
            return;
        }
        let id = next_id.get();
        next_id.set(id + 1);
        todos.update(|v| v.push(Todo { id, title, done: false }));
        draft.set(String::new());
    };

    vstack((
        hstack((
            text_field(draft)
                .placeholder("What needs doing?")
                .submit_label(Submit::Done)
                .on_submit(add)
                .weight(1.0),
            button("Add", add).disabled(draft.with(|d| d.trim().is_empty())),
        ))
        .spacing(8.0)
        .padding(16.0),
        todos.with(Vec::is_empty).then(|| {
            text("Nothing to do.").color(colors().on_surface_variant).padding(16.0)
        }),
        list(todos.get(), |t| t.id, move |t: Todo| {
            let id = t.id;
            todo_row(t, move || {
                todos.update(|v| {
                    if let Some(t) = v.iter_mut().find(|t| t.id == id) {
                        t.done = !t.done;
                    }
                })
            })
        })
        .swipe_actions(move |t| {
            let id = t.id;
            [button("Delete", move || todos.update(|v| v.retain(|t| t.id != id)))
                .role(Role::Destructive)]
        })
        .weight(1.0),
    ))
    .fill_max_size()
    .navigation_title("Todos")
}

#[component]
fn todo_row(todo: Todo, on_toggle: impl Fn()) -> impl View {   // skipped unless this task changed
    hstack((
        text(todo.title).color(if todo.done {
            colors().on_surface_variant
        } else {
            colors().on_surface
        }),
        spacer(),
        todo.done.then(|| icon(Icon::Check).color(colors().primary)),
    ))
    .padding(16.0)
    .clickable(move || on_toggle())
}
```

The [todo sample](../examples/todo) is a complete version of this screen, with the tasks stored in SQLite, a details screen, a sheet to create a task and filters.

## 16. Trade-offs

- `vstack((..))` needs double parentheses, because the children are one tuple argument.
- The arms of a `match` need `.any()`, because Rust requires one type per expression; SwiftUI hides this with `@ViewBuilder`.
- Remembered values follow the position of the call, so loops that create state need `key(..)`, as in Compose.
- `#[component]` is the only attribute in everyday use, and `rx!` the only macro; the rest of the API is ordinary functions and methods.
