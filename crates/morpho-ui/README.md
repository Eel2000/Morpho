# morpho-ui

**Morpho**, a Rust UI framework for Android and iOS: Compose- and SwiftUI-style views, drawn with Skia, Material on Android and Cupertino on iOS. This is the one crate an app depends on.

```toml
[dependencies]
morpho-ui = { version = "0.1.0-alpha.2", features = ["http", "sqlite"] }
```

```rust
use morpho_ui::prelude::*;

#[component]
pub fn counter() -> impl View {
    let count = state(0);
    vstack((
        text(rx!("Count: {}", count.get())),
        button("Add", move || count.update(|n| *n += 1)),
    ))
}

morpho_ui::main!(counter);
```

Features: `io` (default), `http`, `sqlite`. Early alpha: the API changes between releases. Guide and getting started: https://github.com/Eel2000/Morpho
