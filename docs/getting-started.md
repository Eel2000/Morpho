# Getting started

This page takes you from a fresh clone to your own Morpho app running on a phone. It takes about ten minutes when the platform tools are already installed.

> Morpho is on crates.io as a pre-release: `morpho-ui = "0.1.0-alpha.2"` (and the nine crates under it). A crate outside this repository can depend on it and run the desktop preview. Phone builds still go through this repository's `cargo xtask`, so apps live here under `examples/` and depend on the crates by path. The `morpho` command line tool (`morpho new my_app`), which builds apps anywhere, comes with M4.

**Contents**

1. [Prerequisites](#1-prerequisites)
2. [Run the gallery on your computer](#2-run-the-gallery-on-your-computer)
3. [Run it on Android](#3-run-it-on-android)
4. [Run it on iOS](#4-run-it-on-ios)
5. [Create your own app](#5-create-your-own-app)
6. [The everyday loop](#6-the-everyday-loop)
7. [Troubleshooting](#7-troubleshooting)
8. [Where to go next](#8-where-to-go-next)

## 1. Prerequisites

| For | You need |
|---|---|
| Everything | [Rust](https://rustup.rs) (stable) and Git |
| Android | The Android SDK and NDK (Android Studio installs both), a JDK 17 or newer (Android Studio's own is enough), `cargo install cargo-ndk`, and `rustup target add aarch64-linux-android x86_64-linux-android` |
| iOS | A Mac with Xcode, and `rustup target add aarch64-apple-ios-sim x86_64-apple-ios` |

The desktop preview needs nothing beyond Rust. Android builds work from Windows, macOS or Linux; iOS builds need a Mac.

```bash
git clone https://github.com/Eel2000/Morpho.git
cd Morpho
```

## 2. Run the gallery on your computer

```bash
cargo run -p gallery
```

A window opens with the gallery: every control Morpho has, one screen each. Click a row to push its screen; press Escape or the bar's back arrow to go back. This window is a development preview: it is the fastest way to work on views, but V1 ships on Android and iOS only.

The first build compiles Skia and takes a few minutes. Later builds take seconds.

## 3. Run it on Android

Plug in a phone with USB debugging turned on (or start an emulator), then:

```bash
cargo xtask android run --app gallery
```

`run` builds the Rust library with cargo-ndk, packages an APK without Gradle, installs it and launches it. It then shows the app's logs in the terminal until Ctrl-C. When only Rust changed, the next `run` pushes the new library and restarts the app without reinstalling.

Useful options:

```bash
cargo xtask android run --app gallery --avd Pixel_8   # a specific emulator
cargo xtask android run --app gallery --full          # reinstall the whole APK
cargo xtask android release --app counter             # a release .aab through Gradle (needs the app's android/ project)
```

## 4. Run it on iOS

```bash
cargo xtask ios run --app gallery                          # the booted simulator, or the newest iPhone
cargo xtask ios run --app gallery --device "iPhone 16 Pro"
```

No Xcode project is involved: cargo builds a static library, `swiftc` links it with a small host, and the app is installed on the simulator.

## 5. Create your own app

Every Morpho app has the same shape. The gallery is the reference ([project-structure.md](project-structure.md)):

```
examples/my_app/
├── Cargo.toml
└── src/
    ├── lib.rs          the root view and the Android / iOS entry points
    ├── main.rs         the desktop preview
    ├── routes.rs       the screens the navigation stack can push
    ├── theme.rs        shared colours
    ├── pages/          one file per screen
    └── components/     reusable views, one file each
```

**Step 1: copy the counter sample**, the smallest complete app:

```bash
cp -r examples/counter examples/my_app
rm -rf examples/my_app/android/build
```

**Step 2: rename it.** In `examples/my_app/Cargo.toml`, set `name = "my_app"` and the binary's name to `my_app-desktop`. Add `"examples/my_app"` to `members` in the root `Cargo.toml`.

**Step 3: write your root view** in `src/lib.rs`:

```rust
use morpho_core::prelude::*;

#[component]
pub fn my_app() -> impl View {
    let count = state(0);

    vstack((
        text(rx!("Taps: {count}")).font_size(24.0),
        button("Tap", move || count.update(|c| *c += 1)),
    ))
    .spacing(12.0)
    .padding(16.0)
}

#[cfg(target_os = "android")]
morpho_android::main!(my_app);
#[cfg(target_os = "ios")]
morpho_ios::main!(my_app);
```

and point `src/main.rs` at it:

```rust
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() {
    morpho_desktop::run(my_app::my_app);
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}
```

**Step 4: run it** anywhere:

```bash
cargo run -p my_app                       # desktop preview
cargo xtask android run --app my_app      # Android
cargo xtask ios run --app my_app          # iOS
```

The Android package id is `dev.morpho.my_app`. To change the id, the name or the icon, edit the Gradle project in `examples/my_app/android` (used by `release`). For iOS, put your own `Info.plist` and `Assets.xcassets` in `examples/my_app/ios/`.

## 6. The everyday loop

1. Write views with the desktop preview open: `cargo run -p my_app`.
2. Check on a real phone often: touch, the keyboard and scrolling feel different there.
3. Keep tests next to the code: `cargo test -p my_app`. Views can be built and laid out in tests without a window (see the tests in `crates/morpho-core`).
4. Read the logs: `log::info!` and `println!` show in the terminal while `cargo xtask ... run` is attached. [debugging.md](debugging.md) covers LLDB.

## 7. Troubleshooting

| Problem | Fix |
|---|---|
| `cargo-ndk` not found | `cargo install cargo-ndk` |
| `ANDROID_HOME` or the NDK cannot be found | Install the NDK from Android Studio's SDK Manager and set `ANDROID_HOME` (or `ANDROID_SDK_ROOT`) to the SDK folder |
| `error[E0463]: can't find crate for core` | The target is missing: `rustup target add aarch64-linux-android` (or the iOS target) |
| No device found | Check `adb devices`; accept the USB debugging prompt on the phone and keep it unlocked |
| The app starts and closes at once | Run again and read the panic in the terminal, or `adb logcat` |
| A build after updating Morpho fails oddly | `cargo clean -p <your app>` and build again |

`cargo xtask help` lists every option. If you are stuck, [open an issue](https://github.com/Eel2000/Morpho/issues) with the command, the output and your platform.

## 8. Where to go next

- [The Morpho guide](guide.md): the tutorial, from a first view to lists, async work, text fields and custom layouts.
- [dsl.md](dsl.md): the full public API.
- [app-basics.md](app-basics.md): navigation, sheets, dialogs and back.
- The [gallery's source](../examples/gallery/src): a working example of every control.
