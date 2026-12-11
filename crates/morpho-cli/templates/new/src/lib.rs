//! {title}: the root view and the Android and iOS entry points.
//!
//! - `routes.rs`: what the navigation stack can push;
//! - `theme.rs`: sizes shared by every screen;
//! - `pages/`: one file per screen;
//! - `components/`: views used by two or more screens.

mod components;
mod pages;
mod routes;
mod theme;

use morpho_ui::prelude::*;
use morpho_ui::view::IntoRoot;

pub use routes::Route;

/// The app the platforms start. Services go here: `app({crate}_app).provide(..)`.
pub fn {crate}() -> impl IntoRoot {
    app({crate}_app)
}

/// The home screen at the root of a navigation stack, and the screen each
/// route opens.
#[component]
pub fn {crate}_app() -> impl View {
    navigation_stack(pages::home()).destination(|route: Route| match route {
        Route::Details(n) => pages::details(n).any(),
    })
}

// The Android and iOS entry points. Desktop uses src/main.rs.
morpho_ui::main!({crate}());
