# Morpho app basics (M3) — design

**Status: accepted on 2026-12-09.** Nothing in this document is built yet. It turns the M3 sketches in [dsl.md](dsl.md) §9–13 and [controls.md](controls.md) §6 into decisions; the ones that changed earlier plans are listed in §12.

M3's goal (architecture.md §17): **the todo example from dsl.md §16 runs on both platforms**: screens in a `navigation_stack`, a `list`, data kept in SQLite, loaded by a `.task`.

## Contents

1. [Scope and order](#1-scope-and-order)
2. [What M3 adds to the core](#2-what-m3-adds-to-the-core)
3. [`navigation_stack`](#3-navigation_stack)
4. [Presentation: `sheet`, `alert`, `confirmation_dialog`](#4-presentation-sheet-alert-confirmation_dialog)
5. [Back](#5-back)
6. [`list`](#6-list)
7. [Services: `provide` and `use_ctx`](#7-services-provide-and-use_ctx)
8. [Files: `paths`](#8-files-paths)
9. [Background I/O and `morpho-http`](#9-background-io-and-morpho-http)
10. [`morpho-sqlite`](#10-morpho-sqlite)
11. [The other M3 controls](#11-the-other-m3-controls)
12. [Decisions](#12-decisions)
13. [Testing](#13-testing)

## 1. Scope and order

controls.md lists a lot for M3. It splits into four slices, each a few pull requests into `staging`:

| Slice | Contents | Why this order |
|---|---|---|
| **M3a** Screens | Presented layers and transitions in the core (§2), `navigation_stack` with its bar (§3), `sheet`, `alert`, `confirmation_dialog` (§4), back on both platforms (§5) | Everything else is shown inside these |
| **M3b** Data | `provide` / `use_ctx` (§7), `paths` (§8), `morpho-sqlite` (§10), `background` and `morpho-http` (§9) | The todo example needs a database; HTTP shares the I/O runtime |
| **M3c** Lists | `list` with swipe actions and pull to refresh (§6); then **the dsl.md todo example on both phones** | Closes M3's goal |
| **M3d** Controls | `toggle`, `radio_group`, `picker`, `slider`, `progress`, `menu`, `tab_view`, `label`, `image(url)`, `lazy_vgrid` (§11) | Independent leaf controls, any order |

M2.5 (the native-control seam spike, architecture.md §17) is postponed, and date and time pickers move to M4 (§12).

## 2. What M3 adds to the core

Three pieces of plumbing that navigation, sheets, dialogs and menus all need. Today each of these exists once, written for a single use (the edit menu, the ripple, the fling).

### 2.1 Presented layers

A **layer** is a subtree drawn above the app's root: a pushed screen during its transition, a sheet, a dialog, a picker's menu.

- Each layer is a **separate root in the same control tree**, built from a view like any other. Focus, text fields, taps, scrolling, lazy rows and tasks work inside it unchanged.
- `App` keeps an ordered stack of layers above the base root. Each frame lays every layer out against the window (inside the safe area unless it ignores it), paints them in order after the base, and hit-tests them **top first**.
- A **modal** layer (sheet, dialog) has a scrim: input never reaches the layers below. A tap on the scrim is the layer's to handle (a sheet closes; an alert ignores it).
- The text handles, the magnifier and the edit menu stay above every layer, as now.
- Keyboard avoidance (text-ime.md) pads the top layer that holds the focused field, not the base.

Layers are created by views, not by `App` directly: `view.sheet(show, content)` builds nothing while `show` is false, and registers a layer when it turns true. Tearing down the view that owns a layer removes the layer.

**Built (M3a part 1):** `view.present(content: Option<W>, style, on_dismiss)` is the building block sheets, dialogs and navigation will use; apps are not meant to call it directly. How it came out:
- The window is a `zstack`: the root view's container, then one container per layer, each filling the window inside the safe area (`LayerStyle::ignores_safe_area` opts out). Input goes to the layers top first and stops at the first modal one.
- A `LayerStyle` sets the alignment, whether the layer is modal, its scrim colour, whether a tap on the scrim or back dismisses it, and its hidden `Appearance` and enter and exit `Timing`s.
- When the content turns `None`, it is **torn down at once** (state freed, tasks cancelled). Its nodes stay on screen, inert, while the exit transition plays; a leaving layer neither takes nor blocks input. Showing it again meanwhile builds a fresh layer.
- Keyboard avoidance pads every layer like the root view for now, rather than only the top one that holds the focused field. `Submit::Next` stays within the focused field's layer.

### 2.2 Transitions

M3 needs timed movement: a screen sliding in, a sheet rising, a scrim fading, a dialog growing in.

- An internal `Transition { from, to, start, duration, curve }` read against `App`'s clock, with the platform curves (Material's emphasized decelerate, iOS's spring-like ease out). While any transition runs, `App` asks for frames; when none runs, it sleeps.
- A transition moves a layer as a whole: an offset, a scale and an opacity applied when the layer is painted. This needs two new display-list commands, `PushLayer { offset, scale, opacity }` / `PopLayer` (a Skia `save_layer` with alpha). Nothing is laid out again during a transition.
  - **Built:** the offset is a node translation (`Tree::set_translation`), so frames and hit tests follow the sliding layer, and it can be a fraction of the content's size (a sheet one content height down) plus logical pixels. Scale and opacity are drawing only: `PushLayer { opacity, scale, pivot }` around the content's centre. The scrim fades with the transition's progress.
- **Interruptible:** a gesture (the iOS back swipe, dragging a sheet) can take a transition over at its current value, and release it towards either end with the finger's velocity.
  - **Built:** hiding a layer during its enter transition turns it around from where it is, over the part of the exit time left. Driving a transition from a finger comes with the first gesture that needs it (the edge swipe or a sheet drag).
- Not a public animation API. `.animation(..)` and friends are M4.

### 2.3 Back requests

A small core API that both the Android back button (§5) and the iOS back swipe go through:

- `App::wants_back() -> bool`: whether Morpho has something to close.
- `App::back()`: closes the topmost thing, in this order: an open edit menu or picker menu, a dialog, a sheet, the top pushed screen.

**Not** on the list: a focused field with the keyboard open. hosts.md §7 had it there. But on Android the system closes the keyboard itself before the app ever sees back, so Morpho would only see a blur with no keyboard to close.

**Built:** `wants_back()` and `back()` cover the edit menu and layers whose style dismisses on back; a modal layer that does not puts the layers under it out of reach. The desktop preview calls `back()` on Escape. The Android host calls them (§5).

## 3. `navigation_stack`

```rust
#[derive(Clone, PartialEq)]
enum Route { Detail(i64), Settings }

navigation_stack(home())
    .destination(|route: Route| match route {
        Route::Detail(id) => detail(id).any(),
        Route::Settings => settings().any(),
    })

// in a screen's body
let nav = use_navigator::<Route>();         // Copy handle to the nearest stack of Route
button("Open", move || nav.push(Route::Detail(7)))
button("Back", move || nav.pop())
view.navigation_title("Inbox").toolbar(button(Icon::Plus, add))
```

### 3.1 Routes and the path

- The stack's state is a **path**: `State<Vec<Route>>`. The root screen is not in it; each entry is one pushed screen. `Route: Clone + PartialEq + 'static`.
- `.path(state)` gives the app the path to read and write: push, pop, pop to root, or replace the whole path for a deep link. Without it the stack keeps its own path.
- `use_navigator::<R>()` returns the nearest enclosing stack whose route type is `R`: `push`, `pop`, `pop_to_root`, `set_path`. It must be called in a body, like `state(..)`, and the handle is captured by closures. dsl.md's free `navigate(..)` is replaced: a tap handler runs outside any body, so it would not know which stack to use when there are several (tabs, a stack inside a sheet).
- Each path entry is built by `.destination(..)`, keyed by its index **and** its route. Replacing an entry with a different route builds a new screen; pushing the same route twice builds two screens.

### 3.2 Screen lifetime

- A **pushed screen** is a component subtree. Popping it tears it down: its state is freed and its `.task`s and body `spawn`s are cancelled (dsl.md §12).
- **Covered screens stay built.** Their state and tasks live on, as in SwiftUI. They are not laid out or painted while fully covered, so they cost memory but no frame time. Going back shows them exactly as they were, scroll offset included.
- Process death loses the path, as it loses all state in V1 (hosts.md §6).

### 3.3 The bar

The stack draws the bar, not the screen. A screen describes its bar with modifiers that write upward to its stack (like SwiftUI's preferences):

| Modifier | Effect |
|---|---|
| `.navigation_title(text)` | Title, reactive (`rx!` works) |
| `.navigation_title_mode(TitleMode::Large \| Inline)` | iOS large title that collapses on scroll; the Material large top app bar |
| `.toolbar(items)` | Trailing actions; `toolbar_item(..).placement(Placement::Leading)` for leading ones |
| `.navigation_bar_hidden(bool)` | No bar for this screen |

| | Android (Material 3) | iOS (Cupertino) |
|---|---|---|
| Height | 64 dp small top app bar; large: 152 dp collapsing to 64 dp | 44 pt; large title: 96 pt collapsing to 44 pt |
| Back | Arrow at the start, when the path is not empty | Chevron with the previous screen's title (or "Back" when it does not fit) |
| Title | Start-aligned | Centred (inline), leading (large) |

The bar sits under the top safe area, and its background extends behind the status bar. Screen content is laid out below it.

### 3.4 Transitions

| | Push | Pop |
|---|---|---|
| Android | Material shared axis X: the new screen slides in 30 dp from the end while fading in; the old one fades out, 300 ms | The reverse |
| iOS | Slides in from the right edge; the screen below moves left by a third and dims slightly, 350 ms | The reverse; **interactive** with the edge swipe |

- **iOS edge swipe:** a drag starting within 20 pt of the left edge, on a stack with a non-empty path, moves the top screen with the finger. On release it pops if the screen is more than half off or the finger moves right fast enough, and slides back otherwise. The swipe is a gesture in core (hosts.md §7), so it wins over a scroll that began at the edge.
- Android's predictive back inside the stack is post-V1. Leaving the app keeps the system's predictive back (§5).
- Only the top screen and, during a transition, the one under it are laid out and painted.

**Built (M3a part 3):** `navigation_stack(root).destination(..).path(..)`, `use_navigator::<R>()` (`push`, `pop`, `pop_to_root`, `set_path`, `path`, `depth`), `.navigation_title`, `.toolbar` and `.navigation_bar_hidden`, both transitions, the iOS edge swipe and back. How it came out:
- **Finding the stack.** A build now carries a small immutable context down the tree (`view/ctx.rs`), which components and lazy stacks keep for later rebuilds. The stack puts its navigator and each page's bar slot in it. It is the internal start of `provide`/`use_ctx` (§7). `use_navigator` reads it from inside a component's body, so a screen that calls it must be a `#[component]`; it panics when no stack of that route type is above.
- **Pages.** Each screen is a page: its own bar above a holder that fills the rest. The stack is a `zstack` of pages. Covered pages are hidden (new tree flags: `hidden` skips painting and hit tests; `inert` skips hit tests during a transition) but stay built, so state, tasks and scroll offsets survive. Popping tears the screen down.
- **The bar is per page**, so on iOS the whole page, bar included, slides; UIKit keeps one bar and cross-fades its titles. Close enough for V1. The back buttons are drawn as line icons: Material's `arrow_back` (24 dp in a 48 dp target) and the iOS chevron (blue, with the previous screen's title or "Back"). A new draw command, `StrokePath`, strokes them; icons have no public API yet (M4).
- **Transitions:** Material slides 30 dp and fades (the old screen fades out over the first 35%), 300 ms, `Curve::STANDARD`. iOS slides in from the right edge while the page below moves a third of the width, 350 ms, ease-out. The page below is not dimmed yet. Taps are ignored while a transition runs.
- **Edge swipe:** in core (`app/stacks.rs`), Cupertino look only. It claims the touch once it has moved right past the touch slop, and pops past half the width or faster than 500 pt/s; otherwise it slides back from where it is.
- **Not yet:** `navigation_title_mode` (large titles), leading toolbar items and `toolbar_item`, icons in toolbar actions, and `rx!` titles (a title is a `String`; a screen whose title changes rebuilds with the new one, which updates the bar).
- Checked on a Galaxy A15 (Android 16) with the gallery, which is now a navigation stack.

## 4. Presentation: `sheet`, `alert`, `confirmation_dialog`

All three are modal layers (§2.1), owned by the view the modifier is on.

```rust
view.sheet(show_filters, || filters())             // State<bool>
    .detents(&[Detent::Medium, Detent::Large])
    .interactive_dismiss(true)

view.alert(show_delete, "Delete this task?", (
    button("Delete", delete).role(Role::Destructive),
    button("Cancel", || {}).role(Role::Cancel),
))
.message("This cannot be undone.")

view.confirmation_dialog(show_share, "Share", (..))
```

- **Two-way state:** the modifier shows the layer when the `State<bool>` turns true. Dismissing it (a swipe, the scrim, back, an alert button) sets the state back to false. The app can also close it by setting false.
- An item-driven form, `view.sheet_item(selected: State<Option<T>>, |item| ..)`, covers "edit this row": the sheet shows while the state is `Some`.
- **Sheet:**
  - Rises from the bottom over a scrim.
  - Detents: `Medium` is half the window, `Large` the full height minus the top safe area. Dragging the grabber or the content's top edge moves between them; dragging below the lowest one dismisses, unless `.interactive_dismiss(false)`.
  - Inside a sheet, a `scroll` at its top hands a downward drag to the sheet, as on both platforms.
  - Material: a modal bottom sheet with 28 dp top corners and a drag handle. Cupertino: a sheet with 10 pt corners; the screen behind it does not shrink in V1.
- **Alert:**
  - A centred dialog over a scrim.
  - Material: 28 dp corners and text buttons at the end.
  - Cupertino: a 270 pt panel with stacked or side-by-side buttons; `Role::Cancel` is bold and last.
  - The scrim does not dismiss it. Back on Android runs the `Cancel` button if there is one.
- **Confirmation dialog:** Material shows a bottom sheet of actions; iOS an action sheet with a separate Cancel.
- A sheet can present its own sheet or alert. Layers stack in the order they open.
- `.full_screen_cover(show, view)`: a layer with no scrim and no detents, covering the window. On Android it slides up; on iOS it covers.

**Built (M3a part 2):** `sheet`, `alert` and `confirmation_dialog`, in the look `env::look()` gives (Material on Android and the desktop, Cupertino on iOS; `env::set_look` overrides it). How they came out:
- `view.sheet(show, || content)` sizes the sheet to its content, at most 640 wide, inside the safe area (so it rides above the keyboard). A filler carries its surface under the navigation bar.
  - Detents, dragging, `sheet_item` and `full_screen_cover` came in part 4, below.
- `alert` and `confirmation_dialog` take an **array of buttons**, not a tuple: `[button("Cancel", ..).role(Role::Cancel), button("Delete", ..).role(Role::Destructive)]`. A dialog draws them itself, so they must all be `Button`s. `.message(..)` adds text under the title.
- **Button order:**
  - Material alerts put `Cancel` left of the confirming action, at the end of the row.
  - iOS puts two buttons side by side with `Cancel` on the left; with more, they are stacked and `Cancel` is at the bottom.
  - Confirmation dialogs list `Cancel` last (iOS: in its own group).
- **Dismissal:**
  - A tap outside, or back, closes a confirmation dialog and runs its `Cancel` button.
  - An alert ignores the scrim; back runs its `Cancel` button, and an alert without one ignores back.
  - Any button closes the dialog, then runs.
- `view.any()` (`AnyView`) erases a view's type. Dialogs use it to change their layout by look, and `navigation_stack` destinations will use it.
- Buttons in dialogs ripple the Material way on iOS too, until Cupertino styling (M4).

**Built (M3a part 4):** dragging sheets, detents, `interactive_dismiss`, `sheet_item` and `full_screen_cover`. How they came out:
- `.sheet(..).detents([Detent::Medium, Detent::Large])`; `Detent::Fraction(f)` and `Detent::Height(h)` too. Heights are measured in the room the sheet has: the window inside the safe area, above the keyboard. `Medium` is half of that room, not half the window. The sheet opens at its lowest detent. Without detents it is as tall as its content.
- **The sheet resizes** between detents rather than sliding a full-height sheet partly off screen, so its content always fits (as UIKit does; Material slides). Below its lowest detent it keeps that height and slides down. Its layer's transition follows the finger, so the scrim fades, and a release that closes it carries on from there.
- **Release:** the nearest detent, or closed below half the lowest. A flick faster than 800 pt/s goes to the next detent in its direction, or closes from the lowest. It settles in 300 ms (Material) or 350 ms (iOS).
- **The whole sheet is draggable**, not only the handle. A vertical scroll inside it keeps a downward drag unless it is at its top, and keeps an upward one once the sheet is at its highest detent. The scroll and the sheet do not yet hand over in the middle of one drag. The Material confirmation dialog is a sheet too, so it can be dragged away.
- `.interactive_dismiss(false)`: a drag down springs back, and a tap outside and back do nothing; only the app closes it. Back is taken (`wants_back()` is true), so the system does not leave the app under it. The same now holds for an alert without a `Cancel` button, which until now let back reach the system.
- `view.sheet_item(item: State<Option<T>>, |item| ..)`: a sheet while `Some`. A different item rebuilds the content in place rather than closing and opening again.
- `view.full_screen_cover(show, || ..)`: slides up over the whole window, with no scrim. Its surface reaches under the system bars, and back closes it.
- Checked on the Galaxy A15: detents, scrolling inside a Large sheet, flicks, a sheet that stays, `sheet_item` and the cover.

## 5. Back

**Android:**
- Morpho registers for back **only while it has something to close** (`App::wants_back()`), so leaving the app keeps the system's predictive-back animation. The host checks after every frame and registers or unregisters:
  - API 33 and up: an `OnBackInvokedCallback` on the window's `OnBackInvokedDispatcher`.
  - Below 33: `MorphoActivity.onBackPressed()` asks `App::back()` and falls through to the system when it returns false.
- `enableOnBackInvokedCallback` stays unset in the template manifest until Morpho draws its own predictive animations (post-V1). The API 33+ callback works either way.
- New JNI: `nativeBack(): Boolean` and `nativeWantsBack(): Boolean`. This is JNI protocol 5.

**Built:** M3a part 2 relied on `onBackPressed()` alone. That stopped working on Android 16: an app targeting API 36 never gets `onBackPressed()` and the system closes the app. Built as designed now, apart from `nativeWantsBack`:
- After each frame Rust compares `App::wants_back()` with what it last told Kotlin, and on a change calls `MorphoBack.setWanted(Boolean)` (JNI protocol 6). On API 33 and up, `MorphoActivity` registers an `OnBackInvokedCallback` while it is true and unregisters it when it is false. The callback calls `nativeBack()`, and the system's back when that returns false.
- Below API 33, `onBackPressed()` asks `nativeBack()` first, as before.
- Back pops the innermost shown navigation stack that has a screen pushed, unless a layer above it closes on back first. A modal layer that does not close on back blocks everything under it.
- Checked on a Galaxy A15 (Android 16): back closes a sheet, an alert or a dialog, then pops the screen, then leaves the app with the system's animation. Checked on a Note20 (Android 13) in part 2.

**iOS:** there is no system back. It's the bar's back button and the edge swipe (§3.4), both in core.

**Desktop preview:** Escape calls `App::back()`.

## 6. `list`

```rust
list(todos, |t| t.id, |t| todo_row(t))
    .swipe_actions(|t| (button("Delete", move || delete(t.id)).role(Role::Destructive),))
    .refreshable(async move { reload().await })
    .separators(true)
```

- `list` is a vertical `scroll` around a `lazy_vstack`, with the same items, keys and row semantics. A row that leaves the visible area is torn down and loses its state; keep state that must survive in the items (lazy.rs already documents this).
- **Separators:** Material lists have none by default. Cupertino has inset hairlines, not under the last row.
- **Swipe actions:**
  - A horizontal drag on a row slides it to reveal its trailing actions, and a full swipe runs the first one when it is `Destructive`.
  - The horizontal drag wins only after it is clearly horizontal (the slop, then the angle), so vertical scrolling is unaffected.
  - One row is open at a time; a tap elsewhere closes it.
  - Material has no swipe-action pattern, but Android apps commonly use swipe to delete. Morpho offers the same gesture on both, styled per platform (§12, decision 5).
- **Pull to refresh:** `.refreshable(future)` on `list` and `scroll`.
  - Pulling down at the top past a threshold starts the future; the indicator shows until it completes.
  - Material: a circular indicator that slides down over the content. Cupertino: an activity indicator revealed under the overscroll.
  - This needs the overscroll that scroll containers lack today (progress.md, scroll follow-ups), at least at the top edge.

**Built (M3c part 1):** `list`, swipe actions, separators and pull to refresh. How it came out:
- `list(items, key, row)` is `scroll(lazy_vstack(..))` with each row wrapped: its content gets the list's background, so the actions under it stay hidden. Rows are torn down out of view as before, and a row's swipe state goes with it.
- **Two changes to the sketch above:** `.swipe_actions(|t| [button(..), ..])` takes anything that iterates over buttons, like `alert`, instead of a tuple. `.refreshable(|| async { .. })` takes a function that returns a future, because each pull needs a new one.
- **Swipe actions:** only trailing ones. The first action is at the trailing edge. Actions are drawn by the list from each button's label and role: red for `Destructive`, the primary colour (Material) or grey (Cupertino) otherwise. While the row moves, the actions' leading edge follows the content's trailing edge.
  - A drag becomes a swipe past the touch slop when it is more horizontal than vertical, else it scrolls. A release opens the row past half the actions' width (or on a flick to the left) and closes it otherwise. Without a full swipe, the row resists being dragged past its actions.
  - **Full swipe:** past 60 % of the row's width, a release runs a destructive first action; the row slides out and comes back unless the action removed it. The gap the row leaves shows the action's colour.
  - One row is open at a time: opening one, starting a scroll, or a touch anywhere but on its actions closes it, and that touch taps nothing. A tap on an action runs it and closes the row.
  - The app moves rows through a controller each row registers (`SwipeCtl`, like sheets' `SheetCtl`); content and actions move by node translation, so no layout runs while a row moves.
- **Pull to refresh:** `.refreshable(..)` on `list` and on `scroll`. A downward drag at the top pulls, even when the content fits, and a drag back up undoes the pull before it scrolls. Past 64 points a release starts the future (on the UI executor; it runs until it completes even if the list goes away) and the indicator rests until it completes; below, it goes back. No fling after a pull.
  - Material: the pull follows the finger at half speed. A 40-point disc with an arc that grows with the pull and turns while refreshing slides down over the rows, which stay put; the top edge does not stretch.
  - Cupertino: since M4 the pull is the scroll's bounce (polish.md §15). The rows move down on the rubber band, uncovering an eight-spoke indicator, and the 64 points and the 56-point resting place are measured on what shows, as with `UIRefreshControl`. This holds with `.overscroll(Overscroll::Never)` too.
  - The indicator is a new `Content::Spinner` drawn with `StrokePath` and `FillCircle`, so the renderer needed no change.
- **Separators:** on by default in the Cupertino look only, inset 16 points, not under the last row; `.separators(bool)` overrides.

## 7. Services: `provide` and `use_ctx`

```rust
morpho::main!(app(todo_app)
    .provide(Db::open("todos.db").migrations(MIGRATIONS))
    .provide(Http::new()));

let db = use_ctx::<Db>();          // in a body; panics with the type's name if none was provided
let api = try_use_ctx::<Http>();   // Option
```

- A **type map** of values, each `Clone + 'static` (cheap handles: `Db` and `Http` are `Arc`s inside).
- `.provide(v)` on the app makes `v` visible everywhere. `.provide(v)` on a view makes it visible to that subtree only, replacing an outer value of the same type (Compose's `CompositionLocalProvider`). That's how a test or preview swaps in a fake database.
- `use_ctx` is read during build, like `state(..)`, and the handle is captured by closures and tasks. A provided value does not change while its subtree lives. Changing data goes in `State`s.
- The `main!` macros on both platforms take the app builder instead of a bare root. `app(root)` with no `provide` stays valid, so existing apps keep compiling.

**Built (M3b part 1):** as designed. How it came out:
- `app(root).provide(..)` returns an `AppBuilder`; `view.provide(v)` wraps a view in `Provide`. Hosts take anything that is `IntoRoot`: a function returning the root view (as before) or an `AppBuilder`.
- The values go into the context `navigation_stack` already used for its navigator. A component keeps the context it was built in, so a body that recomposes on its own still finds them.
- `use_ctx` panics with the type's name and says where to add `.provide`.
- **Order matters for files.** The `main!` macros run their argument inside the host's start, after the folders of §8 are set: `app(root).provide(Notes::file())` would otherwise reach `paths::data_dir()` before Android had passed its folders.

## 8. Files: `paths`

```rust
paths::data_dir()    // kept, backed up: Android getFilesDir(), iOS Application Support/
paths::cache_dir()   // may be cleared by the system: Android getCacheDir(), iOS Caches/
paths::temp_dir()
```

- The host passes the three paths once at startup: Android in `nativeCreate`, from the `Context`; iOS from `NSFileManager`. Desktop uses `dirs`-style folders under the app's name.
- iOS creates Application Support on first use; it does not exist on a fresh install.

**Built (M3b part 1):** `morpho_core::paths::{data_dir, cache_dir, temp_dir}`, each created on first call. How it came out:
- **Android** reads `getFilesDir()` and `getCacheDir()` from the `Context` over JNI in `nativeCreate`, so Kotlin did not change. It has no temp folder of its own: `temp_dir()` is `cache/tmp`.
- **iOS** builds them from `HOME` (the app's sandbox container, which `NSHomeDirectory` reads) and `TMPDIR`: `Library/Application Support`, `Library/Caches`.
- **Desktop** needs no host: on first use it picks the per-user folders named after the executable (`%APPDATA%\gallery`, `~/Library/Application Support/gallery`, `~/.local/share/gallery`), with no `dirs` dependency.
- Morpho's own tests use folders under the system temp folder.

## 9. Background I/O and `morpho-http`

### 9.1 `background(..)`

```rust
let user = background(api_call()).await;   // the future runs on the I/O thread; awaited on the UI thread
```

- **One I/O thread** with a single-threaded Tokio runtime, started on first use (architecture.md §11). `background(fut)` needs `fut: Future + Send + 'static`. It returns a future for the UI executor, which wakes through the host as other tasks do. Dropping it aborts the task.
- `background_stream(s)` delivers a stream's items on the UI thread.
- Tokio does not go into `morpho-core`. A new crate, **`morpho-io`**, holds the runtime and `background`; `morpho-http` and `morpho-sqlite` depend on it. Apps without networking or a database carry no Tokio (§12, decision 3).

**Built (M3b part 2):** `morpho-io` with `background`, `background_stream` and two additions. How it came out:
- The runtime is built on the first call and moved to a thread named `morpho-io` (`THREAD_NAME`), which runs it forever. Tokio features: `rt`, `time`, `sync`, `net`, `io-util`; `morpho-http` will use `net`.
- `Background<T>` wraps Tokio's `JoinHandle`. The UI executor's wakers are already thread-safe, so the I/O thread wakes the task directly and the host schedules a frame, with nothing new in `morpho-core`. A panic in the future resumes where the result is awaited. `Drop` aborts.
- `BackgroundStream<T>`: a forwarding task on the I/O thread and a channel of 64 items, so a fast stream pauses when the UI falls behind. `next().await`, or `futures_core::Stream`. `Drop` aborts the forwarder, which drops the stream.
- **Added:** `stream(|tx| async move { .. })`, a stream written as a function, since Tokio has no stream type of its own without `tokio-stream`; `tx.send(item).await` returns `false` once nobody reads. And `pub use tokio`, so code for the I/O thread (`tokio::time::sleep`) needs no Tokio dependency of the app's own.
- Core's `sleep` and `compute` still use a thread per call; moving them onto this runtime would put Tokio into `morpho-core`.

### 9.2 `morpho-http`

```rust
let api = use_ctx::<Http>();
let todos: Vec<Todo> = api.get("https://example.com/todos").send().await?.json().await?;
```

- A thin wrapper over `reqwest` (rustls, JSON, gzip), with requests run through `background`, so callers await on the UI thread with no `Send` bounds on their side.
- Re-exports `reqwest` types where wrapping adds nothing: `Method`, `StatusCode`, `HeaderMap`.
- **TLS roots: the platform's (§12, decision 4).** `rustls-platform-verifier` checks certificates against the system store, so user-installed and enterprise CAs work. On Android it needs a small Kotlin/Java part in the APK: the Gradle path adds it as a dependency; the fast path dexes it into the host like the Kotlin stdlib. A `webpki-roots` feature uses bundled Mozilla roots instead.

**Built (M3b part 3):** as designed, on reqwest 0.13. How it came out:
- **reqwest 0.13** uses `rustls-platform-verifier` itself. Its `rustls-no-provider` feature keeps that verifier and leaves the crypto provider to us: **ring**, installed once on first use. aws-lc-rs, reqwest's default, needs cmake to cross-compile for Android on Windows. rustls marks ring's provider deprecated for lacking post-quantum key exchange; the classic groups remain.
- `Http::new()`, `Http::builder()` (timeouts, default headers, user agent), `get`/`post`/`put`/`patch`/`delete`/`request`, `Request::{header, headers, bearer_auth, query, json, body, timeout, send}`, `Response::{status, headers, url, error_for_status, bytes, text, json}`. Errors are one `Error` enum (`Request`, `Status`, `Json`) whose message includes the cause (DNS, TLS, refused). Default user agent `morpho-http/<version>`, timeout 30 s.
- **JSON is decoded on the UI thread** from bytes read on the I/O thread, so app types need not be `Send`. Request bodies are serialised on the calling thread for the same reason.
- **reqwest needs Tokio's runtime in places that do not await:** building the client (its timers) and calling `send`, which starts the timeout timer when called. The client is built inside `morpho_io::with_runtime` (new), and `send`, `bytes` and `text` are called inside the future that runs on the I/O thread.
- **Android:** on first use `morpho-http` hands the verifier the JVM and the `Context` that `morpho-android` registered with `ndk-context` (`init_with_env`), so `morpho-android` does not depend on it. The Kotlin component is an `.aar` in rustls's Maven archive on GitHub, versioned like the `rustls-platform-verifier-android` crate:
  - **fast path:** xtask reads the app's `cargo tree`, downloads the `.aar` once into `~/.morpho`, checks it against a SHA-256 pinned in `xtask/src/android/verifier.rs`, and dexes its `classes.jar` with the host. It also compiles the `.aar`'s `res` folder, a network security config that lets the verifier fetch revocation lists (CRLs) over plain HTTP from the hosts CAs publish them on, and points the manifest's `android:networkSecurityConfig` at it. Without it, a certificate that names no OCSP responder (Let's Encrypt's and Google Trust Services' since 2025) fails as revoked: Android falls back from OCSP to the CRL and accepts the certificate only if it can read that CRL. It also adds INTERNET to the manifest when the app uses `morpho-http` or `reqwest`.
  - **Gradle:** the app's `settings.gradle.kts` (the counter template) reads the version from `cargo tree` and adds the Maven repository; the `:morpho` module adds the dependency. The module's new `consumer-rules.pro` keeps `org.rustls.platformverifier` and `dev.morpho` through R8 (before, nothing kept the host's methods that only Rust calls, such as `MorphoIme.request` and `MorphoBack.setWanted`).
- `webpki-roots` uses the `webpki-root-certs` crate (whole certificates, which reqwest needs) as the only roots.

## 10. `morpho-sqlite`

```rust
let db = Db::open("todos.db").migrations(&[
    "CREATE TABLE todos (id INTEGER PRIMARY KEY, title TEXT NOT NULL, done INTEGER NOT NULL DEFAULT 0)",
]);
let todos: Vec<Todo> = db.call(|c| Todo::all(c)).await?;
```

- `rusqlite` with `bundled`, so it has the same SQLite on both platforms. Each database gets **one dedicated thread** that owns the connection. `db.call(f)` sends the closure there and returns a future that resolves on the UI thread. Calls run in order, so there is a single writer and no `SQLITE_BUSY`.
- Paths are relative to `paths::data_dir()` unless absolute.
- **Migrations:** an ordered list of SQL strings, numbered by position. `PRAGMA user_version` records how many have run, and each runs in a transaction on open. WAL mode and foreign keys are on by default.
- **Live queries** (dsl.md §18, free): `db.watch(|c| Todo::all(c))` returns a `State<Option<Result<T>>>` that runs again when a table it read changes, using SQLite's update hook. The state is owned by the component that called `watch`. It lands as its own pull request right after M3c (§12, decision 6).

**Built (M3b part 4):** as designed, on rusqlite 0.43 (`bundled`, plus `cache` for `prepare_cached`). How it came out:
- `Db::open(path)` and `Db::memory()` (for previews and tests, as in `.provide(Db::memory())`) return at once: the connection is opened on the database's thread, named `morpho-sqlite <file>`. `.migrations(&[..])` queues the migrations before any later call. `db.call(|c| ..)` takes `&mut Connection`, so `c.transaction()` works, and returns a `Call<T>` future. `db.path()` says where the file is. rusqlite is re-exported (`morpho_sqlite::rusqlite`, `params`, `Connection`, `OptionalExtension`, `Transaction`).
- **No Tokio:** the thread reads a std channel and fills a slot the future polls, so any executor can await a call and apps that only use SQLite carry no runtime. `morpho-sqlite` depends on `morpho-core` only, for `paths::data_dir`.
- **Errors:** one `Error` enum. `Sqlite` comes from the closure. `Open` and `Migration { number }` mean the database could not be set up: the failed migration is rolled back, and every call returns the same error, so a screen can show it. `TooNew { version, known }` refuses a database written by a newer app (more migrations than this one has), rather than running against a schema it does not know.
- A migration may hold several statements (`execute_batch`), and the version is set in the same transaction.

**Built (live queries):** `db.watch(|c| query)` in a component body returns `State<Watched<T>>` (`Option<Result<T>>`, `None` until the first run). How it works, all on the database's thread:
- While the query runs, SQLite's **authorizer** records each table it reads. The statement cache is flushed first, because SQLite only asks the authorizer while compiling. The tables are recorded again on every run.
- The **update hook** records each table a statement writes to; the **rollback hook** forgets them.
- After each call, once nothing is left uncommitted, every live query that read a changed table runs again and sends its result with a `StateSender`. A transaction of 1,000 inserts runs it once; a rolled-back one, not at all.
- The query is registered by `remember` in the calling component; when the component goes, its handle is dropped and the query is removed. On a database that failed to open or migrate, the state holds that error and the query never runs. A query that panics gives `Error::WatchPanicked`.
- Not seen: changes made by another process or another connection to the same file.
- **A panic in a call** is raised where it is awaited, like `background`; an open transaction is rolled back and the database goes on.
- **Dropping the last `Db` does not wait:** the thread finishes the calls already made, then closes. Opening the same file again straight after can overtake them; the tests wait for a call first.
- WAL mode and foreign keys are on; `journal_mode` answers `memory` for `Db::memory()`.

## 11. The other M3 controls

These are leaf views on top of the pieces above. Their look per platform is in controls.md §4, and each is a small pull request. `date_picker` and `time_picker` moved to M4 (§12, decision 7).

| Control | Needs |
|---|---|
| `toggle`, `radio_group`, `slider`, `progress`, `label` | Nothing new |
| `menu`, `picker` (menu style) | A non-modal layer (§2.1) anchored to the control, closed by a tap outside or back |
| `tab_view` | One `navigation_stack` per tab, kept alive across tab switches; the bar at the bottom |
| `image(url)` | `morpho-http`, decoding on the worker pool, a memory cache |
| `lazy_vgrid` | `lazy_vstack`'s machinery with rows of cells |

**Built (M3d part 1):** `toggle` (`ToggleStyle::Switch` and `Checkbox`), `radio_group`, `progress()` and `progress_value(..)`, in `view/controls.rs`. How it came out:
- They are drawn from stacks and modifiers (rounded boxes, outlines, the `Glyph::CHECK` line icon), each in a component of its own that reads the state, so a change redraws the control without running the screen's body. Tapping anywhere on a toggle's row flips it; tapping a radio row picks it.
- Sizes follow the platforms: Material 3's 52 × 32 switch (thumb 24 on, 16 off), 18 pt checkbox and 20 pt radio; the iOS 51 × 31 green switch, a Reminders-style circle for the checkbox, and a checkmark on the chosen row of a radio group, with hairlines between rows.
- `progress()` reuses pull to refresh's spinner without its disc (`Spinner::framed`); the app turns every shown spinner each frame (`app/spinner.rs`) and stops asking for frames when none is left. `progress_value` takes an `f32`, a `State<f32>`, a `Derived<f32>` or a closure (`IntoFraction`); outside 0 to 1 it is clamped.
- Not animated yet: a switch's thumb jumps. `label` waits for public icons (M4).

**Built (M3d part 2):** `slider(value, a..=b)` with `.step(s)` and `.on_editing_changed(..)`, as sketched in controls.md, in `view/controls.rs` (drawing) and `app/slider.rs` (the finger).
- Drawn by a small layout policy: the track across the whole width, the filled part up to the thumb's centre, the thumb kept inside at both ends. Material 3: a 4 pt track, a 20 pt thumb, 48 pt tall. iOS: the blue fill, a white 28 pt thumb with a thin edge, 44 pt tall.
- The finger, like a swipe row's: past the touch slop, a drag more horizontal than vertical becomes the slider's (a vertical one scrolls), and the press and ripple of what holds the slider are cancelled. Material: a tap moves the thumb to the finger and a drag keeps it under the finger. Cupertino, as `UISlider`: a tap does nothing and a drag moves the thumb by as much as the finger. Values snap to the step and stay in the range; the finger may leave the slider while it drags. `on_editing_changed` hears `true` when a drag takes the slider (or a tap lands) and `false` when it ends or the system takes the pointer.
- Not yet: the thumb does not grow while pressed (Material) and there is no haptic tick per step.

**Built (M3d part 3):** `tab_view((tab(label, glyph, screen), ..)).selection(state)`, with `.badge(..)` on a tab, in `view/tabs.rs`.
- Every tab's screen is built once, in one `zstack`; the ones not shown are hidden (not painted, no input, their navigation stack ignored by back) and keep their state, tasks, stack and scroll positions, as `UITabBarController` and Compose's saved state do. `.selection(..)` is the shown tab's index, for switching from code; without it the tab view keeps its own.
- The bar: Material 3's navigation bar (80 dp, the icon in a 64 × 32 pill when selected, labels under the icons) or the iOS tab bar (49 pt, a hairline above, blue for the selected tab, grey for the others). Both fill the home indicator's area below them, as the top bars fill the status bar's.
- `.badge(..)` takes a closure, read again when the states it reads change: a count (none at 0, "99+" past 99), `true` for a dot, or text.
- Icons: controls.md's `Icon::Home` is the coming icon API (M4); until then a tab takes a `Glyph`, now public with `HOME`, `SEARCH`, `PERSON`, `LIST` and `STAR` added to the line glyphs.
- Not yet: tapping the selected tab does not pop its stack to the root or scroll to the top; switching is instant, without Material's fade.

**Built (M3d part 4):** `label(title, glyph)` with `.color(..)`, in `view/label.rs`: the icon before the title, 8 apart and centred on each other, in one colour (the look's text colour unless set). Material: a 24 dp icon with 16 dp text; iOS: 22 pt with 17 pt. More line glyphs for labels, menus and pickers: `PLUS`, `PENCIL`, `TRASH`, `SETTINGS`, `MORE`, `MORE_HORIZONTAL`, `CHEVRON_DOWN`, `CHEVRON_UP_DOWN`.
- Not yet: `button(label(..), ..)`. Buttons still take a string; a label inside one comes with the button styles (`ButtonStyle`, controls.md §4), which are not built. Until then a label can be made tappable with `.clickable(..)`.

**Built (M3d part 5):** `menu(trigger, items)`, in `view/menu.rs` and `app/popup.rs`. The trigger is a `Glyph` (an icon in a 48 dp / 44 pt target), a word, or a `label`; the items are buttons, in an array, a `Vec` or a tuple, and `Role::Destructive` ones are red.
- The list is a presented layer: modal without a scrim, so a tap outside closes it and reaches nothing below, and back closes it (`wants_back` is true while it shows). Tapping an item closes the menu and runs it. It grows in from smaller and fades (Material 0.15 s; iOS 0.3 s).
- **Placement:** the layer lays the list out at the window's top left; after layout the app moves it under its button: from the button's start (Material) or on the button's side of the window (iOS), above the button when there is no room below, always 8 from the window's edges and inside the safe area and clear of the keyboard.
- **Looks:** Material 3's menu (rows 48 dp, 16 dp text, 4 dp corners, 112 to 280 dp wide in steps of 56) and the iOS pull-down menu (250 pt, rows 44 pt, 13 pt corners, hairlines between rows). Material's width is estimated from the longest title: rows fill the list's width, so the list cannot take its width from them.
- Not yet: icons in items (they come with `button(label(..))`), submenus, sections, a shadow (the list has a thin edge instead), long-press context menus (post-V1).

**Built (M3d part 6):** `picker(selection, options).picker_style(..)`, in `view/picker.rs`; options are titles and values, like `radio_group`.
- `PickerStyle::Menu` (the default) is a button showing the current title that opens the menu's popup (part 5) with every option and a check on the current one; picking one sets `selection` and closes it. Material: an outlined 56 dp field with a down arrow (the exposed dropdown menu, without a floating label yet). iOS: the title in blue with up and down chevrons (the pop-up button).
- `PickerStyle::Segmented`: the options side by side in equal widths. Material 3's segmented button (40 dp, outlined, the chosen segment filled with a check); the iOS segmented control (a 32 pt grey track, the chosen segment a white pill, dividers between the others).
- A value that is no option shows as the first title in a menu picker and marks no segment.
- Not yet: the Material field's floating label, the menu matching the field's width, the iOS pill sliding between segments.

**Built (M3d part 7):** `lazy_vgrid(items, key, cell).columns(..).spacing(..)`, in `view/grid.rs`, on `lazy_vstack`: the items are cut into rows of as many cells as there are columns, each row keyed by its first cell, and only the rows near the visible area are built. Cells share the width; the last row keeps the others' column widths.
- `Columns::Fixed(n)` or `Columns::Adaptive(min)`: as many columns as fit at least `min` wide. The adaptive count follows the width the grid was laid out in (a small layout policy notes it in a state), so the first frame a grid shows it is laid out in one column and the next in the right count, and a rotation re-cuts the rows.
- Pull to refresh comes from the scroll around it: `scroll(lazy_vgrid(..)).refreshable(..)`.
- Not yet: cells keyed on their own (a row's cells are built again when one of its items changes or the rows are re-cut), sections, horizontal grids.

**Built (M3d part 8, M3d is done):** `image(Image::url(..))`, in `view/url_image.rs`, with `Http::image_loader()` in `morpho-http`.
- Core does not reach the network: an `ImageLoader` provided above the image fetches the bytes. `morpho_http::Http::image_loader()` makes one that fetches with the client on the I/O thread; tests and other clients give `ImageLoader::new(fetch)` their own async function.
- The loader keeps the images it fetched in a **memory cache** (32 MiB of encoded bytes by default, `.cache_bytes(..)`), least recently used first out, so a URL shown again draws in its first frame. Clones share the cache.
- `image(..)` now takes an `ImageSource`: `ImageData` as before, or `Image::url(..)`. Until the image arrives, or if it fails, it is empty and as large as its modifiers make it; with no loader provided it stays empty (and says so on stderr in debug builds).
- **JPEG:** `ImageData::jpeg` reads the size from the frame header and `ImageData::decode` tells PNG from JPEG, so photos from servers work; Skia decodes both.
- **Decoding:** core only reads headers; the backend decodes an image the first time it is drawn, and #57 bounds its decoded-image cache. Moving that decode off the UI thread is left for later.
- Not yet: `Image::file(..)`, WebP, a placeholder or failure view, sharing one fetch between images asking for the same URL at once.

## 12. Decisions

Accepted on 2026-12-09, as proposed:

1. **M2.5 seam spike: postponed.** No throwaway native handlers now. Reviews keep controls.md's "native later" column honest instead, so that no control's API is one only Skia could implement.
2. **`use_navigator::<Route>()` instead of a free `navigate(..)`.** The handle names its stack, so several stacks (tabs, a stack in a sheet) are unambiguous. dsl.md and controls.md now show it.
3. **Tokio lives in a new `morpho-io` crate**, with `background(..)` and `background_stream(..)`. `morpho-core` keeps no Tokio dependency.
4. **TLS on Android: `rustls-platform-verifier`**, with `webpki-roots` behind a feature (§9.2).
5. **Swipe actions on both platforms**, styled per platform (§6).
6. **Live queries right after M3c**, as their own pull request (§10).
7. **`date_picker` and `time_picker` move to M4.** The M3 goal does not need them.
8. **Covered screens stay built in V1**, as in SwiftUI (§3.2). Tearing them down and restoring them is post-V1.

## 13. Testing

- **Core:** each piece gets tests in the desktop test harness (`App` with `FixedWidthText`, as now):
  - push and pop, with state freed and tasks cancelled;
  - covered screens kept;
  - back order;
  - sheets opening and closing from state and by dismissal;
  - layers taking input first;
  - transitions advanced by the test clock;
  - `use_ctx` scoping;
  - `list` keys and swipe and refresh state.
- **Crates:** `morpho-sqlite` and `morpho-http` get tests on the desktop (an in-memory database, a local HTTP server).
- **Phones:** each slice is checked on an Android phone here and on the iOS simulator on the Mac before its pull request merges, as in M2. The M3 goal is checked last: the todo example kept across app restarts on both.
