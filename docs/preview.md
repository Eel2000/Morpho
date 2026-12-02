# Morpho previews in VS Code — design

Status: **Draft for review** · Date: 2026-12-02 · Builds on the desktop host ([hosts.md](hosts.md) §9) and `#[preview]` ([dsl.md](dsl.md) §15).

Previews are docked inside VS Code, next to the code, like Android Studio's Compose previews and Xcode's canvas. The standalone `morpho preview` window remains for other editors and for CI.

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
| M1 | Standalone `morpho preview` window (already planned) and `#[preview]` registration |
| M2 | Preview server, VS Code extension with grid mode and refresh on save |
| M3 | Interactive mode with changed-region streaming and the simulated keyboard |
| Post-V1 | Inspector and jump to source, hot reload, other editors |

## 8. Decisions

Settled on 2026-12-02.

| Question | Decision |
|---|---|
| Free and paid split | **As in §6:** panel, grid, interactive mode, devices, themes and refresh on save are free; inspector / jump to source, hot reload and the multi-device matrix with screenshot export are paid dev tools |
| Default mode | **"▶ Preview" opens interactive mode directly when a file has only one preview;** with several, it opens the grid |
| Frame transport | **Changed regions encoded with QOI** (lossless, low latency, no encoder dependency). A video stream is not planned |
