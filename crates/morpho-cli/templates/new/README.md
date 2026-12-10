# {title}

A [Morpho](https://github.com/Eel2000/Morpho) app: one Rust source for Android and iOS.

```bash
cargo run                 # the desktop preview
morpho android run        # a phone or an emulator
morpho ios run            # the iOS simulator (macOS)
morpho doctor             # what each platform still needs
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
