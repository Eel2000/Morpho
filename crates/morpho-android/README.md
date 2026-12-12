# morpho-android

Morpho's Android host. It has two parts:

- a small Kotlin activity (package `dev.morpho`, in `android/`), which owns the window surface, the keyboard connection, accessibility and the platform services;
- the Rust side, in this crate, which receives the surface, frames from the Choreographer, touches, insets, the keyboard and back events through JNI, and runs the app on the main thread.

The `morpho` tool compiles the Kotlin sources and packages them with the app's Rust library; apps do not need to change them. The host also fills in [`ndk-context`](https://crates.io/crates/ndk-context), so that crates that call Android APIs through JNI find the Java VM and the application context.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps do not depend on this crate directly: they depend on [`morpho-ui`](https://crates.io/crates/morpho-ui), which uses it. The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
