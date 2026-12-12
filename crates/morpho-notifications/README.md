# morpho-notifications

Local notifications for Morpho apps on Android and iOS: shown immediately or scheduled for later. Tapping a notification opens the app.

```rust
use std::time::Duration;
use morpho_notifications::Notification;

if morpho_notifications::request_permission().await.allowed() {
    Notification::new(1, "Tea is ready", "Your timer has ended.")
        .after(Duration::from_secs(180))
        .schedule();
}
```

A notification is identified by its number: scheduling another one with the same number replaces it, and `cancel(id)` removes it. Scheduled notifications are kept by the system while the app is closed; Android may deliver them a few minutes late to save battery. On iOS, a notification is also shown while the app is open.

On Android 13 and later, and on iOS, nothing is shown until the user allows notifications, which `request_permission()` asks. When an app depends on this crate, the `morpho` tool adds the Android permission, and the receiver that shows scheduled notifications, to the manifest. Call these functions on the UI thread; the desktop preview only logs the notifications.

## About Morpho

Morpho is a Rust UI framework for Android and iOS. Apps use this crate through the `notifications` feature of [`morpho-ui`](https://crates.io/crates/morpho-ui). The [repository](https://github.com/Eel2000/Morpho) contains the [getting started guide](https://github.com/Eel2000/Morpho/blob/main/docs/getting-started.md), the [guide](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md) and sample apps.

Morpho is in early development and published as pre-releases: the API can change from one version to the next.

Licensed under either of the [MIT License](https://github.com/Eel2000/Morpho/blob/main/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/Eel2000/Morpho/blob/main/LICENSE-APACHE), at your option.
