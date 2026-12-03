# Implementation progress

Where the code stands and how to pick it up on another machine. Design lives in the other docs; this file tracks the build.

## Pull requests

Merged into `main`: #1 iOS host, #3 reactive runtime, #4 control tree and layout, #5 Android host (#2 had merged into `feat/ios-host` after that branch was already in `main`, so #5 brought it over), #6 cargo xtask and the ANR fix, #7 counter sample and M1 view layer, #8 thin Kotlin host with Gradle-free builds and hot-swap, #9 `#[component]` with parameter skipping, #10 edge-to-edge with safe-area insets and a dark-mode launch screen #11 `#[component]` generics, `Rc` / `Arc` pointer-first and the not-`PartialEq` report, #12 owners, `derived` and `rx!`, #13 MAUI-style sample with `image`, `text_align` and button styling, #14 keyed rows with `for_each` (#8 to #14 squash-merged; #13 without its iOS check, whose job never got a macOS runner).

Open: #15 scroll containers (branch `feat/scroll`; its phone check is still to do), then lazy stacks (branch `feat/lazy-stacks`).

## Done

- **M0 surfaces:** Skia CPU raster surface, frame scheduler, desktop host, iOS simulator host, Android emulator host. Screenshots in `docs/demo/images`.
- **Dev loop:** `cargo xtask android|ios build|run` builds the demo app and, with `run`, boots an emulator or simulator, installs and launches it. Works on Windows, macOS and Linux (iOS on a Mac). It stands in for `morpho-cli` until M4.
- **Reactive runtime:** `State<T>`, `Scope`, dependency tracking, once-per-frame `recompose`, frame-requester hook.
  - **Owners:** a scope owns the state created while it runs and the values it remembers; dropping it (a component leaving the tree) frees them. Environment values are unowned.
  - **`derived(|| ..)`:** a cached `Derived<T>` (`PartialEq`), computed by an eager scope that `recompose` settles before ordinary scopes, so readers see a new value in the same frame and re-run only when it changes.
  - **Deferred reads:** `text(..)` takes `impl IntoReactive<String>`: a value, a `State` / `Derived`, or a closure. `rx!("Taps: {count}")` is `move || format!(..)`. A closure becomes a small effect that updates that text node only, without the component. The counter uses both: its body runs once more at 10 taps, not on every tap.
- **Layout:** `Constraints`, modifiers (padding, size, fill_max, offset, weight, align, match_parent_size), `vstack` / `hstack` / `zstack` / `spacer`, arrangements, relayout boundaries, single-measure rule.
- **Counter sample (`examples/counter`):** runs on an Android phone and in a desktop window from one source. `cargo xtask android run` (the default `--app` is `counter`), `cargo run -p counter`.
  - **Views** (`morpho_core::view`): the `View` trait with build / rebuild / teardown and `node()`, tuples of children, `Option<V>` branches, `text`, `button`, `spacer`, stacks, and `ViewExt` modifiers that chain into one flat list.
  - **Components:** `#[component] fn name(params) -> impl View` (crate `morpho-macros`, re-exported by `morpho_core::prelude`) makes a recomposition scope whose parameters are props. When a parent rebuilds and every parameter is `PartialEq` and equal, the child's body is skipped; other parameters count as changed every time. `impl Fn(..)` parameters are callbacks kept in a `Handler` slot: a new closure is not a change, and calls go to the latest one. Parameters must be owned and `Clone`. `Rc` / `Arc` parameters compare by pointer first, then by value. Generic functions work (type parameters need `'static`; a parameter of a generic type is compared when the declared bounds make it `PartialEq`). Debug builds report each parameter that is not `PartialEq` once on stderr and in `morpho_core::view::not_skippable()` (the "debug lint" of architecture.md Â§4). `component(|| ..)` is still there for inline scopes (always re-runs with its parent). `remember` and `state` keep values by call order.
  - **Drawing:** `background`, `border` and `corner_radius` modifiers drawn on the exact box of the layer they wrap; text measured and drawn through the `TextSystem` trait (Skia paragraph layout in `morpho-skia`); display lists in logical pixels, scaled to device pixels by the renderer.
  - **Input:** `App` hit-tests taps (down and up on the same control). The Android host feeds touch events and density; the desktop host feeds the mouse and scale factor.
  - **Scroll containers:** `scroll(content)` (vertical, or `.axis(Axis::Horizontal)`) is a `Kind::Scroll` node: the viewport takes all the space it is given, the content gets unbounded space along the axis, and the offset lives in the tree (moving it repaints without a layout). Paint clips to the viewport (`DrawCmd::PushClip` / `PopClip`, mapped to Skia `save` / `clip_rect` / `restore`) and skips subtrees outside it; taps only hit what is inside.
    - **Gestures in `App`:** `pointer_move` (Android `ACTION_MOVE`, desktop cursor moves). Past an 8 px touch slop the drag goes to the innermost scroll along its main direction that can move (a sideways drag on a horizontal row inside a vertical page moves the row), and the pending tap is cancelled. Release speed over the last 100 ms starts a fling that decays exponentially (time constant 0.325 s, so it travels speed × 0.325) and stops at either end; touching it stops it without a tap. `App::wheel` scrolls what is under the cursor (40 px per notch, touchpad pixels as given) for the desktop host.
    - The sample wraps its page in `scroll(..)`, like the MAUI template's `ScrollView`; checked on the desktop in a 420 px tall window with the mouse wheel (clipped under the title, stops at the button's bottom padding).
  - **Lazy stacks:** `lazy_vstack(items, key, row)` and `lazy_hstack(..)` (`.spacing(..)`), usually inside `scroll(..)`. A `Kind::Lazy` node shares a `LazyLayout` with the view: item sizes (measured, or the average of those measured for the rest), the built items and their offsets. After each layout `App` asks every lazy stack for the rows overlapping what shows (`Tree::visible_range`, through every scroll above it), plus half a viewport beyond each end when inside a scroll on its axis; new rows are built, far ones torn down, and layout runs again (at most 4 rounds). The first pass builds one row to learn a real size. Rows are keyed components like `for_each` rows; a torn-down row loses its state. Measured sizes are kept by key. A fling advances before layout, so what it uncovers is built in the same frame. `cargo run -p morpho-desktop --example lazy_list` shows 10,000 uneven rows and 1,000 cards; checked on the desktop with the wheel.
  - **Keyed rows:** `for_each(items, key, row)` builds one row per item inside a stack, alone or next to other children (`vstack((title, for_each(..)))`); stack children are now a `ViewSeq` that flattens tuples and rows, and the stack takes its node list from it (`Tree::set_children`). Each row is a component whose only prop is its item: it keeps its state and nodes when items move, its body is skipped while its item is equal, and a key that disappears frees its row's state. Items need `Clone + PartialEq`, keys `Eq + Hash + Clone`; debug builds panic on a duplicate key.
  - **MAUI-style page:** the sample is laid out like the default .NET MAUI app (title, logo, headline, subheadline, full-width "Click me" counting clicks). It brought `image(ImageData)` (PNG bytes, aspect-fit, decoded and cached by Skia), `text_align` and `button(..).background(..).corner_radius(..)`. The logo PNG comes from `cargo run -p morpho-skia --example render_logo`.
  - **Hosts:** `morpho_android::main!(app)` and `morpho_desktop::run(app)`. The iOS host still shows the M0 scene.
- **Thin Kotlin host (Android, [hosts.md](hosts.md) Â§3, Â§4, Â§8, Â§12):** replaces `NativeActivity` / `android-activity`.
  - Kotlin module `dev.morpho` in `crates/morpho-android/android/`: `MorphoActivity` (loads the library named by the `dev.morpho.lib_name` meta-data, checks the JNI protocol version, forwards density and lifecycle) and `MorphoSurfaceView` (surface callbacks and touches). No `MorphoInputView` yet (M2).
  - Default branding in the module's `res/`: the Morpho logo as an adaptive launcher icon (`@mipmap/morpho_icon`), the Android 12+ splash icon, and a centred-logo launch screen before 12 (`@style/Theme.Morpho`). Apps replace them with their own `android:icon` / theme.
  - Rust side: `main!(app)` generates the `Java_dev_morpho_MorphoNative_*` exports. Frames come from `AChoreographer`, posted only when state changes or the surface, density or lifecycle needs a redraw (`App::on_frame_request`). CPU raster into the `ANativeWindow`, as before. Panics are written to Logcat (tag `Morpho`) before the abort.
- **Safe area and edge-to-edge ([hosts.md](hosts.md) Â§5):** `MorphoActivity` draws edge to edge on every API level (transparent bars, cutouts included, dark bar icons while app content is light) and `MorphoSurfaceView` sends the system-bar and cutout insets in pixels (`nativeInsets`, JNI protocol 2). Core keeps them as the environment value `safe_area()` (reactive, logical pixels); `App::set_safe_area` lays the root view out inside them unless it uses `.ignores_safe_area()`. The launch screen and window background follow dark mode (`@color/morpho_window`, `values-night`). Checked on the Galaxy Note20: portrait and landscape (the 92 px camera cutout moves to the left edge and the content shifts clear of it), taps in both, and dark mode switched on with the app running.
- **Two Android build paths ([hosts.md](hosts.md) Â§12):**
  - **Fast path, no Gradle** (`cargo xtask android build|run`, the daily loop): cargo-ndk builds the library; kotlinc 2.5.0 (from `KOTLINC_HOME`, `PATH`, or downloaded once into `~/.morpho` and checked by SHA-256) and d8 compile the host with the Kotlin stdlib into a DEX cached in `~/.morpho/host/<hash>` until the host sources change; aapt2, zipalign and apksigner make a debuggable APK from `xtask/templates/AndroidManifest.xml`.
  - **Hot-swap:** when the device already has the same manifest, host and resources (fingerprint in `target/android/<app>/installed-<serial>.txt`), `run` pushes only `lib<app>.so` into the app's `files/morpho/` with `run-as` and restarts it, about 3 s from build end on the Galaxy A15. A debuggable `MorphoActivity` loads that copy when it is newer than the install; a full install clears it. `--full` forces a reinstall.
  - **Gradle** (`examples/counter/android`, Gradle 9.9.3 wrapper, AGP 9.5.3 with built-in Kotlin): `cargo xtask android release` (an AAB, R8-shrunk), Android Studio, and apps whose Gradle project adds dependencies or `java` / `kotlin` / `res` / `assets` under `app/src/main` (then `build` / `run` use it and say why). `settings.gradle.kts` finds morpho-android through `cargo metadata`; a `cargoBuild` task runs cargo-ndk into a generated jniLibs folder.

## Next (M1)

0. **Android follow-ups:**
   - Install the Gradle release AAB on the phone once (`bundletool`, a download) to confirm R8 keeps the JNI bridge, `nativeInsets` included.
   - Watch the dark launch screen on a slower start: on the Note20 (Android 13) the first frame comes before a screenshot can catch the splash. The APK resolves `@color/morpho_window` to `#121212` under `night` and the `night-v31` theme uses it (checked with `aapt2 dump resources`).
   - Keyboard (IME) insets come with text input (M2); bar icon colours with theming.
1. **iOS host in Rust (`objc2`)**, the iOS counterpart of the thin Kotlin host ([hosts.md](hosts.md) Â§3, Â§4, Â§12). Needs the Mac.
   - `morpho-ios` defines `MorphoViewController`, `MorphoView` (backed by a `CAMetalLayer`, CPU raster copied in until the Metal backend lands) and later the `UITextInput` view, as `objc2` classes. No Swift or Objective-C glue to keep in sync.
   - The Swift template shrinks to an `AppDelegate` / `SceneDelegate` whose only job is to call `morpho_start(windowScene)`. Apps can still add SDKs in Swift. `ios/main.swift` and `morpho_render_bgra` go away.
   - `morpho_ios::main!(app)` generates `morpho_start`, so app code is the same as on Android.
   - Frames through `CADisplayLink`, registered only when a frame is requested. Touches from `touchesBegan` / `Ended` / `Cancelled` go to `App`, in points, with `contentScaleFactor` as the scale. Rotation, safe-area insets, and background / foreground, with no drawing while in the background.
   - Panic hook to `os_log`.
   - `cargo xtask ios run` builds and launches `examples/counter` on the simulator. Then test on an iPhone.
2. Remaining reactive items: `rx!` on more properties (modifiers such as `offset`, future `progress_value`), `key(id, || view)` for state in plain loops (rows of `for_each` already keep theirs), tasks owned by components (`.task`, `spawn`), `StateSender` for other threads.
3. Layout leftovers: intrinsics, pixel snapping, `layout(children, policy)`. Lazy stack follow-ups: the `list` control (lazy plus swipe actions and refresh), recycling row scopes, prefetching text and images off the main thread (architecture.md §11), offsets in a prefix-sum tree instead of an O(items) pass per layout, scrolling to an item. Scroll follow-ups: platform overscroll (Android stretch, iOS bounce), scroll indicators, `.scroll_position(state)` to read or set the offset, keeping the offset steady when content above changes, multi-touch.
4. Pressed state for buttons, gestures beyond taps, `image` from files and other formats than PNG.
5. **Desktop as a supported target (planned, upcoming).** Today `morpho-desktop` is a preview host. Screenshot of the sample on Windows: `docs/demo/images/desktop-windows-sample.png` (also in the README).

## Resume on another machine

```bash
git clone https://github.com/Eel2000/Morpho && cd Morpho
git fetch --all
cargo test --workspace
```

Toolchain: stable Rust, plus for mobile `rustup target add aarch64-apple-ios-sim aarch64-linux-android x86_64-linux-android`, `cargo install cargo-ndk`, the Android SDK with build-tools, platform 36 and NDK 27.2.12479018, and a JDK 17+ (Android Studio's bundled one works). kotlinc is downloaded on first use; Gradle downloads itself through the wrapper when a release build needs it. `ANDROID_HOME` and `ANDROID_NDK_HOME` are optional: `cargo xtask` looks in the default SDK folder. Then `cargo xtask android run` or `cargo xtask ios run`.

## Working rules

- One feature per branch, tested, pushed, with a pull request.
- `morpho-core` must stay free of Skia and platform crates (CI checks it).
- No AI attribution in commits or PR text.
- At the end of every task, update this file: pull requests, done, next, known gaps.
- On the Windows dev PC, test Android on the phone only, never the emulator.

## Known gaps

CPU Skia only (no Metal or GL), size and memory budgets not measured yet. Android is tested on two real devices (Samsung Galaxy A15 and Galaxy Note20, both arm64); the Kotlin host was not run on the emulator. `.ignores_safe_area()` only works on the root view until `navigation_stack` and scroll containers exist; the app content stays light in dark mode (no theming yet), so the dark launch screen switches to a light app. d8 warns that its Kotlin metadata reader stops at 2.2 when it dexes the 2.5 stdlib; harmless in debug (it only matters to R8 shrinking, which the Gradle path does with its own R8). `#[component]`: no lifetime parameters or `&T` parameters, `impl Trait` parameters only for `Fn(..)`; the not-`PartialEq` report goes to stderr, which Android does not show (a Logcat hook can come with the host's logging). Reactive: `derived` keeps the closure from its first run (capture state handles, like Compose); a `State` used after its component left the tree panics on read; scope entries are marked dead but not reused (ids keep creation order). An `Option` that is `None` leaves a zero-size placeholder, which still gets stack spacing.
