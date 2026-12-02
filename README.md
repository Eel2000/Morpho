# Morpho

A mobile-first, cross-platform UI framework for Rust.

Morpho renders with Skia on Android and iOS in V1, with a design that leaves room for native controls later through MAUI-style handlers. Apps are written in a SwiftUI-style DSL with Jetpack Compose's layout model and smart recomposition.

> **Status:** design phase. There is no code yet; the design documents below are the plan the implementation will follow.

## Design documents

| Document | Contents |
|---|---|
| [docs/dsl.md](docs/dsl.md) | The public API: components, state, modifiers, layout, async, business decisions |
| [docs/architecture.md](docs/architecture.md) | Crates, recomposition runtime, handlers, layout, rendering, threading, milestones |
| [docs/hosts.md](docs/hosts.md) | Android, iOS and desktop hosts: startup, surfaces, lifecycle, insets |
| [docs/text-ime.md](docs/text-ime.md) | Text editing, keyboards and IME on Android and iOS |
| [docs/controls.md](docs/controls.md) | The V1 control catalogue with Material and Cupertino looks |
| [docs/preview.md](docs/preview.md) | Previews docked in VS Code |

## License

The Morpho core is released under the [MIT License](LICENSE). Paid developer tools and support are planned separately (see [docs/dsl.md](docs/dsl.md) §18).
