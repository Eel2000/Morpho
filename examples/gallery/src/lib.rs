//! The Morpho gallery: every control Morpho has today, one screen each, in a
//! `navigation_stack`. The home screen lists the sections; each opens on its
//! own screen under a bar with a back button. Each milestone adds its
//! controls here, so one app on a phone checks them.
//!
//! `cargo xtask android run --app gallery`, `cargo xtask ios run --app gallery`,
//! or `cargo run -p gallery` for the desktop preview.
//!
//! Laid out the way a Morpho app is (docs/project-structure.md):
//! - `lib.rs`: the root view and the entry points;
//! - `routes.rs`: what the navigation stack can push;
//! - `theme.rs`: colours shared by every screen;
//! - `data/`: the services the app provides to its screens (and `Http`);
//! - `pages/`: one file per screen;
//! - `components/`: reusable views, one file each;
//! - `assets/`: files bundled into the app.

mod components;
mod data;
mod pages;
mod routes;
mod theme;

use morpho_core::prelude::*;
use morpho_core::view::IntoRoot;

pub use routes::Page;

/// The app with its services: what the platforms start.
pub fn gallery() -> impl IntoRoot {
    let http = morpho_http::Http::new();
    app(gallery_app)
        .provide(data::Notes::file())
        .provide(http.clone())
        .provide(http.image_loader())
        .provide(data::items::open())
}

/// The app: the home screen at the root of a navigation stack, and the
/// screen each route opens.
#[component]
pub fn gallery_app() -> impl View {
    navigation_stack(pages::home()).destination(|page: Page| match page {
        Page::Text => pages::text().any(),
        Page::Buttons => pages::buttons().any(),
        Page::Fields => pages::fields().any(),
        Page::Stacks => pages::stacks().any(),
        Page::Chips => pages::chips().any(),
        Page::Controls => pages::controls().any(),
        Page::Dates => pages::dates().any(),
        Page::Tabs => pages::tabs().any(),
        Page::Image => pages::image().any(),
        Page::Async => pages::tasks().any(),
        Page::Strip => pages::strip().any(),
        Page::Grid => pages::grid().any(),
        Page::Lists => pages::lists().any(),
        Page::Presented => pages::presented().any(),
        Page::Moving => pages::moving().any(),
        Page::Motion => pages::motion().any(),
        Page::Services => pages::services().any(),
        Page::Background => pages::background().any(),
        Page::Http => pages::http().any(),
        Page::Sqlite => pages::sqlite().any(),
        Page::Device => pages::device().any(),
        Page::Files => pages::files().any(),
        Page::Navigation(level) => pages::navigation(level).any(),
    })
}

// The Android and iOS entry points. Desktop uses src/main.rs.
#[cfg(target_os = "android")]
morpho_android::main!(gallery());
#[cfg(target_os = "ios")]
morpho_ios::main!(gallery());
