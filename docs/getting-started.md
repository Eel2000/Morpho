# Getting started

This guide installs the tools Morpho needs, creates an app with the `morpho` command line tool, and runs it in the desktop preview, on an Android phone or emulator, and on the iOS simulator. With the platform tools already installed, it takes about ten minutes, most of it spent on the first build.

**Contents**

1. [Requirements](#1-requirements)
2. [Installing the morpho tool](#2-installing-the-morpho-tool)
3. [Creating an app](#3-creating-an-app)
4. [Running in the desktop preview](#4-running-in-the-desktop-preview)
5. [Running on Android](#5-running-on-android)
6. [Running on the iOS simulator](#6-running-on-the-ios-simulator)
7. [Declaring permissions](#7-declaring-permissions)
8. [Release builds](#8-release-builds)
9. [Day-to-day work](#9-day-to-day-work)
10. [Troubleshooting](#10-troubleshooting)
11. [Working in the Morpho repository](#11-working-in-the-morpho-repository)

## 1. Requirements

| Platform | Requirements |
|---|---|
| All | [Rust](https://rustup.rs) 1.89 or later, installed with rustup |
| Android | The Android SDK and NDK, a JDK 17 or later, [`cargo-ndk`](https://github.com/bbqsrc/cargo-ndk), and the Rust targets `aarch64-linux-android` and `x86_64-linux-android` |
| iOS | A Mac with Xcode and its command line tools, and the Rust targets `aarch64-apple-ios-sim` and `x86_64-apple-ios` |

Android apps can be built on Windows, macOS and Linux. iOS apps can only be built on a Mac.

**Android.** The simplest way to get the SDK, the NDK and a JDK is to install [Android Studio](https://developer.android.com/studio), then the NDK from its SDK Manager (*SDK Tools*, *NDK (Side by side)*). Morpho uses NDK 27.2.12479018 when it is installed, and the newest installed NDK otherwise. It looks for the SDK in `ANDROID_HOME`, then `ANDROID_SDK_ROOT`, then Android Studio's default location; `ANDROID_NDK_HOME` selects a specific NDK. Android Studio's own JDK is found without configuration; any other JDK is used through `JAVA_HOME` or the `PATH`. Then install the Rust parts:

```bash
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-ndk
```

The Kotlin compiler, which builds Morpho's small Android host, is not needed in advance: the first Android build downloads a pinned version into `~/.morpho` and checks its SHA-256 checksum. A `kotlinc` on the `PATH`, or in `KOTLINC_HOME`, is used instead when present.

**iOS.** Install Xcode from the App Store, open it once to accept its licence, then add the simulator targets:

```bash
rustup target add aarch64-apple-ios-sim x86_64-apple-ios
```

**Linux.** The desktop preview needs the development packages for fontconfig, X11 and xkbcommon. On Debian and Ubuntu:

```bash
sudo apt-get install libfontconfig1-dev libx11-dev libxkbcommon-dev
```

## 2. Installing the morpho tool

```bash
cargo install morpho-cli
```

This installs the `morpho` command. Check what each platform still needs with:

```bash
morpho doctor
```

`doctor` lists every requirement from section 1 as found (`[ok]`) or missing (`[--]`), with what to install for each missing one. It changes nothing on the system. `morpho help` lists all commands and options.

## 3. Creating an app

```bash
morpho new my_app
cd my_app
```

The name must start with a lowercase letter and contain only lowercase letters, digits, `_` and `-`. `--path DIR` creates the app in another folder. The new app depends on `morpho-ui` from crates.io, at the version of the `morpho` tool that created it, and builds without changes:

| Path | Contents |
|---|---|
| `Cargo.toml` | The package, built both as a library (the app, for Android and iOS) and as the `my_app-desktop` binary (the desktop preview) |
| `src/lib.rs` | The root view, a navigation stack, and the Android and iOS entry points |
| `src/main.rs` | The desktop preview |
| `src/routes.rs` | The screens the navigation stack can open |
| `src/theme.rs` | Sizes shared by all screens |
| `src/pages/` | One file per screen: `home.rs` and `details.rs` |
| `src/components/` | Views shared by several screens: `card.rs` |
| `assets/` | Files bundled into the app, such as images and fonts |

The home screen shows a counter and five cards; tapping a card opens its details screen. [Project structure](project-structure.md) explains how to organise the app as it grows.

## 4. Running in the desktop preview

```bash
cargo run
```

A window opens with the app. The first build compiles Morpho and its dependencies and takes a few minutes; later builds take seconds. Click to tap, drag or use the mouse wheel to scroll, and press Escape to go back.

The preview is the fastest way to work on layout and logic, but it is a development tool: touch, the keyboard and scrolling behave differently on a phone, so check there regularly. `morpho preview --watch` rebuilds and restarts the app each time a source file is saved.

## 5. Running on Android

Connect a phone with USB debugging enabled (*Settings*, *About phone*, tap *Build number* seven times, then *Developer options*, *USB debugging*), or create an emulator in Android Studio's Device Manager. Then:

```bash
morpho android run
```

`run` builds the Rust library for the device's processor with `cargo-ndk`, packages it with Morpho's Android host into an APK, installs the APK and starts the app. It then shows the app's log in the terminal until you press Ctrl-C. When no device is connected, it starts an emulator. When only Rust code changed since the last run, it copies the new library to the device and restarts the app instead of reinstalling it.

| Option | Effect |
|---|---|
| `--serial ID` | Uses this device (as listed by `adb devices`) |
| `--avd NAME` | Starts this emulator when no device is connected |
| `--abi ABI` | Builds for this ABI (`arm64-v8a`, `armeabi-v7a`, `x86_64`, `x86`); repeatable |
| `--full` | Reinstalls the whole APK |
| `--watch` | Rebuilds and restarts the app each time a source file is saved |
| `--detach` | Returns once the app has started instead of showing its log |
| `--debug` | Builds without optimisations and attaches LLDB ([Debugging](debugging.md)) |

`morpho android build` only builds the APK, into `target/android/my_app`. The app's Android application ID is `dev.morpho.my_app`; section 8 explains how to change it.

## 6. Running on the iOS simulator

```bash
morpho ios run
```

`run` builds the Rust library as a static library, links it with Morpho's iOS host, installs the app on the simulator and starts it, then shows its output until it exits or you press Ctrl-C. It uses the simulator that is already running, or starts the newest iPhone simulator. No Xcode project is involved.

| Option | Effect |
|---|---|
| `--device NAME` | Uses this simulator, by name (`"iPhone 16 Pro"`) or UDID |
| `--release` | Builds with optimisations |
| `--watch` | Rebuilds, reinstalls and restarts the app each time a source file is saved |
| `--detach` | Returns once the app has started |
| `--debug` | Attaches LLDB before the app's first instruction ([Debugging](debugging.md)) |

The bundle identifier is `dev.morpho.my-app`. To use your own `Info.plist` or app icon, put an `Info.plist` or an `Assets.xcassets` folder in an `ios/` folder at the root of the app. Builds for physical iPhones are not supported yet.

## 7. Declaring permissions

An app that asks for runtime permissions (with `morpho-ui`'s `permissions` feature) declares them in `Cargo.toml`, each with the sentence iOS shows when it asks the user:

```toml
[package.metadata.morpho.permissions]
camera = "Scan receipts with the camera."
location = "Show the shops near you."

[package.metadata.morpho]
# Android permissions without a Morpho name, written as they are.
android-permissions = ["android.permission.VIBRATE"]
```

`morpho android run` and `morpho ios run` write these declarations into the Android manifest and the iOS `Info.plist`. An undeclared permission is denied immediately on Android, and makes iOS terminate the app when it is requested.

## 8. Release builds

**Android.** `morpho android release` builds an Android App Bundle (`.aab`) with Gradle. It needs a Gradle project in the app's `android/` folder, which `morpho new` does not create yet: copy `examples/counter/android` from the [Morpho repository](https://github.com/Eel2000/Morpho) into the app, then set the application ID (`applicationId` in `android/app/build.gradle.kts`), the app's name (`android:label` in its manifest) and its icon. When this project exists, `morpho android run` also uses its application ID and name. The bundle is unsigned: add a release `signingConfig` to the Gradle project to sign it. Android Studio can open and run the same project.

**iOS.** Release builds for physical devices and the App Store are not supported yet.

## 9. Day-to-day work

- Work on screens in the desktop preview with `morpho preview --watch`, or in Visual Studio Code with the [Morpho extension](../editors/vscode), which shows live previews of each component beside the code. Put `#[preview]` above a function that returns a view to add it to the previews; the generated `card.rs` contains an example.
- Run the app on a device regularly with `morpho android run --watch` or `morpho ios run --watch`. These restart the app from its first screen on each change.
- Keep the app's logic in plain functions and types, and test it with `cargo test`.
- `log::info!` and `println!` output appears in the terminal while `run` is attached to the app. [Debugging](debugging.md) explains how to use LLDB and how to read crashes.

## 10. Troubleshooting

| Problem | Solution |
|---|---|
| `Android SDK not found` | Install Android Studio, or set `ANDROID_HOME` to the SDK folder |
| `Android NDK not found` | Install the NDK from Android Studio's SDK Manager, or set `ANDROID_NDK_HOME` |
| `cargo-ndk` is not installed | `cargo install cargo-ndk` |
| `error[E0463]: can't find crate for core` | The Rust target is missing: add it with `rustup target add`, as in section 1 |
| No device is found | Run `adb devices`, accept the USB debugging prompt on the phone and keep it unlocked |
| The app starts and closes immediately | Read the panic message in the terminal; on Android, `adb logcat` shows earlier output |
| A build fails after updating Morpho | Run `cargo clean -p my_app` and build again |

If a problem remains, [open an issue](https://github.com/Eel2000/Morpho/issues) with the command you ran, its complete output and your operating system.

## 11. Working in the Morpho repository

The repository contains Morpho's sample apps under `examples/`. They depend on the crates by path, and the repository runs the `morpho` commands as `cargo xtask`:

```bash
git clone https://github.com/Eel2000/Morpho.git
cd Morpho
cargo run -p gallery                      # the desktop preview
cargo xtask android run --app gallery     # Android
cargo xtask ios run --app gallery         # the iOS simulator
```

`cargo xtask` accepts the same commands and options as `morpho`; `--app` selects the sample, and defaults to `counter`. The gallery shows every control, one screen each, and is organised the way [Project structure](project-structure.md) describes.

## Next steps

- The [guide](guide.md) builds an app step by step, from a first view to lists, navigation, asynchronous work and text input.
- The [API overview](dsl.md) and the [API reference](https://docs.rs/morpho-ui) describe every view, modifier and function.
- The [gallery's source code](../examples/gallery/src) shows a working example of every control.
