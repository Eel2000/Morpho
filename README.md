<p align="center">
  <img src="assets/logo-wordmark.svg" alt="Morpho" width="320">
</p>

<p align="center">
  <strong>Native-feeling mobile apps in Rust.</strong><br>
  A UI that reads like SwiftUI, lays out like Jetpack Compose, and runs on Android and iOS from one source.
</p>

<p align="center">
  <a href="https://crates.io/crates/morpho-ui"><img src="https://img.shields.io/crates/v/morpho-ui.svg?include_prereleases&label=crates.io" alt="morpho-ui on crates.io"></a>
  <a href="https://docs.rs/morpho-ui"><img src="https://img.shields.io/docsrs/morpho-ui?label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/Eel2000/Morpho/actions/workflows/ci.yml"><img src="https://github.com/Eel2000/Morpho/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg" alt="MIT or Apache-2.0 license"></a>
  <img src="https://img.shields.io/badge/platforms-Android%20%7C%20iOS-green.svg" alt="Android and iOS">
  <img src="https://img.shields.io/badge/status-alpha-orange.svg" alt="Alpha">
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

Morpho is a cross-platform UI framework for Rust, built for phones. You write your interface as plain Rust functions; Morpho draws it with Skia, in the Material style on Android and the Cupertino style on iOS. No JavaScript bridge, no web view, no second language.

> [!IMPORTANT]
> **Morpho is an early alpha.** `0.1.0-alpha.2` is on [crates.io](https://crates.io/crates/morpho-ui) since 2026-12-10. The core (state, layout, views, touch, text input, navigation, sheets, lists, tabs, controls, HTTP and SQLite) runs on Android phones and the iOS simulator. The API will still change between alphas, and Morpho has not yet run on a physical iPhone. Try it, read the code, tell us what you think. Don't ship a production app on it yet.

## Releases

| Version | Date | Branch | What it is |
|---|---|---|---|
| [`0.1.0-alpha.2`](https://github.com/Eel2000/Morpho/releases/tag/v0.1.0-alpha.2) | 2026-12-10 | `staging` | **Current.** The first pre-release by the release rule: M1 to M3 (views, layout, text input, navigation, sheets and dialogs, lists, tabs, controls, images, files, background work, HTTP, SQLite) and the fixes from the M3 check on the iOS simulator |
| [`0.1.0-alpha.1`](https://github.com/Eel2000/Morpho/releases) | 2026-12-10 | `feat/m4-publish` | The first publish of the ten crates, mostly to reserve their names (tags `v0.1.0-alpha.1` and `v0.1.0-alpha.1+names`); kept for history |

All ten crates are published at `0.1.0-alpha.2` (versions with `-alpha` are pre-releases: Cargo picks them only when asked for by version):

| Crate | crates.io | What it is |
|---|---|---|
| [`morpho-ui`](https://crates.io/crates/morpho-ui) | ![](https://img.shields.io/crates/v/morpho-ui.svg?include_prereleases&label=) | **The one crate an app depends on.** Re-exports the core and the hosts; `http` and `sqlite` features |
| [`morpho-core`](https://crates.io/crates/morpho-core) | ![](https://img.shields.io/crates/v/morpho-core.svg?include_prereleases&label=) | Reactive runtime, views, layout, gestures, navigation. Builds without Skia or any platform crate |
| [`morpho-macros`](https://crates.io/crates/morpho-macros) | ![](https://img.shields.io/crates/v/morpho-macros.svg?include_prereleases&label=) | `#[component]` |
| [`morpho-skia`](https://crates.io/crates/morpho-skia) | ![](https://img.shields.io/crates/v/morpho-skia.svg?include_prereleases&label=) | Painting and text layout with Skia |
| [`morpho-android`](https://crates.io/crates/morpho-android) | ![](https://img.shields.io/crates/v/morpho-android.svg?include_prereleases&label=) | A thin Kotlin host plus JNI: surface, frames, touches, insets, keyboard, back |
| [`morpho-ios`](https://crates.io/crates/morpho-ios) | ![](https://img.shields.io/crates/v/morpho-ios.svg?include_prereleases&label=) | The iOS host, written in Rust with `objc2` |
| [`morpho-desktop`](https://crates.io/crates/morpho-desktop) | ![](https://img.shields.io/crates/v/morpho-desktop.svg?include_prereleases&label=) | The development preview window (Windows, macOS, Linux) |
| [`morpho-io`](https://crates.io/crates/morpho-io) | ![](https://img.shields.io/crates/v/morpho-io.svg?include_prereleases&label=) | The I/O thread: a Tokio runtime, `background` and `background_stream` |
| [`morpho-http`](https://crates.io/crates/morpho-http) | ![](https://img.shields.io/crates/v/morpho-http.svg?include_prereleases&label=) | An HTTP client on the I/O thread, with certificates checked by the platform |
| [`morpho-sqlite`](https://crates.io/crates/morpho-sqlite) | ![](https://img.shields.io/crates/v/morpho-sqlite.svg?include_prereleases&label=) | SQLite on a thread per database, with migrations and live queries |

Pre-releases are tagged on `staging` and releases on `main` ([docs/publishing.md](docs/publishing.md)). The next pre-release brings M4.

## Quick start

**From crates.io**, add Morpho to an app crate:

```toml
[dependencies]
morpho-ui = { version = "0.1.0-alpha.2", features = ["http", "sqlite"] }
```

The desktop preview then runs with `cargo run`. Building for a phone still goes through this repository's `cargo xtask` for now: until the `morpho` command line tool ships (M4), an app lives under `examples/`, as below.

**From the repository**, you need [Rust](https://rustup.rs). Clone it and open the gallery in the desktop preview:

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
- **Async built in.** `spawn`, `.task`, `compute` and `StateSender` bring work from any thread back to the UI safely; `morpho-io`, `morpho-http` and `morpho-sqlite` do I/O off the UI thread.
- **Your crates work.** An app is a normal Rust crate; existing crates run on the phone.
- **Room to grow.** V1 draws everything with Skia. The design leaves room for real native controls later without changing app code.

## Screenshots

Every screenshot is from a real run of the gallery or the todo sample in `0.1.0-alpha.2`.

### Android (Samsung Galaxy A15 and Note20, Material)

| Gallery home | Chips in a flow | A sheet | An alert |
|---|---|---|---|
| <img src="docs/demo/images/android-gallery-home.png" width="200" alt="The gallery home screen on an Android phone: a list of sections"> | <img src="docs/demo/images/android-gallery-chips.png" width="200" alt="Topic chips wrapped over several lines with three picked"> | <img src="docs/demo/images/android-gallery-sheet.png" width="200" alt="A sheet at the bottom of a dimmed screen with a star rating"> | <img src="docs/demo/images/android-alert.png" width="200" alt="The todo sample with a Material alert: Clear done tasks? with Cancel and Clear"> |

| Todo sample | New task sheet |
|---|---|
| <img src="docs/demo/images/android-todo-sample.png" width="200" alt="The todo sample on Android: four tasks with Undo, Done and Delete buttons"> | <img src="docs/demo/images/android-sheet.png" width="200" alt="The New task sheet over the todo list: title, description and category chips"> |

### iOS (iPhone 16 Pro simulator, iOS 18.2, Cupertino)

| Gallery home | Navigation | Sheet | Alert |
|---|---|---|---|
| <img src="docs/demo/images/ios-gallery-home.png" width="200" alt="The gallery home screen on iOS: a list of pages in the Cupertino look"> | <img src="docs/demo/images/ios-navigation-push.png" width="200" alt="A pushed screen: the back chevron reads Navigation"> | <img src="docs/demo/images/ios-sheet.png" width="200" alt="A sheet over a dim scrim with a grabber, a star rating, Close and Done"> | <img src="docs/demo/images/ios-alert.png" width="200" alt="An iOS alert: Delete this photo? with Cancel and a red Delete"> |

| Action sheet | Swipe actions | Tabs | Switches and slider |
|---|---|---|---|
| <img src="docs/demo/images/ios-action-sheet.png" width="200" alt="An iOS action sheet: Share the gallery, Copy link, Send by email, Cancel"> | <img src="docs/demo/images/ios-swipe-actions.png" width="200" alt="A list row dragged left showing a grey Flag and a red Delete"> | <img src="docs/demo/images/ios-tabs.png" width="200" alt="A tab bar with Feed, Count and Inbox, Inbox showing a badge of 3"> | <img src="docs/demo/images/ios-switches.png" width="200" alt="iOS switches, a circle checkbox, a radio group with a check and a slider"> |

| Menus and pickers | Picker menu | Selection handles | Edit menu |
|---|---|---|---|
| <img src="docs/demo/images/ios-controls.png" width="200" alt="The more menu, the Sort menu, a pop-up picker, a segmented control, a spinner and a progress bar"> | <img src="docs/demo/images/ios-picker-menu.png" width="200" alt="The picker's pop-up menu with a check on Newest, floating on a shadow"> | <img src="docs/demo/images/ios-selection-handles.png" width="200" alt="The todo form with fresh milk selected between two handles, the keyboard open"> | <img src="docs/demo/images/ios-edit-menu.png" width="200" alt="The edit menu with Cut, Copy and Select All over a selected word"> |

| HTTP | Image from a URL | Todo sample |
|---|---|---|
| <img src="docs/demo/images/ios-http.png" width="200" alt="JSON for rust-lang/rust fetched from the GitHub API: stars, forks, language and time"> | <img src="docs/demo/images/ios-image-url.png" width="200" alt="The bundled PNG logo at three sizes and a landscape photo loaded from a URL"> | <img src="docs/demo/images/ios-todo-sample.png" width="200" alt="The todo sample on the iPhone 16 Pro simulator"> |

What each iOS screen was checked for: [docs/demo/ios-m3.md](docs/demo/ios-m3.md). More, including the desktop preview, in [docs/demo/images](docs/demo/images).

## What works today (`0.1.0-alpha.2`)

| Area | Available now |
|---|---|
| Views | `text`, `button`, `label`, `image` (bundled or from a URL), `spacer`, `vstack` / `hstack` / `zstack`, `scroll`, `for_each`, `lazy_vstack` / `lazy_hstack`, `lazy_vgrid`, `flow`, `layout(children, policy)` |
| Controls | `toggle` (switch and checkbox), `radio_group`, `slider`, `progress` and `progress_value`, `menu`, `picker` (menu and segmented), `text_field` / `secure_field` |
| Lists and tabs | `list` with `.swipe_actions(..)` and `.refreshable(..)`; `tab_view` with badges, each tab keeping its stack, scroll and state |
| Modifiers | padding, size, `fill_max_*`, offset, weight, align, background, border, corner radius, `.shadow(..)`, safe area, `clickable`; `Text::line_limit(..)` |
| State | `state`, `remember`, `derived`, `rx!`, `key(id, \|\| ..)`; state is freed with its component |
| Async and data | `spawn`, `.task`, `.task_id`, `compute`, `sleep`, `StateSender`; `background` and `background_stream` (`morpho-io`); HTTP with platform-checked certificates (`morpho-http`); SQLite with migrations and `db.watch` (`morpho-sqlite`); `paths::data_dir()` and friends; services with `provide` / `use_ctx` |
| Navigation | `navigation_stack`, `use_navigator` (push, pop, pop to root), titles, toolbars, platform bars and transitions |
| Presentation | `.sheet` with detents and drag to close, `.sheet_item`, `.full_screen_cover`, `.alert`, `.confirmation_dialog` |
| Input | Taps with the press ripple, drag and fling scrolling with Android's stretch and iOS's bounce past the edges, Android back (Android 16 included), the iOS edge swipe |
| Text | The platform keyboard, IME composition, caret, selection handles, magnifier, cut / copy / paste, hardware-keyboard shortcuts, keyboard avoidance |
| Platforms | Android (checked on Samsung Galaxy A15 and Note20); iOS simulator (iPhone 16 Pro, iOS 18.2; iPhone 12 Pro, iOS 26.2). The desktop window is a development preview |

## Coming in M4 (in review, not released yet)

M4 is open as pull requests into `phase/m4`; each is merged after review and the whole phase goes to `staging` for the next pre-release. Design: [docs/polish.md](docs/polish.md).

The stack up to #87 has been **checked on the iPhone 16 Pro simulator (iOS 18.2), in light and dark mode, switched while the app ran** (#91). Every screen redrew with no touch. The fixes this check found are in #91. Screen by screen: [docs/demo/ios-m4.md](docs/demo/ios-m4.md).

| Controls, light | Controls, dark | Buttons, light | Buttons, dark | Home, dark |
|---|---|---|---|---|
| <img src="docs/demo/images/ios-m4-controls-light.png" width="160" alt="Toggles page in light mode: green switch, round empty checkbox, slider with a white thumb"> | <img src="docs/demo/images/ios-m4-controls-dark.png" width="160" alt="The same page in dark mode: black page, white text, the checkbox ticked in a blue disc"> | <img src="docs/demo/images/ios-m4-buttons-light.png" width="160" alt="Buttons page in light mode: filled, tonal, outlined, elevated and raised buttons with soft shadows"> | <img src="docs/demo/images/ios-m4-buttons-dark.png" width="160" alt="Buttons page in dark mode: a light pill with a dark label"> | <img src="docs/demo/images/ios-m4-home-dark.png" width="160" alt="Gallery home list in dark mode: dark cards with white titles and grey notes"> |

| Part | What it adds | Pull request | iOS simulator |
|---|---|---|---|
| Theme | Material 3 colour roles, dark mode, Android dynamic colour, iOS system colours, `light_dark` | #76, #77 | ✅ Light and dark, switched live |
| Fonts | Bundled fonts, weights and italics, text styles per platform, Dynamic Type and the font scale | #78 | ✅ Text page, both modes |
| Icons | 50 Material Symbols, `icon(Icon::..)` | #79 | In the build checked, not checked on its own |
| Animations | `animate(..)` with tweens and springs, transitions, `.opacity` / `.scale` / `.rotation` | #80, #81 | ✅ Grow and Hide |
| Scroll effects | `.parallax(..)`, `.scroll_effect(..)`, the scroll offset as state, Material 3 Expressive springs | #83 | In the build checked, not checked on its own |
| Press feedback | Ripple on the whole view or only an icon, highlight, dim, spring scale, Expressive pressed shape | #84 | ✅ Filled buttons shrink and spring back |
| Buttons | Filled, tonal, elevated, outlined, text and plain styles; sizes; disabled; elevation and shadows | #82, #85 | ✅ Every style, disabled ignores taps |
| Controls that move | Switch thumbs and checkboxes on springs, the iOS segment pill that slides | #87 | ✅ Round checkbox fixed in #91 |
| Text fields | Text areas that grow to `max_lines` then scroll; outlined, filled and plain styles; floating label; help and error text | #88, #89 | Not yet |
| Still to come | Date and time pickers, file and folder pickers, large titles, the `morpho` command line tool (`morpho new`) | | |

## Roadmap

| Milestone | Goal | Status |
|---|---|---|
| **M0** Surfaces | A Skia surface and frame loop | ✅ Done |
| **M1** Core | Reactive runtime, layout, basic controls, touch | ✅ Done |
| **M1i** iOS | The Rust iOS host | 🟡 Simulator done; a physical iPhone next |
| **M2** Text | Text fields, selection, IME, keyboard avoidance | ✅ Done |
| **M3** App basics | Navigation, sheets, back, services, files, HTTP, SQLite, lists, tabs, controls | ✅ Done, released in `0.1.0-alpha.2` |
| **M4** Polish | Theming, fonts, icons, animation, Material and Cupertino styles, pickers, CLI | ✅ Merged into `staging` (#104), for the next pre-release; up to #87 checked on the iOS simulator |

Every pull request is tracked in [docs/progress.md](docs/progress.md); the full plan is in [docs/architecture.md](docs/architecture.md#17-milestones).

## Project layout

The crates are listed under [Releases](#releases). The repository also holds:

| Folder | What it is |
|---|---|
| [`crates/`](crates) | The crates: the ten published ones, and `morpho-permissions`, `morpho-notifications` and `morpho-cli` (the `morpho` command), which come with M4 |
| [`xtask`](xtask) | `cargo xtask android\|ios build\|run\|release`: builds, installs and runs an app on a phone, an emulator or the simulator |
| [`examples/`](examples) | `counter`, `clickable`, `todo` (a SQLite-backed todo list), and `gallery` (every control, and the reference layout for an app) |
| [`docs/`](docs) | The guide, the design documents and the progress log |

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

Contributions are welcome, and feedback on the API is the most useful one right now. Read [CONTRIBUTING.md](CONTRIBUTING.md) for how to build, test and open a pull request. Work goes in a branch per feature, into the phase branch (`phase/m4` now); an approved phase goes to `staging` for a pre-release, and `staging` goes to `main` for a release. Good first steps: run the gallery on your phone and [open an issue](https://github.com/Eel2000/Morpho/issues) for anything that looks or feels wrong.

## License

Morpho is dual-licensed under either of

- the [MIT License](LICENSE-MIT), or
- the [Apache License, Version 2.0](LICENSE-APACHE),

at your option, like Rust itself and most of its ecosystem. The Apache License adds an explicit patent grant, which some companies require.

The Material Symbols in `crates/morpho-core/icons` are Google's, under the Apache License 2.0 ([their licence](crates/morpho-core/icons/LICENSE-material-symbols)).
