# Implementation progress

Where the code stands and how to pick it up on another machine. Design lives in the other docs; this file tracks the build.

## Pull requests

Merged into `main`: #1 iOS host, #3 reactive runtime, #4 control tree and layout, #5 Android host (#2 had merged into `feat/ios-host` after that branch was already in `main`, so #5 brought it over).

## Done

- **M0 surfaces:** Skia CPU raster surface, frame scheduler, desktop host, iOS simulator host, Android emulator host. Screenshots in `docs/demo/images`.
- **Dev loop:** `cargo xtask android|ios build|run` builds the demo app and, with `run`, boots an emulator or simulator, installs and launches it. Works on Windows, macOS and Linux (iOS on a Mac). It stands in for `morpho-cli` until M4.
- **Reactive runtime:** `State<T>`, `Scope`, dependency tracking, once-per-frame `recompose`, frame-requester hook.
- **Layout:** `Constraints`, modifiers (padding, size, fill_max, offset, weight, align, match_parent_size), `vstack` / `hstack` / `zstack` / `spacer`, arrangements, relayout boundaries, single-measure rule.
- **Counter sample (`examples/counter`):** runs on an Android phone and in a desktop window from one source. `cargo xtask android run` (the default `--app` is `counter`), `cargo run -p counter`.
  - **Views** (`morpho_core::view`): the `View` trait with build / rebuild / teardown and `node()`, tuples of children, `Option<V>` branches, `text`, `button`, `spacer`, stacks, and `ViewExt` modifiers that chain into one flat list.
  - **Components:** `component(|| ..)` is a recomposition scope; `remember` and `state` keep values by call order. No `#[component]` macro and no parameter skipping yet: a child component re-runs when its parent rebuilds.
  - **Drawing:** `background`, `border` and `corner_radius` modifiers drawn on the exact box of the layer they wrap; text measured and drawn through the `TextSystem` trait (Skia paragraph layout in `morpho-skia`); display lists in logical pixels, scaled to device pixels by the renderer.
  - **Input:** `App` hit-tests taps (down and up on the same control). The Android host feeds touch events and density; the desktop host feeds the mouse and scale factor.
  - **Hosts:** `morpho_android::main!(app)` and `morpho_desktop::run(app)`. The iOS host still shows the M0 scene.

## Next (M1)

1. `#[component]` macro (`morpho-macros`) with parameter skipping.
2. iOS host runs an app like Android does (`App`, touch, scale), so the counter runs on the simulator.
3. Remaining reactive items: `derived`, `rx!`, owners and disposal (state created by `state(..)` is not freed when its component leaves the tree yet).
4. Layout leftovers: intrinsics, pixel snapping, scroll containers, `layout(children, policy)`.
5. `image`, pressed state for buttons, gestures beyond taps.

## Resume on another machine

```bash
git clone https://github.com/Eel2000/Morpho && cd Morpho
git fetch --all
cargo test --workspace
```

Toolchain: stable Rust, plus for mobile `rustup target add aarch64-apple-ios-sim aarch64-linux-android x86_64-linux-android`, `cargo install cargo-ndk`, Android NDK 27.2.12479018, and the Android SDK platform 34. `ANDROID_HOME` and `ANDROID_NDK_HOME` are optional: `cargo xtask` looks in the default SDK folder and takes the newest NDK there. Then `cargo xtask android run` or `cargo xtask ios run`.

## Working rules

- One feature per branch, tested, pushed, with a pull request.
- `morpho-core` must stay free of Skia and platform crates (CI checks it).
- No AI attribution in commits or PR text.

## Known gaps

CPU Skia only (no Metal or GL), size and memory budgets not measured yet. Android is tested on one real device (Samsung Galaxy A15, arm64) and the x86_64 emulator. An `Option` that is `None` leaves a zero-size placeholder, which still gets stack spacing.
