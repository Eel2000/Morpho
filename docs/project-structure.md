# How a Morpho app is laid out

A Morpho app is one Rust crate. Its files follow one layout, so any screen or reusable piece is where you expect it. [examples/gallery](../examples/gallery) is the reference. In M4, `morpho new my_app` (from `morpho-cli`) generates this layout, depending on `morpho-ui` from crates.io, so an app no longer lives inside a clone of the Morpho repository.

```
my_app/
├── Cargo.toml
├── assets/                  files bundled into the app (images, fonts)
│   └── logo.png
└── src/
    ├── lib.rs               the root view and the Android / iOS entry points
    ├── main.rs              the desktop preview (`cargo run -p my_app`)
    ├── routes.rs            what the navigation stack can push
    ├── theme.rs             colours and sizes shared by every screen
    ├── pages/               one file per screen
    │   ├── mod.rs
    │   ├── home.rs
    │   └── settings.rs
    └── components/          reusable views, one file each
        ├── mod.rs
        ├── primary_button.rs
        └── section_row.rs
```

## The files

| File | Holds | Rules |
|---|---|---|
| `lib.rs` | The root view (usually a `navigation_stack`) and `morpho_android::main!` / `morpho_ios::main!` | Wiring only: it maps each route to its page and declares the modules. No screen code |
| `main.rs` | `morpho_desktop::run(root)` | Nothing else |
| `routes.rs` | The route enum (`#[derive(Clone, PartialEq)]`) and what belongs to a route: its title, its icon | One enum per navigation stack |
| `theme.rs` | `const` colours, spacings, corner radii | No views |
| `data/` | The services the app provides with `app(root).provide(..)` (a notes store, later a database or an HTTP client), one file each, and `data/mod.rs` re-exporting them | No views. Pages read them with `use_ctx::<T>()`. A service is a cheap `Clone` handle |
| `pages/<name>.rs` | One screen: a `#[component] pub fn <name>(..) -> impl View` named after the file | Its state, its bar (`.navigation_title`, `.toolbar`) and what it presents (`.sheet`, `.alert`). Helpers only this screen uses stay private in its file |
| `pages/mod.rs` | `mod <name>;` and `pub use <name>::<name>;` for each page | Nothing else |
| `components/<name>.rs` | A view used by **two or more** pages: a `pub fn <name>(..) -> impl View` (or a `#[component]` when it has state) | No navigation: a component takes values and callbacks (it may read display data, such as a route's title) and never pushes or pops, so any page can use it |
| `components/mod.rs` | `mod` and `pub use` for each component | Nothing else |
| `assets/` | Files loaded with `include_bytes!("../../assets/..")` | |

## When something moves

- A helper starts in the page that needs it. When a second page needs it, it moves to `components/`.
- A page that grows its own pieces can become a folder: `pages/settings/mod.rs` holds the page, and `pages/settings/<piece>.rs` the pieces only it uses.
- Data and services (a database, an HTTP client, models) live in `src/data/`, beside `pages/`. `lib.rs` provides them: `pub fn gallery() -> impl IntoRoot { app(gallery_app).provide(data::Notes::file()) }`, and `main!(gallery())` (docs/app-basics.md §7).

## Names

- Pages and components are functions in `snake_case`, named after their file: `pages/home.rs` → `pages::home()`.
- A page whose name is also a Morpho view (`text`, `image`) is still named after its file. Inside that file, call the Morpho view by its full path (`morpho_core::view::text(..)`).
- Rust keywords cannot name a module, so the async demo is `pages/tasks.rs`.
