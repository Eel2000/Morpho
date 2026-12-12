# morpho-io

Morpho's I/O thread: a single-threaded Tokio runtime that runs network and file work away from the UI thread. The results are awaited on the UI thread, where the app can update its state.

```rust
use morpho_io::{background, tokio};

// In a component's .task(..), or a future spawned on the UI thread:
let notes = background(async move { tokio::fs::read_to_string(path).await }).await;
```

- `background(future)` runs a `Send` future on the I/O thread and resumes on the UI thread with its output. Dropping the returned future aborts the work.
- `background_stream(stream)` delivers a stream's items one by one on the UI thread; `stream(|tx| async move { .. })` writes a stream as a function.

Only apps that use this crate include Tokio.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps use this crate through the default `io` feature of [`morpho-ui`](https://crates.io/crates/morpho-ui). The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
