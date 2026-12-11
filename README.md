<p align="center">
  <img src="assets/logo-wordmark.svg" alt="Morpho" width="320">
</p>

<p align="center">
  <strong>Native-feeling mobile apps in Rust.</strong><br>
  A UI that reads like SwiftUI, lays out like Jetpack Compose, and runs on Android and iOS from one source.
</p>

<p align="center">
  <a href="https://github.com/Eel2000/Morpho/actions/workflows/ci.yml"><img src="https://github.com/Eel2000/Morpho/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg" alt="MIT or Apache-2.0 license"></a>
  <img src="https://img.shields.io/badge/platforms-Android%20%7C%20iOS-green.svg" alt="Android and iOS">
  <img src="https://img.shields.io/badge/status-pre--alpha-orange.svg" alt="Pre-alpha">
</p>

<p align="center">
  <a href="docs/getting-started.md">Getting started</a> ·
  <a href="docs/guide.md">Guide</a> ·
  <a href="docs/dsl.md">API</a> ·
  <a href="examples/gallery/src">Gallery</a> ·
  <a href="docs/progress.md">Progress</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

---

```rust
use morpho_core::prelude::*;

#[component]
fn counter() -> impl View {
    let count = state(0);

    vstack((
        text(rx!("Taps: {count}")),
        button("Tap", move || count.update(|c| *c += 1)),
        (count.get() >= 10).then(|| text("Ten taps!")),
    ))
    .spacing(12.0)
    .padding(16.0)
}
```

Morpho is a cross-platform UI framework for Rust, built for phones. You write your interface as plain Rust functions; Morpho draws it with Skia, in the Material style on Android and the Cupertino style on iOS. No JavaScript bridge, no web view, no second language.

> [!IMPORTANT]
> **Morpho is pre-alpha.** The core (state, layout, views, touch, text input, navigation, sheets) runs on Android phones and the iOS simulator, but the API will change and the crates are not on crates.io yet. Try it, read the code, tell us what you think. Don't ship a production app on it yet.

## Quick start

You need [Rust](https://rustup.rs). Clone the repository and open the gallery in the desktop preview:

```bash
git clone https://github.com/Eel2000/Morpho.git
cd Morpho
cargo run -p gallery
```

Then put it on a phone (setup for each platform is in [Getting started](docs/getting-started.md)):

```bash
cargo xtask android run --app gallery     # a plugged-in phone or an emulator
cargo xtask ios run --app gallery         # the iOS simulator (macOS)
```

Add `--watch` to rebuild and restart the app each time you save (a hot restart: the app starts again from its first screen).

In VS Code, the [Morpho extension](editors/vscode) docks a live preview of each component beside the code: put `#[preview]` above a function that returns a view.

**Next:** [create your own app](docs/getting-started.md#5-create-your-own-app), then follow the [guide](docs/guide.md) from a first view to lists, async work and text fields.

## Why Morpho

- **Plain Rust, declarative UI.** Components are ordinary functions. `if`, `match`, iterators and your own types work as usual.
- **Fine-grained updates.** When state changes, only the components that read it run again; components with equal parameters are skipped.
- **A familiar vocabulary.** SwiftUI names (`vstack`, `text`, `button`, `navigation_stack`, `.sheet`) and chained modifiers (`.padding(16).background(..).corner_radius(12)`).
- **Predictable layout.** Constraints go down, sizes come up, each child is measured once, as in Jetpack Compose. Write your own with a `LayoutPolicy`.
- **Feels right on each platform.** Material ripples, bars and transitions on Android; Cupertino on iOS; Android's back gesture and the iOS edge swipe.
- **Real text input.** The platform keyboard, IME composition (Japanese, Chinese, Korean), selection handles, the magnifier and the edit menu.
- **Async built in.** `spawn`, `.task`, `compute` and `StateSender` bring work from any thread back to the UI safely.
- **Your crates work.** An app is a normal Rust crate; existing crates run on the phone.
- **Room to grow.** V1 draws everything with Skia. The design leaves room for real native controls later without changing app code.

## Screenshots

| Gallery home | Chips in a flow | A sheet | Todo on iOS |
|---|---|---|---|
| <img src="docs/demo/images/android-gallery-home.png" width="200" alt="The gallery home screen on an Android phone: a list of sections"> | <img src="docs/demo/images/android-gallery-chips.png" width="200" alt="Topic chips wrapped over several lines with three picked"> | <img src="docs/demo/images/android-gallery-sheet.png" width="200" alt="A sheet at the bottom of a dimmed screen with a star rating"> | <img src="docs/demo/images/ios-todo-sample.png" width="200" alt="The todo sample on the iPhone 16 Pro simulator"> |

More, including the desktop preview and the press ripple, in [docs/demo/images](docs/demo/images). The M3 check on the iOS simulator, screen by screen: [docs/demo/ios-m3.md](docs/demo/ios-m3.md); M4, light and dark: [docs/demo/ios-m4.md](docs/demo/ios-m4.md).

## What works today

| Area | Available now |
|---|---|
| Views | `text`, `button`, `text_field` / `secure_field`, `image`, `spacer`, `vstack` / `hstack` / `zstack`, `scroll`, `for_each`, `lazy_vstack` / `lazy_hstack`, `flow`, `layout(children, policy)` |
| Modifiers | padding, size, `fill_max_*`, offset, weight, align, background, border, corner radius, safe area, `clickable` |
| State | `state`, `remember`, `derived`, `rx!`, `key(id, \|\| ..)`; state is freed with its component |
| Async | `spawn`, `.task`, `.task_id`, `compute`, `sleep`, `StateSender` |
| Navigation | `navigation_stack`, `use_navigator` (push, pop, pop to root), titles, toolbars, platform bars and transitions |
| Presentation | `.sheet` with detents and drag to close, `.sheet_item`, `.full_screen_cover`, `.alert`, `.confirmation_dialog` |
| Input | Taps with the press ripple, drag and fling scrolling with Android's stretch and iOS's bounce past the edges, Android back (Android 16 included), the iOS edge swipe |
| Text | The platform keyboard, IME composition, caret, selection handles, magnifier, cut / copy / paste, hardware-keyboard shortcuts, keyboard avoidance |
| Platforms | Android (tested on Samsung Galaxy A15 and Note20); iOS simulator. The desktop window is a development preview |

## Roadmap

| Milestone | Goal | Status |
|---|---|---|
| **M0** Surfaces | A Skia surface and frame loop | ✅ Done |
| **M1** Core | Reactive runtime, layout, basic controls, touch | ✅ Mostly done |
| **M1i** iOS | The Rust iOS host | 🟡 Simulator done; iPhone next |
| **M2** Text | Text fields, selection, IME, keyboard avoidance | ✅ Done |
| **M3** App basics | Navigation, sheets, back, services, files, HTTP, SQLite, `list` | 🟡 M3a and M3b done; M3c in review (phone checks next) |
| **M4** Polish | Material and Cupertino styling, CLI, first release on crates.io | ⏳ Planned |

Every pull request is tracked in [docs/progress.md](docs/progress.md); the full plan is in [docs/architecture.md](docs/architecture.md#17-milestones).

## Project layout

| Crate | Role |
|---|---|
| [`morpho-core`](crates/morpho-core) | Reactive runtime, views, layout, gestures, navigation. Builds without Skia or any platform crate |
| [`morpho-macros`](crates/morpho-macros) | `#[component]` |
| [`morpho-skia`](crates/morpho-skia) | Painting and text layout with Skia |
| [`morpho-android`](crates/morpho-android) | A thin Kotlin host plus JNI: surface, frames, touches, insets, keyboard, back |
| [`morpho-ios`](crates/morpho-ios) | The iOS host, written in Rust with `objc2` |
| [`morpho-desktop`](crates/morpho-desktop) | The development preview window (Windows, macOS, Linux) |
| [`morpho-io`](crates/morpho-io) | The I/O thread: a Tokio runtime, `background` and `background_stream` |
| [`morpho-http`](crates/morpho-http) | An HTTP client on the I/O thread, with certificates checked by the platform |
| [`morpho-sqlite`](crates/morpho-sqlite) | SQLite on a thread per database, with migrations |
| [`morpho-permissions`](crates/morpho-permissions) | Runtime permissions (camera, microphone, location, notifications, photos, contacts) on Android and iOS |
| [`morpho-notifications`](crates/morpho-notifications) | Local notifications, shown now or scheduled |
| [`xtask`](xtask) | `cargo xtask android\|ios build\|run\|release` |
| [`examples/`](examples) | `counter`, `clickable`, `todo`, and `gallery` (every control, and the reference layout for an app) |

## Documentation

| Start here | |
|---|---|
| [Getting started](docs/getting-started.md) | Install, run on a phone, create your own app |
| [The Morpho guide](docs/guide.md) | Step-by-step tutorial and reference |
| [Project structure](docs/project-structure.md) | How an app's files are laid out |

| Reference and design | |
|---|---|
| [dsl.md](docs/dsl.md) | The public API: components, state, modifiers, layout, async |
| [app-basics.md](docs/app-basics.md) | Navigation, sheets, dialogs, back, services, files, HTTP, SQLite |
| [controls.md](docs/controls.md) | The control catalogue with Material and Cupertino looks |
| [text-ime.md](docs/text-ime.md) | Text editing, keyboards and IME |
| [architecture.md](docs/architecture.md) | Crates, runtime, layout, rendering, threading |
| [hosts.md](docs/hosts.md) | The Android, iOS and desktop hosts |
| [debugging.md](docs/debugging.md) | Logs, LLDB, using existing crates on phones |
| [preview.md](docs/preview.md) | Live previews in VS Code |
| [platform-views.md](docs/platform-views.md) | Design (accepted): native views inside Morpho layouts, permissions and the camera plugin |

## Contributing

Contributions are welcome, and feedback on the API is the most useful one right now. Read [CONTRIBUTING.md](CONTRIBUTING.md) for how to build, test and open a pull request. Good first steps: run the gallery on your phone and [open an issue](https://github.com/Eel2000/Morpho/issues) for anything that looks or feels wrong.

## License

Morpho is dual-licensed under either of

- the [MIT License](LICENSE-MIT), or
- the [Apache License, Version 2.0](LICENSE-APACHE),

at your option, like Rust itself and most of its ecosystem. The Apache License adds an explicit patent grant, which some companies require.

The Material Symbols in `crates/morpho-core/icons` are Google's, under the Apache License 2.0 ([their licence](crates/morpho-core/icons/LICENSE-material-symbols)).
