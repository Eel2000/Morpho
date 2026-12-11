# morpho-notifications

Local notifications for Morpho apps: shown now, or scheduled for later, on Android and iOS. Tapping one opens the app.

```rust
use std::time::Duration;
use morpho_notifications::Notification;

if morpho_notifications::request_permission().await.allowed() {
    Notification::new(1, "Tea is ready", "Your timer ended.")
        .after(Duration::from_secs(180))
        .schedule();
}
```

Part of **Morpho**, a Rust UI framework for Android and iOS. Apps depend on [`morpho-ui`](https://crates.io/crates/morpho-ui) with its `notifications` feature. Early alpha. https://github.com/Eel2000/Morpho
