# Implementation progress

Where the code stands and how to pick it up on another machine. Design lives in the other docs; this file tracks the build.

## Open pull requests

| PR | Branch | Base | Content |
|---|---|---|---|
| #1 | `feat/ios-host` | `main` | M0 workspace, core display list, Skia replay, desktop preview, iOS simulator host |
| #2 | `feat/android-host` | `feat/ios-host` | Android NativeActivity host and APK build script |
| #3 | `feat/reactive-runtime` | `main` | State handles, scopes, recomposition |
| #4 | `feat/layout-tree` | `main` | Control tree and Compose-style layout |

Merge order: #1, then retarget #2 to `main` and merge it, then #3 and #4 (they touch `lib.rs`, so expect a trivial conflict on the module list).

## Done

- **M0 surfaces:** Skia CPU raster surface, frame scheduler, desktop host, iOS simulator host, Android emulator host. Screenshots in `docs/demo/images`.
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

Toolchain: stable Rust, plus for mobile `rustup target add aarch64-apple-ios-sim aarch64-linux-android x86_64-linux-android`, `cargo install cargo-ndk`, Android NDK 27.2.12479018, and `ANDROID_HOME` / `ANDROID_NDK_HOME` set. Build scripts: `ios/build-sim.sh` and `android/build-apk.sh` (both on a Mac).

## Working rules

- One feature per branch, tested, pushed, with a pull request.
- `morpho-core` must stay free of Skia and platform crates (CI checks it).
- No AI attribution in commits or PR text.

## Known gaps

CPU Skia only (no Metal or GL), no real-device testing, no arm64 Android emulator run, size and memory budgets not measured yet.
