# morpho-runtime

Morpho's reactive runtime. State lives in an arena on the UI thread; a scope records the state it reads and runs again when that state changes, at most once per frame. The crate also holds derived values, remembered values, and an executor for futures that belong to a component and stop with it.

It has no dependencies and knows nothing of views, layout or drawing. [`morpho-core`](https://crates.io/crates/morpho-core) builds components on it.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps do not depend on this crate directly: they depend on [`morpho-ui`](https://crates.io/crates/morpho-ui), which re-exports it. The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
