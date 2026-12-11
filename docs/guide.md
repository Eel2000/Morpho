# The Morpho guide

This guide describes Morpho as it is built today. It has two parts. **Learning Morpho** is a step-by-step tutorial that builds a small app, from a first line of text to async work and custom layouts. **Reference** and **How it works** then cover each feature in detail, along with what happens inside the framework.

New to Morpho? [Getting started](getting-started.md) installs the tools and runs an app on your phone first.

The design documents ([dsl.md](dsl.md), [architecture.md](architecture.md), [hosts.md](hosts.md)) describe where Morpho is going. This guide sticks to what you can run now. [progress.md](progress.md) tracks the build pull request by pull request.

**Contents**

- [What works today](#what-works-today)
- [Learning Morpho](#learning-morpho)
  1. [Set up and run the sample](#1-set-up-and-run-the-sample)
  2. [Your first view](#2-your-first-view)
  3. [State and buttons](#3-state-and-buttons)
  4. [Components and their parameters](#4-components-and-their-parameters)
  5. [Layout: stacks and modifiers](#5-layout-stacks-and-modifiers)
  6. [Lists: `for_each`, `key` and `Vec` children](#6-lists-for_each-key-and-vec-children)
  7. [Scrolling](#7-scrolling)
  8. [Reading state cheaply: `derived` and `rx!`](#8-reading-state-cheaply-derived-and-rx)
  9. [Async work](#9-async-work)
  10. [Your own layout](#10-your-own-layout)
  11. [Text fields](#11-text-fields)
  12. [On a phone](#12-on-a-phone)
- [Reference](#reference)
- [How it works](#how-it-works)
- [Limits today](#limits-today)

---

## What works today

| Area | What you get |
|---|---|
| Views | `text`, `button`, `text_field` / `secure_field`, `image`, `spacer`, `vstack` / `hstack` / `zstack`, `scroll`, `for_each`, `lazy_vstack` / `lazy_hstack`, `flow`, `layout(children, policy)`, `Option<V>` branches, tuples and `Vec`s of children |
| Modifiers | padding, size, `fill_max_*`, offset, weight, align, background, border, corner radius, `ignores_safe_area`, `clickable` (with the Material press ripple) |
| State | `state`, `remember`, `derived`, `rx!`, `key(id, \|\| ..)`, owners that free state with its component |
| Components | `#[component] fn` with parameter skipping, generic components, `component(\|\| ..)` inline scopes |
| Async | `spawn`, `.task(..)`, `.task_id(..)`, `compute`, `sleep`, `StateSender` from any thread |
| Input | Taps (with an Android-style ripple on buttons and `.clickable` views), drags, flings and the mouse wheel on scroll containers; typing with the platform keyboard in text fields, with selection, the edit menu and hardware-keyboard shortcuts (checked on Android phones and the iOS simulator) |
| Rendering | Skia on the CPU, logical pixels snapped to device pixels |
| Hosts | Android (thin Kotlin host, phone-tested), iOS (Rust host, simulator-tested). The desktop window is a development preview; V1 is mobile only |
| Tooling | `cargo xtask android run` with hot-swap of the Rust library, `cargo xtask ios run` |

Text fields are new (milestone M2): typing, composition (CJK), autocorrect, the keyboard's action key, a blinking caret, double tap, long press, selection handles with a magnifier, the edit menu (Cut, Copy, Paste, Select all), arrow keys across wrapped lines and hardware-keyboard shortcuts (copy, paste, undo, redo) work.

---

## Learning Morpho

The tutorial builds a small "tags" app step by step. Every snippet compiles against `morpho_core::prelude::*`. Run each step in a desktop window, since that is the fastest loop, then on a phone at the end.

### 1. Set up and run the sample

You need stable Rust. Clone the repository and run the sample in a window:

```bash
git clone https://github.com/Eel2000/Morpho && cd Morpho
cargo run -p counter                              # the MAUI-style sample
cargo run -p morpho-desktop --example tasks       # async work
cargo run -p morpho-desktop --example flow        # wrapping chips
cargo test --workspace
```

A Morpho app is a library crate whose entry point is a function returning a view. To follow along, copy `examples/counter` and keep its `Cargo.toml`. That file makes the library a `cdylib` (for Android) plus a small desktop binary:

```rust
// src/main.rs, the desktop preview
fn main() {
    morpho_desktop::run(my_app::app);
}
```

### 2. Your first view

A view is a value that describes part of the screen. Views are built by functions and combined by stacks:

```rust
use morpho_core::prelude::*;

pub fn app() -> impl View {
    vstack((
        text("Tags").font_size(24.0).bold(),
        text("Nothing here yet").color(Color::TEXT),
    ))
    .spacing(12.0)
    .padding(24.0)
}
```

- `vstack` puts its children one above the other. Its children are a tuple, so they can be different view types.
- `.font_size`, `.bold`, `.color` and `.text_align` style the text itself.
- `.spacing` belongs to the stack. `.padding` is a *modifier*: it wraps any view.

All sizes are **logical pixels** (Android dp, iOS points). The host converts them to device pixels.

### 3. State and buttons

A view that changes needs state. `state(initial)` makes a `State<T>` that belongs to the component running it. Reading it with `.get()` subscribes that component, and setting it schedules a new frame:

```rust
#[component]
pub fn app() -> impl View {
    let taps = state(0);

    vstack((
        text(format!("Tapped {} times", taps.get())),
        button("Tap", move || taps.update(|t| *t += 1)),
    ))
    .spacing(12.0)
    .padding(24.0)
}
```

- `State<T>` is `Copy`, so closures can `move` it in freely.
- `.get()` clones the value; `.with(|v| ..)` borrows it. `.set(v)` replaces it; `.update(|v| ..)` changes it in place.
- `#[component]` turns the function into a **recomposition scope**. When `taps` changes, this function runs again and Morpho updates only what changed in the views it returns.

`state` is `remember(|| State::new(..))`. `remember(|| value)` keeps any value across runs. Identity is the **call order**, as in Jetpack Compose: a `remember` inside an `if` or a loop must run the same number of times on every pass. Section 6 shows what to do when a loop's items change.

### 4. Components and their parameters

Split the page into components. A component's parameters are its *props*:

```rust
#[component]
fn tag_chip(name: String, selected: bool, on_tap: impl Fn()) -> impl View {
    button(name, move || on_tap())
        .background(if selected { Color::PRIMARY } else { Color::rgb(0xEC, 0xE8, 0xF8) })
        .color(if selected { Color::WHITE } else { Color::PRIMARY })
        .corner_radius(16.0)
}
```

- When the parent runs again and every parameter is `PartialEq` and equal, the child's body is **skipped**.
- `impl Fn(..)` parameters are callbacks. A new closure does not count as a change, and calls always go to the latest one.
- `Rc` and `Arc` parameters compare by pointer first, then by value.
- Parameters must be owned and `Clone`. Generic components work.
- In debug builds, a parameter that is not `PartialEq` is reported once on stderr, because it makes the component run every time.

For a one-off scope without parameters, `component(|| ..)` works inline.

Buttons are not the only thing you can tap. `.clickable(on_tap)` makes any view tappable, with the press ripple Android shows:

```rust
#[component]
fn tag_row(name: String, on_open: impl Fn()) -> impl View {
    text(name)
        .padding_insets(Insets::symmetric(20.0, 14.0))
        .fill_max_width()
        .clickable(move || on_open())
}
```

- The ripple and the tap area are the box of everything written **before** `.clickable`. Write `.padding(..)`, `.background(..)` and `.corner_radius(..)` first; anything after it sits outside.
- The ripple is the text colour at 10% opacity. On a dark or coloured fill, use `.ripple_color(Color::WHITE)`.
- Buttons ripple on their own, in their label colour.

### 5. Layout: stacks and modifiers

Morpho uses Compose's layout model: **constraints go down, sizes come up, and each child is measured once**.

```rust
hstack((
    text("Left"),
    spacer(),                       // takes the leftover width
    text("Right").padding(8.0).background(Color::ORANGE),
))
.alignment(Align::Center)           // cross axis
.fill_max_width()
```

- **Stacks:** `vstack`, `hstack` and `zstack` (layers, last in front). Linear stacks take `.spacing`, `.arrangement(Arrangement::SpaceBetween)` (also `Start`, `Center`, `End`, `SpaceAround`, `SpaceEvenly`) and `.alignment(Align::..)`. A zstack takes `.alignment(Alignment::CENTER)` and similar.
- **Sizing:** `.size(w, h)`, `.width`, `.height`, `.fill_max_width()`, `.fill_max_height()`, `.fill_max_size()`, and `.weight(w)` for a share of the leftover space in a stack (`spacer()` has weight 1).
- **Placement:** `.align(Alignment::..)` inside the parent, and `.offset(x, y)`, which moves a view without changing its size.
- **Drawing:** `.background(color)`, `.border(width, color)`, `.corner_radius(r)`, and `.shadow(blur, y, color)`, a soft shadow under the box, rounded like it. Write `.shadow` after the background and border it sits under.
- **Text:** `text(..)` takes `.font_size(..)`, `.bold()`, `.color(..)` and `.line_limit(n)`, which shows at most `n` lines and ends the last with "…".

**Order matters, and reads outside-in like SwiftUI.** `.padding(8).background(c)` puts the background around the padding. `.background(c).padding(8)` leaves the padding transparent outside the background.

### 6. Lists: `for_each`, `key` and `Vec` children

Children of a stack can be a tuple, a `Vec`, `for_each` rows, or a mix inside one tuple. Three tools cover lists.

**`for_each(items, key, row)`** builds one *component* per item. A row's body is skipped while its item stays equal, and its state follows its key:

```rust
#[component]
fn tag_list(tags: Vec<String>) -> impl View {
    vstack((
        text("Tags"),
        for_each(tags, |t| t.clone(), |t| {
            let taps = state(0);                // belongs to this tag
            button(format!("{t} {}", taps.get()), move || taps.update(|n| *n += 1))
        }),
    ))
}
```

**`key(id, || ..)`** does the same for a plain loop. Inside it, `remember`, `state` and `spawn` attach to the key rather than to the call order:

```rust
vstack(
    tags.get().into_iter()
        .map(|t| key(t.clone(), move || {
            let selected = state(false);        // follows `t` when the list reorders
            button(t.clone(), move || selected.update(|s| *s = !*s))
        }))
        .collect::<Vec<_>>(),
)
```

- A `Vec` of `key(..)` views is matched **by key**, so nodes move with their items.
- A key that a run does not use is dropped at the end of that run: its values are dropped, its state freed and its tasks cancelled.
- Keys must be unique. Debug builds panic on a duplicate.

**A plain `Vec<V>`** is matched **by position**. That is fine for lists that only grow or shrink at the end.

Use `for_each` when rows are worth skipping, and `key` when you build views inline.

### 7. Scrolling

Wrap content that may not fit in `scroll(..)`:

```rust
scroll(
    vstack(rows).spacing(8.0).padding(16.0),
)
// sideways: scroll(row).axis(Axis::Horizontal)
```

- The viewport takes all the space it is given. Its content gets unbounded space along the scroll axis, so `fill_max_height()` inside a vertical scroll is a layout error, reported on stderr.
- Drags past an 8 px touch slop scroll the innermost scroll container that can move that way, and cancel the tap. A fast release flings, and the fling slows down until it stops. The mouse wheel scrolls whatever is under the cursor.
- Dragged past an edge, a scroll stretches in the Material look (as Android 12 and later do) and bounces in the Cupertino look (as iOS does), then springs back; a fling that reaches an edge carries on into it. By default it does what the platform's own lists do: Material when the content is longer than the scroll, Cupertino vertical scrolls always. `.overscroll(Overscroll::WhenScrollable | Always | Never)` changes that. The offset itself never leaves its range.
- Content outside the viewport is clipped and skipped when painting.

For long lists, put a **lazy stack** in the scroll. It builds only the rows near the visible area:

```rust
scroll(
    lazy_vstack(messages.get(), |m| m.id, message_row).spacing(8.0),
)
```

- Rows are matched by key and skipped while their item is equal, as with `for_each`.
- A row that scrolls a full viewport away is torn down and its state freed. It is built again, with fresh state, when it comes back, so keep lasting state in the items.
- Rows not built yet count as the average size of the ones measured, so the scroll length settles as rows are seen.
- `lazy_hstack` does the same sideways. `cargo run -p morpho-desktop --example lazy_list` scrolls 10,000 rows.

### 8. Reading state cheaply: `derived` and `rx!`

Two tools keep recomposition small.

`derived(|| ..)` caches a computed value. Readers run again only when the result changes (`PartialEq`):

```rust
let count = state(0);
let is_big = derived(move || count.get() >= 10);   // readers react only when this flips
```

`rx!` makes a **deferred read**. `text(..)` accepts a closure, and `rx!("..")` is shorthand for `move || format!(..)`. The closure runs as a tiny effect that updates that one text node, *without* running the component again:

```rust
text(rx!("Tapped {taps} times"))    // the component body does not re-run on each tap
```

### 9. Async work

All UI state lives on the UI thread. Morpho brings work back to that thread for you.

```rust
#[component]
fn search(query: String) -> impl View {
    let results = state(Vec::<String>::new());
    let progress = state(0u32);

    vstack((
        // Restarts whenever `query` changes; cancelled when the view goes away.
        text(rx!("{} results", results.get().len())).task_id(query.clone(), {
            let q = query.clone();
            async move {
                let found = compute(move || slow_search(&q)).await;  // your function, on another thread
                results.set(found);                                  // back on the UI thread
            }
        }),
        button("Import", move || {
            let tx = progress.sender();                 // Send + Clone
            std::thread::spawn(move || {
                for p in 0..=100 { tx.set(p); }          // the latest value wins
            });
        }),
    ))
}
```

- `spawn(future)` runs a future on the UI executor. Called in a component body, the task belongs to that component and is cancelled when the component leaves. Called in a tap handler, it runs to its end even if the screen is gone, so a save completes; setting state that no longer exists does nothing.
- `view.task(fut)` starts with the view and is cancelled when the view is torn down. `view.task_id(id, fut)` also restarts when `id` changes.
- `compute(f)` runs `f` on another thread and resolves on the UI thread. `sleep(d)` waits.
- `state.sender()` returns a `StateSender<T>` for plain threads. Its `set` and `update` are applied at the start of the next frame.

### 10. Your own layout

`flow` wraps children onto new lines, which is good for tags:

```rust
flow(chips).spacing(8.0).line_spacing(8.0).alignment(Align::Center)
```

When no built-in layout fits, write a `LayoutPolicy`. It measures each child once and places it:

```rust
#[derive(Clone, PartialEq)]
struct Diagonal { step: f32 }

impl LayoutPolicy for Diagonal {
    fn layout(&self, children: &mut LayoutChildren, c: Constraints) -> Size {
        let (mut x, mut y) = (0.0, 0.0);
        for i in 0..children.len() {
            let s = children.measure(i, c.loosen());
            children.place(i, x, y);
            x += self.step;
            y += s.height;
        }
        Size::new(x, y)
    }
}

layout((text("one"), text("two"), text("three")), Diagonal { step: 24.0 })
```

The node is laid out again when the policy changes (`PartialEq`) or when a child's size may have changed. Otherwise the cached result is used.

### 11. Text fields

`text_field(state)` edits a `State<String>`. The state always holds what the field shows, and setting it from code replaces the field's text:

```rust
#[component]
fn new_task() -> impl View {
    let title = state(String::new());
    let notes = state(String::new());
    vstack((
        text_field(title)
            .placeholder("What needs doing?")
            .submit_label(Submit::Next)   // the keyboard's key moves to the next field
            .fill_max_width(),
        text_field(notes).placeholder("Details").multiline(3).fill_max_width(),
        button("Add", move || {
            println!("{}: {}", title.get(), notes.get());
            title.set(String::new());     // clears the field
        }),
    ))
    .spacing(10.0)
}
```

- Tap a field to focus it: the keyboard opens and the caret goes under the finger. A tap on empty space closes the keyboard; a drag does not.
- Put forms inside `scroll(..)`: the focused field scrolls above the keyboard.
- The state includes text the keyboard is still composing (a Japanese word before conversion). `max_length` and `filter` only apply once it is committed.
- `.keyboard(Keyboard::Email)`, `.capitalization(..)`, `.autocorrect(false)`, `.on_submit(..)`; `secure_field(state)` masks a password.

### 12. On a phone

Android, on Windows, macOS or Linux, needs the Android SDK and NDK, a JDK 17+, `cargo install cargo-ndk` and the Android Rust targets:

```bash
cargo xtask android run            # builds, installs and launches on the connected phone
```

Add `morpho_android::main!(app);` under `#[cfg(target_os = "android")]` in your library, as the sample does. The first run installs the app. Later runs, when only Rust changed, push the new library and restart the app in about 3 seconds. On iOS, `morpho_ios::main!(app);` under `#[cfg(target_os = "ios")]` does the same, and `cargo xtask ios run` builds and launches the app on the simulator.

---

## Reference

### Views

| View | Notes |
|---|---|
| `text(value)` | `value` is a `&str` / `String`, a `State`, a `Derived`, or a closure (`rx!`). `.font_size`, `.bold`, `.color`, `.text_align` |
| `button(label, on_tap)` | Filled, rounded. `.background(color)` replaces its fill, `.color(c)` sets the label colour, `.corner_radius(r)`. Ripples in its label colour when pressed |
| `view.clickable(on_tap)` | Makes any view tappable with the Material ripple: it starts under the finger, grows to fill the view (clipped to its corner radius) and fades after release; inside a scroll it waits 100 ms so a drag never flashes it. It covers what is written before it (`.padding(16).background(..).corner_radius(12).clickable(..)`); later modifiers are outside its tap area. `.ripple_color(c)` (default: the text colour, use white on dark fills) |
| `text_field(state)` | Edits a `State<String>`. `.placeholder`, `.multiline(lines)`, `.keyboard(Keyboard::..)`, `.submit_label(Submit::..)`, `.on_submit(f)`, `.max_length(n)` (grapheme clusters, on committed text), `.filter(f)`, `.autocorrect(bool)`, `.capitalization(..)`, `.font_size`, `.color`. Outlined; the outline thickens in the accent colour while focused. 280 wide by default: use `.fill_max_width()` in forms |
| `secure_field(state)` | A `text_field` that draws bullets, with no suggestions or learning |
| `image(ImageData)` | `ImageData::png(bytes)`. Aspect-fit and centred. Decoded once and cached by the renderer |
| `spacer()` | Weight 1 by default |
| `vstack` / `hstack` | `.spacing`, `.arrangement`, `.alignment` |
| `zstack` | `.alignment(Alignment)`. Children can override it with `.align(..)` |
| `scroll(content)` | `.axis(Axis::Horizontal)` for sideways; `.overscroll(Overscroll::..)` for when it stretches or bounces past its edges |
| `for_each(items, key, row)` | Rows are components. Items `Clone + PartialEq`, keys `Eq + Hash + Clone` |
| `lazy_vstack` / `lazy_hstack(items, key, row)` | Like `for_each`, but builds only the rows near the visible area. `.spacing` |
| `key(id, \|\| view)` | Returns `Keyed`. A `Vec<Keyed>` is matched by key |
| `flow(children)` | `.spacing`, `.line_spacing`, `.alignment` |
| `layout(children, policy)` | Any `LayoutPolicy + Clone + PartialEq` |
| `Option<V>` | `cond.then(\|\| view)` shows or hides a branch |
| `view.any()` | Erases the view's type, so `match` arms can return different views |
| `view.sheet(show, \|\| content)` | A bottom sheet while `show: State<bool>` is true. A tap above it or back closes it |
| `view.alert(show, title, [buttons])` | A dialog; `.message(..)` adds text. `button(..).role(Role::Cancel)` runs on back; `Role::Destructive` is red |
| `view.confirmation_dialog(show, title, [buttons])` | A Material bottom sheet of actions or an iOS action sheet. A tap outside or back runs `Cancel` |
| `.sheet(..).detents([Detent::Medium, Detent::Large])` | The heights a sheet rests at (also `Fraction(f)`, `Height(h)`); it opens at the lowest. Drag between them, or down past the lowest to close |
| `.sheet(..).interactive_dismiss(false)` | No drag, tap outside or back closes it; only the app does |
| `view.sheet_item(item, \|item\| content)` | A sheet while `item: State<Option<T>>` is `Some`; closing it sets `None` |
| `view.full_screen_cover(show, \|\| content)` | Covers the whole window, sliding up; back closes it |
| `app(root).provide(value)` | The app with a service every screen can read; hand it to `main!` |
| `view.provide(value)` | `value` visible to this view's subtree only, hiding an outer one of its type (a fake in a preview) |
| `use_ctx::<T>()`, `try_use_ctx::<T>()` | In a body: the nearest provided `T` (panics naming `T` if none), or `Option<T>` |
| `paths::data_dir()`, `cache_dir()`, `temp_dir()` | The app's folders: kept and backed up, clearable by the system, temporary |
| `morpho_io::background(future).await` | Runs a `Send` future on the I/O thread (Tokio) and resumes on the UI thread with its output; dropping it aborts the work |
| `morpho_io::background_stream(stream)` | A stream's items, produced on the I/O thread, one by one on the UI thread: `while let Some(x) = items.next().await` |
| `morpho_io::stream(\|tx\| async move { tx.send(x).await; })` | A stream written as a function, for `background_stream` |
| `list(items, \|t\| t.id, row)` | A scrolling, lazy list of rows; `.separators(bool)` |
| `.swipe_actions(\|t\| [button("Delete", ..).role(Role::Destructive)])` | Actions a row reveals when dragged left; a full swipe runs a destructive first one |
| `.refreshable(move \|\| async move { .. })` | Pull to refresh on a `list` or a `scroll`; the indicator shows until the future completes |
| `app(root).provide(Http::new())`, then `use_ctx::<Http>()` | An HTTP client (reqwest on the I/O thread), shared by every screen |
| `http.get(url).query(..).bearer_auth(..).send().await?` | Sends a request from the I/O thread; also `post`, `put`, `patch`, `delete`, `.json(&body)` |
| `Db::open("app.db").migrations(&["CREATE TABLE ..", ..])` | A SQLite database in the data folder, on its own thread; migrations numbered by position, recorded in `user_version` |
| `db.call(\|c\| c.query_row(..)).await?` | Runs a closure on the database's thread, in order, and awaits its result; `Db::memory()` for previews and tests |
| `response.error_for_status()?.json::<T>().await?` | The status checked, the body decoded on the UI thread (`T` need not be `Send`); also `text`, `bytes` |
| `navigation_stack(root).destination(\|route\| view)` | A stack of screens under a Material or iOS bar. `.path(State<Vec<Route>>)` lets the app own the path. Covered screens stay built and keep their state; popped ones are torn down |
| `use_navigator::<Route>()` | In a component's body: the nearest stack of that route type. `push`, `pop`, `pop_to_root`, `set_path`, `path`, `depth`. Copy it into tap handlers |
| `view.navigation_title(text)` / `.toolbar([buttons])` / `.navigation_bar_hidden(bool)` | The bar of the screen this view is in: its title, its trailing actions, or no bar |

### State and runtime

| Function | What it does |
|---|---|
| `state(init)` | A `State<T>` owned by the running component |
| `remember(\|\| v)` | Keeps `v` across runs, by call order (or by key inside `key`) |
| `derived(\|\| ..)` | A cached `Derived<T>`. Readers re-run only when it changes |
| `rx!("..{x}..")` | A deferred `format!` for `text` |
| `key(id, \|\| ..)` | Groups remembered values under `id` |
| `spawn(fut)` → `Task` | `Task::cancel`, `Task::is_finished` |
| `compute(f)`, `sleep(d)` | Futures for other-thread work and timers |
| `State::sender()` | A `StateSender<T>` for other threads |
| `env::safe_area()` | System bar and cutout insets, reactive |

### Rules worth remembering

1. `remember` and `state` are identified by call order. Inside loops whose items change, use `key` or `for_each`.
2. A child is measured once per layout pass. Custom policies must not measure a child twice (debug builds panic).
3. State belongs to the component that created it. After that component leaves the tree, reading the `State` panics and setting it does nothing. In a task that may outlive its screen, read with `try_get()`.
4. UI state is touched only on the UI thread. Use `compute`, `spawn` or `StateSender` to come back to it.
5. A tuple holds up to 10 children. Nest tuples for more; they flatten into the same stack.
6. `fill_max_*` needs bounded space. It does nothing along a scroll axis, and an error is reported.

---

## How it works

### The crates

| Crate | Role |
|---|---|
| `morpho-core` | Runtime, views, control tree, layout, paint into a display list, input and gestures. No Skia or platform code (CI checks this) |
| `morpho-macros` | `#[component]` |
| `morpho-skia` | Replays display lists with Skia, and lays out text with Skia paragraphs |
| `morpho-android` | JNI side of the thin Kotlin host: surface, Choreographer frames, touches, insets, the wake pipe |
| `morpho-desktop` | A winit window for previews and tests |
| `morpho-ios` | M0 iOS scene and the main-queue wake hook |
| `morpho-io` | The I/O thread: a Tokio runtime, `background` and `background_stream`. Only apps that use it carry Tokio |
| `morpho-sqlite` | SQLite (rusqlite, bundled): one thread per database, `call`, migrations. Needs no Tokio |
| `morpho-http` | An HTTP client on `morpho-io`: reqwest with rustls, certificates checked by the platform (Android's trust manager, Apple's Security framework) |
| `xtask` | `cargo xtask android/ios build/run/release` |

### One frame

Hosts call `App::frame()` when something asked for a frame: a state change, a touch, a resize or a woken task. A frame runs these steps:

1. **Async:** apply values sent from other threads, poll woken tasks, and recompose. This is repeated up to 4 rounds, so a task started by a view that just appeared still runs this frame.
2. **Recompose:** run every invalid scope once, parents first. `derived` values settle before the ordinary scopes.
3. **Rebuild:** each re-run component returns new views. `View::rebuild(prev)` compares them with the previous ones and changes only the affected nodes in the control tree.
4. **Layout:** constraints go down and sizes come up. Nodes that did not change and got the same constraints are reused. Nodes whose content was measured with tight constraints are relayout boundaries.
5. **Lazy rows:** lazy stacks build the rows that are now visible and drop the ones a viewport away. Layout runs again, up to 4 rounds, because new rows' sizes can move others.
6. **Paint:** the tree becomes a `DisplayList` of commands in logical pixels, clipped and culled inside scroll viewports. Edges are then snapped to device pixels.
7. **Render:** Skia draws the list at the host's scale straight into the window buffer.

If nothing changed, no frame runs at all.

### The reactive runtime

- **Slots and scopes.** State lives in a thread-local arena of slots. A *scope* is a body that ran. It records which slots it read, and when one of them is set, the scope is marked invalid and a frame is requested.
- **Owners.** A scope owns the state it created, the values it remembered, its keyed groups and the tasks it spawned. When the scope is dropped (its component left the tree), all of them are freed. Values are dropped outside the runtime borrow, so their destructors may use the runtime.
- **Keyed groups.** Inside `key`, `remember` uses the group's own cursor and memo instead of the scope's. Groups that a run did not visit are released at the end of that run.
- **The executor.** A task is a pinned future in a slab, with a generation counter. Wakers push `(index, generation)` onto a mutex-protected ready list and call the host's wake hook. On Android that hook writes to a pipe on the main looper. On the desktop it is an event-loop proxy, and on iOS `dispatch_async` on the main queue. Cancelled tasks bump their generation, so late wakes do nothing.

### Views and the control tree

- A `View` has `build` (create nodes), `rebuild(prev)` (diff against the last value), `teardown` and `node`.
- **Components** are views that own a scope. Their props decide whether the body runs.
- **Children** are a `ViewSeq`. Tuples flatten, `for_each` and `Vec<Keyed>` match by key, and `Vec<V>` matches by position. After a rebuild, the stack takes the new node list and the tree reorders its children.
- The **control tree** is an arena of nodes (`Kind`: stacks, leaves, scroll, custom) with modifiers, cached layout and layer boxes. The paint pass uses those boxes to draw each background or border on exactly the box it wraps.

### Input

- `App` hit-tests a tap on the deepest control under the pointer, and fires it when the pointer goes down and up on the same control. A `.clickable` view takes taps only inside its ripple box.
- **The press ripple** follows Compose's `RippleAnimation`. `.clickable` adds a `Modifier::Ripple(color)` marker to the node, so the ripple's box is the layer of everything before it. On a press, `App` starts a ripple. Each frame it works out how far the ripple has grown, its centre and its fade, and the paint pass draws it after the node's children:
  - It starts at 30% of the box's longer side under the finger and grows to half the diagonal plus 10 over 225 ms (fast-out-slow-in), while its centre moves to the middle.
  - It fades in over 75 ms, and fades out over 150 ms once it is released *and* fully grown.
  - It is drawn as a `FillCircle` inside a `PushClip` with the node's corner radius.
  - Inside a scroll, a press waits 100 ms (Android's tap timeout). A drag that starts first cancels it, and a quicker release shows it at once.
  - While a ripple runs, the app keeps asking for frames, and it stops once the ripple is gone.
- **Text fields:** a tap on a field gives it focus and opens a keyboard session with a new number. The host bridge (Android `InputConnection`, iOS `UITextInput`) passes that number back with every call, so a late call meant for an earlier field is ignored. Keyboard calls become editor commands (`morpho_core::edit`), with positions converted from UTF-16. After each change the app tells the bridge either to update the selection (the keyboard's own edits) or to restart (the app or a filter changed the text), so suggestions and swipe typing are never reset by their own echo. The keyboard's height pads the root view, and the focused caret is scrolled into view.
- After a tap runs its action, further taps are ignored until the next frame shows what it did, so a quick double tap cannot act twice on a screen that is already out of date (it would push the same screen twice).
- Drags past the touch slop go to the innermost scroll container that can move along the drag. Velocity over the last 100 ms starts an exponential fling (time constant 0.325 s).

---

## Limits today

- Rendering is CPU Skia. Metal and GL backends come later, and size and memory budgets are not measured yet.
- The iOS keyboard bridge is checked on the simulator only, not on an iPhone, and the iOS magnifier is not yet run there. There is no theming yet (dark mode keeps a light app); the navigation bar has no large titles, and a scroll inside a sheet does not hand a drag over to the sheet midway.
- The press ripple is Material's on both platforms; the iOS highlight comes with Cupertino styling (M4). `.clickable` has no long press yet (text fields do).
- V1 is mobile only: the desktop window is a development preview.
- The iOS host runs on the simulator only so far (an iPhone needs a signing identity), with no App Store build yet.
- `compute` and `sleep` use a thread per call until there is a worker pool and a timer.
- Custom layout policies do not read parent data (`weight`, `align`) yet.
- `for_each` and `Vec` children build every row; use a lazy stack for long lists. Lazy rows lose their state when they scroll far away.
