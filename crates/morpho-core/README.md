# morpho-core

The core of Morpho: views and modifiers, the control tree, layout, gestures and scrolling, text fields, navigation and presentation, theming, animation and accessibility semantics. Each frame produces a display list, which a renderer such as [`morpho-skia`](https://crates.io/crates/morpho-skia) draws.

It is built on three smaller crates and re-exports them: [`morpho-runtime`](https://crates.io/crates/morpho-runtime) (state and recomposition), [`morpho-draw`](https://crates.io/crates/morpho-draw) (the display list) and [`morpho-edit`](https://crates.io/crates/morpho-edit) (the text editing model).

The crate contains no Skia or platform code. Its tests build views, lay them out and simulate touches without a window, so they run on any machine.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps depend on [`morpho-ui`](https://crates.io/crates/morpho-ui), which re-exports this crate. The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
