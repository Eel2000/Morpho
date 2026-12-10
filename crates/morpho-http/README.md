# morpho-http

Morpho's HTTP client: reqwest on the I/O thread, with the platform's certificate checks, awaited on the UI thread; and `Http::image_loader()` for `image(Image::url(..))`.

Part of **Morpho**, a Rust UI framework for Android and iOS. Apps depend on [`morpho-ui`](https://crates.io/crates/morpho-ui), which re-exports this crate where apps need it. Early alpha. https://github.com/Eel2000/Morpho
