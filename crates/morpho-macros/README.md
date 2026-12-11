# morpho-macros

The procedural macros of Morpho:

- `#[component]` turns a function that returns a view into a component, which runs again when the state it read changes and is skipped when its parameters are unchanged;
- `#[preview]` registers a preview of a component for the Visual Studio Code extension and `morpho preview --serve`.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps use these macros through the prelude of [`morpho-ui`](https://crates.io/crates/morpho-ui). The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
