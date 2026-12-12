# morpho-desktop

A desktop window for Windows, macOS and Linux, used to preview Morpho apps while developing them. It also serves an app's `#[preview]` functions to the Visual Studio Code extension.

The window is a development tool: Morpho apps are built for Android and iOS. Apps open it with `morpho_ui::preview(..)` in their `main.rs`.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps do not depend on this crate directly: they depend on [`morpho-ui`](https://crates.io/crates/morpho-ui), which uses it. The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
