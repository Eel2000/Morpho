<p align="center">
  <img src="assets/logo-wordmark.svg" alt="Morpho" width="320">
</p>

# Morpho

**Build native-feeling mobile apps in Rust, with a UI that reads like SwiftUI and lays out like Jetpack Compose.**

Morpho is a mobile-first, cross-platform UI framework for Rust. You write your interface once as plain Rust functions. Morpho draws it on Android and iOS with Skia, using Material on Android and Cupertino on iOS.

> **Status: design phase.** There is no code yet. The design documents in [`docs/`](docs) are the plan the implementation will follow, and they are open for feedback.

```rust
#[component]
fn counter() -> impl View {
    let count = state(0);

    vstack((
        text(format!("Taps: {}", count.get())),
        button("Tap", move || count.inc()),
        (count.get() >= 10).then(|| text("Ten taps!")),
    ))
    .padding(16)
}
```

## Why Morpho

- **Declarative UI in plain Rust.** Components are ordinary functions. State, `if`, `match` and iterators work the way you already know.
- **Smart recomposition.** When state changes, only the components that read it run again. Components with equal parameters are skipped, and only changed properties reach the screen.
- **A familiar vocabulary.** SwiftUI names (`VStack`, `HStack`, `ZStack`, `Text`, `Button`) and chained modifiers (`.padding(16).background(..).corner_radius(12)`).
- **Predictable layout.** Constraints go down, sizes come up, and each child is measured once, as in Jetpack Compose.
- **Text and keyboard input done properly.** Text rendering, editing and IME support are the main focus of V1, including languages such as Japanese.
- **Right look on each platform.** Material on Android and Cupertino on iOS are chosen automatically.
- **Made to grow.** V1 renders everything with Skia. The design already leaves room for real native controls later, through MAUI-style handlers and property mappers, without changing app code.
- **Small and fast by design.** Size and memory budgets are part of the plan and are checked in CI.

## Planned architecture

| Crate | Role |
|---|---|
| `morpho-core` | Reactive runtime, control tree, layout, editing model. Compiles without Skia or any platform crate |
| `morpho-skia` | Skia painting, text layout, Material and Cupertino styles |
| `morpho-android` / `morpho-ios` | Platform hosts: lifecycle, surfaces, input, IME |
| `morpho-desktop` | Preview and test host for Windows and macOS |
| `morpho-ui` | The umbrella crate you depend on: `use morpho::prelude::*` |
| `morpho-http`, `morpho-sqlite` | Optional networking and local storage |
| `morpho-cli` | `morpho new / run / build / preview` |

## Try it on a phone

The sample app, laid out like the default .NET MAUI app page, is in [examples/counter](examples/counter/src/lib.rs). The same source runs on Android and in a desktop window (`cargo run -p counter`).

| Sample on an Android phone | Sample on the iOS simulator | M0 on the Android emulator |
|---|---|---|
| <img src="docs/demo/images/android-maui-style-sample.png" width="240" alt="The Morpho sample on a Samsung Galaxy Note20: a Home title, the Morpho gear logo, Hello, World!, Welcome to Morpho, and a purple Click me button"> | <img src="docs/demo/images/ios-maui-style-sample.png" width="240" alt="The Morpho sample on the iPhone 16 Pro simulator after three taps: Home title, gear logo, Hello, World!, Welcome to Morpho, and a purple Clicked 3 times button"> | <img src="docs/demo/images/android-m0-emulator.png" width="240" alt="Morpho M0 demo on the Android emulator"> |

### Desktop (planned, upcoming)

Desktop support is planned and has not shipped yet. Today the desktop window is a preview host for development. The sample runs there unchanged, laid out like the default .NET MAUI app page:

<img src="docs/demo/images/desktop-windows-sample.png" width="640" alt="The Morpho sample in a Windows desktop window: a Home title, the Morpho gear logo, Hello, World!, Welcome to Morpho, and a full-width purple Click me button">

`run` builds the app, starts an emulator or simulator if none is running, installs the app and launches it. `build` only builds it. Both work from Windows, macOS or Linux (iOS needs a Mac).

**Android** (needs the Android SDK and NDK, a JDK 17+ (Android Studio's is enough), `cargo install cargo-ndk`, and `rustup target add x86_64-linux-android aarch64-linux-android`):

```bash
cargo xtask android run                  # connected device, or boots the first emulator
cargo xtask android run --avd Pixel_8    # a specific emulator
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
cargo xtask ios build --app counter
```

A thin Swift host (a `UIView` and an app delegate, shipped inside the `morpho-ios` crate) hands the size, safe area, touches and lifecycle to Rust and shows the frames it draws. No Xcode project: cargo builds the app as a static library, swiftc links it with the host, actool compiles the icon and launch screen, and the simulator app is ad-hoc signed. An app can bring its own `Info.plist` and `Assets.xcassets` in `examples/<app>/ios/`.

`cargo xtask help` lists every option.

## Roadmap

| Milestone | Goal |
|---|---|
| **M0** Surfaces | A Skia surface and frame loop on Android and desktop |
| **M1** Core | Reactive runtime, layout, basic controls, touch. The counter example runs on Android |
| **M1i** iOS surfaces | The same on the iOS simulator |
| **M2** Text | Text fields, selection, IME bridges, keyboard avoidance on Android and iOS |
| **M2.5** Seam spike | Prove native controls can plug in without changing app code |
| **M3** App basics | Lazy lists, navigation, sheets, async tasks, HTTP and SQLite |
| **M4** Polish | Material and Cupertino styling, CLI, experimental release |

Full details are in [docs/architecture.md](docs/architecture.md#17-milestones).

## Design documents

| Document | What it covers |
|---|---|
| [docs/dsl.md](docs/dsl.md) | The public API: components, state, modifiers, layout, async |
| [docs/architecture.md](docs/architecture.md) | Crates, recomposition runtime, handlers, layout, rendering, threading |
| [docs/hosts.md](docs/hosts.md) | Android, iOS and desktop hosts: startup, surfaces, lifecycle, insets |
| [docs/text-ime.md](docs/text-ime.md) | Text editing, keyboards and IME on Android and iOS |
| [docs/controls.md](docs/controls.md) | The V1 control catalogue with Material and Cupertino looks |
| [docs/preview.md](docs/preview.md) | Live previews docked in VS Code |

## Contributing

Morpho is at the stage where feedback on the design matters most. If something in the API or architecture looks wrong, open an issue.

## License

The Morpho core is released under the [MIT License](LICENSE). Paid developer tools and support are planned separately (see [docs/dsl.md](docs/dsl.md) Â§18).
