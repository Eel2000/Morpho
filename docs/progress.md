# Implementation progress

Where the code stands and how to pick it up on another machine. Design lives in the other docs; this file tracks the build.

## Pull requests

Merged into `main`: #1 iOS host, #3 reactive runtime, #4 control tree and layout, #5 Android host (#2 had merged into `feat/ios-host` after that branch was already in `main`, so #5 brought it over).

## Done

- **M0 surfaces:** Skia CPU raster surface, frame scheduler, desktop host, iOS simulator host, Android emulator host. Screenshots in `docs/demo/images`.
- **Dev loop:** `cargo xtask android|ios build|run` builds the demo app and, with `run`, boots an emulator or simulator, installs and launches it. Works on Windows, macOS and Linux (iOS on a Mac). It stands in for `morpho-cli` until M4.
- **Reactive runtime:** `State<T>`, `Scope`, dependency tracking, once-per-frame `recompose`, frame-requester hook.
- **Layout:** `Constraints`, modifiers (padding, size, fill_max, offset, weight, align, match_parent_size), `vstack` / `hstack` / `zstack` / `spacer`, arrangements, relayout boundaries, single-measure rule.

## Next (M1)

1. `View` trait: build / rebuild / teardown over the tree, with typed identity.
2. Components: `#[component]`, `remember`, positional memoisation, skipping equal parameters.
3. Draw and paint pass: draw modifiers (`background`, `border`, `corner_radius`), text and button leaves, tree to display list.
4. Touch input and hit testing, so the counter example runs.
5. Remaining reactive items: `derived`, `rx!`, owners and disposal.
6. Layout leftovers: intrinsics, pixel snapping, scroll containers, `layout(children, policy)`.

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

CPU Skia only (no Metal or GL), no real-device testing, no arm64 Android emulator run, size and memory budgets not measured yet.
