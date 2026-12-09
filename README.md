<p align="center">
  <img src="assets/logo-wordmark.svg" alt="Morpho" width="320">
</p>

# Morpho

**Build native-feeling mobile apps in Rust, with a UI that reads like SwiftUI and lays out like Jetpack Compose.**

Morpho is a mobile-first, cross-platform UI framework for Rust. You write your interface once as plain Rust functions. Morpho draws it on Android and iOS with Skia, using Material on Android and Cupertino on iOS.

> **Status: early, working core (milestones M1 and M2, M3 under way).** The reactive runtime, layout, the basic views, tappable views with the press ripple, scrolling, lists, async work and text fields with the platform keyboard run on Android phones and the iOS simulator. Navigation stacks, sheets you can drag between detents, full-screen covers, alerts and confirmation dialogs are new in M3, with Android's back button and the iOS edge swipe. HTTP and SQLite are next. It is not ready for production apps yet.
>
> **V1 is mobile only:** Android and iOS. The desktop window is a development preview, not a target.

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

**New here? Start with the [Morpho guide](docs/guide.md).** Its Learning section walks from a first view to lists, scrolling, async work and custom layouts, and its reference explains how each part works inside.

## Why Morpho

- **Declarative UI in plain Rust.** Components are ordinary functions. State, `if`, `match` and iterators work the way you already know.
- **Smart recomposition.** When state changes, only the components that read it run again. Components with equal parameters are skipped, and only changed properties reach the screen.
- **A familiar vocabulary.** SwiftUI names (`VStack`, `HStack`, `ZStack`, `Text`, `Button`) and chained modifiers (`.padding(16).background(..).corner_radius(12).clickable(..)`).
- **Touch that feels native.** Buttons and `.clickable` views answer a press with Android's ripple, with the same timings and the same tap delay inside scrolls.
- **Predictable layout.** Constraints go down, sizes come up, and each child is measured once, as in Jetpack Compose. Write your own layouts with a `LayoutPolicy`.
- **Async built in.** `spawn`, `.task(..)`, `compute(..)` and `StateSender` bring work from any thread back to the UI thread safely.
- **Text and keyboard input done properly.** Text rendering, editing and IME support are the main focus of V1, including languages such as Japanese.
- **Right look on each platform.** Material on Android and Cupertino on iOS are chosen automatically.
- **Made to grow.** V1 renders everything with Skia. The design already leaves room for real native controls later, through MAUI-style handlers and property mappers, without changing app code.
- **Small and fast by design.** Size and memory budgets are part of the plan and are checked in CI.

## What works today

| Area | Available now |
|---|---|
| Views | `text`, `button`, `text_field` / `secure_field`, `image`, `spacer`, `vstack` / `hstack` / `zstack`, `scroll`, `for_each`, `lazy_vstack` / `lazy_hstack`, `flow`, `layout(children, policy)` |
| Modifiers | padding, size, `fill_max_*`, offset, weight, align, background, border, corner radius, safe area, `clickable` |
| State | `state`, `remember`, `derived`, `rx!`, `key(id, \|\| ..)`; state is freed with its component |
| Components | `#[component]` functions whose body is skipped when their parameters are equal |
| Async | `spawn`, `.task`, `.task_id`, `compute`, `sleep`, `StateSender` |
| Navigation | `navigation_stack(root).destination(..)`, `use_navigator::<Route>()` (push, pop, pop to root, set the path), `.navigation_title`, `.toolbar`, `.navigation_bar_hidden`; a Material or iOS bar and transition, the iOS edge swipe to go back. Covered screens keep their state |
| Presentation | `.sheet` with detents and drag to close, `.sheet_item`, `.full_screen_cover`, `.alert`, `.confirmation_dialog`, in the Material or Cupertino look |
| Back | Android's back button and gesture (Android 16 included) pop screens and close sheets and dialogs before leaving the app; Escape in the desktop preview |
| Input | Taps with the Material press ripple (buttons and `.clickable` views); drag and fling scrolling |
| Text | Typing with the platform keyboard (composition, autocorrect, the action key), a blinking caret, double tap and long press to select, selection handles, a magnifier, Cut / Copy / Paste / Select all, arrow keys and hardware-keyboard shortcuts, keyboard avoidance |
| Platforms | Android (tested on Samsung Galaxy A15 and Note20), iOS simulator (Rust host). The desktop window is a development preview |

Next in M3 ([docs/app-basics.md](docs/app-basics.md)): services, files, background I/O, HTTP and SQLite (M3b), then `list` (M3c); and the iOS host on an iPhone. [docs/progress.md](docs/progress.md) tracks every step.

## Architecture

| Crate | Role | State |
|---|---|---|
| `morpho-core` | Reactive runtime, views, control tree, layout, gestures. Compiles without Skia or any platform crate | Working |
| `morpho-macros` | `#[component]` | Working |
| `morpho-skia` | Skia painting and text layout | CPU raster |
| `morpho-android` | Thin Kotlin host plus JNI: surface, frames, touches, insets | Working |
| `morpho-desktop` | Development preview and test host for Windows and macOS (not a V1 target) | Preview |
| `morpho-ios` | iOS host in Rust (`objc2`): window, view controller, Metal layer, touches, lifecycle | Working on the simulator |
| `xtask` | `cargo xtask android/ios build/run/release` | Working |
| `morpho-ui`, `morpho-http`, `morpho-sqlite`, `morpho-cli` | Umbrella crate, networking, storage, CLI | Planned |

## Examples

| Command | Shows |
|---|---|
| `cargo xtask android run`<br>`cargo xtask ios run` | The MAUI-style counter sample on a phone or simulator: image, text, a counting button, scrolling |
| `cargo xtask android run --app clickable`<br>`cargo xtask ios run --app clickable` | `.clickable(..)` on settings rows and cards, with the Android press ripple |
| `cargo xtask android run --app todo`<br>`cargo xtask ios run --app todo` | A todo list kept in memory (a `Vec` in one `State`) in a lazy stack: a New task form (title, description, category chips), mark done, delete, filter, clear done, add 1,000 |
| `cargo xtask android run --app gallery`<br>`cargo xtask ios run --app gallery` | The gallery: every control Morpho has, one screen each in a navigation stack (text, buttons, `.clickable`, text fields, stacks, `flow` chips, an image, async work, a lazy strip of 1,000 tiles, sheets and dialogs, sheets that move, nested navigation). Each milestone adds its controls here. It is also the reference layout for a Morpho app ([docs/project-structure.md](docs/project-structure.md)). `cargo run -p gallery` opens it in the desktop preview |
| `cargo run -p morpho-desktop --example tasks` | A `.task` clock, `compute` on another thread, a thread reporting progress |
| `cargo run -p morpho-desktop --example lazy_list` | 10,000 rows in a lazy stack, built only while near the screen |
| `cargo run -p morpho-desktop --example flow` | Wrapping chips with `flow`, each keeping its selection with `key` |

The desktop examples (`cargo run -p counter`, `cargo run -p morpho-desktop --example ...`) open the development preview window: the quickest loop while writing views, not a release target.

## Try it on a phone

The sample app, laid out like the default .NET MAUI app page, is in [examples/counter](examples/counter/src/lib.rs). The same source runs on Android and iOS.

| Sample on an Android phone | Sample on the iOS simulator | M0 on the Android emulator |
|---|---|---|
| <img src="docs/demo/images/android-maui-style-sample.png" width="240" alt="The Morpho sample on a Samsung Galaxy Note20: a Home title, the Morpho gear logo, Hello, World!, Welcome to Morpho, and a purple Click me button"> | <img src="docs/demo/images/ios-maui-style-sample.png" width="240" alt="The Morpho sample on the iPhone 16 Pro simulator after three taps: Home title, gear logo, Hello, World!, Welcome to Morpho, and a purple Clicked 3 times button"> | <img src="docs/demo/images/android-m0-emulator.png" width="240" alt="Morpho M0 demo on the Android emulator"> |

The todo sample ([examples/todo](examples/todo/src/lib.rs)) runs from the same source on both phones. Both shots show the same steps: #1 marked done, one task added, #4 deleted.

| Todo on an Android phone | Todo on the iOS simulator |
|---|---|
| <img src="docs/demo/images/android-todo-sample.png" width="240" alt="The todo sample on a Samsung Galaxy A15: Todos title, 2 left of 4, Clear done, Add task and Add 1,000 buttons, All Active Done filters, Buy milk and Call the bank done with Undo, Water the plants and Pay the rent open with Done"> | <img src="docs/demo/images/ios-todo-sample.png" width="240" alt="The todo sample on the iPhone 16 Pro simulator in the same state: Todos title, 2 left of 4, Buy milk and Call the bank done with Undo, Water the plants and Pay the rent open with Done"> |

### The gallery

[examples/gallery](examples/gallery/src/lib.rs) shows every control Morpho has, one screen each. The home screen lists the sections; tapping one pushes its screen, and back (the bar's arrow, Android's back button, or the iOS edge swipe) pops it.

| Home | Chips in a flow | A sheet |
|---|---|---|
| <img src="docs/demo/images/android-gallery-home.png" width="240" alt="The gallery home screen on a Samsung Galaxy A15: a Gallery title and a list of sections, Text, Buttons, Text fields, Stacks, Chips in a flow, Image, Async, A lazy strip, Sheets and dialogs"> | <img src="docs/demo/images/android-gallery-chips.png" width="240" alt="The Chips in a flow screen: a back arrow and title in the bar, topic chips wrapped over several lines with three picked"> | <img src="docs/demo/images/android-gallery-sheet.png" width="240" alt="The Sheets and dialogs screen dimmed under a scrim, with a sheet at the bottom holding a star rating and Close and Done buttons"> |

### How an app is laid out

Every Morpho app follows the gallery's layout, described in [docs/project-structure.md](docs/project-structure.md):

```
src/
├── lib.rs          the root view (a navigation_stack) and the entry points
├── routes.rs       the screens the stack can push
├── theme.rs        shared colours
├── pages/          one file per screen
└── components/     reusable views, one file each
```

### Tappable views

[examples/clickable](examples/clickable/src/lib.rs) makes plain views tappable with `.clickable(..)`. A press ripples like on Android: the circle starts under the finger, grows to fill the view (clipped to its rounded corners) and fades after release. Inside a scroll it waits 100 ms, so starting a drag never flashes it. Buttons ripple too, in their label colour.

```rust
vstack((text(title).font_size(17.0), text(detail).color(MUTED)))
    .padding_insets(Insets::symmetric(20.0, 14.0))
    .fill_max_width()
    .clickable(move || open(title))

text("Dark card")
    .color(Color::WHITE)
    .padding(20.0)
    .background(DARK)
    .corner_radius(16.0)
    .clickable(move || open("Dark card"))
    .ripple_color(Color::WHITE)
```

The ripple and the tap area cover everything written before `.clickable`; modifiers written after it are outside.

| A held row on the iOS simulator |
|---|
| <img src="docs/demo/images/ios-clickable-ripple.png" width="240" alt="The clickable sample on the iPhone 16 Pro simulator: Light card, Dark card and a purple button at the top, then settings rows; the Bluetooth row is held and its ripple fills the row edge to edge in light grey"> |

### Desktop (after V1)

V1 targets Android and iOS only. The desktop window is a preview host for development. The sample runs there unchanged, laid out like the default .NET MAUI app page. The `flow` example shows wrapping chips:

| Sample | `flow` example |
|---|---|
| <img src="docs/demo/images/desktop-windows-sample.png" width="400" alt="The Morpho sample in a Windows desktop window: a Home title, the Morpho gear logo, Hello, World!, Welcome to Morpho, and a full-width purple Click me button"> | <img src="docs/demo/images/desktop-flow-sample.png" width="400" alt="The flow example: chips named Rust, Android, iOS, Desktop, Skia, Layout, State, Async and Keys wrapping over three lines, Rust selected, with Add and Remove buttons"> |

`run` builds the app, starts an emulator or simulator if none is running, installs the app and launches it. `build` only builds it. Both work from Windows, macOS or Linux (iOS needs a Mac).

**Android** (needs the Android SDK and NDK, a JDK 17+ (Android Studio's is enough), `cargo install cargo-ndk`, and `rustup target add x86_64-linux-android aarch64-linux-android`):

```bash
cargo xtask android run                  # connected device, or boots the first emulator
cargo xtask android run --avd Pixel_8    # a specific emulator
cargo xtask android run --debug          # attach LLDB before the first view is built
cargo xtask android build --abi arm64-v8a --abi x86_64
cargo xtask android release              # .aab through Gradle
```

A thin Kotlin host (`dev.morpho.MorphoActivity`, shipped inside the `morpho-android` crate) hands the surface, touches and lifecycle to Rust. `build` and `run` skip Gradle: cargo-ndk builds the library, kotlinc compiles the host once (downloaded and cached on first use) and the SDK tools package the APK. When only Rust changed, `run` pushes the new library and restarts the app without reinstalling (`--full` reinstalls).

Release builds and Android Studio use the app's Gradle project ([examples/counter/android](examples/counter/android)): `cargo xtask android release`, or open that folder in Android Studio and press Run.

**iOS** (needs Xcode and `rustup target add aarch64-apple-ios-sim x86_64-apple-ios`):

```bash
cargo xtask ios run                      # booted simulator, or the newest iPhone
cargo xtask ios run --device "iPhone 16 Pro"
cargo xtask ios run --release            # optimized build
cargo xtask ios run --debug              # attach LLDB before the app's first instruction
cargo xtask ios build --app counter
```

The host is Rust: `morpho-ios` defines the view controller and a `CAMetalLayer`-backed view with `objc2`. The only Swift is a two-class template (app and scene delegates, shipped in the crate) that calls `morpho_start(windowScene)`; apps can add SDKs there. No Xcode project: cargo builds the app as a static library, swiftc links it with the host, actool compiles the icon and launch screen, and the simulator app is ad-hoc signed. An app can bring its own `Info.plist` and `Assets.xcassets` in `examples/<app>/ios/`.

`run` then shows the app's output in the terminal until Ctrl-C, like `cargo run`: its `log` records, `println!` and panics. The app is a plain Rust crate, so existing crates work on the phone; crates that call Android APIs find the `JavaVM` and `Context` through `ndk-context`. See [docs/debugging.md](docs/debugging.md).

`cargo xtask help` lists every option.

## Roadmap

| Milestone | Goal | Status |
|---|---|---|
| **M0** Surfaces | A Skia surface and frame loop on Android and desktop | Done |
| **M1** Core | Reactive runtime, layout, basic controls, touch. The counter example runs on Android | Mostly done |
| **M1i** iOS surfaces | The same on the iOS simulator | Rust host runs on the simulator; iPhone next |
| **M2** Text | Text fields, selection, IME bridges, keyboard avoidance on Android and iOS | Done on Android phones; iOS checked on the simulator |
| **M2.5** Seam spike | Prove native controls can plug in without changing app code | Postponed |
| **M3** App basics | Lazy lists, navigation, sheets, async tasks, HTTP and SQLite | M3a done: navigation stacks, sheets with detents, alerts, back. HTTP and SQLite (M3b) next |
| **M4** Polish | Material and Cupertino styling, CLI, experimental release | Material press ripple done; rest planned |

Full details are in [docs/architecture.md](docs/architecture.md#17-milestones).

## Documentation

| Document | What it covers |
|---|---|
| [docs/guide.md](docs/guide.md) | **Start here.** Learning Morpho step by step, a reference of what is built, and how it works inside |
| [docs/progress.md](docs/progress.md) | Build progress, pull requests, what is next, known gaps |
| [docs/dsl.md](docs/dsl.md) | The public API: components, state, modifiers, layout, async |
| [docs/architecture.md](docs/architecture.md) | Crates, recomposition runtime, handlers, layout, rendering, threading |
| [docs/debugging.md](docs/debugging.md) | Logs, LLDB and using existing crates on Android and iOS |
| [docs/hosts.md](docs/hosts.md) | Android, iOS and desktop hosts: startup, surfaces, lifecycle, insets |
| [docs/text-ime.md](docs/text-ime.md) | Text editing, keyboards and IME on Android and iOS |
| [docs/controls.md](docs/controls.md) | The V1 control catalogue with Material and Cupertino looks |
| [docs/app-basics.md](docs/app-basics.md) | M3 design: navigation, sheets and dialogs, back, `list`, services, SQLite and HTTP |
| [docs/project-structure.md](docs/project-structure.md) | How a Morpho app's files are laid out: pages, components, routes, theme, assets |
| [docs/preview.md](docs/preview.md) | Live previews docked in VS Code |

## Contributing

Feedback on the API and the design is the most useful contribution right now: open an issue if something looks wrong. For code, keep one feature per branch with tests, open its pull request against `staging` (which goes to `main` later), and keep `morpho-core` free of Skia and platform crates. `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` must pass.

## License

The Morpho core is released under the [MIT License](LICENSE). Paid developer tools and support are planned separately (see [docs/dsl.md](docs/dsl.md) §18).
