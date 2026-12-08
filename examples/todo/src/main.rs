//! Desktop preview of the todo sample: `cargo run -p todo`. On phones the
//! library is the app, so this binary is empty there.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() {
    morpho_desktop::run(todo::todo_app);
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}
