# morpho-ui

Morpho is a framework for writing Android and iOS apps in Rust. The user interface is built from views returned by ordinary Rust functions; Morpho lays them out, draws them with Skia, and gives each control the look and behaviour of its platform: Material 3 on Android, Cupertino on iOS.

`morpho-ui` is the crate an app depends on. It re-exports Morpho's core, the platform hosts, and the optional crates behind features.

```toml
[dependencies]
morpho-ui = { version = "0.1.0-alpha.3", features = ["http", "sqlite"] }
```

```rust
use morpho_ui::prelude::*;

#[component]
pub fn counter() -> impl View {
    let count = state(0);

    vstack((
        text(rx!("Count: {count}")),
        button("Add", move || count.update(|n| *n += 1)),
    ))
    .spacing(12.0)
    .padding(16.0)
}

// The Android and iOS entry points.
morpho_ui::main!(counter);
```

On a computer, `morpho_ui::preview(counter)` opens the same view in a window. The [`morpho-cli`](https://crates.io/crates/morpho-cli) tool creates an app with this layout and runs it on a phone or the iOS simulator.

## Features

| Feature | Adds |
|---|---|
| `io` (default) | `background` and `background_stream`, which run work on the I/O thread ([`morpho-io`](https://crates.io/crates/morpho-io)) |
| `http` | An HTTP client, and images loaded from a URL ([`morpho-http`](https://crates.io/crates/morpho-http)) |
| `sqlite` | SQLite databases with migrations and live queries ([`morpho-sqlite`](https://crates.io/crates/morpho-sqlite)) |
| `chrono` | `Date` and `Time` convert to and from chrono's `NaiveDate` and `NaiveTime` |
| `permissions` | Runtime permissions ([`morpho-permissions`](https://crates.io/crates/morpho-permissions)) |
| `notifications` | Local notifications ([`morpho-notifications`](https://crates.io/crates/morpho-notifications)); enables `permissions` |
| `files` | The system's file and folder pickers ([`morpho-files`](https://crates.io/crates/morpho-files)) |

## Platforms

Android 8.0 (API level 26) and later, and the iOS simulator (iOS 15.0 and later). Builds for physical iPhones are not supported yet. The desktop window is a development tool. The minimum supported Rust version is 1.89.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
