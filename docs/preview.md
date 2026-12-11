# Morpho previews in VS Code — design

Status: **Built in M4** (2026-12-11), from the draft of 2026-12-02 · Builds on the desktop host ([hosts.md](hosts.md) §9) and `#[preview]` ([dsl.md](dsl.md) §15).

Previews are docked inside VS Code, next to the code, like Android Studio's Compose previews and Xcode's canvas. The standalone `morpho preview` window remains for other editors and for CI.

## 0. What M4 built

**`#[preview]`** (`morpho-macros`, registry in `morpho_core::preview`):

- Each attribute on a function is one preview. Several attributes show the same component several ways:

  ```rust
  #[preview]
  #[preview(name = "Dark, large text", dark, font_scale = 1.5)]
  #[preview(device = "iphone-15")]
  fn todo_row_preview() -> impl View { todo_row(Todo::sample()) }
  ```

- **Options:**
  - `name`, and `component`: the panel's group. It defaults to the function's name without `_preview`.
  - `device`: one of `morpho_core::preview::DEVICES`, Android and iOS phones and tablets.
  - `width` and `height`: a size in logical pixels instead of a device.
  - `dark` or `light`, `look = "material" | "cupertino"`, `font_scale`.
  - What a preview leaves unset follows the panel's toolbar.
- **Registration:** previews register at link time (`inventory`), on the desktop only. On Android and iOS the function stays as written and nothing else is compiled.
- `morpho preview --serve` builds the app crate as one codegen unit, so that the linker keeps the registrations: they live in statics nothing names.

**The preview server** (`morpho-desktop`, `serve.rs`):

- **Starting it:** `morpho_desktop::run` serves the previews instead of opening a window when `MORPHO_PREVIEW=serve`. `morpho preview --serve` sets that.
- **Connection:** the server prints `MORPHO_PREVIEW_PORT <port> <token>` and listens on 127.0.0.1 only; the first message must carry the token. Messages are JSON lines over TCP, not WebSocket: the extension starts the process, so a plain socket is enough.
- **Sessions:** each open preview is a session on its own thread, with its own runtime, look and state. The extension can therefore show Material and Cupertino, light and dark, at once.
- **Frames:** QOI, in base64, sent only when something was drawn. Whole frames for now (§2 "Frames": changed regions come later).
- **Input:** `pointer` (down, move, up, cancel), `wheel`, `back`, and `set`, which changes the device, theme, look or text size live.
- **Panics:** a session that panics reports its message; the other sessions keep running.

**The VS Code extension** (`editors/vscode`, published as **Morpho**):

- **Docking by component.** Each component gets its own panel: an ordinary editor tab. VS Code then docks it: split, stacked, or moved to another window.
  - A panel shows every preview of its component side by side.
  - **Open All Components** spreads the panels over two groups beside the code.
- **Toolbar per panel:**
  - the device;
  - light, dark or both;
  - the device's look, Material, Cupertino, or both;
  - text size and zoom.
  - "Both" multiplies the frames, except what a preview fixes itself. The toolbar is remembered per component.
- **Interactive:**
  - click to tap, drag, scroll with the wheel, Escape for back;
  - animations play;
  - every frame is live, with no separate interactive mode.
- **Refresh on save:** the server restarts with the new build. The last frames stay, dimmed, until the new ones arrive. Build errors show in the panel and in the Morpho output.
- **Side bar:** components and their previews; a preview opens its source, and so does **↗** on a frame.
- **CodeLens** above each `#[preview]` function: **▶ Preview component** and **⧉ All components**.
- **Ctrl+Alt+P / ⌘⌥P** opens the active file's components.
- **Also, as XenoUI's extension has:**
  - **New Project…** (`morpho new`), and **New Page…** and **New Component…**, which write the file with its preview and add it to `mod.rs`;
  - **Select Device** (adb, and the iOS simulators on a Mac), with the choice in the status bar;
  - **Run on Selected Device**, and **…and Watch** (the `--watch` restart).
- **The app's lifecycle** (a later PR of M4):
  - start, debug, watch, stop, build, release, the desktop window and doctor, run as VS Code tasks with errors in Problems;
  - buttons in the status bar;
  - F5 through a `morpho` launch configuration: the desktop window under CodeLLDB with breakpoints, the phones with LLDB in a terminal.

**Compared with XenoUI's extension**, which renders the `[Preview]` components of the active C# file while typing:

| | XenoUI | Morpho |
|---|---|---|
| Layout | One preview pane for the active file | A docked panel per component, anywhere in the editor |
| Variants | One render per preview | Device, theme, look and text size per panel; light and dark, or Material and Cupertino, side by side |
| Interaction | Rendering | Live: taps, scroll, back, animations |
| Errors | — | A panicking preview reports its message without stopping the others; a failed build keeps the last frames |
| Templates, devices, run | Yes | Yes, plus run-and-watch |
| Refresh | While typing | On save: Rust must compile. That is a real gap, which the hot reload below would close |

**Still to come:**

- jump to source from a pixel (the inspector);
- changed-region frames;
- the simulated on-screen keyboard and text input from the panel;
- previews in other crates of the workspace (only the app crate is built as one codegen unit);
- publishing the extension to the Marketplace and Open VSX (CI packages a `.vsix`).

---

## 1. What the developer sees

```
┌──────────────── editor ────────────────┬──────────── Morpho Preview ────────────┐
│ ▶ Preview | ▶ Interactive              │ [Pixel 8 ▾] [Material|Cupertino|Both]  │
│ #[preview]                             │ [Light|Dark] [Font 100% ▾] [LTR|RTL]   │
│ fn todo_row_preview() -> impl View {   │ ┌──────────┐  ┌──────────┐             │
│     todo_row(Todo::sample())           │ │ Material │  │Cupertino │             │
│ }                                      │ │  light   │  │  light   │             │
│                                        │ └──────────┘  └──────────┘             │
│                                        │ ✔ built in 1.8 s                        │
└────────────────────────────────────────┴────────────────────────────────────────┘
```

- **CodeLens** above every `#[preview]` function: "▶ Preview" and "▶ Interactive".
- **Preview panel** docked beside the editor (`ViewColumn.Beside`), following the VS Code theme for its own chrome.
- **Grid mode:** every preview in the current file, in the chosen device, look (Material, Cupertino or both), light/dark, font scale and direction.
- **Interactive mode:** one preview, live. Mouse acts as touch; the keyboard and the OS input method type into text fields; a simulated on-screen keyboard shows the inset (hosts.md §9).
- **Refresh on save:** saving a file rebuilds and updates the panel. Build errors appear in the panel and in VS Code's Problems view.
- **Jump to source** (paid dev tools, §6): clicking an element in the panel opens the line of the component that created it.
- **Default:** "▶ Preview" opens interactive mode directly when the file has a single preview, and the grid when it has several.

## 2. How it works

VS Code cannot embed a native window, so the preview renders in a separate process and streams pixels into a webview.

```
VS Code                                          Preview process (Rust)
┌───────────────────────────┐                    ┌─────────────────────────────────────┐
│ Extension (TypeScript)    │  spawn / restart   │ morpho-cli: builds the preview      │
│  - CodeLens, commands     │ ─────────────────► │ binary (desktop host, headless)     │
│  - file watcher           │                    │                                     │
│ Webview panel             │  WebSocket         │ Preview server                      │
│  - <canvas> display       │ ◄── frames ─────── │  - runs #[preview] fns              │
│  - toolbar                │ ─── input ───────► │  - Skia raster/GPU, offscreen       │
│                           │ ─── control ─────► │  - device/theme/locale simulation   │
└───────────────────────────┘                    └─────────────────────────────────────┘
```

### Preview binary

- `morpho preview --serve` builds a **preview binary** from the app crate with the `preview` feature: the desktop host in headless mode (no window) plus a small server.
- `#[preview]` functions register themselves in a distributed list at link time (`linkme` / `inventory`), with their name, file and line. The binary needs no generated `main`.
- Build profile tuned for iteration: the app crate in debug, dependencies at `opt-level = 1`, Skia from prebuilt binaries, incremental compilation on.

### Server protocol

WebSocket on `127.0.0.1` with a random port and a random token passed to the extension at spawn; nothing listens on other interfaces. Messages:

| Direction | Message | Purpose |
|---|---|---|
| Extension → server | `list` | All previews with file, line and name |
| Extension → server | `render { preview, device, look, theme, font_scale, direction }` | One static frame (grid mode) |
| Extension → server | `open { preview, .. }` / `close` | Start or stop an interactive session |
| Extension → server | `pointer`, `key`, `ime`, `resize` | Input in interactive mode |
| Extension → server | `inspect { x, y }` | Which node is at a point, with its source location |
| Server → extension | `frame { id, rect, encoding, bytes }` | Full frame or a changed region |
| Server → extension | `source { file, line, column }` | Answer to `inspect` |
| Server → extension | `log`, `panic { message, location }` | Shown in the panel; a panic shows the red error screen in the preview |

### Frames

- **Grid mode:** each preview is rendered once per change and sent as PNG.
- **Interactive mode:** frames are sent only when something was drawn. Only the **changed region** is sent (the renderer already knows dirty nodes), encoded with QOI (fast lossless) and drawn into a `<canvas>` in the webview.
- Rendering at the device's logical size times the editor's pixel ratio (usually 2×) keeps a phone-sized frame around 1–2 MB uncompressed, and typing or tapping usually changes a small region. Target: 60 fps for small changes, at least 30 fps for full-screen scrolling.

### Source mapping

`#[component]` already records the call site of every component (architecture.md §4). In preview builds those locations are kept on each node, so `inspect` can answer "which component drew this pixel" and the extension opens that file and line.

## 3. Refresh cycle

1. A Rust file in the workspace is saved.
2. The extension asks `morpho-cli` to rebuild the preview binary (incremental `cargo build`).
3. On success, the old preview process is replaced; the panel keeps its selected preview, device and settings. App state inside the preview restarts from scratch.
4. On failure, the panel shows the compiler errors and keeps the last good frames, dimmed.

Typical target: under 3 seconds from save to new frames for a small change, dominated by incremental compilation.

**Hot reload later:** instead of restarting the process, changed functions can be patched into the running preview while keeping state. Dioxus's `subsecond` crate shows this is possible for Rust. This is planned as part of the paid developer tools (dsl.md §18).

## 4. The extension

- Name: **Morpho** in the VS Code Marketplace and Open VSX (for VSCodium and Cursor).
- Written in TypeScript; activates in workspaces whose `Cargo.toml` depends on `morpho-ui`.
- Finds `#[preview]` functions with a fast text scan for CodeLens; the server's `list` is the source of truth.
- Commands: *Morpho: Open Preview*, *Morpho: Interactive Preview*, *Morpho: Choose Device*, *Morpho: Restart Preview Server*.
- Settings: default device, default look, auto-refresh on save, frame rate cap.
- Works alongside rust-analyzer; it does not replace it.

## 5. Other editors

The server protocol is editor-neutral. `morpho preview` (standalone window) works everywhere today; RustRover / JetBrains and Zed panels can be built later on the same protocol.

## 6. Free and paid

| Feature | Proposed tier |
|---|---|
| Docked preview panel, grid mode, refresh on save, devices, light/dark, Material/Cupertino | **Free** (helps adoption) |
| Interactive mode | **Free** |
| Jump to source / element inspector | **Paid** (dev tools) |
| Hot reload with state kept | **Paid** (dev tools) |
| Multi-device matrix (many devices at once) and screenshot export | **Paid** (dev tools) |

## 7. Milestones

| When | What |
|---|---|
| M4 (built) | `#[preview]`, the preview server, the VS Code extension with a panel per component, variants, live input and refresh on save (§0) |
| Later | Changed-region streaming, the simulated keyboard, the inspector and jump to source, hot reload with state, other editors |

## 8. Decisions

Settled on 2026-12-02.

| Question | Decision |
|---|---|
| Free and paid split | **As in §6:** panel, grid, interactive mode, devices, themes and refresh on save are free; inspector / jump to source, hot reload and the multi-device matrix with screenshot export are paid dev tools |
| Default mode | **"▶ Preview" opens interactive mode directly when a file has only one preview;** with several, it opens the grid |
| Frame transport | **Changed regions encoded with QOI** (lossless, low latency, no encoder dependency). A video stream is not planned |
