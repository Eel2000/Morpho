# Contributing to Morpho

Thanks for your interest in Morpho. It is early, so every bug report, design comment and pull request shapes it.

## Ways to help

- **Try it and report what you find.** Run the gallery on your phone ([Getting started](docs/getting-started.md)) and [open an issue](https://github.com/Eel2000/Morpho/issues) for anything that looks, feels or behaves wrong. Say which device and OS version you used.
- **Comment on the design.** The design is described in [docs/](docs): the [API overview](docs/dsl.md), [navigation and app services](docs/app-basics.md) and the [architecture](docs/architecture.md). An issue that says "this API will hurt because…" is very valuable now, before 1.0.
- **Improve the docs.** Fix what is unclear, wrong or missing.
- **Write code.** Pick an open issue, or open one first for a larger change so we can agree on the approach.

## Building and testing

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

All four must pass before a pull request is merged; CI runs them too. Most of the framework lives in `morpho-core`, whose tests build and lay out views without a window, so you can work on it without a phone.

The code that is not Rust has its own linters, which CI also runs:

- **The VS Code extension's TypeScript** (`editors/vscode`): ESLint, with typescript-eslint's type-aware rules. Run `npm install`, then `npm run lint`.
- **The Android host's Kotlin** (`crates/morpho-android/android`, the Gradle scripts): [ktlint](https://pinterest.github.io/ktlint/) in its own style (`.editorconfig`). `ktlint -F` fixes most of what it reports.
- **The iOS host's Swift** (`crates/morpho-ios/ios`): [SwiftLint](https://github.com/realm/SwiftLint) (`.swiftlint.yml`), run with `swiftlint lint --strict`.

Changes that touch touch handling, text input, the hosts or anything visual should also be checked on a real device (`cargo xtask android run --app gallery` or `cargo xtask ios run --app gallery`). Say in the pull request what you checked and on which device.

## Branches and pull requests

- **One branch per phase.** Work is grouped in phases, each with its own branch made from `staging` (`phase/<name>`, such as `phase/docs`). Branch from the current phase branch and open your pull request against it.
- A phase branch is tried as a whole, on phones, before it goes further: it is merged into `staging` only with the maintainer's approval. `main` only receives `staging` at release points.
- Fixes and docs that belong to no phase go to the current phase's branch.
- **Publishing on crates.io:** a pre-release (`-alpha`, `-beta`, `-rc`) is tagged on `staging`, a release on `main`; never from a phase branch or a pull request ([docs/publishing.md](docs/publishing.md)).
- One feature or fix per pull request, with its tests.
- Describe what changed, why, and how you tested it. Screenshots help for anything visual.
- If you add or change a control, add it to the gallery ([examples/gallery](examples/gallery/src)) so it can be tried.
- Update the docs your change affects.

## Ground rules for the code

- **`morpho-core` stays free of Skia and platform crates.** Painting belongs in `morpho-skia`; platform code belongs in the host crates. CI checks this.
- **No new dependencies without discussion.** Size and build time matter on phones; open an issue first.
- **Public API changes are design changes.** Propose them in an issue or in the matching doc before coding.
- Follow the existing style: small modules, doc comments on public items, tests next to the code.

## App layout

Examples and apps follow one layout ([docs/project-structure.md](docs/project-structure.md)): `pages/` with one file per screen, `components/` with reusable views, plus `routes.rs` and `theme.rs`.

## License

Unless you explicitly state otherwise, any contribution you submit for inclusion in Morpho is dual-licensed under the [MIT License](LICENSE-MIT) and the [Apache License, Version 2.0](LICENSE-APACHE), as Morpho is, without any additional terms or conditions.
