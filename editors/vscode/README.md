# Morpho for Visual Studio Code

This extension supports the development of [Morpho](https://github.com/Eel2000/Morpho) apps, a Rust UI framework for Android and iOS. It shows live previews of components beside the code, runs and debugs the app on a phone, an emulator or the iOS simulator, and creates apps, pages and components.

## Previews

Add `#[preview]` above a function that returns a view. Each attribute adds one preview of the component:

```rust
#[preview]
#[preview(name = "Dark, large text", dark, font_scale = 1.5)]
#[preview(device = "iphone-15")]
fn todo_row_preview() -> impl View {
    todo_row(Todo::sample())
}
```

The options are `name`, `component`, `device`, `width` and `height`, `dark` or `light`, `look` (`material` or `cupertino`) and `font_scale`.

**Opening a preview.** Click *Preview* above the function, or run **Morpho: Open Preview** (Ctrl+Alt+P, or Cmd+Alt+P on macOS). The component's panel opens beside the code and shows all of its previews side by side. **Morpho: Open All Components** opens one panel per component, spread over two editor groups.

**Panels.** Panels are ordinary editor tabs: they can be split, stacked or moved to another window. Each panel has a toolbar to choose the device (phones and tablets of both platforms), the theme (light, dark or both), the look (the device's own, Material, Cupertino or both), the text size and the zoom. Options set by a `#[preview(..)]` attribute stay fixed.

**Interaction.** Previews run the real app, drawn by Morpho's own renderer. Click to tap, drag or use the mouse wheel to scroll, and press Escape to go back. Animations play.

**Refreshing.** Saving a `.rs` file or `Cargo.toml` rebuilds the previews. Build errors are shown in the panel, over the last frames. A preview that panics shows its message, and the others keep running.

**Side bar.** The Morpho view in the side bar lists the components and their previews. Clicking a preview opens its source; the arrow on a frame does the same.

## Running the app

Choose a phone, an emulator or a simulator with **Morpho: Select Device**; the selected device is shown in the status bar, next to buttons to start, debug, watch and stop the app.

| Command | What it runs |
|---|---|
| **Morpho: Start on Device** | `morpho <platform> run`: builds, installs and starts the app, then shows its log |
| **Morpho: Debug on Device** | An unoptimised build that waits for the debugger, with breakpoints in the editor (see below) |
| **Morpho: Start on Device and Watch** | `run --watch`: restarts the app each time a file is saved |
| **Morpho: Stop** | Stops what the extension started |
| **Morpho: Build for Device** | `morpho <platform> build` |
| **Morpho: Release Build** | On Android, an unsigned `.aab` built with Gradle; on iOS, an optimised build for the simulator |
| **Morpho: Start in a Desktop Window** (and **...and Watch**) | `morpho preview`: the app in a desktop window |
| **Morpho: Doctor: Check the Tools** | `morpho doctor`: the tools each platform still needs |

Each command runs as a task in its own terminal, and compiler errors appear in the Problems view. The same tasks are available under **Terminal > Run Task > morpho**, and can be added to `tasks.json`:

```json
{ "type": "morpho", "action": "watch", "platform": "android" }
```

## Debugging

The extension debugs through [CodeLLDB](https://marketplace.visualstudio.com/items?itemName=vadimcn.vscode-lldb), which Visual Studio Code installs together with it. If CodeLLDB is missing later (uninstalled, or the extension installed offline from a `.vsix` file), the first debug session installs it. If that fails, debugging falls back to LLDB in the terminal.

Breakpoints, stepping, variables (with Rust types formatted) and the call stack work on three targets:

- **Android**, on a phone or an emulator: the NDK's `lldb-server` runs inside the app and is reached through adb;
- **the iOS simulator**: LLDB attaches directly to the app's process on the Mac;
- **the desktop window**, launched by CodeLLDB.

**Morpho: Debug on Device** builds the app without optimisations and starts it waiting for the debugger, so breakpoints in start-up code are hit too; Visual Studio Code then attaches. Stopping the debug session removes the app's `lldb-server`, and the next normal start no longer waits.

To debug with F5, add a Morpho configuration to `launch.json`, with `"target"` set to `desktop`, `android` or `ios`. **Morpho: Debug on Device in the Terminal** runs `run --debug` instead, with LLDB at a prompt in the terminal.

Debugging on a physical iPhone is not supported yet, because the `morpho` tool cannot install apps on one.

## Creating apps, pages and components

- **Morpho: New Project...** creates an app with `morpho new`.
- **Morpho: New Page...** and **Morpho: New Component...** create a page or a component with its preview, and add it to the `mod.rs` of its folder.

## Requirements

Rust, and Morpho's command line tool: `cargo install morpho-cli`. In the Morpho repository, the extension uses `cargo xtask` instead. Previews build the app's desktop binary, as `cargo run` does.

## Settings

| Setting | Default | Description |
|---|---|---|
| `morpho.command` | `auto` | The command that runs Morpho: `morpho`, `cargo xtask`, or another one |
| `morpho.preview.defaultDevice` | `pixel-8` | The device new panels start with |
| `morpho.preview.refreshOnSave` | `true` | Rebuild the previews when a `.rs` file or `Cargo.toml` is saved |
| `morpho.preview.scale` | `0` | Pixels per point for the frames; 0 uses the screen's scale |

How previews work: [Previews](https://github.com/Eel2000/Morpho/blob/main/docs/preview.md).
