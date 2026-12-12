# morpho-http

Morpho's HTTP client. Requests are sent with [reqwest](https://crates.io/crates/reqwest) and rustls on Morpho's I/O thread, with certificates checked by the platform's verifier (Android's trust manager, Apple's Security framework). Responses are awaited and decoded on the UI thread, so the decoded type does not need to be `Send`.

```rust
use morpho_ui::http::Http;

// Provided once: app(root).provide(Http::new()), then in a component:
let http = use_ctx::<Http>();
let repo: Repo = http
    .get("https://api.github.com/repos/rust-lang/rust")
    .header("User-Agent", "my-app")
    .send()
    .await?
    .error_for_status()?
    .json()
    .await?;
```

`Http::image_loader()`, provided as a service, lets `image(Image::url(..))` load images from the network.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps use this crate through the `http` feature of [`morpho-ui`](https://crates.io/crates/morpho-ui). The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
