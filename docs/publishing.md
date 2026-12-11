# Publishing Morpho on crates.io

**The rule (2026-12-10):** a **pre-release** (`0.2.0-alpha.1`, `-beta.1`, `-rc.1`) is tagged on **`staging`**; a **release** (`0.2.0`) is tagged on **`main`**. Nothing is published from a phase branch or a pull request. The publish workflow checks the tag's branch and refuses any other.

Apps depend on one crate, [`morpho-ui`](../crates/morpho-ui), which re-exports the others (docs/polish.md §9). Every crate of the workspace that is not `publish = false` is published, all with the workspace's version, in dependency order: `cargo publish --workspace` works the order out.

## Every pull request

CI's "crates package and build as published" job runs `cargo publish --workspace --dry-run`: each crate is packaged and built from its package alone, as crates.io will build it. A file a crate needs but does not package (a Kotlin source, a template) fails it there.

## The first release

crates.io cannot create a crate through trusted publishing, so the first release of each crate is published with an API token:

1. On crates.io (signed in with GitHub): Account Settings → API Tokens → New Token, with the scopes `publish-new` and `publish-update`, limited to the crate names `morpho-*`.
2. On GitHub: Settings → Secrets and variables → Actions → New repository secret, `CARGO_REGISTRY_TOKEN`, the token as its value.
3. Push the tag `v<version>` on the right branch (the rule above): the workflow checks that the tag matches the workspace's version and its branch, and publishes.
4. On crates.io, for each crate: Settings → Trusted Publishing → add GitHub, owner `Eel2000`, repository `Morpho`, workflow `publish.yml`, environment `crates-io`.
5. Delete the `CARGO_REGISTRY_TOKEN` secret and revoke the token.

## Later releases

Raise the version in the workspace's `Cargo.toml` (`[workspace.package]` and the versions in `[workspace.dependencies]`), then:

- **Pre-release:** once the phase branch is approved and in `staging`, create a GitHub release with the tag `v<version>` (say `v0.1.0-alpha.2`) targeting `staging`, marked as a pre-release.
- **Release:** once `staging` is in `main`, create a GitHub release with the tag `v<version>` (say `v0.1.0`) targeting `main`.

The workflow publishes one crate at a time, skips versions already on crates.io, and waits when crates.io limits new crates (five at once, then about one every ten minutes), so a run that stopped can be started again.

## The VS Code extension

`editors/vscode` is published by `.github/workflows/vscode-publish.yml`, on the same flow as the crates. The difference is VS Code's channels: an **odd minor** version (`0.1.x`, `0.3.x`) is a **pre-release**, an **even minor** (`0.2.x`) a **release**. Users choose a channel in VS Code; pre-releases reach only those who asked for them.

**Once, by the publisher (Eliezer BWANA):**

1. **Marketplace token.** Create a Personal Access Token at [dev.azure.com](https://dev.azure.com):
   - organisation: "All accessible organizations";
   - scope: **Marketplace › Manage**.

   Save it in GitHub under Settings › Secrets and variables › Actions as `VSCE_PAT`. The publisher in `editors/vscode/package.json` (`EliezerBwana`) must be the one the token belongs to.
2. **Open VSX (optional).** Open VSX is the catalogue of VSCodium and Cursor. Create a token on [open-vsx.org](https://open-vsx.org), and claim the `EliezerBwana` namespace there. Save the token as `OVSX_PAT`.
3. **Approval (optional).** In Settings › Environments, give the `vscode-marketplace` environment a required reviewer: nothing is uploaded until they approve the run.

Tokens stay in GitHub's secrets: nobody else, Claude included, needs them.

**Each version:**

1. **Bump the version** in `editors/vscode/package.json`, in a pull request that goes through the phase branch like any other.
2. **Pre-release:** once it is on `staging`, tag the merge commit `vscode-v0.1.0` (odd minor) and push the tag.
3. **Release:** once it is on `main`, tag `vscode-v0.2.0` (even minor).
4. **What the workflow does:**
   - It checks that the tag matches the version, and that a pre-release comes from `staging` and a release from `main`.
   - It builds, tests and packages, then publishes to the Marketplace, and to Open VSX when `OVSX_PAT` is set.
   - A version already published is skipped.
5. **Trying the package first:** run the workflow by hand (Actions › Publish the VS Code extension › Run workflow). With `dry_run`, the default, it only packages the `.vsix`, as an artifact to install with Extensions › … › Install from VSIX.

## History

- **`v0.1.0-alpha.1`** (2026-12-10), the only exception to the rule: tagged on pull request #71's branch before it reached `main`. crates.io stopped the run after five new crates (its limit on new crates): `morpho-macros`, `morpho-core`, `morpho-io`, `morpho-skia` and `morpho-sqlite` are published; the release stays as it is, for the record.
- **`v0.1.0-alpha.1+names`** (2026-12-10), the same exception, to take the remaining names: the same version, tagged on #71's branch, publishes `morpho-android`, `morpho-desktop`, `morpho-http`, `morpho-ios` and `morpho-ui` (the workflow skips the five already published). Build metadata after `+` lets a second tag name the same version; the workflow compares the version without it. Without the secret, it asks crates.io for a short-lived token through GitHub's OIDC (trusted publishing).

- **`v0.1.0-alpha.2`**, the first pre-release by the rule: a GitHub pre-release tagged on `staging`. It brings M3 (#74) with its iOS simulator check and fixes (#86): iOS switch and slider thumbs, menu shadows, one-line bar titles, `.shadow(..)` and `Text::line_limit(..)`.

A published version cannot be replaced or deleted; `cargo yank` only stops new projects from picking it.
