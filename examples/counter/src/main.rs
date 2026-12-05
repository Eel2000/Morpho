//! Desktop preview of the counter: `cargo run -p counter`. On phones the
//! library is the app, so this binary is empty there.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() {
    morpho_desktop::run(counter::counter);
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}
