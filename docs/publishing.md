# Publishing Morpho on crates.io

Apps depend on one crate, [`morpho-ui`](../crates/morpho-ui), which re-exports the others (docs/polish.md §9). Every crate of the workspace that is not `publish = false` is published, all with the workspace's version, in dependency order: `cargo publish --workspace` works the order out.

## Every pull request

CI's "crates package and build as published" job runs `cargo publish --workspace --dry-run`: each crate is packaged and built from its package alone, as crates.io will build it. A file a crate needs but does not package (a Kotlin source, a template) fails it there.

## The first release

crates.io cannot create a crate through trusted publishing, so the first release of each crate is published with an API token:

1. On crates.io (signed in with GitHub): Account Settings → API Tokens → New Token, with the scopes `publish-new` and `publish-update`, limited to the crate names `morpho-*`.
2. On GitHub: Settings → Secrets and variables → Actions → New repository secret, `CARGO_REGISTRY_TOKEN`, the token as its value.
3. Push the tag `v<version>` (here `v0.1.0-alpha.1`): the workflow checks that the tag matches the workspace's version and publishes. The first alpha was tagged on pull request #71's branch, before it reached `main`; every later tag must be on `main`, and the workflow refuses one that is not.
4. On crates.io, for each crate: Settings → Trusted Publishing → add GitHub, owner `Eel2000`, repository `Morpho`, workflow `publish.yml`, environment `crates-io`.
5. Delete the `CARGO_REGISTRY_TOKEN` secret and revoke the token.

## Later releases

Raise the version in the workspace's `Cargo.toml` (`[workspace.package]` and the versions in `[workspace.dependencies]`), merge into `main` (through `staging`), and push the tag `v<version>` on `main`'s commit. Without the secret, it asks crates.io for a short-lived token through GitHub's OIDC (trusted publishing).

A published version cannot be replaced or deleted; `cargo yank` only stops new projects from picking it.
