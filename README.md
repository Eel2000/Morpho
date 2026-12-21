<p align="center">
  <img src="assets/logo-wordmark.svg" alt="Morpho" width="320">
</p>

<p align="center">
  A Rust UI framework for Android and iOS apps.
</p>

<p align="center">
  <a href="https://crates.io/crates/morpho-ui"><img src="https://img.shields.io/crates/v/morpho-ui.svg?include_prereleases&label=crates.io" alt="morpho-ui on crates.io"></a>
  <a href="https://docs.rs/morpho-ui"><img src="https://img.shields.io/docsrs/morpho-ui?label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/Eel2000/Morpho/actions/workflows/ci.yml"><img src="https://github.com/Eel2000/Morpho/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg" alt="MIT or Apache-2.0 license"></a>
</p>

<p align="center">
  <a href="docs/getting-started.md">Getting started</a> ·
  <a href="docs/guide.md">Guide</a> ·
  <a href="docs/dsl.md">API overview</a> ·
  <a href="https://docs.rs/morpho-ui">API reference</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

---

Morpho is a framework for writing Android and iOS apps in Rust. The user interface is a tree of views built by ordinary Rust functions. Morpho lays the tree out, draws it with [Skia](https://skia.org), and gives each control the look and behaviour of the platform it runs on: Material 3 on Android, Cupertino on iOS. An app is a Rust library. A small host, written in Kotlin on Android and in Rust on iOS, gives it a drawing surface, input events and access to platform services.

```rust
use morpho_ui::prelude::*;

#[component]
pub fn counter() -> impl View {
    let count = state(0);

    vstack((
        text(rx!("Taps: {count}")),
        button("Tap", move || count.update(|c| *c += 1)),
        (count.get() >= 10).then(|| text("Ten taps!")),
    ))
    .spacing(12.0)
    .padding(16.0)
}

// The Android and iOS entry points.
morpho_ui::main!(counter);
```

`state(0)` creates a value owned by the component. `rx!` reads it lazily: the text reads the count again when it changes, without running the component. `count.get()` reads it immediately, so the component runs again on each change, here to show or hide the last line. On a computer, `morpho_ui::preview(counter)` opens the same view in a window, which is the quickest way to work on a screen.

## Status

Morpho is in early development and published as pre-releases (`0.1.0-alpha.N`). The API can change from one pre-release to the next, and Morpho is not ready for apps in production.

It is tested on Android phones (Samsung Galaxy A15 and Galaxy Note20) and on the iOS simulator (iPhone 16 Pro with iOS 18.2, iPhone 12 Pro with iOS 26.2). It has not yet been run on a physical iPhone: iOS builds currently target the simulator only. The desktop window is a development tool, not a supported platform.

| Platform | Minimum version |
|---|---|
| Android | Android 8.0 (API level 26) |
| iOS | iOS 15.0 (simulator) |
| Rust | 1.89 |

## Features

| Area | What is available |
|---|---|
| Views and layout | `text`, `button`, `label`, `icon`, `image` (bundled, or loaded from a URL), `spacer`; `vstack`, `hstack`, `zstack`, `flow`, `scroll`; `for_each`; lazy stacks and grids for long lists; custom layouts through `layout(children, policy)`. Layout passes constraints down and sizes up, and measures each child once. |
| Modifiers | Padding, fixed and maximum sizes, weights, alignment, offset, background, border, corner radius, shadows, opacity, scale, rotation, the safe area, `clickable`. |
| State | `state`, `remember`, `derived`, the `rx!` macro for deferred reads, `key(..)` for identity. A component runs again only when state it read has changed, and components whose parameters are equal are skipped. State is freed with the component that owns it. |
| Look and feel | Material 3 colour roles and Cupertino system colours, dark mode, Android's dynamic colour, `light_dark(..)`. Bundled font families with weights and italics, platform text styles, and the system font size (Android's font scale, iOS Dynamic Type). 49 Material Symbols icons. |
| Controls | Buttons in filled, tonal, elevated, outlined, text and plain styles, with sizes and a disabled state; `toggle` (switch or checkbox), `radio_group`, `slider`, `progress`, `menu`, `picker` (menu or segmented); `text_field` and `secure_field` in outlined, filled and plain styles, with floating labels, help and error text, and multi-line fields that grow up to a maximum number of lines. |
| Lists and tabs | `list` with swipe actions and pull to refresh; `tab_view` with badges, where each tab keeps its own navigation stack, scroll position and state. |
| Navigation and presentation | `navigation_stack` and `use_navigator` (push, pop, pop to root), titles, toolbars, and the platform's bars and transitions. Sheets with detents and drag to dismiss, full-screen covers, alerts and confirmation dialogs. Android's back button and back gesture; the iOS edge swipe. |
| Motion and touch | `animate(..)` with tweens and springs, enter and leave transitions, scroll-driven effects such as parallax. Press feedback: the Material ripple, highlight, dimming and spring scaling. Drag and fling scrolling, with Android's stretch and iOS's bounce at the edges. |
| Text input | The platform keyboard, IME composition (Chinese, Japanese, Korean), caret and selection handles, the magnifier, cut, copy and paste, hardware keyboard shortcuts, and keyboard avoidance. |
| Asynchronous work and data | `spawn`, `.task`, `compute`, `sleep` and `StateSender` on the UI thread; `background` and `background_stream` on an I/O thread. An HTTP client that checks certificates against the platform's trust store. SQLite with migrations and live queries. The app's data, cache and temporary folders. Services shared through `provide` and `use_ctx`. |
| Platform services | The system's file and folder pickers: open files by type or extension, save one, and keep access to a folder after a restart. Runtime permissions (camera, microphone, location, notifications, photos, contacts) and local notifications, shown at once or scheduled. |
| Accessibility | Every control reports its role, label, value and state to TalkBack and VoiceOver. This has not yet been tested with the screen readers on devices. |
| Tools | The `morpho` command line tool: `morpho new` creates an app, `morpho doctor` checks the platform tools, `morpho android run` and `morpho ios run` build, install and launch it, with `--watch` to restart it on every change. A [Visual Studio Code extension](editors/vscode) shows live previews of components beside the code and runs, debugs and releases the app on a device. |

Not available yet: large navigation titles, builds for physical iPhones and the App Store, and native platform views inside a Morpho layout ([design](docs/platform-views.md)).

## Getting started

Install the command line tool, create an app and open it in the desktop preview:

```bash
cargo install morpho-cli
morpho new my_app
cd my_app
cargo run
```

Running it on a phone needs the platform tools: the Android SDK and NDK, a JDK and `cargo-ndk` for Android, and a Mac with Xcode for iOS. `morpho doctor` reports what is missing. Then:

```bash
morpho android run        # a connected phone, or an emulator
morpho ios run            # the iOS simulator (macOS only)
```

[Getting started](docs/getting-started.md) covers the installation of each platform's tools in detail, and the [guide](docs/guide.md) continues from a first view to lists, navigation, asynchronous work and text input.

To try the samples without creating an app, clone this repository and run the gallery, which shows every control:

```bash
git clone https://github.com/Eel2000/Morpho.git
cd Morpho
cargo run -p gallery                      # the desktop preview
cargo xtask android run --app gallery     # Android
cargo xtask ios run --app gallery         # the iOS simulator
```

## Crates

An app depends on `morpho-ui` alone and enables the features it needs:

```toml
[dependencies]
morpho-ui = { version = "0.1.0-alpha.3", features = ["http", "sqlite"] }
```

| Feature | Adds |
|---|---|
| `io` (default) | `background` and `background_stream`, which run work on the I/O thread |
| `http` | The HTTP client, and images loaded from a URL |
| `sqlite` | SQLite databases with migrations and live queries |
| `chrono` | `Date` and `Time` convert to and from chrono's `NaiveDate` and `NaiveTime` |
| `permissions` | Runtime permissions |
| `notifications` | Local notifications (enables `permissions`) |
| `files` | The system's file and folder pickers |

The other crates are its building blocks:

| Crate | Contents |
|---|---|
| [`morpho-ui`](crates/morpho-ui) | The crate apps depend on: re-exports the core and the platform hosts, and the optional crates behind features |
| [`morpho-core`](crates/morpho-core) | Views, layout, gestures, navigation and theming, built on the next three crates. It builds without Skia or any platform crate, so its tests run anywhere |
| [`morpho-runtime`](crates/morpho-runtime) | The reactive runtime: state, derived values, recomposition and the UI-thread executor |
| [`morpho-draw`](crates/morpho-draw) | The display list and its values: colours, rectangles, text styles, images, font families. All a renderer needs |
| [`morpho-edit`](crates/morpho-edit) | The text editing model: selection, IME composition, undo |
| [`morpho-pickers`](crates/morpho-pickers) | Date and time pickers, and their `Date` and `Time` |
| [`morpho-macros`](crates/morpho-macros) | The `#[component]` and `#[preview]` attributes |
| [`morpho-skia`](crates/morpho-skia) | Drawing and text layout with Skia |
| [`morpho-android`](crates/morpho-android) | The Android host: a small Kotlin activity and the JNI bridge for the surface, frames, touches, insets, the keyboard and back |
| [`morpho-ios`](crates/morpho-ios) | The iOS host, written in Rust with `objc2` |
| [`morpho-desktop`](crates/morpho-desktop) | The desktop preview window for Windows, macOS and Linux |
| [`morpho-io`](crates/morpho-io) | The I/O thread, a Tokio runtime |
| [`morpho-http`](crates/morpho-http) | The HTTP client |
| [`morpho-sqlite`](crates/morpho-sqlite) | SQLite, one thread per database |
| [`morpho-permissions`](crates/morpho-permissions) | Runtime permissions on Android and iOS |
| [`morpho-notifications`](crates/morpho-notifications) | Local notifications on Android and iOS |
| [`morpho-files`](crates/morpho-files) | The system's file and folder pickers on Android and iOS |
| [`morpho-cli`](crates/morpho-cli) | The `morpho` command line tool |

## Screenshots

Taken from the gallery and the todo sample.

**Android** (Samsung Galaxy A15 and Galaxy Note20, Material)

| Gallery | Chips | Sheet | Alert |
|---|---|---|---|
| <img src="docs/images/android-gallery-home.png" width="200" alt="The gallery's home screen on an Android phone: a list of sections"> | <img src="docs/images/android-gallery-chips.png" width="200" alt="Topic chips wrapped over several lines, three of them selected"> | <img src="docs/images/android-gallery-sheet.png" width="200" alt="A sheet at the bottom of a dimmed screen, with a star rating"> | <img src="docs/images/android-alert.png" width="200" alt="The todo sample with a Material alert asking whether to clear the done tasks"> |

| Todo sample | New task |
|---|---|
| <img src="docs/images/android-todo-sample.png" width="200" alt="The todo sample on Android: four tasks with Undo, Done and Delete buttons"> | <img src="docs/images/android-sheet.png" width="200" alt="The New task sheet over the todo list: title, description and category chips"> |

**iOS** (iPhone 16 Pro simulator, iOS 18.2, Cupertino)

| Gallery | Navigation | Sheet | Alert |
|---|---|---|---|
| <img src="docs/images/ios-gallery-home.png" width="200" alt="The gallery's home screen on iOS: a list of pages"> | <img src="docs/images/ios-navigation-push.png" width="200" alt="A pushed screen whose back button reads Navigation"> | <img src="docs/images/ios-sheet.png" width="200" alt="A sheet over a dimmed screen with a grabber, a star rating, Close and Done"> | <img src="docs/images/ios-alert.png" width="200" alt="An iOS alert asking whether to delete a photo, with Cancel and a red Delete"> |

| Action sheet | Swipe actions | Tabs | Switches and slider |
|---|---|---|---|
| <img src="docs/images/ios-action-sheet.png" width="200" alt="An iOS action sheet: Share the gallery, Copy link, Send by email, Cancel"> | <img src="docs/images/ios-swipe-actions.png" width="200" alt="A list row dragged to the left, showing a grey Flag and a red Delete action"> | <img src="docs/images/ios-tabs.png" width="200" alt="A tab bar with Feed, Count and Inbox; Inbox shows a badge of 3"> | <img src="docs/images/ios-switches.png" width="200" alt="Switches, a round checkbox, a radio group and a slider in the Cupertino style"> |

| Menus and pickers | Picker menu | Selection handles | Edit menu |
|---|---|---|---|
| <img src="docs/images/ios-controls.png" width="200" alt="A menu, a sort menu, a pop-up picker, a segmented control, a spinner and a progress bar"> | <img src="docs/images/ios-picker-menu.png" width="200" alt="A picker's pop-up menu, with a check mark on Newest"> | <img src="docs/images/ios-selection-handles.png" width="200" alt="Text selected between two handles in the todo form, with the keyboard open"> | <img src="docs/images/ios-edit-menu.png" width="200" alt="The edit menu with Cut, Copy and Select All above a selected word"> |

| Light and dark | | Button styles | |
|---|---|---|---|
| <img src="docs/images/ios-toggles-light.png" width="200" alt="The toggles page in light mode: a green switch, a round checkbox and a slider"> | <img src="docs/images/ios-toggles-dark.png" width="200" alt="The same page in dark mode, with the checkbox ticked"> | <img src="docs/images/ios-buttons-light.png" width="200" alt="Filled, tonal, outlined, elevated and plain buttons in light mode"> | <img src="docs/images/ios-buttons-dark.png" width="200" alt="The same buttons in dark mode"> |

| HTTP | Image from a URL | Todo sample | Gallery, dark |
|---|---|---|---|
| <img src="docs/images/ios-http.png" width="200" alt="Details of rust-lang/rust fetched from the GitHub API: stars, forks, language and time"> | <img src="docs/images/ios-image-url.png" width="200" alt="A bundled logo at three sizes and a photo loaded from a URL"> | <img src="docs/images/ios-todo-sample.png" width="200" alt="The todo sample on the iOS simulator"> | <img src="docs/images/ios-gallery-home-dark.png" width="200" alt="The gallery's home screen in dark mode"> |

## Documentation

Guides:

| Document | Contents |
|---|---|
| [Getting started](docs/getting-started.md) | Installing the tools, running an app on a phone, the everyday workflow |
| [Guide](docs/guide.md) | Building an app step by step, from a first view to lists, navigation, asynchronous work and text input |
| [Project structure](docs/project-structure.md) | How an app's files are organised |
| [Debugging](docs/debugging.md) | Logs, LLDB, and using existing crates on phones |
| [API overview](docs/dsl.md) | Components, state, modifiers, layout and asynchronous work |
| [Controls](docs/controls.md) | Every control, with its Material and Cupertino appearance |

The API reference for each crate is on [docs.rs](https://docs.rs/morpho-ui).

Design documents, which explain how Morpho works internally: [architecture](docs/architecture.md), [platform hosts](docs/hosts.md), [text input and IME](docs/text-ime.md), [navigation and app services](docs/app-basics.md), [theming and controls](docs/polish.md), [native views and permissions](docs/platform-views.md), [previews](docs/preview.md) and [publishing](docs/publishing.md).

## Repository layout

| Path | Contents |
|---|---|
| [`crates/`](crates) | The crates listed above |
| [`examples/`](examples) | Sample apps: `counter`, `clickable`, `todo` (a task list stored in SQLite) and `gallery` (every control, organised as a reference app) |
| [`xtask/`](xtask) | `cargo xtask`, the `morpho` tool for apps inside this repository |
| [`editors/vscode/`](editors/vscode) | The Visual Studio Code extension |
| [`docs/`](docs) | Guides and design documents |

## Contributing

Bug reports, feedback on the API and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to build and test the project, how branches are organised, and what a pull request should contain.

## License

Morpho is licensed under either of

- the [MIT License](LICENSE-MIT), or
- the [Apache License, Version 2.0](LICENSE-APACHE),

at your option.

The Material Symbols icons in `crates/morpho-core/icons` are made by Google and distributed under the Apache License 2.0 ([licence](crates/morpho-core/icons/LICENSE-material-symbols)).
