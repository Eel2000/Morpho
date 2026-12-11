# Decisions

Decisions about the product, the design and the way of working, newest first. Each entry gives the reason and where the decision is recorded.

## 2026-12-11

- **Internal documents leave the public documentation.** The build log, the code review, the simulator check pages and the business section of the API design are kept on this orphan branch, `internal`, until a private repository holds them with the other private notes. Reason: the public documentation is for readers outside the project. The repository is public, so this branch is too.
- **Merged branches are deleted.** Each one's work is in `staging` or `main` through a merged pull request, and the pull request can restore the branch. Kept: `main`, `staging`, the active phases, the branches of open pull requests, and `refactor/m4-typed-errors` for its history. GitHub's "Automatically delete head branches" setting is to be turned on. The assistant's proxy cannot delete branches or change settings: the maintainer runs `delete-merged-branches.sh` and changes the setting.
- **The public documentation is rewritten** (#117 to #122, on `phase/docs`). Scope: the README, getting started, project structure, the guide, the API overview (`dsl.md`), the controls catalogue, debugging, the crate READMEs and the extension's README. No milestone codes, pull request numbers, status emojis or slogans; features dated by version; examples checked against the code. The design documents (architecture, hosts, text input, app basics, polish, platform views, previews, publishing) stay as they are for now.
- **`dsl.md` section 18 (business and packaging) leaves the public documentation.** It stays here, in [docs/dsl.md](docs/dsl.md).
- **#115 is squash-merged.** One of its commits had "Claude" as committer, after a failed amend. Squashing it into its base keeps that commit out of `phase/m4`, without a force-push; its branch is kept for history.
- **Linters for the code that is not Rust** (#116): ESLint 10 with typescript-eslint's type-aware rules for the extension; ktlint 2.0.0 in its own style (`ktlint_official`), whose trailing commas and 140 columns the Kotlin already followed, rather than `android_studio`, which removed the commas and broke lines awkwardly at 100 columns; SwiftLint 0.65.1 through its Docker image. ktlint is pinned with its SHA-256.
- **Typed errors** (#115): `ImageLoadError`, `PlatformError`, and SQLite's `Open` and `Migration` keep their cause in an `Arc`, because every later call returns the same error again and `rusqlite::Error` is not `Clone`.
- **`missing_docs` and `missing_debug_implementations` join the workspace lints** (#113, #114); CI's `-D warnings` holds them.
- **The MSRV is 1.89**, declared in every crate, with a CI job that checks it (#112).
- **The iOS and Android host modules are split by purpose** (#110, #111): frame, system, touch, text input, accessibility, lifecycle, logging.
- **The VS Code previewer and extension belong to M4**, not M6 (#99 to #103). The extension installs CodeLLDB as a dependency, and publishes through the `staging` and `main` flow with the `VSCE_PAT` and `OVSX_PAT` secrets, which the maintainer sets; tokens are never shared in the conversation.
- **M6 is GPU rendering and the camera**, moved out of M5; `morpho-webview` is M5's first plugin (#96).
- **Dual licence, MIT or Apache-2.0** (#94), like Rust's own crates; Apache-2.0 adds a patent grant.

## 2026-12-10

- **One branch per phase** (`phase/m3`, `phase/m4`, then `phase/m5` and `phase/docs`), made from `staging`. A phase goes to `staging` only with the maintainer's approval, after a check on phones (#69).
- **The crate an app depends on is `morpho-ui`**: `morpho` is taken on crates.io. It re-exports the core and the platform entry points.
- **Pre-releases are tagged on `staging`, releases on `main`**, never from a phase branch or a pull request ([publishing.md](https://github.com/Eel2000/Morpho/blob/staging/docs/publishing.md), #71).
- **M4 grows**: fonts, custom animations, file and folder pickers, `morpho new`, and publishing on crates.io join it (#69).

## 2026-12-09

- **The M3 design is accepted** with its eight recommendations: M2.5 postponed; `use_navigator` handles; Tokio in `morpho-io`; `rustls-platform-verifier`; swipe actions on both platforms; live queries right after M3c; date and time pickers in M4; covered screens kept built ([app-basics.md](https://github.com/Eel2000/Morpho/blob/staging/docs/app-basics.md)).
- **The platform views and camera design is accepted** (#50), with the decisions of its §13.

## 2026-12-02

- **The name is Morpho**, after the blue morpho butterfly; crates use the `morpho-` prefix.
- **The API takes SwiftUI's names and Jetpack Compose's layout and update model**; children are tuples; modifiers are chained and stored as one list per control.
- **V1 draws every control with Skia**; native controls may come later through handlers.
- **Licence and business model**: see section 18 of [docs/dsl.md](docs/dsl.md).
- **Control decisions** (the iOS checkbox, the default text field style, icons, `weight`, custom button styles): see section 13 of [docs/controls.md](docs/controls.md).

## Working with the assistant

- Commits and pull requests are authored as Eliezer BWANA, with no AI attribution. No force-push, and no amending of pushed commits: fixes come as new commits or merges.
- Merging a pull request into a phase branch, and a phase into `staging`, needs the maintainer's explicit approval for each one.
- The maintainer pushes tags; the assistant's proxy refuses them, and also refuses deleting branches and changing repository settings.
- One fix per pull request, stacked when they depend on each other.
