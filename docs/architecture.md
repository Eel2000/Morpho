# Morpho architecture — V1

Status: **Draft for review** · Date: 2026-12-02 · Companion to [dsl.md](dsl.md), which defines the public API.

This document describes how Morpho works inside: the crates, the runtime, the seam that keeps native controls possible later, rendering, text and IME, threading, the platform hosts and the milestones.

---

## 1. Goals and non-goals

**V1 goals**

- Ship an experimental framework that renders everything with Skia on Android and iOS.
- First-class text: rendering, editing and IME that hold up against real keyboards (Gboard, Samsung, SwiftKey, iOS, CJK input).
- A public API (the DSL) that will not have to change when native controls arrive.
- Small, predictable memory use and app size.
- A fast developer loop: desktop previews on Windows and Mac.

**V1 non-goals**

- Native controls (the seam exists; no native handlers ship).
- Accessibility (the seam exists; see §14).
- Animations beyond basic transitions.
- Platform plugins (camera, push, biometrics).
- Desktop or web as shipping targets (desktop exists only for previews and tests).

## 2. Layers

```
┌──────────────────────────────────────────────────────────────┐
│  App code (DSL: vstack, text, .padding, state, .task)        │  morpho-ui (umbrella)
├──────────────────────────────────────────────────────────────┤
│  Core: reactive runtime · control tree · modifiers · layout  │  morpho-core
│        text editing model · gestures · executors · traits   │
├──────────────────────────────── Backend seam ────────────────┤
│  Skia backend: handlers · paint · text layout · styles      │  morpho-skia
│  (later: native backends — UIKit / Android Views)            │
├──────────────────────────────── Host seam ───────────────────┤
│  Platform hosts: surface · vsync · input · IME · lifecycle   │  morpho-android
│                                                              │  morpho-ios
│                                                              │  morpho-desktop (preview)
└──────────────────────────────────────────────────────────────┘
```

Two seams matter:

- **Backend seam:** core never knows how a control is drawn or measured. It calls handlers.
- **Host seam:** core and backends never call Android or iOS APIs directly. They talk to a `Host`.

## 3. Crates

| Crate | Depends on | Contents |
|---|---|---|
| `morpho-core` | — | Reactive runtime, control tree, `View`, modifiers, layout protocol, editing model, gestures, executors, `Backend`/`Handler`/`Host` traits |
| `morpho-skia` | core, `skia-safe` | Skia handlers, painting, `TextLayout` via SkParagraph, Material and Cupertino styles, GPU context |
| `morpho-android` | core, skia, `jni`, `ndk` | Android host + Kotlin sources (Activity, surface view, IME view) |
| `morpho-ios` | core, skia, `objc2` | iOS host (view controller, Metal layer, `UITextInput` view) |
| `morpho-desktop` | core, skia, `winit` | Preview and test host for Windows and Mac |
| `morpho-ui` | all of the above (by target) | Umbrella: `use morpho::prelude::*`, picks the host for the current target |
| `morpho-http` | core, `reqwest`, `rustls` | Optional HTTP client running on the background runtime |
| `morpho-sqlite` | core, `rusqlite` | Optional SQLite actor thread, migrations, live queries |
| `morpho-cli` | — | `morpho new / run / build / preview`; drives Gradle, Xcode and cargo |
| `morpho-macros` | — | `#[component]`, `rx!`, `#[preview]` |

Rule: **`morpho-core` must compile without Skia and without any platform crate.** CI enforces it.

## 4. Reactive runtime: smart recomposition

Morpho uses **smart recomposition** in the style of Jetpack Compose and SwiftUI: a component is a function of state, and when state it read changes, the function runs again. Unchanged children are skipped, and only properties that actually changed reach the handlers. Fine-grained signals (SolidJS / Leptos style) are kept as a fast path for hot values. (Decided 2026-12-02; replaces the earlier build-once design.)

### State

- **Arena:** all state lives in one main-thread arena (a slot map). `State<T>` is a small `Copy` ID plus a generation counter, so stale IDs are caught instead of reading the wrong value.
- **Kinds:** `state(..)` (a value), `derived(..)` (a cached value computed from other state, Compose's `derivedStateOf`), `remember(..)` (any value kept across recompositions without being observable).
- **Thread rule:** the arena is `!Send`. Code on other threads communicates through `StateSender` handles, `compute(..)` / `background(..)` results, or streams that resolve on the main thread (§11).

### Recomposition scopes

- Every `#[component]` function is a **recomposition scope**. Its body runs once when the component first appears.
- **Tracking:** while a body runs, every state it reads is recorded as a dependency of that scope.
- **Invalidation:** setting a state marks every scope that read it as invalid. Nothing re-runs immediately.
- **Scheduling:** once per frame (§8, step 3), invalid scopes re-run in tree order, parents before children. A child that is invalid *and* re-created or skipped by its parent's recomposition is handled once, by the parent pass.
- Plain functions without `#[component]` are fine: they simply belong to the scope of the component that calls them.

### Skipping

- `#[component]` turns the function's parameters into a generated struct. When a parent re-runs and passes **equal parameters** (`PartialEq`) to a child component, the child's body is **skipped**, like Compose's skippable functions and SwiftUI's `Equatable` views.
- Parameters that are not `PartialEq` make the component always re-run with its parent; a debug lint lists such components.
- **Callbacks never prevent skipping.** Closures cannot be compared, so every callback parameter or `on_*` handler is stored in a slot that is updated to the latest closure on each recomposition *without* counting as a change (React's `useEvent` pattern). A button whose callback captures new values still skips if nothing else changed.
- `Rc` / `Arc` parameters compare by pointer first.

### Positional memory

- `state(..)`, `remember(..)`, `derived(..)` and `text_field_state()` are `#[track_caller]`. Their identity is the component instance plus the call site plus how many times that call site has run in this pass, like Compose's positional memoization, without a compiler plugin.
- **Loops and reordering:** state created inside a loop must be keyed: `key(item.id, || row(item))`, or use keyed `list` / `for_each`, like Compose's `key {}`. Debug builds detect a call site running a different number of times between passes without keys and report it.
- When a component leaves the tree, its remembered values are dropped, its tasks cancelled and its state slots freed (owners, below).

### Deferred reads: the fine-grained fast path

- Reading state **inside a closure** passed to a control (`rx!(..)`, `move || ..`) does not register a dependency on the component. Instead the closure becomes a small effect bound to that one property.
- When such state changes, only that property is recomputed and sent to the mapper; no body re-runs. This is Compose's "defer state reads" optimisation (e.g. `Modifier.offset { }`), and it is how scroll-driven offsets, animations and progress values stay cheap.
- Rule of thumb: read state in the body for normal UI; use `rx!` for values that change every frame.

### Owners

Every component, effect, task and child control belongs to an *owner*. Disposing an owner disposes everything under it: effects stop, `.task` and `spawn` futures are cancelled, remembered values are dropped and arena slots are freed. This is how "cancelled when the view disappears" works.

## 5. Control tree

The tree is **retained**: controls are created once and then updated in place. Recomposition produces new *view values* (cheap, typed descriptions), which are compared with the previous ones; only the differences reach the retained controls.

### Rebuild

```rust
pub trait View {
    type State;                                                     // per-instance data kept between passes
    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State);
    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx);
    fn teardown(&self, state: Self::State, cx: &mut Cx);
    fn node(state: &Self::State) -> NodeId;                         // current root node
}
```

One context type (`Cx`: the tree, the text system, tap handlers) serves all three passes. `node` exists because a branch can replace a view's root node during `rebuild`; the view puts the new node in the old one's place with `Tree::replace_inside`, which moves the modifiers written around the view (its outer *segments*) to the new node. Wrappers such as modifiers keep a segment id, never a node id, and ask `node` when they need one.

- **Identity comes from types**, as in SwiftUI and Xilem. A recomposed body returns a value of the same concrete type as before, so `rebuild` walks the old and new values side by side. Rust checks this at compile time; there is no runtime tree diff.
- **Property changes:** for each property, `rebuild` compares old and new values. Only changed properties are written and passed to the handler's mapper (§6): one changed property, one mapper call.
- **Branches:** `Option<V>` (from `cond.then(|| ..)`), `Either<A, B>` and `AnyView` (from `.any()`) tear down and build a fresh subtree when the branch changes; state inside the old branch is dropped.
- **Lists:** `list`, `for_each` and `key(..)` match children by key; moved items keep their nodes and state.
- **Cost:** view values are plain structs on the stack; generic types avoid heap allocation for static parts, so re-running a body costs about as much as building a struct. `AnyView` allocates once per change of branch, not per pass.

```rust
struct Node {
    kind: ControlKind,          // VStack, Text, Button, TextField, ...
    props: PropBag,             // typed, per control kind
    modifiers: ModifierList,    // ordered, Compose-style storage
    children: SmallVec<[NodeId; 4]>,
    parent: Option<NodeId>,
    owner: OwnerId,             // disposal scope
    layout: LayoutCache,        // last constraints, measured size, position
    handler: HandlerSlot,       // backend's per-node state
    dirty: DirtyFlags,          // PROPS | LAYOUT | PAINT
}
```

- A property given as a closure (`rx!`) is a deferred read (§4): an effect that writes one property and calls the handler's mapper for that property only, without recomposition.
- `list` is keyed and lazy: it builds only rows inside the viewport plus a small margin, and recycles row scopes. Each row is its own recomposition scope.

### Dirty flags

| Flag | Set when | Causes |
|---|---|---|
| `PROPS` | A mapped property changed | Mapper call; it decides whether layout or paint is affected |
| `LAYOUT` | Size could change (text, font, padding, children) | Re-layout of this node, walking up to the nearest node whose size is fixed |
| `PAINT` | Only appearance changed (color, opacity) | Repaint of this node only |

## 6. Backend seam: handlers and mappers

This is the MAUI-style hook kept open for native controls.

```rust
pub trait Backend: 'static {
    type Text:      Handler<Text>;
    type Button:    Handler<Button>;
    type TextField: Handler<TextField>;
    type Image:     Handler<Image>;
    type Toggle:    Handler<Toggle>;
    // one associated type per control: a missing handler fails to compile
}

pub trait Handler<C: Control> {
    type State;                                                   // per-node backend data
    fn create(cx: &mut HandlerCx, props: &C::Props) -> Self::State;
    fn mapper() -> &'static Mapper<C, Self::State>;              // property -> update fn
    fn measure(state: &Self::State, props: &C::Props, constraints: Constraints) -> Size; // must satisfy constraints
    fn intrinsics(state: &Self::State, props: &C::Props) -> Intrinsics { Intrinsics::from_measure() } // optional
    fn place(state: &mut Self::State, frame: Rect);
    fn paint(state: &Self::State, canvas: &mut dyn Canvas);       // Skia backend only
    fn dispose(state: Self::State);
}
```

- **Mapper:** a static table from property (and modifier kind) to an update function, like MAUI's `PropertyMapper`. Each update returns which dirty flags it caused.
- **Modifiers:** the handler receives the ordered list. A native handler later applies what the platform supports to the native view (padding, background, corner radius) and asks core to wrap the rest in a Skia-drawn layer. The Skia backend applies all of them.
- **Custom drawing:** controls that are always custom (charts, canvases) use a `Canvas` control. In a future native backend it becomes a native view hosting a Skia surface.
- **Behaviour vs style:** a handler owns behaviour plumbing; how a control *looks* comes from a `Style` (§12).

V1 has exactly one implementation: `SkiaBackend`. Milestone M2.5 (§17) would build two throwaway native handlers to prove the seam is not secretly Skia-shaped; it is postponed (app-basics.md §12), and reviews check each control against its native counterpart instead. M5's platform views ([platform-views.md](platform-views.md)) are the first native views inside Morpho's layout, so they test the seam with a real use.

## 7. Layout

Morpho uses **Jetpack Compose's layout model**: constraints go down, sizes come up, each child is measured once, and modifiers take part in layout. The DSL keeps SwiftUI's names (`vstack`, `hstack`, `zstack`, `spacer`); only the rules underneath are Compose's. (Decided 2026-12-02; replaces the earlier SwiftUI layout protocol.)

### Constraints, measure, place

```rust
pub struct Constraints { min_w: f32, max_w: f32, min_h: f32, max_h: f32 } // max may be INFINITY
```

1. **Measure:** the parent passes `Constraints` to a child; the child returns a size that satisfies them. Leaves ask their handler; containers measure their children and compute their own size.
2. **Place:** the parent positions each measured child relative to itself.

- **Single-pass rule:** a parent may measure each child **at most once** per layout pass. Debug builds panic on a second measurement, as Compose throws; this keeps layout cost proportional to the number of nodes.
- **Unbounded constraints:** scroll containers pass `max = INFINITY` along their scroll axis. A child that wants to fill an infinite axis (`fill_max_height()` inside a vertical scroll) is a layout error with a clear message, not a silent zero.
- **Intrinsics** answer "how big would you like to be" *before* the real measurement: `min_intrinsic_width(height)`, `max_intrinsic_width(height)`, and the height equivalents. They are only used when a modifier asks for them (`.width(Intrinsic::Max)`, `.height(Intrinsic::Min)`, Compose's `IntrinsicSize`), for example to make a row of buttons as wide as the widest. They do not count as a measurement.
- **Units:** layout works in logical units (`f32` dp/pt). Final positions and sizes are snapped to device pixels when placed, so text and hairlines stay sharp.

### Modifiers in layout

The ordered modifier list (§5) becomes a chain of layout steps around the control, exactly like Compose's modifier nodes.

| Kind | Examples | What it does in layout |
|---|---|---|
| Layout modifiers | `padding`, `size`, `width`, `height`, `fill_max_width`, `fill_max_size`, `wrap_content_size`, `size_in(min, max)`, `aspect_ratio`, `offset` | Change the constraints on the way down and the size or position on the way up |
| Parent data | `weight`, `align` (inside stacks), `match_parent_size` (inside `zstack`) | Read by the parent container, not applied by the node itself |
| Draw modifiers | `background`, `border`, `corner_radius` (clip), `shadow`, `opacity` | Draw at the size of the layout step at their position in the chain |
| Input modifiers | `clickable` (built, with the press ripple), `swipe_actions` | Hit area = the layout step at their position in the chain |

**Reading order follows the DSL, not Compose's `Modifier` order.** Morpho chains modifiers on the view, so each modifier wraps everything written before it, as in SwiftUI:

```rust
text("Hello").padding(16).background(Color::CARD)  // background covers text + padding (a card)
text("Hello").background(Color::CARD).padding(16)  // background covers the text only; padding outside it
```

Internally the list is applied from the last modifier (outermost) to the first (innermost). That is the same as Compose's `Modifier.background(..).padding(16)`, so the measuring rules are Compose's while the code reads naturally.

### Containers

| DSL | Compose equivalent | Measuring |
|---|---|---|
| `vstack` | `Column` | 1. Measure children **without** `weight`, giving each the remaining height (unbounded if the parent is unbounded). 2. Split the leftover height between weighted children in proportion to their weights, measuring each with that exact height. 3. Width: each child gets `min 0, max = parent max`; the stack's width is the widest child (or the parent's min). |
| `hstack` | `Row` | Same, with the axes swapped |
| `zstack` | `Box` | Children measured with loose constraints (`min 0`); size = largest child (at least the parent's min); each child aligned by its `align(..)` or the stack's `alignment`. Children with `match_parent_size()` are measured last, at the stack's final size |
| `spacer()` | `Spacer(Modifier.weight(1f))` | An empty weighted child; `spacer().weight(2.0)` takes twice the share. Outside a stack it is zero-sized |
| `layout(children, policy)` | `Layout { measurables, constraints -> }` | App-defined; see dsl.md §6 |

- **Arrangement** on the main axis: `.spacing(8)` (Compose's `spacedBy`), or `.arrangement(Arrangement::SpaceBetween | SpaceAround | SpaceEvenly | Center | End)`.
- **Alignment** on the cross axis: `.alignment(..)` on the stack, overridable per child with `.align(..)`.
- **Weights in an unbounded stack** (a `vstack` inside a vertical scroll) are ignored with a debug warning, as in Compose.

### Lazy lists

`list(..)` measures and builds rows **during layout**: it keeps creating rows until the viewport is filled (plus a small margin), as Compose's `LazyColumn` does through subcomposition. This is the one place where views are built during the layout pass; rows leaving the viewport are disposed or recycled.

### Caching and relayout boundaries

- Each node caches its last constraints and measured size. It re-measures only if it is `LAYOUT`-dirty or receives different constraints.
- A node measured with **fixed constraints** (`min == max` on both axes, for example `.size(48)` or a weighted child) is a relayout boundary: a size change inside it cannot change its own size, so re-layout stops there instead of walking up to the root.

### Handlers

Leaf measurement goes through the handler (§6), which in V1 uses Skia's paragraph layout for text. A native `Text` later measures with the platform's text engine. Compose's constraints map directly to Android's `View.measure` specs (`EXACTLY` / `AT_MOST` / `UNSPECIFIED`) and to iOS's `sizeThatFits` with the maximum size, which keeps the native mapper slot simple.

Taffy (flexbox and CSS grid) may be added later as optional `flex` / `grid` containers. Taffy supports leaf measurement callbacks, so Morpho's handlers would still measure text inside them.

## 8. Rendering pipeline

Frames are driven by the display's refresh signal (Android `Choreographer`, iOS `CADisplayLink`) and **only requested when something is dirty**. An idle app draws nothing.

Rendering is split across two threads (§11): the **main thread** decides what to draw, the **raster thread** draws it on the GPU.

### On the main thread (one frame)

1. **Input:** dispatch queued touch, key and IME events (§9, §10).
2. **Cross-thread updates:** apply values posted through `State::sender()` handles (§11), latest value per state.
3. **Recompose:** re-run invalid component scopes in tree order (§4), rebuild their view values against the previous ones (§5), and run deferred-read effects; mappers mark nodes dirty.
4. **Tasks:** poll ready futures on the UI executor (which may set more state; loop with a limit).
5. **Layout:** re-layout dirty subtrees (§7).
6. **Record:** for each `PAINT`-dirty node, record a fresh Skia `Picture`; clean nodes reuse their cached `Picture`. The result is an immutable **display list** (`Arc<DisplayList>`, `Send`): the pictures, their transforms, clips, opacity and layers.
7. **Hand off** the display list to the raster thread and return to waiting for input.

### On the raster thread

8. **Upload** newly decoded images to GPU textures.
9. **Replay** the display list into the Skia GPU surface.
10. **Flush and present.**

```
Main:    [input → state → layout → record N] [record N+1]          [record N+2] ...
                                    │                │
Raster:                             └► [draw N, present] └► [draw N+1, present] ...
```

- **One frame in flight at most.** If the raster thread is still drawing frame N when frame N+1 is recorded, N+1 waits in a one-slot mailbox (a newer frame replaces an older waiting one). Added latency is never more than one frame.
- **Why:** a slow GPU frame (a large image upload, a shader compile) no longer blocks touch handling or typing. This is the same split as Flutter's UI and raster threads and Android's RenderThread, and it is part of V1 because it is hard to retrofit.
- **The raster thread owns the GPU context** (EGL on Android, Metal on iOS). Nothing else touches it.
- **Surface changes are the one synchronised moment:** on resize or surface loss the main thread waits until the raster thread has finished with the old surface (hosts.md §4).
- **Tests:** `TestHost` and headless snapshots run the raster step synchronously on the calling thread, so results are deterministic.
- **GPU backends:** Skia Ganesh on OpenGL ES (Android) and Metal (iOS), built in milestone M6 (§17); until then both hosts draw with Skia's CPU raster on the main thread. Vulkan on Android and Skia Graphite are later options behind the same code.
- **Layers:** nodes with opacity, clipping or transforms that animate are given their own layer (offscreen texture) to avoid repainting children. V1 keeps this minimal.
- **Scrolling:** scroll containers translate cached content instead of repainting it.

Frame budget: main thread ≤ 8 ms and raster thread ≤ 8 ms per frame on a mid-range phone, which allows 120 Hz.

## 9. Input and gestures

- Hosts deliver platform-neutral `PointerEvent`s (down, move, up, cancel; id, position, pressure).
- **Hit testing** walks the tree back-to-front using last layout frames and the `Shape` of each node.
- **Gesture arena** (as in Flutter): several recognisers (tap, long press, horizontal swipe, vertical scroll) compete for a pointer; one wins, the rest are cancelled. This prevents a tap firing at the end of a scroll.
- Hardware keyboards produce `KeyEvent`s routed to the focused node; text input goes through IME (§10), never through raw key events.

## 10. Text and IME

> The detailed design is in [text-ime.md](text-ime.md); where the two differ, text-ime.md wins.

This is the core of V1. It is split into three layers so that native text controls can replace two of them later without touching app code.

```
  Platform keyboard
        │  (InputConnection / UITextInput calls)
        ▼
  IME bridge (host) ──────► EditCommand ──────► Editing model (core)
        ▲                                             │ state changes
        │  selection, composing range, caret rect     ▼
        └───────────────────────────────────── TextLayout (Skia backend)
                                                      │
                                                      ▼
                                              Painting (Skia backend)
```

### Editing model (`morpho-core`)

- Buffer: a `ropey` rope, which also provides char and UTF-16 index conversion.
- State: text, selection (anchor/focus as byte offsets on grapheme boundaries), **composing range**, undo stack.
- Commands: `CommitText`, `SetComposingText`, `SetComposingRegion`, `FinishComposing`, `DeleteSurrounding { before, after }`, `SetSelection`, `MoveCursor(Grapheme|Word|Line)`, `Undo`, `Redo`, clipboard actions.
- All offsets crossing the platform boundary are converted between Rust byte offsets and the platform's units (UTF-16 on both Android and iOS). This conversion is centralised and heavily tested; it is a classic source of emoji and CJK bugs.
- The editing model is the single source of truth. After every change it tells the host what the keyboard must know (new selection, composing range, whether text changed).

### Text layout (`TextLayout` trait, Skia implementation)

- Shaping, bidirectional text, line breaking and font fallback via Skia's paragraph module (HarfBuzz and ICU inside Skia).
- Queries: measure, hit-test (point → offset), caret rect, selection rects, line metrics, word boundaries.
- Paragraphs are cached per node and rebuilt only when text or style changes.

### IME bridges

**Android (`morpho-android`)**

- A Kotlin `MorphoInputView` (focusable `View`) overrides `onCreateInputConnection`, returning a `BaseInputConnection` subclass whose methods call into Rust over JNI.
- `EditorInfo` is filled from the focused field: input type (text, email, number, password, phone, URL), IME action (done, next, search, send), autocorrect and suggestion flags.
- Rust → keyboard: `InputMethodManager.updateSelection(..)` after every change, `restartInput` when the field or type changes, `updateCursorAnchorInfo` for the caret position.
- Show/hide keyboard via `InputMethodManager`; keyboard height via `WindowInsetsCompat` (IME insets).

**iOS (`morpho-ios`)**

- A `UIView` subclass (defined with `objc2`) implementing `UITextInput` and `UITextInputTraits`: marked text (composing), selected range, `textInRange`, `replaceRange`, `firstRectForRange`, `caretRectForPosition`, `selectionRectsForRange`, tokenizer.
- Keyboard frame from `keyboardWillChangeFrame` notifications.
- `inputDelegate` notifications (`textWillChange`, `selectionDidChange`) are sent whenever Rust changes text or selection itself.

### Morpho-drawn text UI (V1)

Caret blinking, selection highlight, selection handles, the magnifier and the copy/cut/paste/select-all menu are drawn by the Skia backend, styled per platform. Clipboard access goes through the host.

### Keyboard avoidance

Hosts report the keyboard's inset as an environment value. The nearest scroll container scrolls the focused field into view; `navigation_stack` shrinks its content area by default (overridable).

### IME test suite

Recorded sequences of `InputConnection` and `UITextInput` calls from real keyboards (Gboard autocorrect, swipe typing, Samsung, Japanese and Chinese composition, emoji with skin tones and ZWJ sequences) are replayed against the editing model in unit tests. This runs on desktop CI without a device.

## 11. Threading and concurrency

Multithreading is one of Morpho's main strengths, built on Rust's compile-time guarantees (`Send` / `Sync`): data races cannot compile.

### The rule: UI state has one owner, everything else runs in parallel

- **The main thread owns** the control tree, reactive state, layout and keyboard input. Android and iOS require input and IME on the main thread anyway, and a single owner means no locks on the hot path and deterministic frames.
- **Everything else moves off it:** GPU work, image decoding, text shaping ahead of time, app computation, networking and the database.
- **Rust enforces the rule.** `State<T>` is `!Send`, so using it on another thread is a compile error. Cross-thread updates go through `Send` handles (below).

UI frameworks that let many threads mutate the UI tree end up with locks on every update and inconsistent frames; that is deliberately never on Morpho's roadmap.

### Threads

| Thread | Runs | Created |
|---|---|---|
| **Main (UI)** | Reactive runtime, control tree, layout, display-list recording, input, IME, the UI executor | At start |
| **Raster** | Display-list replay, GPU texture uploads, present; owns the GPU context (§8) | When the first surface appears |
| **Worker pool** | Image decoding, text-shaping prefetch, `compute(..)` jobs | Lazily, on first use; size = CPU cores − 1 (at least 1) |
| **Background I/O** | One single-threaded Tokio runtime (`morpho-http`, `background(..)`) | Lazily, on first use |
| **SQLite** | One dedicated thread per database (`morpho-sqlite`) | When a database is opened |
| Platform-owned | Whatever the OS uses internally (GPU driver, audio) | — |

An app that never uses networking, a database or `compute` runs with only the main and raster threads.

### Work moved off the main thread automatically

- **Images** are always decoded on the worker pool, at their display size. Only the texture upload happens on the raster thread.
- **Lazy lists prefetch:** while scrolling, the next rows' text is shaped and their images decoded on workers, so when a row enters the viewport its layout is a cache hit. Prefetched paragraphs are keyed by text, style and width and are discarded if any of them changes.
- **Text shaping** for display-only `text(..)` can be prepared on workers. Editable fields always shape on the main thread, because keyboard queries need answers immediately (text-ime.md §7).
- To verify at M2: Skia's paragraph shaping is safe to run concurrently with one builder per thread and a shared font collection.

### APIs for app developers

```rust
// CPU-heavy work on the worker pool, awaited from UI code
let thumbs = compute(move || resize_all(&photos)).await;

// Update state from any thread through a Send handle
let progress_tx = progress.sender();               // StateSender<f32>: Send + Clone
std::thread::spawn(move || {
    for p in import_files() { progress_tx.set(p); }    // coalesced: the UI applies the latest value per frame
});

// Streams from the I/O runtime, consumed on the UI thread
.task(async move {
    while let Some(msg) = background_stream(socket.messages()).next().await {
        messages.push(msg);
    }
})
```

| API | Runs on | Returns |
|---|---|---|
| `compute(f)` | Worker pool | A future resolving on the main thread; dropping it cancels the job if it has not started |
| `background(fut)` | I/O runtime | A future resolving on the main thread; dropping it aborts the task |
| `background_stream(s)` | I/O runtime | A stream whose items arrive on the main thread |
| `state.sender()` | Any thread | `StateSender<T>` (`Send + Clone`); `.set(v)` and `.update(f)` are queued and applied at step 2 of the next frame (§8). Values sent after the state is disposed are dropped |

Data is shared between threads without copying, through `Arc` and channels. Flutter's isolates, by comparison, copy every message.

The compiler error app developers see when they get it wrong:

```text
error[E0277]: `State<i32>` cannot be sent between threads safely
  = help: use `count.sender()` to update it from another thread
```

Android reports the same mistake only at runtime (`CalledFromWrongThreadException`), and iOS through the runtime Main Thread Checker.

### Executors

- **UI executor:** a local executor woken through the host (Android: a `Handler` on the main `Looper`; iOS: the main dispatch queue). It runs only between frames and never blocks.
- Futures polled on the UI executor may hold `State` handles; futures sent to the I/O runtime or the worker pool must be `Send`, which the compiler checks.

### Not in V1

- **Parallel layout.** Compose-style single-pass measuring follows the parent's order; prefetched caches give most of the benefit without the risk.
- **Mutating UI state from several threads.** Never planned (see the rule above).

## 12. Theming and styles

- App code uses semantic tokens only (`Color::PRIMARY`, `Font::Title`, `Shadow::SMALL`).
- A `Theme` maps tokens to values and provides a `Style` per control kind. `Style` paints a control given its state (pressed, focused, disabled, checked).
- `MaterialTheme` (Material 3) is the default on Android, `CupertinoTheme` on iOS; previews show both. Light and dark variants follow the system setting.
- Fonts come from the system through Skia's font manager (Roboto via the Android font manager, San Francisco via CoreText on iOS). Apple fonts are never bundled. Icons: a bundled subset of Material Symbols (Apache 2.0) and, on iOS, SF Symbols drawn through the platform where licensing permits; otherwise the Material set.

## 13. Memory and size budgets

Targets to verify at M0 and track in CI:

| Budget | Target |
|---|---|
| Added app size (arm64, release, compressed) | ≤ 7 MB |
| "Hello" app memory (Android, after start) | ≤ 45 MB |
| Skia GPU resource cache | 48 MB cap (configurable) |
| Idle CPU | 0 frames drawn when nothing is dirty |

Mechanisms:

- Release profile: `opt-level = "s"`, LTO, `codegen-units = 1`, `panic = "abort"`, stripped symbols. Unused Skia features (PDF, SVG, XPS) disabled.
- Images decoded at their on-screen size; an LRU image cache with a byte budget.
- Lazy lists and recycled row scopes.
- On Android `onTrimMemory` / iOS memory warnings: purge Skia caches, the image cache and paragraph caches. On going to the background: release the GPU surface and context resources.

## 14. Accessibility (seam only in V1)

Each node can expose semantics (role, label, value, actions, focusable). V1 records them but sends them nowhere. Post-V1, a semantics pass builds an AccessKit tree from the control tree, which AccessKit's Android and iOS adapters expose to TalkBack and VoiceOver. Native handlers will get accessibility from the platform for free.

## 15. Platform hosts

> The detailed host design is in [hosts.md](hosts.md). It replaces the `Host` trait sketch below with an event queue (`HostEvent`) and a request outbox (`HostRequest`); where the two differ, hosts.md wins.

```rust
pub trait Host {
    fn request_frame(&self);
    fn wake_executor(&self);
    fn show_keyboard(&self, config: KeyboardConfig);
    fn hide_keyboard(&self);
    fn ime_update(&self, update: ImeUpdate);         // selection / composing changed
    fn clipboard(&self) -> &dyn Clipboard;
    fn safe_area(&self) -> Insets;                   // incl. keyboard inset
    fn paths(&self) -> &Paths;                       // data_dir, cache_dir
    fn open_url(&self, url: &str);
}
```

### Android

- Template Gradle project generated by `morpho new`; the Rust code builds into `libapp.so` per ABI with `cargo-ndk`, invoked from Gradle.
- Kotlin: `MorphoActivity` (single activity), a `SurfaceView` for rendering, `MorphoInputView` for IME, small JNI bridge. Roughly a few hundred lines, shipped inside `morpho-android`.
- Lifecycle mapping: `onResume` → resumed, `onPause` → inactive, `onStop` → background (release GPU), `onDestroy` / process death → state lost unless saved (state restoration is post-V1).
- Minimum API level: 26 (Android 8).

### iOS

- Template Xcode project generated by `morpho new`; Rust builds into a static library (`aarch64-apple-ios`, plus simulator targets) packaged as an XCFramework.
- `MorphoViewController` hosting a `CAMetalLayer`-backed view plus the `UITextInput` view; scene lifecycle mapped like Android's.
- Minimum iOS: 15.

### Desktop (preview and tests)

- `winit` window plus Skia (GL or Metal). Mouse simulates touch; physical keyboard plus the OS IME exercise the editing model.
- `#[preview]` functions are collected and shown in a grid, Material and Cupertino side by side, light and dark.
- Headless mode renders to PNG for snapshot tests.

## 16. Testing strategy

| Level | What | Where |
|---|---|---|
| Unit | Reactive runtime, layout protocol, editing model, UTF-16 conversions | Desktop CI |
| IME replay | Recorded keyboard sequences (§10) | Desktop CI |
| Snapshot | Headless Skia renders of previews compared to reference PNGs | Desktop CI |
| Device | Sample apps on Android emulator and iOS simulator; scripted UI tests | Mac (Android and iOS), Windows (Android) |
| Budgets | App size, memory after start, frame time on a mid-range device | Release checklist |

## 17. Milestones

Android and iOS can both be developed on a Mac (iOS requires one); Windows works for Android and desktop previews. The two platforms proceed in parallel after M1.

| Milestone | Content | Done when |
|---|---|---|
| **M0** Surfaces | Workspace; Android and desktop hosts; Skia surface; frame loop | A coloured rectangle renders on the emulator and on desktop; size and memory measured against §13 |
| **M1** Core | Reactive runtime, control tree, layout protocol, `vstack/hstack/zstack/text/button/image`, touch and gestures, desktop previews | The counter example runs on Android and in preview |
| **M1i** iOS surfaces | iOS host, Metal surface, touch | The counter example runs on the iOS simulator |
| **M2** Text | Editing model, `TextLayout`, `text_field`, Android IME bridge, selection UI, keyboard avoidance | The V1 text checklist passes on Android with Gboard |
| **M2i** iOS text | `UITextInput` bridge | The same checklist passes on iOS, including Japanese input |
| **M2.5** Seam spike (postponed; M5 proves the seam instead) | Throwaway native `Button` and `TextField` handlers on Android | Counter and login screens run with native controls and unchanged app code |
| **M3** App basics | `list` (lazy), `navigation_stack`, `.sheet`, `.task`, `background` (`morpho-io`), `morpho-http`, `morpho-sqlite`; design in [app-basics.md](app-basics.md) | The todo example from dsl.md runs on both platforms |
| **M4** Polish | Material and Cupertino styles for `Button`, `TextField`, `Toggle`, navigation bars; **fonts** (font files bundled with the app, families and weights, next to the system fonts); **custom animations** (an animation API apps can use, beyond the built-in transitions); **file and folder pickers** with filters (the system's: Android's document picker, `UIDocumentPickerViewController`); **`morpho-cli`** with **`morpho new`**, which creates an app with the standard project structure ([project-structure.md](project-structure.md)) and its Android and iOS hosts, so an app is made and run without cloning this repository; **the crates published on crates.io**, apps depending on one crate, `morpho-ui`; budgets in CI | Experimental release: `cargo install morpho-cli`, `morpho new my_app`, and the app runs on both phones with Morpho from crates.io |
| **M5** Platform views | Native views (Android `View`, iOS `UIView`) placed by Morpho's layout under a translucent surface, in step with Morpho's frame; touch fall-through; plugins (`app(..).plugin(..)`, `host_call`); permissions; `morpho-webview` as the first plugin. Design in [platform-views.md](platform-views.md), slices M5a to M5e (§12) | The gallery's Web page runs on both phones, and the sync check (platform-views.md §14) finds no frame where a native view and its hole are apart |
| **M6** GPU rendering and the camera | Skia Ganesh on OpenGL ES (Android) and Metal (iOS) on the raster thread (§8, §11): GPU context, surface loss, texture uploads, the platform-view sync paths for frames presented off the main thread (platform-views.md §14). Then `morpho-camera` with frames drawn as GPU textures, and an analysis stream (platform-views.md §10). Design to write first | The gallery runs on the GPU on both phones within the §8 frame budget, and the Camera page shows a live preview with rounded corners and a scrim over it |

## 18. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| IME behaviour varies by keyboard vendor | Broken typing is a deal-breaker | Replay suite from real keyboards; test Gboard, Samsung, SwiftKey early (M2) |
| Skia binary size and build time | Large apps, slow CI | Prebuilt `skia-safe` binaries; feature trimming; measure at M0 |
| Rust compile times hurt iteration | Unpleasant developer loop | Desktop previews; `.any()` at component boundaries; hot reload later |
| Seam turns out Skia-shaped | Native backend becomes a rewrite | Each control reviewed against its native counterpart; the M2.5 spike before the API is frozen |
| Two machines, two platforms drift | One platform lags | Shared repository; core and tests run on both; platform code isolated in hosts |
| Self-drawn controls feel "almost native" | User trust | Invest in Material/Cupertino styles for the few controls people touch most |

## 19. Decisions

Settled on 2026-12-02.

| Question | Decision | Why |
|---|---|---|
| Minimum OS versions | **Android 8 (API 26), iOS 15** | Covers the large majority of active devices while keeping modern APIs (window insets, Metal) |
| Text buffer for editing | **`ropey`** | Mature, fast edits on large texts, built-in char and UTF-16 index conversion |
| Android rendering view | **`SurfaceView`** | Own compositor layer: best performance and battery. Mixing with native views later is harder but solvable (see below) |
| Gradle and Xcode projects | **Apps keep them** | `morpho new` generates them once into the app's repository. Developers edit them freely (icons, permissions, SDKs); `morpho-cli` builds the Rust part and calls Gradle and Xcode |
| Template code licence | **MIT, same as core** (default; not yet confirmed) | Simple and consistent; users can modify and ship it |

### Consequences

- **`SurfaceView` and native controls later:** when native handlers arrive, native views must sit above or below the Skia surface. Options at that point: overlaying native views on the `SurfaceView` with matching clips, or switching specific screens to a `TextureView`-based host. M2.5 will show which is needed. *Update (2026-12-11):* M5 puts native views under Morpho's drawing. While one is on screen, Android 10+ shows Morpho's frame through an `ImageReader` in the window instead of the `SurfaceView`, so both move in the same frame (platform-views.md §14).
- **Apps own their native projects:** template changes in new Morpho versions are not applied automatically. `morpho-cli` will need an `upgrade` command that shows the template diff, and the Kotlin and Swift glue should live inside the `morpho-android` and `morpho-ios` libraries rather than in the templates, so most upgrades need no template changes.
