# Morpho for Visual Studio Code

Live previews of [Morpho](https://github.com/Eel2000/Morpho) components, next to the code.

## Previews, docked by component

Put `#[preview]` above a function that returns a view:

```rust
#[preview]
#[preview(name = "Dark, large text", dark, font_scale = 1.5)]
#[preview(device = "iphone-15")]
fn todo_row_preview() -> impl View {
    todo_row(Todo::sample())
}
```

- **One panel per component.** **▶ Preview** above the function, or **Morpho: Open Preview** (Ctrl+Alt+P, ⌘⌥P on a Mac), opens the component's panel beside the code, with every preview of it side by side.
- **Docking.** Panels are ordinary editor tabs: split them, stack them, or drag one to another window. **Morpho: Open All Components** opens every component, each in its own panel, spread over two groups.
- **Toolbar.** Each panel has its own toolbar:
  - the device: phones and tablets of both platforms;
  - the theme: light, dark or both;
  - the look: the device's own, Material, Cupertino, or both;
  - the text size and the zoom.
  - What a `#[preview(..)]` sets itself stays fixed.
- **Live.** Previews are the real app, drawn by Morpho's own renderer:
  - click to tap, drag to scroll, and use the mouse wheel;
  - press Escape for back;
  - animations play.
- **Refresh on save.** Saving rebuilds the previews. Build errors show in the panel, with the last frames dimmed. A preview that panics shows its message; the others keep running.
- **Side bar.** The Morpho side bar lists components and their previews. Click a preview to jump to its source; **↗** on a frame does the same.

## Also

- **Morpho: New Project…, New Page…, New Component…** create an app (`morpho new`), or a page or component with its preview, added to its folder's `mod.rs`.
- **Morpho: Select Device** lists phones and emulators (adb) and, on a Mac, the iOS simulators.
- **Run on Selected Device** runs the app; **Run on Selected Device and Watch** restarts it on each save.

## Requirements

Rust, and Morpho's command line tool: `cargo install morpho-cli`. Inside the Morpho repository the extension uses `cargo xtask` instead. Previews build the app's desktop binary, as `cargo run` does.

## Settings

| Setting | Default | |
|---|---|---|
| `morpho.command` | `auto` | `morpho`, `cargo xtask`, or another command |
| `morpho.preview.defaultDevice` | `pixel-8` | The device panels start with |
| `morpho.preview.refreshOnSave` | `true` | Rebuild when a `.rs` or `Cargo.toml` is saved |
| `morpho.preview.scale` | `0` | Pixels per point for frames (0: the screen's) |

How it works: [docs/preview.md](https://github.com/Eel2000/Morpho/blob/main/docs/preview.md).
