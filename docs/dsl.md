# Morpho DSL — V1 design

Status: **Accepted** · Date: 2026-12-02 · Scope: the public API for writing UI in Morpho V1.

How it works inside is described in [architecture.md](https://github.com/Eel2000/Morpho/blob/staging/docs/architecture.md). The list of V1 controls is in [controls.md](controls.md).

This document is the contract the implementation follows. If code and this document disagree, one of them must be changed on purpose.

---

## 1. Context

Morpho is a mobile-first, cross-platform UI framework for Rust.

| Decision | Choice |
|---|---|
| V1 rendering | Skia only (one GPU surface per window) |
| V1 focus | Text rendering, text editing, IME |
| Later | MAUI-style handlers and property mappers for native controls |
| Platforms | Android and iOS, both developed on a Mac (Windows also works for Android and desktop previews) |
| Android host | A small Kotlin `Activity` and IME view; Rust does the real work |
| Reactivity | Smart recomposition (Compose / SwiftUI style) with skipping and typed rebuilds over a retained control tree; fine-grained deferred reads (`rx!`) as a fast path |
| Naming | SwiftUI names: `VStack`, `HStack`, `ZStack`, `Text`, `Button` |
| Children | Plain tuples: `vstack((a, b, c))` |
| Modifiers | SwiftUI-style chaining, stored Compose-style as one ordered list per control |
| Theming | Material on Android, Cupertino on iOS, chosen automatically |
| Layout and measuring | Jetpack Compose's model: constraints down, sizes up, single-pass measurement, modifiers in layout |
| Licence | MIT or Apache-2.0 core (dual, the user's choice); paid dev tools, support and commercial terms (see §18) |
| Crate names | `morpho-*` prefix (see §18) |

## 2. Design rules

1. **UI is a function of state.** A component is a plain function marked `#[component]`; when state it read changes, it runs again (smart recomposition, as in Compose and SwiftUI). Plain Rust (`format!`, `if`, `match`, iterators) works in the body.
2. **Everything you capture is `Copy`.** State and service handles are small arena IDs, so closures never need `.clone()` before them.
3. **Unchanged work is skipped.** Components with equal parameters are skipped, and only changed properties reach the controls.
4. **Modifiers read like sentences.** `.padding(16).background(Color::CARD).corner_radius(12)`
5. **The shortest code is the correct code.** Cancellation, threading and keyboard handling are the default behaviour.

## 3. Components and state

```rust
#[component]
fn counter() -> impl View {
    let count = state(0);                               // remembered across recompositions

    vstack((
        text(format!("Taps: {}", count.get())),         // read in the body: this component recomposes when it changes
        button("Tap", move || count.inc()),
        (count.get() >= 10).then(|| text("🎉 Ten!")),   // plain Rust control flow
    ))
}

#[component]
fn todo_row(todo: Todo) -> impl View {                  // skipped when `todo` equals last time
    hstack((check(todo.done), text(todo.title)))
}
```

How it works (details in [architecture.md](https://github.com/Eel2000/Morpho/blob/staging/docs/architecture.md) §4–5):

- **Recomposition:** a `#[component]` body re-runs when state it read changes, once per frame at most. Parents run before children.
- **Skipping:** a child component whose parameters are equal (`PartialEq`) to last time is skipped. Callbacks never prevent skipping; the latest closure is always used.
- **Only differences reach controls:** the new view value is compared with the previous one by type and property; unchanged properties cost nothing.
- **Plain functions** without `#[component]` are allowed; they belong to the calling component's scope.

### Remembered values

| Function | Meaning | Compose / SwiftUI |
|---|---|---|
| `state(init)` | Observable value kept across recompositions | `remember { mutableStateOf() }` / `@State` |
| `derived(\|\| ..)` | Cached value computed from other state; recomposes readers only when the result changes | `derivedStateOf` |
| `remember(\|\| ..)` | Any value kept across recompositions, not observable | `remember { }` |
| `key(id, \|\| view)` | Keeps remembered values attached to an item when loops reorder | `key(id) { }` / `.id()` |

Remembered values are identified by their call position (`#[track_caller]`). Inside a loop, wrap the item in `key(..)` or use a keyed `list` / `for_each`; debug builds report unkeyed loops whose length changes.

### State methods

`State<T>` is `Copy`, `!Send`, and lives on the main thread.

| Method | Meaning |
|---|---|
| `get()` | Copy or clone out the value (tracked). For small values. |
| `with(\|v\| ..)` | Borrow the value without copying (tracked). For large values. |
| `set(v)` | Replace the value and notify. |
| `update(\|v\| ..)` | Change the value in place and notify. |
| `inc()` / `dec()` | Numbers. |
| `toggle()` | `bool`. |
| `push(x)` / `remove(i)` / `retain(f)` | `Vec`. |
| `take()` | Return the value and leave `Default` behind, e.g. read and clear a text field. |

`State<T>` implements `Display` when `T: Display`; formatting it reads the current value and is tracked.

## 4. Fast path: deferred reads with `rx!`

Normal code reads state in the body and lets the component recompose. For values that change very often (scroll offsets, animations, progress, timers), a property can instead take a closure. Reading state inside the closure updates **only that property**, without re-running the component (Compose's "defer state reads").

Controls take `impl IntoReactive<T>`, which is implemented for:

- plain values: `text("Static")`, `text(format!(..))`
- state: `text(count)` (a deferred read of `count`)
- closures: `text(move || ...)`

`rx!` is shorthand for a deferred-read closure:

```rust
rx!("Taps: {count}")              // => move || format!("Taps: {count}")
rx!(draft.with(String::is_empty)) // => move || draft.with(String::is_empty)

progress_value(rx!(download.get()))             // updates the bar only; the screen does not recompose
image(photo).offset(rx!((0.0, -scroll.get() * 0.5)))  // parallax without recomposition
```

`rx!` is an optimisation, never required for correctness.

## 5. Two-way binding

A `State<T>` is its own binding (SwiftUI's `$value`):

```rust
text_field(email).placeholder("Email").keyboard(Keyboard::Email)
secure_field(password)
toggle("Dark mode", dark)
slider(volume, 0.0..=1.0)
```

## 6. Layout and children

Names follow SwiftUI; layout and measuring follow Jetpack Compose (constraints down, sizes up, each child measured once). Details in [architecture.md](https://github.com/Eel2000/Morpho/blob/staging/docs/architecture.md) §7.

```rust
vstack((a, b, c)).spacing(8).alignment(Alignment::Leading)    // Compose: Column
hstack((a, spacer(), b))                                       // Compose: Row
zstack((background, foreground)).alignment(Alignment::Center)  // Compose: Box
```

- Children are tuples. `View` is implemented for tuples up to 16; larger groups nest.
- Possible later sugar, not in V1: `vstack![a, b, c]`.

### Sizing

| Modifier | Compose equivalent |
|---|---|
| `.size(48)`, `.size((w, h))` | `Modifier.size(..)` |
| `.width(120)`, `.height(40)` | `Modifier.width(..)`, `height(..)` |
| `.size_in(min, max)`, `.width_in(..)`, `.height_in(..)` | `Modifier.sizeIn(..)` |
| `.fill_max_width()`, `.fill_max_height()`, `.fill_max_size()` (optionally a fraction: `.fill_max_width_fraction(0.5)`) | `Modifier.fillMaxWidth()` ... |
| `.wrap_content_size()` | `Modifier.wrapContentSize()` |
| `.aspect_ratio(16.0 / 9.0)` | `Modifier.aspectRatio(..)` |
| `.width(Intrinsic::Max)`, `.height(Intrinsic::Min)` | `Modifier.width(IntrinsicSize.Max)` ... |
| `.offset(x, y)` | `Modifier.offset(..)` |

### Inside stacks

```rust
hstack((
    image(Icon::Avatar).size(40),
    vstack((text(name).font(Font::Headline), text(status))).weight(1.0), // takes the remaining width
    button(Icon::More, menu),
))
.spacing(12)
.alignment(Alignment::CenterVertically)
.padding(16)
.fill_max_width()
```

- `.weight(w)`: share of the leftover space along the stack's axis. `spacer()` is an empty child with `weight(1.0)`.
- `.spacing(8)` or `.arrangement(Arrangement::SpaceBetween | SpaceAround | SpaceEvenly | Center | End)` on the main axis.
- `.alignment(..)` on the stack for the cross axis; `.align(..)` on one child overrides it.
- In `zstack`, `.align(Alignment::BottomEnd)` positions one child, and `.match_parent_size()` makes a child exactly the stack's size (for overlays and scrims).
- Weights inside a scroll direction are ignored, with a debug warning.

### Custom layouts

```rust
fn equal_width_row(children: impl Views) -> impl View {
    layout(children, |measurables, constraints| {
        let w = constraints.max_w / measurables.len() as f32;
        let placeables: Vec<_> = measurables
            .map(|m| m.measure(Constraints::fixed_width(w).with_height(constraints.height_range())))
            .collect();
        let h = placeables.iter().map(|p| p.height()).fold(0.0, f32::max);
        Layout::new(constraints.max_w, h, move |place| {
            for (i, p) in placeables.iter().enumerate() {
                place.at(p, i as f32 * w, 0.0);
            }
        })
    })
}
```

Each child may be measured only once (`measure` consumes the measurable), as in Compose.

## 7. Modifiers

Modifiers are chained on any view:

```rust
text("Hello")
    .font(Font::Title)
    .foreground(Color::PRIMARY)
    .padding(16)
    .background(Color::CARD)
    .corner_radius(12)
```

- **Order matters**, and reads like SwiftUI: each modifier wraps everything before it. `.padding(16).background(..)` puts the background behind the text *and* the padding (a card); `.background(..).padding(16)` puts it behind the text only. Internally this is Compose's modifier chain applied outermost-first (architecture.md §7).
- **Storage:** each control holds one ordered modifier list. Modifiers do not create wrapper nodes.
- **Why:** a future native handler receives one control plus its list. It applies what the platform supports (padding, background, corner radius) to the native view and draws the rest with Skia. Each modifier is therefore one mapper entry.

### Custom modifiers

A custom modifier is a plain function, applied with `.apply`:

```rust
fn card(v: impl View) -> impl View {
    v.padding(16).background(Color::CARD).corner_radius(12).shadow(Shadow::SMALL)
}

text("Hello").apply(card)
```

## 8. Control flow

Control flow is plain Rust in the component body:

```rust
#[component]
fn profile_screen(id: u64) -> impl View {
    let load = state(Load::Loading);

    vstack((
        show_banner.get().then(|| banner()),          // `if` without else: Option<V>

        match load.get() {                            // several branches: .any()
            Load::Loading   => progress().any(),
            Load::Ready(u)  => profile_card(u).any(),
            Load::Failed(e) => error_view(e).any(),
        },

        if compact { compact_footer().left() } else { full_footer().right() }, // two branches, no allocation
    ))
    .task(async move { load.set(fetch_profile(id).await.into()) })
}
```

- `cond.then(|| view)` gives `Option<V>`: shown or not.
- `.left()` / `.right()` give `Either<A, B>` for two branches without allocation.
- `.any()` erases the type so `match` arms agree. It is also used at component boundaries to keep generic types, and compile times, small.
- When the branch changes, the old subtree is removed (its state and tasks are dropped) and the new one is built.

## 9. Lists

```rust
list(todos, |t| t.id, todo_row)     // lazy: only on-screen rows exist
for_each(tags, |t| t.clone(), chip) // eager: for short lists
```

Rows are keyed. Each row is its own recomposition scope: a row is rebuilt when its key is new or its value changed, and skipped otherwise. For a plain loop in a body, use `key(id, || view)` around each item.

## 10. Events and gestures

```rust
button("Save", save)
button(Icon::Plus, add)
view.clickable(move || count.inc())   // built: any view, with the Material press ripple
view.on_long_press(..)
text_field(draft).on_submit(add).submit_label(Submit::Done)
row.swipe_actions((button("Delete", delete).role(Role::Destructive),))
```

Because callbacks capture only `Copy` handles, they are themselves `Copy` and can be reused (`add` above is used twice).

## 11. Services and context

SwiftUI's `@Environment` / Compose's `CompositionLocal`:

```rust
app(root)
    .provide(Db::open("app.db").migrations(MIGRATIONS))
    .provide(Api::new(BASE_URL))
    .run();

let db = use_ctx::<Db>(); // Copy handle
```

## 12. Async

Two executors:

1. **UI executor** on the main thread, driven by Android's main looper and iOS's main run loop. Code that reads or sets state runs here.
2. **Background runtime:** one single-threaded Tokio runtime thread for I/O, plus one dedicated SQLite thread.

```rust
.task(async move {
    let result = background(api::get_user(id)).await; // runs on the I/O thread
    user.set(result.into());                          // back on the main thread
})

spawn(async move { ... }) // UI-executor task owned by the current view
```

- `.task` starts when the view appears and is **cancelled when it disappears**.
- `spawn` tasks started in a component body are also cancelled when the component is removed. Started in a tap handler, they run to their end; setting state that is gone does nothing.
- `background(fut)` runs `fut` on the background runtime and returns a future the UI side can await.

### Threads and heavy work

Details in [architecture.md](https://github.com/Eel2000/Morpho/blob/staging/docs/architecture.md) §11.

```rust
let thumbs = compute(move || resize_all(&photos)).await;   // CPU work on the worker pool

let progress_tx = progress.sender();                        // Send handle to a State
std::thread::spawn(move || {
    for p in import_files() { progress_tx.set(p); }          // applied on the UI thread, latest value per frame
});
```

`State<T>` cannot leave the main thread; trying to move it into another thread is a compile error that points to `.sender()`.

### HTTP

`reqwest` with `rustls` and `rustls-platform-verifier` (system trust store). Shipped as an optional crate.

### SQLite

`rusqlite` with `bundled`, on one dedicated thread behind an async API (single writer). Shipped as an optional crate.

```rust
let todos: Vec<Todo> = db.call(|c| {
    c.prepare("SELECT id, title, done FROM todos")?
     .query_map([], Todo::from_row)?
     .collect()
}).await?;
```

`paths::data_dir()` maps to Android's `getFilesDir()` and iOS's Application Support folder.

## 13. Navigation and presentation

```rust
navigation_stack(home())
view.navigation_title("Todos")
view.toolbar(button(Icon::Plus, add))
view.sheet(show_settings, settings_screen)
let nav = use_navigator::<Route>(); // typed routes; push, pop, pop_to_root, set_path
nav.push(Route::Detail(id));
```

Design and decisions: [app-basics.md](https://github.com/Eel2000/Morpho/blob/staging/docs/app-basics.md) §3.

## 14. Theming

- Semantic tokens only in app code: `Color::PRIMARY`, `Color::SECONDARY`, `Color::CARD`, `Font::Title`, `Font::Body`.
- Each control is split into **behaviour** (state, gestures, text editing) and a **style** that paints it. The platform picks the style: Material 3 on Android, Cupertino on iOS.
- V1 gives full platform styles to `Button`, `TextField`, `Toggle` and navigation bars; other controls share a neutral style at first.
- Fonts: system fonts through Skia's font manager (Roboto on Android, San Francisco via CoreText on iOS). Apple fonts are never bundled.

## 15. Previews

```rust
#[preview]
fn todo_row_preview() -> impl View {
    todo_row(Todo::sample())
}
```

Each `#[preview(..)]` is one preview of the component; options: `name`, `component`, `device`, `width` and `height`, `dark` or `light`, `look`, `font_scale`. Previews are docked in VS Code, a panel per component: a CodeLens above each `#[preview]` opens it beside the editor, with the device, light and dark, Material and Cupertino side by side, live and refreshed on save. `morpho preview` opens the same previews in a standalone desktop window (Windows or Mac) for other editors. Both use the same Skia renderer; this is the foundation for hot reload later. Design in [preview.md](https://github.com/Eel2000/Morpho/blob/staging/docs/preview.md).

## 16. Complete example

```rust
use morpho::prelude::*;

#[derive(Clone, PartialEq)]
struct Todo { id: i64, title: String, done: bool }

fn main() {
    app(|| navigation_stack(todo_screen()))
        .provide(Db::open("todos.db").migrations(MIGRATIONS))
        .run();
}

#[component]
fn todo_screen() -> impl View {
    let db    = use_ctx::<Db>();
    let todos = state(Vec::<Todo>::new());
    let draft = state(String::new());

    let add = move || spawn(async move {
        let title = draft.take();
        if title.trim().is_empty() { return; }
        if let Ok(todo) = db.call(move |c| Todo::insert(c, &title)).await {
            todos.push(todo);
        }
    });

    vstack((
        hstack((
            text_field(draft)
                .placeholder("What needs doing?")
                .submit_label(Submit::Done)
                .on_submit(add),
            button(Icon::Plus, add).disabled(draft.with(String::is_empty)),
        ))
        .spacing(8),

        list(todos, |t| t.id, move |t| todo_row(t).on_tap(move || toggle_done(db, todos, t.id))),

        todos.with(Vec::is_empty).then(|| {
            text("Nothing to do 🎉").foreground(Color::SECONDARY)
        }),
    ))
    .padding(16)
    .navigation_title("Todos")
    .task(async move {
        todos.set(db.call(Todo::all).await.unwrap_or_default());
    })
}

#[component]
fn todo_row(todo: Todo) -> impl View {   // skipped unless this todo changed
    hstack((
        image(if todo.done { Icon::CheckCircle } else { Icon::Circle }),
        text(todo.title).strikethrough(todo.done),
        spacer(),
    ))
    .padding_vertical(8)
}
```

## 17. Known trade-offs

- `vstack((...))` uses double parentheses. Optional `vstack![...]` may be added later.
- `match` arms need `.any()` (or `.left()` / `.right()`) because Rust requires one type per expression; SwiftUI hides this with `@ViewBuilder`.
- `#[component]` is the one attribute in everyday use; `rx!` is an optional optimisation. Everything else is ordinary function calls.
- Remembered values follow call position, so loops that create state need `key(..)`, as in Compose (debug builds report misuse).

## 18. Business and packaging decisions

Settled on 2026-12-02.

### Licence and paid parts

- **Core framework:** MIT or Apache-2.0, at the user's option (dual-licensed since 2026-12-11, like Rust's own crates; Apache-2.0 adds a patent grant). Free for everyone, including commercial apps.
- **Paid:**
  - developer tools: hot reload, visual inspector, advanced previews;
  - support contracts and commercial terms for companies.
- **Not paid:** pro widgets and cloud iOS builds are not planned for now.
- **Possible later:** a paid licence for companies, depending on how the Rust community responds.
  - Code already released under MIT (or MIT or Apache-2.0) stays so forever, so a company licence could only apply to new versions.
  - To keep that option open, decide before the first public release, and require a Contributor License Agreement (CLA) from outside contributors. Without a CLA, their code cannot be relicensed.

### Name and crates

The framework is called **Morpho**, after the blue morpho butterfly: it "morphs" per platform (Material on Android, Cupertino on iOS) and later from Skia-drawn to native controls. Earlier working names were "Rusty" and "Butterfly".

Checked on crates.io on 2026-12-02:

| Name | Status |
|---|---|
| `morpho` | Taken: a blog generator, last updated 2022 |
| `morpho-ui`, `morpho-core`, `morpho-skia`, `morpho-android`, `morpho-ios`, `morpho-http`, `morpho-sqlite`, `morpho-cli` | Free |

Proposed layout:

| Crate | Contents |
|---|---|
| `morpho-ui` | Umbrella crate apps depend on. Its library name is set to `morpho`, so code writes `use morpho::prelude::*`. |
| `morpho-core` | State, views, modifiers, layout seam, handler traits. No Skia, no platform code. |
| `morpho-skia` | Skia backend: handlers, text layout, Material and Cupertino styles. |
| `morpho-android`, `morpho-ios` | Platform hosts: windowing, input, IME bridges, lifecycle. |
| `morpho-http` | Optional: `reqwest` + `rustls`. |
| `morpho-sqlite` | Optional: `rusqlite` on a dedicated thread, live queries. |

To do before publishing: reserve these names with placeholder releases, optionally ask the owner of `morpho` about transferring it, and run a trademark search on the name.

### HTTP and SQLite

Optional crates (`morpho-http`, `morpho-sqlite`). The core has no networking or database dependencies.

### Live queries

Free, part of `morpho-sqlite`. A query's state refreshes automatically when its tables change, using SQLite's change notifications.
