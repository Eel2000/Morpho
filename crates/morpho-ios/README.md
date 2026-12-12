# morpho-ios

Morpho's iOS host, written in Rust with `objc2`. It provides a UIKit view backed by a Metal layer, touches, the keyboard and text input (`UITextInput`), accessibility for VoiceOver, the app's lifecycle, and the main-queue hook that wakes Morpho's executor.

The app's Swift template, in `ios/`, only starts the host from its scene delegate, so apps can still add Swift code and SDKs. The `morpho` tool builds the app as a static library and links it with this template.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps do not depend on this crate directly: they depend on [`morpho-ui`](https://crates.io/crates/morpho-ui), which uses it. The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
