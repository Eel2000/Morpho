# The Morpho guide

This guide explains how to build an app with Morpho. The first part is a tutorial: each section introduces one concept with code you can run. The second part is a reference of the views, modifiers and functions the tutorial uses. The third part describes how Morpho works internally, for readers who want to understand what happens when state changes or a finger touches the screen.

The guide assumes an app created with `morpho new`, as described in [Getting started](getting-started.md). Every example uses the prelude:

```rust
use morpho_ui::prelude::*;
```

Run the examples in the desktop preview (`morpho preview --watch`), which rebuilds the app each time a file is saved, and check them on a phone from time to time.

**Contents**

Part 1: Building an app

1. [Views](#1-views)
2. [State](#2-state)
3. [Components](#3-components)
4. [Layout and modifiers](#4-layout-and-modifiers)
5. [Colours, fonts and the theme](#5-colours-fonts-and-the-theme)
6. [Buttons and controls](#6-buttons-and-controls)
7. [Lists](#7-lists)
8. [Scrolling](#8-scrolling)
9. [Deferred reads: `derived` and `rx!`](#9-deferred-reads-derived-and-rx)
10. [Navigation](#10-navigation)
11. [Sheets and dialogs](#11-sheets-and-dialogs)
12. [Text fields](#12-text-fields)
13. [Animation](#13-animation)
14. [Asynchronous work](#14-asynchronous-work)
15. [Services and data](#15-services-and-data)
16. [Custom layouts](#16-custom-layouts)

Part 2: [Reference](#part-2-reference)

Part 3: [How Morpho works](#part-3-how-morpho-works)

[Current limitations](#current-limitations)

---

## Part 1: Building an app

### 1. Views

A view is a value that describes a part of the screen. Views are created by functions such as `text` and `button`, and combined by containers such as `vstack`:

```rust
pub fn empty_list() -> impl View {
    vstack((
        text("Tasks").font(Font::Title).bold(),
        text("Nothing to do yet.").color(colors().on_surface_variant),
    ))
    .spacing(12.0)
    .padding(24.0)
}
```

- `vstack` places its children from top to bottom. Its children are a tuple, so each can be a different type of view.
- `.font`, `.bold` and `.color` belong to the text. `.spacing` belongs to the stack.
- `.padding` is a *modifier*. Modifiers apply to any view: they size it, place it, or draw around it.

Sizes are in *logical pixels*: density-independent pixels (dp) on Android, points on iOS. The host converts them to physical pixels for the screen.

A function that returns `impl View` is enough for a view that never changes. A view that changes needs state.

### 2. State

`state(initial)` creates a `State<T>`: a value that belongs to the component that created it. When the value changes, Morpho updates the screen.

```rust
#[component]
pub fn counter() -> impl View {
    let taps = state(0);

    vstack((
        text(format!("Tapped {} times", taps.get())),
        button("Tap", move || taps.update(|t| *t += 1)),
    ))
    .spacing(12.0)
}
```

- `taps.get()` returns a copy of the value and *subscribes* the component: when the value changes, the component's function runs again. `taps.with(|v| ..)` reads it by reference, for values that are expensive to clone.
- `taps.set(v)` replaces the value, and `taps.update(|v| ..)` changes it in place. Either one schedules a new frame.
- `State<T>` is `Copy`, so closures can capture it with `move` without cloning.
- `#[component]` turns the function into a *recomposition scope*. When the function runs again, Morpho compares the views it returns with the previous ones and changes only what differs on the screen.

`state(initial)` is shorthand for `remember(|| State::new(initial))`. `remember(|| value)` keeps any value across runs of the component. Remembered values are identified by the *order of the calls*, as in Jetpack Compose: a `remember` inside an `if` or a loop must run the same number of times on every run. Section 7 shows how to keep state for the items of a list that changes.

### 3. Components

A component is a function marked `#[component]`. Its parameters are its *props*:

```rust
#[component]
fn task_row(title: String, done: bool, on_toggle: impl Fn()) -> impl View {
    hstack((
        text(title).color(if done { colors().on_surface_variant } else { colors().on_surface }),
        spacer(),
        button(if done { "Undo" } else { "Done" }, move || on_toggle())
            .button_style(ButtonStyle::Tonal),
    ))
    .padding(12.0)
}
```

- When the parent runs again and every parameter compares equal (`PartialEq`) to its previous value, the component's function is *skipped*.
- Parameters of type `impl Fn(..)` are callbacks. A new closure does not count as a change, and a call always reaches the most recent closure.
- `Rc` and `Arc` parameters compare by pointer first, then by value.
- Parameters must be owned and `Clone`. Components can be generic.
- In debug builds, a parameter type that does not implement `PartialEq` is reported once on standard error, because it makes the component run every time its parent does.

`component(|| ..)` creates a component inline, for a scope without parameters.

Any view can respond to taps with `.clickable(on_tap)`. On Android it shows the Material ripple; on iOS, a highlight:

```rust
#[component]
fn task_link(title: String, on_open: impl Fn()) -> impl View {
    text(title)
        .padding_insets(Insets::symmetric(20.0, 14.0))
        .fill_max_width()
        .clickable(move || on_open())
}
```

The tap area and the press effect cover everything written *before* `.clickable`. Write `.padding`, `.background` and `.corner_radius` first; modifiers written after it are outside the tap area. `.press_effect(PressEffect::..)` chooses another effect, and `.ripple_color(color)` changes the ripple's colour on dark or coloured backgrounds.

### 4. Layout and modifiers

Morpho uses the layout model of Jetpack Compose: a parent passes *constraints* (minimum and maximum sizes) down to each child, each child returns its size, and the parent places it. Each child is measured once per layout pass.

```rust
hstack((
    text("Groceries"),
    spacer(),                                   // takes the remaining width
    text("3").padding(8.0).background(colors().secondary_container),
))
.alignment(Align::Center)                       // the cross axis
.fill_max_width()
```

**Stacks.** `vstack` and `hstack` arrange their children along one axis; `zstack` draws them on top of each other, the last one in front. Linear stacks take `.spacing(gap)`, `.arrangement(Arrangement::..)` (`Start`, `Center`, `End`, `SpaceBetween`, `SpaceAround`, `SpaceEvenly`) and `.alignment(Align::..)` on the cross axis. A `zstack` takes `.alignment(Alignment::CENTER)` and the other `Alignment` constants.

**Size.** `.size(width, height)`, `.width(w)` and `.height(h)` set a fixed size. `.fill_max_width()`, `.fill_max_height()` and `.fill_max_size()` take all the space the parent allows. `.weight(w)` gives a child a share of the space left in its stack; `spacer()` has a weight of 1.

**Placement.** `.align(Alignment::..)` places a view inside its parent. `.offset(x, y)` moves it without changing its size or the layout around it.

**Drawing.** `.background(color)`, `.border(width, color)` and `.corner_radius(radius)` draw around the view. `.shadow(Shadow::new(color).offset(0.0, 2.0).blur(8.0))` draws a soft shadow under it, with the same rounded corners; `Shadow::soft()` is a ready-made one. Write `.shadow` after the background it belongs to.

**Order matters.** Modifiers apply from the inside out, as in SwiftUI. `.padding(8.0).background(c)` draws the background around the padding; `.background(c).padding(8.0)` leaves the padding transparent outside the background.

**The safe area.** The root view stays inside the system bars, the display cutout and the keyboard. `.ignores_safe_area()` lets a background extend under them.

### 5. Colours, fonts and the theme

Morpho styles controls in the platform's design language: Material 3 on Android and Cupertino on iOS. `colors()` returns the current colour scheme, which follows the system's light or dark appearance:

```rust
text("Overdue")
    .color(colors().error)
    .padding(8.0)
    .background(colors().error_container)
    .corner_radius(8.0)
```

The scheme has the Material 3 colour roles (`primary`, `on_primary`, `primary_container`, `secondary`, `tertiary`, `error`, `surface`, `on_surface`, `on_surface_variant`, the `surface_container` levels, `outline` and others), mapped to the iOS system colours in the Cupertino look. Using roles instead of fixed colours keeps the app readable in dark mode. `morpho_ui::theme::light_dark(light, dark)` picks between two fixed colours by appearance, and `Color::rgb(r, g, b)` and `Color::rgba(r, g, b, a)` create fixed colours.

Text styles follow the platform's type scale, and the user's text size setting (the font scale on Android, Dynamic Type on iOS):

```rust
vstack((
    text("Settings").font(Font::Title),
    text("Notifications").font(Font::Headline),
    text("Choose what the app may notify you about.").font(Font::Body),
))
```

The styles are `LargeTitle`, `Title`, `Title2`, `Title3`, `Headline`, `Body`, `Callout`, `Subheadline`, `Footnote`, `Caption` and `Caption2`. `.font_size(size)` sets a fixed size instead, which does not follow the user's setting. `.font_weight(FontWeight::SEMIBOLD)`, `.bold()` and `.italic()` change the weight and the style.

The app's theme is set where the app is built:

```rust
pub fn my_app() -> impl IntoRoot {
    app(my_app_root)
        .theme(Theme::platform().accent(Color::rgb(0x00, 0x6A, 0x60)).dynamic_color(true))
        .font(FontFamily::new("Inter").regular(include_bytes!("../assets/Inter-Regular.ttf")))
}
```

`Theme::platform()` uses the look of the platform the app runs on; `Theme::material()` and `Theme::cupertino()` force one look everywhere. `.accent(color)` derives the colour scheme from one colour, and `.dynamic_color(true)` uses the wallpaper colours on Android 12 and later. `.font(family)` registers a bundled font family, and `Theme::font_family(name)` makes it the default.

### 6. Buttons and controls

`button(label, action)` creates a button in the platform's style. `.button_style(..)` chooses among `Filled` (the default), `Tonal`, `Elevated`, `Outlined`, `Text` and `Plain`; `.button_size(ButtonSize::Small)` and `Large` change its size, and `.disabled(true)` makes it ignore taps:

```rust
hstack((
    button("Cancel", move || editing.set(false)).button_style(ButtonStyle::Text),
    button("Save", move || save()),
))
.spacing(8.0)
```

`.role(Role::Destructive)` marks a destructive action, drawn in the error colour, and `Role::Cancel` marks the action that dismisses a dialog.

The controls take a `State` and edit it:

```rust
#[component]
fn preferences() -> impl View {
    let notify = state(true);
    let volume = state(40.0f32);
    let sort = state(Sort::Newest);

    vstack((
        toggle("Notifications", notify),
        slider(volume, 0.0..=100.0).step(5.0),
        picker(sort, [("Newest", Sort::Newest), ("Oldest", Sort::Oldest)])
            .picker_style(PickerStyle::Segmented),
    ))
    .spacing(16.0)
}
```

- `toggle(label, state)` is a switch; `.toggle_style(ToggleStyle::Checkbox)` makes it a checkbox.
- `radio_group(selection, options)` shows one choice among several options.
- `slider(value, range)` edits an `f32`; `.step(s)` snaps it to steps.
- `picker(selection, options)` opens a menu of options, or shows segments with `PickerStyle::Segmented`.
- `menu(trigger, items)` opens a menu of buttons from an icon, a text or a label.
- `date_picker(label, date)` and `time_picker(label, time)` choose a `Date` and a `Time`, in the user's language and clock. `.range(..=Date::today())` limits the days, `.minute_interval(5)` the minutes, and `DatePickerStyle::Graphical` puts the calendar in the page.
- `progress()` shows an indeterminate spinner, and `progress_value(fraction)` a bar from 0 to 1.
- `icon(Icon::Search)` draws one of the bundled Material Symbols icons; `.icon_size(size)` and `.color(color)` style it.

### 7. Lists

The children of a stack can be a tuple, a `Vec`, the rows of `for_each`, or a mix of these inside one tuple.

**`for_each(items, key, row)`** builds one component per item. A row is skipped while its item stays equal, and its state follows its key when items are inserted, removed or reordered:

```rust
#[component]
fn task_list(tasks: Vec<Task>) -> impl View {
    vstack(for_each(tasks, |t| t.id, |t| {
        let expanded = state(false);            // belongs to this task
        task_card(t, expanded)
    }))
    .spacing(8.0)
}
```

Items must be `Clone + PartialEq`, and keys `Eq + Hash + Clone`.

**`key(id, || view)`** gives the same identity to views built in an ordinary loop. Inside it, `remember`, `state` and `spawn` are attached to the key rather than to the call order:

```rust
vstack(
    tags.get()
        .into_iter()
        .map(|tag| key(tag.clone(), move || {
            let selected = state(false);        // follows `tag` when the list is reordered
            button(tag.clone(), move || selected.update(|s| *s = !*s))
        }))
        .collect::<Vec<_>>(),
)
```

- A `Vec` of `key(..)` views is matched by key, so the views move with their items.
- A key that is not used during a run is released at the end of that run: its remembered values are dropped, its state is freed and its tasks are cancelled.
- Keys must be unique. Debug builds panic on a duplicate.

**A plain `Vec<V>`** is matched by position. That is enough for lists that only grow or shrink at the end.

**`list(items, key, row)`** is a scrolling list for long collections: it builds only the rows near the visible area. Rows can reveal actions when dragged to the left, and the list can be pulled down to refresh:

```rust
list(messages.get(), |m| m.id, message_row)
    .swipe_actions(move |m| {
        let id = m.id;
        [button("Delete", move || messages.update(|v| v.retain(|m| m.id != id)))
            .role(Role::Destructive)]
    })
    .refreshable(move || async move {
        reload(messages).await;
    })
```

A full swipe runs the first action when it is destructive. The refresh indicator stays visible until the future completes. `.separators(bool)` shows or hides the lines between rows.

### 8. Scrolling

`scroll(content)` lets content larger than the screen scroll:

```rust
scroll(
    vstack(rows).spacing(8.0).padding(16.0),
)
```

- `scroll(..).axis(Axis::Horizontal)` scrolls sideways.
- The scroll container takes all the space it is given. Its content gets unlimited space along the scroll axis, so `.fill_max_height()` inside a vertical scroll is a layout error, reported on standard error.
- A drag longer than the touch slop (8 logical pixels) scrolls the innermost container that can move in that direction, and cancels the tap. A quick release continues as a fling that slows down until it stops.
- Past an edge, the content stretches in the Material look (as on Android 12 and later) and bounces in the Cupertino look, then springs back. By default a scroll does what the platform's own lists do; `.overscroll(Overscroll::Always)`, `WhenScrollable` or `Never` changes it.

For long content, use a *lazy stack* inside the scroll. It builds only the rows near the visible area:

```rust
scroll(
    lazy_vstack(messages.get(), |m| m.id, message_row).spacing(8.0),
)
```

- Rows are matched by key and skipped while their item is equal, as with `for_each`.
- A row that scrolls more than one screen away is removed and its state freed. It is built again, with new state, when it comes back, so keep lasting state in the items themselves.
- Until they are built, rows count with the average size of the rows already measured, so the scroll length settles as rows appear.
- `lazy_hstack` scrolls sideways, and `lazy_vgrid(items, key, row)` arranges the rows in columns.

### 9. Deferred reads: `derived` and `rx!`

`state.get()` in a component's function makes the whole component run again when the state changes. Two tools reduce this work.

`derived(|| ..)` caches a computed value. Its readers run again only when the result changes:

```rust
let count = state(0);
let is_large = derived(move || count.get() >= 10);   // readers run again only when this flips
```

`rx!` creates a *deferred read*. `text(..)` accepts a closure, and `rx!("..")` is shorthand for `move || format!("..")`. The closure runs as a small effect that updates that one text, without running the component again:

```rust
text(rx!("Tapped {taps} times"))    // a tap updates the text, not the component
```

`text` also accepts a `State` or a `Derived` directly: `text(count)`.

### 10. Navigation

A `navigation_stack` shows one screen at a time under a navigation bar, and opens further screens on top of it. The screens it can open are the variants of a *route* type:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Task(u32),
    Settings,
}

#[component]
pub fn my_app_root() -> impl View {
    navigation_stack(pages::home()).destination(|route: Route| match route {
        Route::Task(id) => pages::task(id).any(),
        Route::Settings => pages::settings().any(),
    })
}
```

`.any()` erases the type of each screen, so the arms of the `match` can return different views. A screen opens and closes other screens through the stack's navigator:

```rust
#[component]
pub fn home() -> impl View {
    let nav = use_navigator::<Route>();

    vstack((
        button("Open task 1", move || nav.push(Route::Task(1))),
        button("Settings", move || nav.push(Route::Settings)),
    ))
    .navigation_title("Tasks")
    .toolbar([button("Settings", move || nav.push(Route::Settings))])
}
```

- `use_navigator::<Route>()` returns the nearest stack for that route type. The navigator is `Copy`; capture it in tap handlers. It has `push`, `pop`, `pop_to_root`, `set_path`, `path` and `depth`.
- `.navigation_title(text)`, `.toolbar([buttons])` and `.navigation_bar_hidden(bool)` set the bar of the screen they are written in.
- Screens below the top one stay built and keep their state; a screen that is popped is removed and its state freed.
- `.path(state)` lets the app own the list of open routes as a `State<Vec<Route>>`, for example to restore it or to open several screens at once.
- Android's back button and back gesture pop the top screen, and so does the edge swipe on iOS.

`tab_view` shows several sections behind a tab bar. Each tab keeps its own navigation stack, scroll position and state when the user switches tabs:

```rust
tab_view((
    tab("Inbox", Icon::Mail, inbox()).badge(rx!(unread.get())),
    tab("Settings", Icon::Settings, settings()),
))
```

### 11. Sheets and dialogs

Sheets and dialogs are modifiers on the view that presents them. Each is shown while a `State<bool>` is `true`, and sets it back to `false` when the user dismisses it:

```rust
#[component]
pub fn task(id: u32) -> impl View {
    let editing = state(false);
    let confirm_delete = state(false);

    vstack((
        button("Edit", move || editing.set(true)),
        button("Delete", move || confirm_delete.set(true)).role(Role::Destructive),
    ))
    .sheet(editing, move || edit_form(id, editing))
    .detents([Detent::Medium, Detent::Large])
    .alert(
        confirm_delete,
        "Delete this task?",
        [
            button("Cancel", || {}).role(Role::Cancel),
            button("Delete", move || delete(id)).role(Role::Destructive),
        ],
    )
    .message("This cannot be undone.")
}
```

- A sheet slides up from the bottom over a dimmed background. `.detents([..])` sets the heights it can rest at (`Detent::Medium`, `Large`, `Fraction(f)`, `Height(h)`); it opens at the lowest one. The user can drag it between detents, and down past the lowest one to close it. `.interactive_dismiss(false)` prevents the user from closing it; only the app can.
- `.sheet_item(item, |value| content)` shows a sheet while a `State<Option<T>>` holds a value, and sets it to `None` when closed.
- `.full_screen_cover(show, || content)` covers the whole screen.
- `.alert(show, title, [buttons])` shows a dialog; `.message(text)` adds a line of text. The `Role::Cancel` button runs when the user presses back.
- `.confirmation_dialog(show, title, [buttons])` shows a list of actions: a bottom sheet on Android, an action sheet on iOS.

### 12. Text fields

`text_field(state)` edits a `State<String>`. The state always holds the text the field shows, and setting it from code replaces that text:

```rust
#[component]
fn new_task() -> impl View {
    let title = state(String::new());
    let notes = state(String::new());

    vstack((
        text_field(title)
            .label("Title")
            .placeholder("What needs doing?")
            .submit_label(Submit::Next)
            .fill_max_width(),
        text_field(notes)
            .label("Notes")
            .multiline(3)
            .max_lines(8)
            .fill_max_width(),
        button("Add", move || {
            add_task(title.get(), notes.get());
            title.set(String::new());
        }),
    ))
    .spacing(12.0)
}
```

- Tapping a field focuses it and opens the platform keyboard. A tap outside any field closes the keyboard; a drag does not.
- Put forms inside a `scroll`: the focused field then scrolls above the keyboard.
- `.label(text)` floats above the text once the field is focused or filled (in the Material look). `.supporting_text(text)` adds a line of help under the field, and `.error(Some(message))` marks it invalid.
- `.text_field_style(TextFieldStyle::Filled)` or `Plain` replaces the default outlined style.
- `.multiline(lines)` makes a field that grows with its text from `lines` lines; `.max_lines(n)` stops it growing and scrolls it instead.
- `.keyboard(Keyboard::Email)` chooses the keyboard layout, `.capitalization(..)` and `.autocorrect(false)` control the keyboard's corrections, and `.on_submit(..)` runs when the keyboard's action key is pressed. `.max_length(n)` and `.filter(f)` limit what can be entered.
- `secure_field(state)` hides the text, for passwords, and disables suggestions.
- While the user composes text with an input method (Chinese, Japanese or Korean), the state includes the text being composed. `max_length` and `filter` apply once it is committed.

### 13. Animation

`animate(target, animation)` returns a value that moves towards `target` each time the target changes:

```rust
#[component]
fn expanding_card() -> impl View {
    let big = state(false);
    let size = animate(if big.get() { 160.0 } else { 80.0 }, Animation::spring());

    text("Tap me")
        .size(size, size)
        .background(colors().primary_container)
        .corner_radius(size / 4.0)
        .clickable(move || big.update(|b| *b = !*b))
}
```

- `Animation::tween(seconds)` moves at a fixed duration along a curve (`.curve(Curve::..)`), and `Animation::spring()` follows a spring (`.damping(..)`). `Animation::spatial(..)` and `Animation::effects(..)` use the platform's motion scheme.
- Numbers, colours, sizes and offsets can be animated.
- `.opacity(..)`, `.scale(..)` and `.rotation(degrees)` change how a view is drawn without changing its layout, which makes them cheap to animate.
- `.transition(Transition::fade().and(Transition::slide(Edge::Bottom)))` animates a view when it appears or disappears, for example in a `cond.then(|| view)` branch.
- `animation_controller(value)` returns a value the app drives itself, for gestures: `animate_to(..)` and `animate_to_with_velocity(..)` start an animation from the current value.
- When the user has asked the system to reduce motion (Android's *Remove animations*, iOS's *Reduce Motion*), `animate` jumps straight to each new target. `reduce_motion()` returns the setting, so the app can replace a movement with a fade.

### 14. Asynchronous work

All user interface state lives on the UI thread. Morpho runs futures on that thread and brings work from other threads back to it:

```rust
#[component]
fn search(query: String) -> impl View {
    let results = state(Vec::<String>::new());
    let progress = state(0u32);

    vstack((
        // Runs when the view appears, again when `query` changes, and is
        // cancelled when the view disappears.
        text(rx!("{} results", results.with(|r| r.len()))).task_id(query.clone(), {
            let q = query.clone();
            async move {
                let found = compute(move || slow_search(&q)).await;   // on another thread
                results.set(found);                                   // back on the UI thread
            }
        }),
        button("Import", move || {
            let tx = progress.sender();         // Send + Clone
            std::thread::spawn(move || {
                for p in 0..=100 {
                    tx.set(p);                  // applied at the next frame; the latest value wins
                }
            });
        }),
    ))
}
```

- `spawn(future)` runs a future on the UI thread's executor and returns a `Task`. Called in a component's function, the task belongs to the component and is cancelled when the component is removed. Called in a tap handler, it runs to completion even if the screen is closed, so that a save finishes; setting state that no longer exists then does nothing.
- `view.task(future)` starts with the view and is cancelled when the view is removed. `view.task_id(id, future)` also restarts when `id` changes.
- `compute(f)` runs `f` on another thread and resolves on the UI thread. `sleep(duration)` waits.
- `state.sender()` returns a `StateSender<T>`, which other threads use to set or update the state. Its changes are applied at the start of the next frame.
- Reading a `State` whose component has been removed panics. In a task that may outlive its screen, read with `try_get()`.

### 15. Services and data

Services are values shared by every screen: a database, an HTTP client, a store. The app provides them once, where it is built, and screens read them with `use_ctx`:

```rust
use morpho_ui::http::Http;
use morpho_ui::sqlite::Db;

pub fn my_app() -> impl IntoRoot {
    app(my_app_root)
        .provide(Http::new())
        .provide(Db::open("tasks.db").migrations(MIGRATIONS))
}

#[component]
fn task_count() -> impl View {
    let db = use_ctx::<Db>();
    let count = state(0i64);

    text(count).task(async move {
        if let Ok(n) = db.call(|c| c.query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))).await {
            count.set(n);
        }
    })
}
```

- A service must be `Clone`, and cloning it should be cheap: a handle to shared state, such as an `Rc` or an `Arc`.
- `use_ctx::<T>()` panics, naming `T`, when no `T` was provided; `try_use_ctx::<T>()` returns an `Option`.
- `view.provide(value)` provides a value to one part of the screen only, for example a test double in a preview.

The data crates are enabled as features of `morpho-ui`:

- **`io`** (enabled by default): `background(future)` runs a `Send` future on the I/O thread, a Tokio runtime, and resumes on the UI thread with its output. `background_stream(stream)` delivers a stream's items one by one on the UI thread.
- **`http`**: `Http::new()` is an HTTP client that runs on the I/O thread and checks certificates against the platform's trust store. `http.get(url).send().await?` sends a request; `response.error_for_status()?.json::<T>().await?` decodes the body. `http.image_loader()`, provided as a service, lets `image(Image::url(..))` load images from the network.
- **`sqlite`**: `Db::open(name)` opens a SQLite database in the app's data folder, on its own thread, and `.migrations(&[..])` brings its schema up to date. `db.call(|connection| ..)` runs a closure on the database thread and returns its result; `db.watch(..)` re-runs a query when the tables it reads change.
- **`permissions`** and **`notifications`**: runtime permissions and local notifications ([Declaring permissions](getting-started.md#7-declaring-permissions)).
- **`files`**: the system's file and folder pickers. `files().pick_file(FileFilter::images()).await` gives a file to read, `save_file(name, filter)` one to write, and `pick_folder()` a folder that `keep()` and `reopen(..)` bring back after a restart ([File and folder pickers](controls.md#file-and-folder-pickers)).

`morpho_ui::paths::data_dir()`, `cache_dir()` and `temp_dir()` return the app's folders: kept and backed up, cleared by the system when space runs low, and temporary.

[Navigation and app services](app-basics.md) describes these services in more detail.

### 16. Custom layouts

`flow(children)` places its children on a line and wraps them onto the next line when they do not fit, as for tags or chips:

```rust
flow(chips).spacing(8.0).line_spacing(8.0).alignment(Align::Center)
```

When no built-in container fits, implement `LayoutPolicy`. A policy measures each child once and places it:

```rust
#[derive(Clone, PartialEq)]
struct Diagonal {
    step: f32,
}

impl LayoutPolicy for Diagonal {
    fn layout(&self, children: &mut LayoutChildren<'_>, constraints: Constraints) -> Size {
        let (mut x, mut y) = (0.0, 0.0);
        for i in 0..children.len() {
            let size = children.measure(i, constraints.loosen());
            children.place(i, x, y);
            x += self.step;
            y += size.height;
        }
        Size::new(x, y)
    }
}

layout((text("one"), text("two"), text("three")), Diagonal { step: 24.0 })
```

The layout runs again when the policy changes (compared with `PartialEq`) or when the size of a child may have changed; otherwise the previous result is reused. Measuring a child twice in one pass is an error, and panics in debug builds.

---

## Part 2: Reference

The [API reference](https://docs.rs/morpho-ui) on docs.rs documents every item. The tables below summarise the most common ones.

### Views

| View | Description |
|---|---|
| `text(value)` | Text. `value` is a `&str` or `String`, a `State`, a `Derived`, or a closure (`rx!`). `.font(Font::..)`, `.font_size`, `.font_weight`, `.bold`, `.italic`, `.color`, `.text_align`, `.line_limit(n)` |
| `button(label, action)` | A button in the platform's style. `.button_style(ButtonStyle::..)`, `.button_size(ButtonSize::..)`, `.role(Role::..)`, `.disabled(bool)`, `.press_effect(..)` |
| `label(title, icon)` | A text with an icon |
| `icon(Icon::..)` | A Material Symbols icon. `.icon_size`, `.color` |
| `image(source)` | An image, scaled to fit and centred. `ImageData::png(bytes)` or `ImageData::decode(bytes)` for bundled images, decoded once; `Image::url(url)` for an image loaded through the provided `ImageLoader` |
| `spacer()` | Empty space with a weight of 1 |
| `vstack`, `hstack` | `.spacing`, `.arrangement`, `.alignment` |
| `zstack` | `.alignment(Alignment::..)`; a child can override it with `.align(..)` |
| `flow(children)` | Wrapping lines. `.spacing`, `.line_spacing`, `.alignment` |
| `layout(children, policy)` | A custom layout, with any `LayoutPolicy + Clone + PartialEq` |
| `scroll(content)` | `.axis(Axis::Horizontal)`, `.overscroll(Overscroll::..)` |
| `for_each(items, key, row)` | One component per item, matched by key |
| `lazy_vstack`, `lazy_hstack`, `lazy_vgrid` | Like `for_each`, but only the rows near the visible area are built. `.spacing` |
| `list(items, key, row)` | A scrolling, lazy list. `.swipe_actions(..)`, `.refreshable(..)`, `.separators(bool)` |
| `key(id, \|\| view)` | A view identified by `id`; a `Vec` of them is matched by key |
| `Option<V>` | `condition.then(\|\| view)` shows a view or nothing |
| `text_field(state)`, `secure_field(state)` | Editable text. `.label`, `.placeholder`, `.supporting_text`, `.error`, `.text_field_style`, `.multiline`, `.max_lines`, `.keyboard`, `.submit_label`, `.on_submit`, `.capitalization`, `.autocorrect`, `.max_length`, `.filter` |
| `toggle(label, state)` | A switch, or a checkbox with `.toggle_style(ToggleStyle::Checkbox)` |
| `radio_group(selection, options)` | One choice among options |
| `slider(value, range)` | `.step(s)` |
| `picker(selection, options)` | A menu of options, or segments with `.picker_style(PickerStyle::Segmented)` |
| `menu(trigger, items)` | A menu of buttons |
| `date_picker(label, selection)` | A day. `.range(..)`, `.date_picker_style(DatePickerStyle::Graphical)` |
| `time_picker(label, selection)` | A time of day. `.minute_interval(minutes)` |
| `progress()`, `progress_value(fraction)` | An indeterminate spinner; a bar from 0 to 1 |
| `navigation_stack(root).destination(\|route\| view)` | A stack of screens under a navigation bar. `.path(State<Vec<Route>>)` |
| `tab_view((tab(label, icon, content), ..))` | Tabs, each with its own state. `tab(..).badge(..)` |

### Modifiers

| Modifier | Effect |
|---|---|
| `.padding(all)`, `.padding_insets(Insets::..)` | Space around the view |
| `.size(w, h)`, `.width(w)`, `.height(h)` | A fixed size |
| `.fill_max_width()`, `.fill_max_height()`, `.fill_max_size()` | All the space the parent allows |
| `.weight(w)` | A share of the space left in a stack |
| `.align(Alignment::..)` | Placement inside the parent |
| `.offset(x, y)` | Moves the view without changing the layout |
| `.background(color)`, `.border(width, color)`, `.corner_radius(r)` | Drawing around the view |
| `.shadow(Shadow::..)` | A soft shadow under the view |
| `.opacity(o)`, `.scale(s)`, `.rotation(degrees)` | Drawing transforms that do not change the layout |
| `.transition(Transition::..)` | Animates the view when it appears or disappears |
| `.clickable(action)` | Makes the view tappable, with a press effect |
| `.on_touch(\|event\| ..)` | Follows a finger on the view: its `phase`, its `position` in the view and the view's `size` |
| `.ignores_safe_area()` | Extends the view under the system bars |
| `.any()` | Erases the view's type |
| `.navigation_title(text)`, `.toolbar([..])`, `.navigation_bar_hidden(bool)` | The navigation bar of the current screen |
| `.sheet(show, \|\| content)`, `.sheet_item(item, \|v\| content)`, `.full_screen_cover(show, \|\| content)` | Presented screens. `.detents([..])`, `.interactive_dismiss(bool)` |
| `.popover(show, \|\| content)` | A small panel next to the view, closed by a tap outside |
| `.alert(show, title, [..])`, `.confirmation_dialog(show, title, [..])` | Dialogs. `.message(text)` |
| `.task(future)`, `.task_id(id, future)` | Asynchronous work tied to the view |
| `.provide(value)` | A service for this part of the screen |

### State and runtime

| Function | Description |
|---|---|
| `state(initial)` | A `State<T>` owned by the running component |
| `remember(\|\| value)` | Keeps a value across runs, by call order (or by key inside `key`) |
| `derived(\|\| ..)` | A cached `Derived<T>`; readers run again only when it changes |
| `rx!("..{x}..")` | A deferred `format!`, for `text` |
| `key(id, \|\| ..)` | Groups remembered values under `id` |
| `spawn(future)` | Runs a future on the UI thread; returns a `Task` (`cancel`, `is_finished`) |
| `compute(f)`, `sleep(duration)` | Work on another thread; a timer |
| `State::sender()` | A `StateSender<T>` for other threads |
| `animate(target, animation)`, `animation_controller(value)` | Animated values |
| `colors()`, `appearance()`, `look()` | The colour scheme, light or dark, Material or Cupertino |
| `locale()` | The user's month and day names, date and time patterns |
| `safe_area()` | The system bars and cutouts, as insets |
| `use_navigator::<R>()`, `use_ctx::<T>()` | The nearest navigation stack; a provided service |

### Rules

1. `remember` and `state` are identified by call order. In loops whose items change, use `key` or `for_each`.
2. A child is measured once per layout pass. Custom layouts must not measure a child twice.
3. State belongs to the component that created it. After the component is removed, reading the state panics and setting it does nothing.
4. User interface state is only accessed on the UI thread. Use `compute`, `spawn`, `background` or `StateSender` to return to it.
5. A tuple holds up to ten children. Nest tuples for more; they are flattened into the same stack.
6. `fill_max_*` needs bounded space. It has no effect along a scroll axis, and reports a layout error there.

---

## Part 3: How Morpho works

### The crates

| Crate | Role |
|---|---|
| `morpho-runtime` | The reactive runtime: state, derived values, recomposition and the UI-thread executor |
| `morpho-draw` | The display list and its values: colours, rectangles, text styles, images. All a renderer needs |
| `morpho-edit` | The text editing model: selection, IME composition, undo |
| `morpho-core` | Views, the control tree, layout, painting into a display list, input and gestures, theming; re-exports the three above. It contains no Skia or platform code, which CI checks |
| `morpho-macros` | `#[component]` and `#[preview]` |
| `morpho-skia` | Draws display lists with Skia, and lays out text with Skia's paragraph module |
| `morpho-android` | The JNI side of the Android host: the surface, frames from the Choreographer, touches, insets, the keyboard, back, and the wake pipe |
| `morpho-ios` | The iOS host in Rust (`objc2`): a UIKit view backed by a Metal layer, touches, the keyboard, accessibility, and the main-queue wake hook |
| `morpho-desktop` | A `winit` window for the desktop preview |
| `morpho-io` | The I/O thread: a Tokio runtime. Only apps that use it include Tokio |
| `morpho-http` | An HTTP client on `morpho-io`: reqwest with rustls, with certificates checked by the platform (Android's trust manager, Apple's Security framework) |
| `morpho-sqlite` | SQLite through rusqlite, with the library bundled: one thread per database, migrations, live queries |
| `morpho-pickers` | The date and time pickers, `Date` and `Time` |
| `morpho-permissions`, `morpho-notifications` | Runtime permissions and local notifications, through the platform's APIs |
| `morpho-files` | The system's file and folder pickers, and the files behind them |
| `morpho-ui` | Re-exports the above behind features, and the `main!` macro |
| `morpho-cli` | The `morpho` tool, and `cargo xtask` in the repository |

### One frame

A host calls `App::frame()` when something requested a frame: a state change, a touch, a resize, or a task that was woken. A frame goes through these steps:

1. **Asynchronous work.** Values sent from other threads are applied, woken tasks are polled, and invalid scopes are recomposed. This repeats up to four times, so a task started by a view that just appeared runs in the same frame.
2. **Recomposition.** Every invalid scope runs once, parents before children. `derived` values settle before ordinary scopes.
3. **Rebuild.** Each component that ran returns new views. `View::rebuild(previous)` compares them with the previous views and changes only the affected nodes of the control tree.
4. **Layout.** Constraints go down and sizes come up. A node that did not change and receives the same constraints keeps its previous layout. A node measured with exact constraints is a relayout boundary.
5. **Lazy rows.** Lazy stacks build the rows that became visible and remove those more than a screen away. Layout runs again, up to four times, because new rows can move others.
6. **Paint.** The tree becomes a `DisplayList` of drawing commands in logical pixels, clipped and culled to the scroll viewports, with edges snapped to physical pixels.
7. **Render.** Skia draws the list at the host's scale into the window's buffer.

When nothing changed, no frame runs.

### The reactive runtime

- **Slots and scopes.** State lives in a thread-local arena of slots. A *scope* is a function that ran. It records which slots it read; when one of them is set, the scope is marked invalid and a frame is requested.
- **Ownership.** A scope owns the state it created, the values it remembered, its keyed groups and the tasks it spawned. When the scope is dropped, because its component left the tree, all of them are released. Values are dropped outside the runtime's borrow, so their destructors may use the runtime.
- **Keyed groups.** Inside `key`, `remember` uses the group's own position and storage instead of the scope's. Groups not visited during a run are released at the end of the run.
- **The executor.** A task is a pinned future in a slab, with a generation counter. Wakers push `(index, generation)` onto a ready list protected by a mutex, and call the host's wake hook: a pipe on the main looper on Android, `dispatch_async` on the main queue on iOS, an event-loop proxy on the desktop. A cancelled task's generation changes, so late wake-ups are ignored.

### Views and the control tree

- A `View` has four operations: `build` creates its nodes, `rebuild(previous)` updates them from the previous view, `teardown` removes them, and `node` returns its root node.
- A *component* is a view that owns a scope. Its props decide whether its function runs.
- Children are a `ViewSeq`. Tuples are flattened, `for_each` and `Vec<Keyed>` are matched by key, and `Vec<V>` by position. After a rebuild, the container takes the new list of nodes and the tree reorders its children.
- The *control tree* is an arena of nodes (stacks, leaves, scroll containers, custom layouts) with their modifiers, cached layout and layer boxes. The paint pass uses the layer boxes to draw each background, border and press effect on exactly the box it wraps.

### Input

- A tap is hit-tested against the deepest control under the pointer, and fires when the pointer goes down and up on the same control.
- **Press feedback.** `.clickable` marks its node, so the effect's box is the layer of everything written before it. On a press, the app starts the effect and computes its progress at each frame; the paint pass draws it after the node's children, clipped to the node's corner radius. The Material ripple starts under the finger and grows to cover the box, then fades once the finger is lifted and the ripple has finished growing. Inside a scroll container, a press waits 100 ms (Android's tap timeout), so that a drag does not flash it.
- After a tap runs its action, further taps are ignored until the next frame shows the result, so a quick double tap cannot act twice on a screen that is already out of date.
- **Scrolling.** A drag longer than the touch slop goes to the innermost scroll container that can move in its direction. The velocity over the last 100 ms starts an exponential fling.
- **Text input.** Tapping a field focuses it and opens a keyboard session with a new number. The platform bridge (`InputConnection` on Android, `UITextInput` on iOS) sends that number with every call, so a late call meant for a previous field is ignored. Keyboard calls become editing commands, with positions converted from UTF-16. After each change, the app tells the bridge either to update the selection (for the keyboard's own edits) or to restart (when the app or a filter changed the text), so that suggestions and gesture typing are not reset by their own echo. The keyboard's height is added to the root view's padding, and the caret is scrolled into view.

---

## Current limitations

- Rendering uses Skia on the CPU; GPU rendering is planned. App size and memory use have not been measured yet.
- iOS builds target the simulator only. Running on a physical iPhone requires signing, which is not supported yet, and there is no App Store build.
- The desktop window is a development preview, not a supported platform.
- There are no large navigation titles yet.
- The file pickers have not been tested with cloud providers, nor on a physical iPhone.
- A scroll container inside a sheet does not hand a drag over to the sheet in the middle of the drag.
- `.clickable` has no long press; text fields do.
- `compute` and `sleep` use one thread per call; a worker pool and a timer thread are planned.
- `for_each` and `Vec` children build every row; use a lazy stack or a `list` for long collections. Lazy rows lose their state when they scroll far away.
- Controls report their role, label and value to TalkBack and VoiceOver, but this has not yet been tested with the screen readers on devices.
