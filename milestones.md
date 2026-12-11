# Milestones

Where each milestone stands on 2026-12-11. The plan as designed is in [architecture.md §17](https://github.com/Eel2000/Morpho/blob/staging/docs/architecture.md#17-milestones), and the detail of each pull request in [docs/progress.md](docs/progress.md).

| Milestone | Goal | Status |
|---|---|---|
| **M0** Surfaces | The workspace, the Android and desktop hosts, a Skia surface and the frame loop | Done |
| **M1** Core | The reactive runtime, the control tree, the layout protocol, the first views, touch and gestures, the desktop preview | Done (#3 to #22, merged into `main`) |
| **M1i** iOS surfaces | The iOS host, written in Rust with `objc2` (#22), a Metal surface, touch | Done on the simulator (iPhone 16 Pro with iOS 18.2, iPhone 12 Pro with iOS 26.2). Not yet run on a physical iPhone, which needs signing |
| **M2** Text | The editor model, `text_field`, the Android IME bridge, caret and selection handles, the magnifier, the edit menu, keyboard navigation, keyboard avoidance | Done (#30 to #39) |
| **M2i** iOS text | The `UITextInput` bridge | Done on the simulator (#31, #32) |
| **M2.5** Native seam spike | Throwaway native `Button` and `TextField` handlers on Android | Postponed (M3 design, 2026-12-09) |
| **M3** App basics | M3a screens: layers, `navigation_stack`, sheets, dialogs, back (#41 to #44). M3b data: services, files, background work, HTTP, SQLite (#46 to #52). M3c: `list`, the todo sample in SQLite, live queries (#53, #59, #60). M3d: the remaining controls (#61 to #68). Fixes (#55 to #58, #73) | Done. `phase/m3` merged into `staging` by #74; checked on the Galaxy Note20 (#72, #75) and the iOS simulator (#86). Released as **0.1.0-alpha.2** on 2026-12-10 |
| **M4** Polish | M4a: theme, colour roles, fonts, icons (#76 to #79). M4b: animation, transitions, scroll effects (#80, #81, #83). M4c: button styles, elevation, switches on springs, text field styles, text areas, press feedback (#82, #84, #85, #87 to #89). M4e: publishing on crates.io (#71), the `morpho` tool (#93), `--watch` (#98). The VS Code extension: previews, run and debug, CodeLLDB, publishing (#99 to #103). Accessibility (#95), permissions and notifications (#97), overscroll (#108, #109), the dual licence (#94), the host splits (#110, #111), the code review and its follow-ups (#112 to #116) | Merged into `staging` by #104 on 2026-12-11. Checked on the Galaxy A15 (#106, #107) and the iOS simulator (#91). To be released as **0.1.0-alpha.3**: the tag is pushed by the maintainer |
| **M4**, not built | Date and time pickers; file and folder pickers; large navigation titles; SF Symbols; a `ButtonStyle` trait; size and memory budgets in CI | Open |
| **M5** Platform views | Native views placed by Morpho's layout under a translucent Skia surface; touch fall-through; a plugin API (Kotlin and Swift `MorphoPlugin`, typed `host_call`, `host_events`, lifecycle); permissions; `morpho-webview` as the first plugin. Five slices, M5a to M5e | Design accepted ([platform-views.md](https://github.com/Eel2000/Morpho/blob/staging/docs/platform-views.md), 2026-12-09; synchronisation §14 accepted and the plugin design revised on 2026-12-11, #96). Branch `phase/m5`; implementation not started |
| **M6** GPU rendering and the camera | Skia on OpenGL ES and Metal on a raster thread, then `morpho-camera`, with frames drawn as GPU textures and an analysis stream | Design to write (moved out of M5 on 2026-12-11) |
| Documentation | The public documentation rewritten for readers outside the project; internal documents moved here | `phase/docs`, pull requests #117 to #122, open |

## Releases

| Version | Date | Content |
|---|---|---|
| `0.1.0-alpha.1` | 2026-12-10 | The first publish of the ten crates, mostly to reserve their names (tags `v0.1.0-alpha.1` and `v0.1.0-alpha.1+names`) |
| `0.1.0-alpha.2` | 2026-12-10 | M1 to M3 and the fixes from the M3 check on the iOS simulator |
| `0.1.0-alpha.3` | Not tagged yet | M4; thirteen crates, with `morpho-permissions`, `morpho-notifications` and `morpho-cli` |

## Branches

Feature branches go into the phase branch (`phase/m4`, `phase/docs`, `phase/m5`), made from `staging`. A phase is tried on phones as a whole and merged into `staging` only with the maintainer's approval. Pre-releases are tagged on `staging`, releases on `main`, which receives `staging` at release points.
