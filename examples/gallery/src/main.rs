//! Desktop preview of the gallery: `cargo run -p gallery`. On phones the
//! library is the app, so this binary is empty there.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() {
    morpho_desktop::run(gallery::gallery_app);
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}
