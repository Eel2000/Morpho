# {title}

A [Morpho](https://github.com/Eel2000/Morpho) app: one Rust source for Android and iOS.

```bash
cargo run                 # the desktop preview
morpho android run        # a phone or an emulator
morpho ios run            # the iOS simulator (macOS)
morpho doctor             # what each platform still needs
```

Add `--watch` to `morpho preview`, `morpho android run` or `morpho ios run` to rebuild and restart the app each time you save. It is a hot restart: the app starts again from its first screen.

Permissions the app asks for (with `morpho-ui`'s `permissions` feature) are declared in `Cargo.toml`, with the sentence iOS shows:

```toml
[package.metadata.morpho.permissions]
camera = "Scan receipts with the camera."
```

## Layout

| Path | Holds |
|---|---|
| `src/lib.rs` | The root view (a navigation stack) and the Android and iOS entry points |
| `src/main.rs` | The desktop preview |
| `src/routes.rs` | The screens the navigation stack can push |
| `src/theme.rs` | Sizes shared by every screen |
| `src/pages/` | One file per screen |
| `src/components/` | Views used by two or more screens, one file each |
| `assets/` | Files bundled into the app |

How Morpho apps are laid out: [project-structure.md](https://github.com/Eel2000/Morpho/blob/main/docs/project-structure.md). The guide: [guide.md](https://github.com/Eel2000/Morpho/blob/main/docs/guide.md).
