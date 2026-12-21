# morpho-draw

The seam between Morpho and its renderer: the display list that a frame produces, and the values in it (colours, rectangles, text styles, images and bundled font families), with the `TextSystem` trait a renderer implements to measure text.

It has no dependencies. [`morpho-core`](https://crates.io/crates/morpho-core) fills the display list; [`morpho-skia`](https://crates.io/crates/morpho-skia) draws it, and depends on nothing else from Morpho.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps do not depend on this crate directly: they depend on [`morpho-ui`](https://crates.io/crates/morpho-ui), which re-exports it. The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
