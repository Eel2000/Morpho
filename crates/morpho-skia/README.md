# morpho-skia

Morpho's renderer. It draws the display lists of [`morpho-draw`](https://crates.io/crates/morpho-draw), its only dependency from Morpho, with [Skia](https://skia.org), through the `skia-safe` crate, and lays out text with Skia's paragraph module: shaping, line breaking, font fallback and bundled font families. Images are decoded once and cached within a memory budget.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps do not depend on this crate directly: they depend on [`morpho-ui`](https://crates.io/crates/morpho-ui), which uses it. The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
