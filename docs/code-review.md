# Code review, end of M4

Date: 2026-12-11 · Branch: `review/m4-code-review`, on `phase/m4` with #111 · Scope: the whole workspace, about 52,000 lines of Rust in 13 crates and 4 examples, plus the Kotlin and Swift hosts and the VS Code extension.

## Method

1. **The repository's rules** ([CONTRIBUTING.md](https://github.com/Eel2000/Morpho/blob/staging/CONTRIBUTING.md)): fmt, clippy with `-D warnings` and the tests pass; `morpho-core` stays free of Skia and platform crates; no new dependency without discussion; doc comments on public items; tests next to the code.
2. **The community's tools**, run in CI on the desktop, Android and iOS targets, because only CI builds the mobile code:
   - clippy's `pedantic` and `nursery` groups;
   - the restriction lints that matter for a library: `unwrap_used`, `expect_used`, `undocumented_unsafe_blocks`, `missing_safety_doc`, `mem_forget`;
   - rustc's `missing_docs`, `unreachable_pub`, `rust_2018_idioms` and `unsafe_op_in_unsafe_fn`;
   - rustdoc warnings;
   - `cargo machete` (unused dependencies) and `cargo audit` (RustSec);
   - `cargo hack` (each feature of `morpho-ui` alone);
   - a probe for the oldest Rust that builds the workspace.
3. **Reading the code** where mistakes cost the most:
   - every `unsafe` block (272 uses), JNI and Objective-C calls;
   - threads and channels (`morpho-io`, `morpho-sqlite`, the preview server);
   - TLS and timeouts (`morpho-http`);
   - the `unwrap` and `expect` calls outside tests;
   - the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/) (C-MUST-USE, C-DEBUG, C-SEND-SYNC, metadata).

## Verdict

The code is in good shape for an alpha:
- **Lints and docs:** clippy is clean at its default level, rustdoc has no warnings.
- **Dependencies:** no dependency is unused, and every feature builds on its own.
- **`unsafe`:** each block was justified except 24, which now are.
- **Panics:** the `unwrap` and `expect` calls in library code guard invariants checked on the line before; none is a panic waiting for user input.

What the review found and fixed is mostly hygiene a published crate owes its users, plus two real problems:
- **A vulnerability:** a dependency with three RustSec advisories;
- **A needlessly recent minimum Rust:** one call made Rust 1.97, released weeks ago, the minimum for every app.

## Fixed in this branch

| # | Finding | Severity | Fix |
|---|---|---|---|
| 1 | `serde_json` 1.0.154: RUSTSEC-2026-0649, -0650 (stack overflow on untrusted input), -0659. `serde` 1.0.229 yanked | **High** (the CLI and the preview server parse JSON) | `serde_json = "1.0.157"` in the three crates using it; `Cargo.lock` at serde_json 1.0.157 and serde 1.0.230 |
| 2 | `usize::isolate_lowest_one` (`morpho-core`, `tree/mod.rs`) made **Rust 1.97** the minimum for every app | **High** for adoption | `k & k.wrapping_neg()`, the same bit: the workspace builds with **1.89** (`rusqlite` and `zip` need it) |
| 3 | No `rust-version`: older toolchains failed with dependency errors instead of a clear message | Medium | `rust-version = "1.89"` for every crate; clippy reads it and suggests nothing newer |
| 4 | 24 `unsafe` blocks without a `// SAFETY:` comment, in `morpho-ios` (`view.rs`), `morpho-permissions` (iOS), and Android's `a11y`, `back`, `debug` and `platform` | Medium | Each block has its own justification |
| 5 | Android platform bridge: a `Context` whose class loader is null was dereferenced | Medium | Checked: an error instead of a crash |
| 6 | iOS logging: `mem::forget` on the pipe's write end leaked a descriptor | Low | Dropped after `dup2`: 1 and 2 keep the pipe open |
| 7 | `View` was not `#[must_use]`: `text("x").padding(8.0);` built nothing, silently (API Guidelines C-MUST-USE) | Medium | `#[must_use]` on the trait: such a line now warns. The workspace had none |
| 8 | `rust_2018_idioms`: hidden lifetimes (`RopeSlice`, `Device`, `Row`, `Arg`); `extern crate self` compiled outside tests | Low | Lifetimes named; `extern crate self` behind `#[cfg(test)]` |
| 9 | `package.homepage` repeated `repository` (cargo now warns) | Low | Removed |
| 10 | Plugin backends `pub` in private modules (`unreachable_pub`); missing docs and `Debug` on the plugins' public types | Low | `pub(crate)`; documented; `Debug` for `Arg`, `Pending`, `Answer` |
| 11 | A needless `String` clone in `Db::open` | Low | Removed |

**So that they stay fixed:**
- **`[workspace.lints]`:** every crate inherits `clippy::undocumented_unsafe_blocks`, `unsafe_op_in_unsafe_fn` and `rust_2018_idioms` through `[lints] workspace = true`, and CI's `-D warnings` holds them.
- **Two new CI jobs:**
  - **RustSec** (`cargo audit`): a dependency with a known vulnerability fails the build;
  - **MSRV** (`cargo check` on Rust 1.89).

## Recommendations, not done here

Ordered by value. Each is a separate pull request; some are design decisions for the maintainer.

1. **Two dependencies were added in M4 without the discussion CONTRIBUTING asks for:**
   - **`inventory`** in `morpho-core`, which registers `#[preview]`. It is desktop-only, small, and has no dependencies of its own. The alternative is an explicit list of previews generated by the CLI.
   - **`serde_json`** in `morpho-desktop`, for the preview server's messages. `morpho-http` and `morpho-cli` already depend on it. A hand-written JSON writer and reader for the few message shapes would remove it.

   Both should be approved or replaced. Neither reaches a phone build.
2. **Edition 2024** (stable since Rust 1.85, below the MSRV):
   - it brings `unsafe extern` blocks and `unsafe_op_in_unsafe_fn` by default, both already followed here, plus the new `impl Trait` capture rules;
   - `cargo fix --edition` does most of it.
3. **Public items without docs: 506**, 437 of them in `morpho-core`, mostly struct fields and enum variants. CONTRIBUTING asks for docs on public items. **Done in a follow-up:** every one documented, and `missing_docs = "warn"` joins the workspace lints.
4. **`Debug` on public types (API Guidelines C-DEBUG):** about 100 types have none, among them `App`, `Renderer`, `Http`, `Db`'s helpers and the `objc2` classes. Then `missing_debug_implementations` can join the workspace lints. **Done in a follow-up:** the 86 types the lint finds have `Debug`, and the lint joins the workspace lints.
5. **`#[must_use]` on view structs:** the trait-level attribute covers `-> impl View`. Concrete types returned by builders (`Text`, `Button`, `Modified<..>`) still need it, which is 122 places, best done with one attribute per type.
6. **JNI:** 81 `unwrap()` calls read the JNI function table (`(f.FindClass.unwrap())(..)`). They never fail, but a small `jni_call!` helper would say so once. A crate such as `jni` would replace them, at the cost of a dependency.
7. **Android drawing:** `host/frame.rs` views the window buffer (`MaybeUninit<u8>`) as `&mut [u8]` before Skia writes it. Skia only writes, so this works, but Rust's rules on uninitialised memory are not settled. Passing Skia a raw pointer would avoid the question.
8. **Typed errors:** a few APIs return `Result<_, String>` (the platform bridge, opening a database). An error enum per crate, implementing `std::error::Error`, lets apps react to the kind of failure. **Done in a follow-up:** `ImageLoadError`, `PlatformError`, and SQLite's `Open` and `Migration` keep their cause.
9. **docs.rs:**
   - the platform crates build their docs for Linux there, so `morpho-android` shows only its three re-exports;
   - documenting the Android and iOS APIs there needs `[package.metadata.docs.rs]` targets, and Skia does not build offline. The alternative is documenting the host API through `doc(cfg)` on stubs.
10. **Unmaintained:** `ttf-parser` (RUSTSEC-2026-0192, a warning, desktop only, through the window decorations). Watch for a successor in its dependents.
11. **The other languages:**
    - the VS Code extension has TypeScript's strict mode and tests, but no ESLint;
    - the Kotlin and Swift hosts have no linter (ktlint, SwiftLint).

    All three are cheap CI additions.

## Numbers

| | Before | After |
|---|---|---|
| Minimum Rust | 1.97 (undeclared) | 1.89 (declared, checked) |
| RustSec vulnerabilities | 3 | 0 |
| `unsafe` blocks without `SAFETY` | 24 | 0, enforced |
| Unused dependencies (machete) | 0 | 0 |
| rustdoc warnings | 0 | 0 |
| Public items without docs | about 500 | about 500 (recommendation 3) |
| clippy pedantic + nursery warnings (tests included) | about 3,000 | Not a target: many are style choices (`use_self`, `must_use_candidate`, `missing_const_for_fn`) the community does not enforce by default |
