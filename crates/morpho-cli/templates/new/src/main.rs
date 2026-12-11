//! The desktop preview: `cargo run`. On phones the library is the app.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() {
    morpho_ui::preview({crate}::{crate}());
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}
