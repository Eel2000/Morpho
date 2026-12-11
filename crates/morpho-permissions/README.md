# morpho-permissions

Runtime permissions for Morpho apps on Android and iOS: camera, microphone, location, notifications, photos and contacts. Each permission is requested in the platform's own way, and the result is awaited on the UI thread.

```rust
use morpho_permissions::Permission;

let status = Permission::Camera.request().await;
if status.allowed() {
    // Open the camera.
}
```

`Permission::Camera.status()` reads the current state without asking. `morpho_permissions::open_settings()` opens the app's page in the system settings, where the user can change a permission they refused.

An app declares the permissions it uses in its `Cargo.toml`, each with the sentence iOS shows when it asks. The `morpho` tool writes them into the Android manifest and the iOS `Info.plist`:

```toml
[package.metadata.morpho.permissions]
camera = "Scan receipts with the camera."
location = "Show the shops near you."
```

Without the declaration, Android refuses the permission immediately, and iOS terminates the app when it asks.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps use this crate through the `permissions` feature of [`morpho-ui`](https://crates.io/crates/morpho-ui). The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
