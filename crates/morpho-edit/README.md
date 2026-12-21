# morpho-edit

Morpho's text editing model: a rope with a selection, IME composition (Chinese, Japanese, Korean), movement by grapheme, word and line, undo and redo, and input filters. Every change is a command, and positions carry their unit (character, byte or UTF-16) in their type.

It has no window, font or view, so sessions recorded from real keyboards are replayed against it in unit tests. [`morpho-core`](https://crates.io/crates/morpho-core)'s text fields and the platform keyboard bridges are built on it.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps do not depend on this crate directly: they depend on [`morpho-ui`](https://crates.io/crates/morpho-ui), which re-exports it. The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
