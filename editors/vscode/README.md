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

## Start, debug, watch, release

Choose a phone, an emulator or a simulator with **Morpho: Select Device** (the device in the status bar). Then:

| | Command | Status bar | What runs |
|---|---|---|---|
| Start | **Morpho: Start on Device** | ▶ | `morpho <platform> run`: builds, installs, launches, shows the log |
| Debug | **Morpho: Debug on Device** | 🐞 | An unoptimised build, waiting for VS Code's debugger: breakpoints in the editor (below) |
| Watch | **Morpho: Start on Device and Watch** | 👁 | `run --watch`: restarts the app on each save |
| Stop | **Morpho: Stop** | ■ | Stops what Morpho runs |
| Build | **Morpho: Build for Device** | | `<platform> build` |
| Release | **Morpho: Release Build** | | Android: an unsigned `.aab` through Gradle. iOS: a release build for the simulator |
| Desktop | **Start in a Desktop Window** (and **…Watch**) | | `morpho preview`: the app in a window |
| Doctor | **Morpho: Doctor** | | Which tools each platform still needs |

- Each runs as a VS Code task in its own terminal, and compiler errors go to the Problems view.
- They are also under **Terminal › Run Task › morpho**, and can go in `tasks.json`:

  ```json
  { "type": "morpho", "action": "watch", "platform": "android" }
  ```

**F5 and breakpoints, on the phone too.** Debugging goes through the [CodeLLDB](https://marketplace.visualstudio.com/items?itemName=vadimcn.vscode-lldb) extension.

- **Installed for you.** VS Code installs CodeLLDB together with Morpho; it is a dependency.
- **If it goes missing** (uninstalled since, or Morpho installed from a `.vsix` offline), the first debug session installs it, without asking.
- **If that fails** (no network, or CodeLLDB disabled), debugging falls back to LLDB in the terminal.

- **Breakpoints in the editor.** You can step, see variables (Rust's types formatted) and use the call stack, on all three targets:
  - **Android**, a phone or an emulator: the NDK's `lldb-server` runs inside the app, reached through adb.
  - **The iOS simulator:** a process on the Mac, which LLDB attaches to directly.
  - **The desktop window.**
- **How it starts.** **Morpho: Debug on Device** (🐞) builds without optimisations and starts the app *waiting* for the debugger, so breakpoints in startup code hit too. Then VS Code attaches.
- **Ending.** Stop the session to end it: the app's `lldb-server` is removed, and the next normal start no longer waits.
- **F5.** Add a Morpho configuration to `launch.json`, with `"target"` set to `desktop`, `android` or `ios`, and press F5.
- **LLDB in the terminal**, if you prefer it: **Morpho: Debug on Device in the Terminal** runs `run --debug`, with LLDB at a prompt.
- **Not yet: a real iPhone.** Morpho's CLI does not install on one yet.

## Also

- **Morpho: New Project…, New Page…, New Component…** create an app (`morpho new`), or a page or component with its preview, added to its folder's `mod.rs`.
- **Morpho: Select Device** lists phones and emulators (adb) and, on a Mac, the iOS simulators.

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
