# morpho-permissions

Runtime permissions for Morpho apps: camera, microphone, location, notifications, photos and contacts, asked the platform's way on Android and iOS.

```rust
use morpho_permissions::{Permission, Status};

let status = Permission::Camera.request().await;
if status.allowed() { /* open the camera */ }
```

Declare what the app asks for in its `Cargo.toml`; `morpho` puts each one in the Android manifest and, with its explanation, in the iOS Info.plist:

```toml
[package.metadata.morpho.permissions]
camera = "Scan receipts with the camera."
location = "Show the shops near you."
```

Part of **Morpho**, a Rust UI framework for Android and iOS. Apps depend on [`morpho-ui`](https://crates.io/crates/morpho-ui) with its `permissions` feature. Early alpha. https://github.com/Eel2000/Morpho
