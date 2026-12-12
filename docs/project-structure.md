# Project structure

A Morpho app is a single Rust crate. Its files follow a fixed layout, so that every screen, shared view and service has an obvious place. `morpho new` creates this layout, and the [gallery](../examples/gallery) follows it at a larger scale.

```
my_app/
├── Cargo.toml
├── assets/                  files bundled into the app: images, fonts
│   └── logo.png
├── ios/                     optional: the app's own Info.plist and Assets.xcassets
├── android/                 optional: a Gradle project, needed for release builds
└── src/
    ├── lib.rs               the root view and the Android and iOS entry points
    ├── main.rs              the desktop preview
    ├── routes.rs            the screens the navigation stack can open
    ├── theme.rs             sizes and colours shared by all screens
    ├── data/                services: storage, network clients, models
    │   ├── mod.rs
    │   └── notes.rs
    ├── pages/               one file per screen
    │   ├── mod.rs
    │   ├── home.rs
    │   └── settings.rs
    └── components/          views shared by several screens, one file each
        ├── mod.rs
        ├── card.rs
        └── section_row.rs
```

## Files and their roles

| Path | Contents | Rules |
|---|---|---|
| `Cargo.toml` | The package, built as a `cdylib` (loaded by the Android app), an `rlib` (linked by the desktop preview) and a `-desktop` binary; the dependency on `morpho-ui` and its features; the [permissions](getting-started.md#7-declaring-permissions) the app declares | |
| `src/lib.rs` | The function that builds the app and provides its services, the root view (usually a `navigation_stack`), and `morpho_ui::main!` | Wiring only: it declares the modules and maps each route to its page. No screen code |
| `src/main.rs` | `morpho_ui::preview(..)`, behind `#[cfg(not(any(target_os = "android", target_os = "ios")))]` | Nothing else |
| `src/routes.rs` | The route enum, which derives at least `Clone` and `PartialEq`, and what belongs to a route, such as its title or icon | One enum per navigation stack |
| `src/theme.rs` | Constants for spacing, corner radii and any colours the platform theme does not provide | No views |
| `src/data/` | The services the app provides: a database, an HTTP client, a store, and their models. One file per service, re-exported by `data/mod.rs` | No views. A service is a cheap `Clone` handle, provided in `lib.rs` and read by pages with `use_ctx::<T>()` |
| `src/pages/<name>.rs` | One screen: `#[component] pub fn <name>(..) -> impl View`, named after its file | The screen's state, its bar (`.navigation_title`, `.toolbar`) and what it presents (`.sheet`, `.alert`). Helpers used only by this screen stay private in its file |
| `src/pages/mod.rs` | `mod <name>;` and `pub use <name>::<name>;` for each page | Nothing else |
| `src/components/<name>.rs` | A view used by two or more pages: `pub fn <name>(..) -> impl View`, or a `#[component]` when it has its own state | No navigation: a component receives values and callbacks, and never pushes or pops a screen itself, so that any page can use it |
| `src/components/mod.rs` | `mod` and `pub use` for each component | Nothing else |
| `assets/` | Files embedded in the app with `include_bytes!` | |
| `ios/` | An `Info.plist` and an `Assets.xcassets` folder that replace the defaults of Morpho's iOS host | |
| `android/` | A Gradle project, copied from `examples/counter/android`, which sets the application ID, name and icon and builds release bundles ([Release builds](getting-started.md#8-release-builds)) | |

## The entry points

`lib.rs` builds the app and declares the entry points. The services are provided once, around the root view, and every screen below it can read them:

```rust
mod components;
mod data;
mod pages;
mod routes;
mod theme;

use morpho_ui::prelude::*;
use morpho_ui::view::IntoRoot;

pub use routes::Route;

/// The app, with its services.
pub fn my_app() -> impl IntoRoot {
    app(my_app_root).provide(data::Notes::open())
}

/// The home screen at the root of a navigation stack, and the screen each
/// route opens.
#[component]
pub fn my_app_root() -> impl View {
    navigation_stack(pages::home()).destination(|route: Route| match route {
        Route::Settings => pages::settings().any(),
    })
}

morpho_ui::main!(my_app());
```

`main.rs` opens the same app in the desktop preview. On Android and iOS the library is the app, so the binary is empty there:

```rust
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() {
    morpho_ui::preview(my_app::my_app());
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}
```

## As the app grows

- A helper starts in the page that needs it. When a second page needs it, it moves to `components/`.
- A page that grows its own parts can become a folder: `pages/settings/mod.rs` holds the page, and `pages/settings/<part>.rs` the parts only it uses.
- Code that talks to a database, a server or the file system belongs in `data/`, not in pages. Pages read services with `use_ctx::<T>()` and keep only the state of the screen itself.

## Names

- Pages and components are `snake_case` functions named after their file: `pages/home.rs` defines `pages::home()`.
- A page whose name is also the name of a Morpho view, such as `text` or `image`, is still named after its file. Inside that file, call the Morpho view by its full path: `morpho_ui::view::text(..)`.
- A Rust keyword cannot name a module. Choose a close name instead: the gallery's screen about asynchronous tasks is `pages/tasks.rs`, not `pages/async.rs`.
