# Morpho hosts — V1 design

Status: **Draft for review** · Date: 2026-12-02 · Expands §15 of [architecture.md](architecture.md). Text input details (IME commands, UTF-16 offsets) are in [text-ime.md](text-ime.md); this document only defines where the IME bridge plugs in.

A **host** is the only part of Morpho that talks to an operating system. It starts the app, owns the window and GPU surface, drives frames, and turns OS callbacks into platform-neutral events. Everything above it (core, Skia backend, app code) is identical on every platform.

V1 has three hosts:

| Host | Crate | Purpose |
|---|---|---|
| Android | `morpho-android` | Shipping target, developed on Mac or Windows |
| iOS | `morpho-ios` | Shipping target, developed on the Mac (requires Xcode) |
| Desktop | `morpho-desktop` | Previews and device simulation on Windows and Mac; not a shipping target |

Plus one for tests: `TestHost` in `morpho-core`, with no window and no GPU.

---

## 1. Responsibilities

| Area | Host does | Host does not |
|---|---|---|
| Startup | Load the Rust library, create the app, hand over the window | Decide what the UI is |
| Surface and GPU | Create, resize and release the native surface and GPU context | Draw anything (the Skia backend draws) |
| Frames | Turn vsync into `Frame` events; request frames only when asked | Decide what is dirty |
| Input | Convert touch, keys and mouse into `PointerEvent` / `KeyEvent` | Hit-test or recognise gestures |
| IME | Bridge the platform keyboard protocol to edit commands | Hold text or selection state |
| Environment | Report size, density, insets, dark mode, font scale, locale, layout direction, reduced motion | Apply them (core turns them into environment signals) |
| Lifecycle | Report resumed / inactive / background / terminating, memory warnings | Decide what to free (core and backend do) |
| Services | Clipboard, paths, open URL, haptics, logging, executor wake-ups | Networking, storage (those are optional crates) |

## 2. The contract

Communication is two one-way channels: **events in** and **requests out**.

```
           HostEvent (queue)
   OS ──► Host ─────────────────────► App runtime (core)
           ▲                                 │
           │         HostRequest (outbox)    │
           └─────────────────────────────────┘
```

### Events in

```rust
pub enum HostEvent {
    // Lifecycle
    Lifecycle(LifecycleState),               // see §6
    MemoryWarning(MemoryLevel),              // Moderate | Critical

    // Surface
    SurfaceCreated(SurfaceInfo),             // native handle, size in px, scale
    SurfaceResized(SurfaceInfo),
    SurfaceDestroyed,

    // Frames
    Frame { vsync_time: Instant, deadline: Instant },

    // Input
    Pointer(PointerEvent),                   // down / move / up / cancel, id, pos (logical), pressure, tool
    Scroll(ScrollEvent),                     // mouse wheel / trackpad (desktop, iPad pointer)
    Key(KeyEvent),                           // hardware keys only
    Ime(ImeEvent),                           // defined in text-ime.md

    // Environment
    Insets(Insets),                          // safe area + keyboard, logical units
    Display(DisplayInfo),                    // logical size, scale, refresh rate, orientation
    Appearance(Appearance),                  // dark mode, font scale, locale, direction, reduced motion, high contrast

    // System
    BackRequested,                           // Android back gesture / button
    OpenUrl(String),                         // deep links
    ExecutorWake,                            // a background future resolved
}
```

### Requests out

```rust
pub enum HostRequest {
    RequestFrame,
    ShowKeyboard(KeyboardConfig),
    HideKeyboard,
    ImeUpdate(ImeUpdate),                    // defined in text-ime.md
    SetClipboard(ClipboardContent),
    OpenUrl(String),
    Haptic(HapticKind),                      // light / medium / selection / success / error
    SetStatusBarStyle(StatusBarStyle),       // light / dark content
    BackHandled(bool),                       // tell Android whether Morpho consumed back
    Exit,                                    // finish the activity (Android only)
}
```

Synchronous queries that cannot wait (reading the clipboard, the IME asking for text) go through a small `HostServices` trait instead of the outbox:

```rust
pub trait HostServices {
    fn clipboard_text(&self) -> Option<String>;
    fn paths(&self) -> &Paths;               // data_dir, cache_dir, temp_dir
    fn platform(&self) -> Platform;          // Android { api_level } | Ios { version } | Desktop
}
```

### Why a queue and an outbox

Calls between Rust and the platform can re-enter. Example: Rust calls Android's `InputMethodManager.updateSelection(..)`, and the keyboard immediately calls back into the `InputConnection`, which calls Rust again while Rust is still in the middle of its own call. With shared mutable state that is a crash (`RefCell` already borrowed) or a subtle bug.

The rule that prevents it:

1. **Events are queued.** Hosts push `HostEvent`s; the runtime drains the queue at well-defined points (start of a frame, or immediately when idle). A host never calls into the runtime while the runtime is running.
2. **Requests are batched.** The runtime writes `HostRequest`s to an outbox; the host performs them after the runtime returns.
3. **One exception — IME queries.** iOS's `UITextInput` and Android's `InputConnection` ask questions that need an answer *now* (text before the cursor, the caret rectangle). The editing model is kept in its own small cell, separate from the rest of the runtime, so it can answer these synchronously. Details in [text-ime.md](text-ime.md) §7.

## 3. Startup

App code is the same on every platform:

```rust
#[morpho::main]
fn app() -> App {
    App::new(|| navigation_stack(home()))
        .provide(Db::open("app.db"))
}
```

`#[morpho::main]` generates the platform entry points, so app authors never write JNI or Objective-C.

### Android

1. The template's `AndroidManifest.xml` points to `dev.morpho.MorphoActivity` (shipped in the Morpho library, not in the template).
2. `MorphoActivity.onCreate` calls `System.loadLibrary("app")`. `JNI_OnLoad` (generated) caches the `JavaVM` and the Kotlin classes Morpho calls.
3. `nativeCreate(activity)` builds the `App`, installs the panic hook and logger, and creates the runtime on the main thread.
4. The activity sets a `MorphoSurfaceView` and a `MorphoInputView` as its content; surface callbacks start arriving.

**Configuration changes** (rotation, screen size, dark mode, font scale, locale, keyboard, density) are declared in `android:configChanges`, so Android does **not** destroy and recreate the activity. The Rust state survives rotation and dark-mode switches; the host just sends `Display` / `Appearance` events.

**One activity per task:** `MorphoActivity` is `launchMode="singleTop"`, and `cargo xtask android run` starts it with the launcher's intent (MAIN, LAUNCHER). Before, a start whose intent did not match the launcher's (xtask's bare `am start -n`, then the app's icon) stacked a second `MorphoActivity` in the task: back then popped to home, closed the top copy onto the other one's home, and only a third press left the app.

### iOS

1. The template contains a minimal Swift `AppDelegate` and `SceneDelegate`, so apps can add SDKs (Firebase, payments) in Swift as they normally would.
2. `SceneDelegate.scene(_:willConnectTo:)` calls one C function, `morpho_start(windowScene)`, exported by the generated entry point.
3. Rust (via `objc2`) creates the `UIWindow`, a `MorphoViewController`, a Metal-backed `MorphoView`, and the `UITextInput` view. These classes are defined in Rust inside `morpho-ios`, so there is no Swift or Objective-C glue to keep in sync.

As built (M1): steps 1 to 3 without the `UITextInput` view (M2). The `AppDelegate` returns a scene configuration whose delegate is the `SceneDelegate`, and `morpho_start` returns the protocol version for the template to check. Until the Ganesh Metal backend lands, Skia draws on the CPU into a shared `MTLBuffer` that is blitted into the layer's drawable.

### Desktop

`morpho preview` or `cargo run --features desktop` opens a `winit` window (§9).

## 4. Surface, GPU and frames

| | Android | iOS | Desktop |
|---|---|---|---|
| Native surface | `SurfaceView` → `ANativeWindow` | `CAMetalLayer` (view's `layerClass`) | `winit` window |
| GPU API | OpenGL ES 3 via EGL | Metal | OpenGL (Windows), Metal (Mac) |
| Skia context | Ganesh GL | Ganesh Metal | Ganesh GL / Metal; CPU raster for headless |
| Vsync source | NDK `AChoreographer` (no JNI per frame) | `CADisplayLink` | `winit` redraw requests |
| High refresh rate | `Surface.setFrameRate` (API 30+) | `preferredFrameRateRange` + `CADisableMinimumFrameDurationOnPhone` in Info.plist | Monitor rate |

Rules:

- **Frames only on request.** The host registers for the next vsync only after `RequestFrame`. An idle app gets no callbacks and uses no CPU.
- **Surface lost ≠ app lost.** On Android the `SurfaceView`'s surface is destroyed when the app goes to the background. The host sends `SurfaceDestroyed`; the backend drops the EGL surface and purges GPU caches, but the control tree and state stay. On `SurfaceCreated` the next frame repaints everything.
- **GPU context loss** (rare on Android) is handled the same way: recreate the context, re-upload images from the image cache or source, repaint.
- **The raster thread owns the GPU** ([architecture.md](architecture.md) §8, §11). Surface callbacks arrive on the main thread; the host passes the native surface (`ANativeWindow`, `CAMetalLayer`) to the raster thread, which creates the EGL surface or Metal drawables and presents frames. Vsync still arrives on the main thread, which records the frame and hands its display list over.
- **Surface changes are synchronised:** on `SurfaceResized` and `SurfaceDestroyed` the host blocks the main thread until the raster thread has finished with the old surface. Android requires that a `SurfaceView`'s surface is no longer used when `surfaceDestroyed` returns.
- **Sizes:** the host reports physical pixels and a scale factor. Everything above the host works in logical units (Android dp, iOS points).

## 5. Insets and edge-to-edge

- Android apps run **edge-to-edge** (required when targeting Android 15+). The host reads `WindowInsetsCompat` for system bars, display cutouts and the IME, and sends one `Insets` event in logical units.
- iOS uses `safeAreaInsets` plus the keyboard frame from `keyboardWillChangeFrame`, including its animation duration and curve, so content can move up in sync with the keyboard.
- Core exposes insets as environment values. `navigation_stack` and scroll containers respect the safe area by default; `.ignores_safe_area()` opts out (for full-screen images, maps).
- As built (M1): `MorphoSurfaceView` sends system bars and cutouts through `nativeInsets` in pixels; `safe_area()` reads them in logical pixels. Until `navigation_stack` exists, the root view is the container that respects the safe area, and `.ignores_safe_area()` applies to it.

## 6. Lifecycle

```
            ┌──────────────┐
  launch ──►│   Resumed    │◄──────────────┐
            └──────┬───────┘               │
                   │ focus lost            │ focus back
            ┌──────▼───────┐               │
            │   Inactive   │───────────────┘
            └──────┬───────┘
                   │ not visible
            ┌──────▼───────┐
            │  Background  │  (surface released, GPU caches purged, tasks keep running briefly: `App::tick`)
            └──────┬───────┘
                   │ OS kills or user quits
            ┌──────▼───────┐
            │ Terminating  │  (best effort; may never arrive)
            └──────────────┘
```

| Morpho state | Android | iOS |
|---|---|---|
| `Resumed` | `onResume` + window focus | `sceneDidBecomeActive` |
| `Inactive` | `onPause` or window focus lost (dialogs, multi-window) | `sceneWillResignActive` (control centre, incoming call) |
| `Background` | `onStop` | `sceneDidEnterBackground` |
| `Terminating` | `onDestroy` with `isFinishing` | `applicationWillTerminate` |

- App code can react through an environment signal (`use_lifecycle()`) or a `.on_lifecycle(..)` modifier, e.g. to save a draft when going to the background.
- **Process death** (Android kills a background app; iOS evicts it) loses all in-memory state in V1. Saving and restoring navigation and field state is post-V1.
- Memory warnings map to `MemoryWarning(Moderate | Critical)` from Android `onTrimMemory` levels and iOS `didReceiveMemoryWarning`.

## 7. Back navigation (Android)

- The host registers an `OnBackPressedCallback` that is **enabled only while Morpho has something to close** (a menu, a dialog, a sheet, a pushed screen; not the keyboard, which Android closes itself; see app-basics.md §2.3 and §5). Core tells the host through `BackHandled(bool)` after every navigation change.
- When disabled, Android handles back itself (closes the app), which keeps the system's predictive-back animation for leaving the app.
- Predictive-back animations *inside* Morpho's navigation stack are post-V1.
- iOS's swipe-from-edge back gesture is implemented by `navigation_stack` itself (a gesture recogniser in core), not by the host.

## 8. Logging, panics and crashes

- The `log` crate is routed to Logcat on Android (tag = app name), `os_log` on iOS, and stderr on desktop.
- A panic hook logs the message and backtrace, then **aborts**, so Firebase Crashlytics, Sentry and the platforms' own crash reporters record a normal native crash.
- Debug builds show a red error screen with the panic message instead of closing instantly (like Flutter's red screen), so problems are visible on a device.

## 9. Desktop host (preview and simulation)

> The desktop host also runs headless behind the VS Code preview panel, streaming frames to the editor; see [preview.md](preview.md).

The desktop host exists to make development fast on Windows and Mac. It is never shipped in an app.

- **Device profiles:** phone and tablet sizes with matching scale factors and safe areas (notch, home indicator, Android navigation bar).
- **Platform look:** switch Material ↔ Cupertino, light ↔ dark, font scale, right-to-left, at runtime.
- **Simulated keyboard:** a fake keyboard panel that animates in, produces the keyboard inset, and feeds the desktop OS's own IME into the editing model.
- **Touch simulation:** mouse acts as one finger; a modifier key adds a second finger for pinch testing.
- **Previews:** collects `#[preview]` functions and shows them in a grid.
- **Headless mode:** CPU raster rendering to PNG for snapshot tests in CI.

## 10. Test host

`TestHost` in `morpho-core` implements the same contract with no window or GPU:

```rust
let mut t = TestHost::new(Device::PHONE).with_appearance(Appearance::DARK);
t.mount(counter);
t.tap(t.find_text("Tap"));
t.frame();
assert_eq!(t.find_text("Taps: 1").count(), 1);
assert!(t.requests().contains(&HostRequest::RequestFrame));
```

It drives events, advances frames and time manually, and records every `HostRequest`. Core, gestures, layout and the editing model are tested with it on any machine.

## 11. Escape hatches

Until platform plugins exist, real apps will need to call platform APIs directly (permissions, SDKs, share sheets). Hosts expose the raw objects, behind platform-specific modules:

```rust
#[cfg(target_os = "android")]
morpho::android::with_activity(|env: &mut JNIEnv, activity: &JObject| { /* call Java */ });

#[cfg(target_os = "ios")]
morpho::ios::with_view_controller(|vc: &UIViewController| { /* call UIKit */ });
```

These run on the main thread between frames. The future plugin system will be built on the same hooks.

**As built.** The hooks exist in the shape Morpho's own plugin crates (`morpho-permissions`, `morpho-notifications`, `morpho-files`) need:

- **Android: `morpho_android::platform`.** `call_static_void`, `call_static_int` and `call_static_string` call a static method of a Kotlin class through the app's class loader, from any thread: one the JVM does not know, such as a thread of the I/O runtime, is attached for the length of the call. An answer that comes later (a permission dialog, a picker) goes through `nativeCallback(id, code, data, text)` on the main thread, to the closure kept by `on_result` (numbers) or `on_text_result` (a text). The text came with JNI protocol 13.
- **Android: activity results.** `MorphoActivity` forwards `onRequestPermissionsResult` to `MorphoPermissions` and `onActivityResult` to `MorphoFiles`. An app whose activity overrides `onActivityResult` for its own requests calls `super` for the others.
- **iOS: `morpho_ios::with_view_controller`.** It calls its closure with the view controller in front, to present another over the app, as `morpho-files` does with the document picker.

**Files (`morpho-files`).** The pickers' bridge does not go through the core: the crate asks the host and awaits the answer (docs/polish.md §8).

| | Android | iOS |
|---|---|---|
| The picker | `MorphoFiles.pick`: the Storage Access Framework's activities | `UIDocumentPickerViewController`, from Rust with `objc2` |
| What it gives | `content://` URIs; any other scheme is refused | Security-scoped `NSURL`s; their access lasts as long as the `PickedFile` or `PickedFolder` |
| Reading and writing | A `ParcelFileDescriptor` from the `ContentResolver`, read by Rust through its descriptor and closed by Kotlin, so that the provider knows a write is complete | `std::fs`, inside an `NSFileCoordinator` access, which downloads a file still in iCloud |
| Keeping a folder | `takePersistableUriPermission`; the string is the folder's URI | A bookmark, in Base64 |

Everything but the picker itself runs on the I/O runtime's blocking threads. If Android ends the app's process while a picker is open, the choice is lost: the app starts again without it.

## 12. Distribution of the platform glue

| Platform | Where the glue lives | How the app gets it |
|---|---|---|
| Android | Kotlin classes (`MorphoActivity`, `MorphoSurfaceView`, `MorphoInputView`, JNI bridge), package `dev.morpho` | Inside the `morpho-android` crate, in its `android/` folder (a Gradle library module). Cargo downloads it with the Rust code; the app's Gradle build includes it as a module. |
| iOS | Rust only (`objc2`-defined classes) | Nothing extra: it is inside the Rust static library |

### How Gradle finds the Kotlin module

The app's `settings.gradle.kts`, generated once by `morpho new`, asks Cargo where the `morpho-android` crate is and includes its `android/` folder:

```kotlin
// settings.gradle.kts
val morphoDir = morphoAndroidDir()   // runs `cargo metadata`, finds the morpho-android crate's folder
include(":morpho")
project(":morpho").projectDir = file("$morphoDir/android")
```
```kotlin
// app/build.gradle.kts
dependencies {
    implementation(project(":morpho"))
}
```

`morphoAndroidDir()` is a small function in the same file: it runs `cargo metadata --format-version 1` from the app's Rust folder and returns the directory of the `morpho-android` package.

Consequences:

- **Versions cannot drift.** The Kotlin code is always the copy that shipped with the Rust crate the app depends on.
- **One release channel.** Publishing to crates.io is enough; there is no Maven Central account, namespace or signing key.
- **Offline builds** work once Cargo has downloaded the crates.
- **Cargo is required to open the project in Android Studio**, because Gradle sync calls `cargo metadata`. Morpho developers have Rust installed anyway; the error message when Cargo is missing must say so clearly.
- **The lookup function lives in the app's own `settings.gradle.kts`.** If it ever needs changing, `morpho upgrade` updates it.
- Maven Central can still be added later as an alternative; apps would change one dependency line.

**Version check:** kept as a safety net. At startup `nativeCreate` returns the Rust side's JNI protocol version and `MorphoActivity` compares it with its own `MorphoNative.PROTOCOL_VERSION`; a mismatch (for example a stale Gradle cache) stops the app with a clear message instead of a mysterious JNI crash.

**Locale:** `nativeLocale(text, utcOffset)` carries the names and patterns for dates and times, one per line in the order of `Locale::from_lines` (core's `env.rs`), and the time zone's offset in seconds. The activity sends it in `onResume` (the 24-hour setting changes without a configuration change) and in `onConfigurationChanged`. On iOS the host builds the same `Locale` itself, when the view loads and when the scene becomes active.

**Default branding.** The module's `res/` carries the Morpho logo as an adaptive launcher icon (`@mipmap/morpho_icon`), the Android 12+ splash icon and a launch screen for older versions (`@style/Theme.Morpho`). The app template points its manifest at them; an app replaces them with its own icon and theme.

### Two build paths

Gradle is heavy for a loop where most edits touch only Rust (a large first download, a minute or more cold, seconds warm even when nothing on the JVM side changed, and over a gigabyte of RAM for the Gradle and Kotlin daemons). So the dev tool builds debug APKs without it, and Gradle stays for what needs it.

| | Fast path (default for `build` / `run`) | Gradle |
|---|---|---|
| Used for | The daily loop | Release builds (`release`: AAB, R8), Android Studio, apps with Android dependencies |
| Rust library | cargo-ndk | cargo-ndk, run by a `cargoBuild` task |
| Kotlin host | kotlinc + d8 with the Kotlin stdlib, once; the DEX is cached under `~/.morpho/host/<hash of sources and tool versions>` | AGP's built-in Kotlin, then R8 |
| Packaging | aapt2 (manifest template + host resources), zipalign, apksigner with the debug key | AGP |

kotlinc comes from `KOTLINC_HOME`, then `PATH`, then a pinned release that the tool downloads once into `~/.morpho` and checks against its published SHA-256. The fast path switches to Gradle by itself, and says so, when the app's Gradle project declares a dependency other than `project(":morpho")` or has `java`, `kotlin`, `res` or `assets` folders under `app/src/main`: the fast path packages only the host and the Rust library. One library is added by itself: when the app's Rust code uses `rustls-platform-verifier` (through `morpho-http`), its Kotlin component, downloaded once from rustls's Maven archive and checked against a pinned SHA-256 (docs/app-basics.md §9.2).

**Hot-swap.** A fast-path debug APK is debuggable. When `run` finds the device already has the same manifest, host DEX, resources and ABI (it keeps a fingerprint per device under `target/android/<app>/`), it pushes only `lib<app>.so`, copies it into the app's `files/morpho/` with `run-as`, and restarts the activity. In a debuggable app `MorphoActivity` loads that copy instead of the APK's when it is newer than the install; release builds never look there. A full install removes it, and `--full` forces one.

## 13. Scope for V1

| In V1 | Post-V1 |
|---|---|
| One window, rotation without recreation | Multiple windows (iPad multitasking scenes, Android multi-window beyond resize) |
| Resizable window (split screen, foldables, iPad) | Foldable posture (hinge) awareness |
| Basic back handling | Predictive-back animations inside Morpho |
| Lifecycle + memory warnings | State restoration after process death |
| Escape hatches | Plugin system for platform APIs |
| Phones and tablets | Android TV, watchOS, CarPlay, desktop as a target |

## 14. Decisions

Settled on 2026-12-02.

| Question | Decision |
|---|---|
| Android glue distribution | **Shipped inside the `morpho-android` crate** and included by Gradle as a module found through `cargo metadata` (§12). Replaces the earlier Maven Central plan. |
| iOS template | **Minimal Swift** `AppDelegate` / `SceneDelegate` calling `morpho_start` (§3) |
| Debug panics | **Red error screen** in debug builds; release builds always abort (§8) |
| Kotlin package | **`dev.morpho`**. No Maven group ID is needed, since nothing is published to Maven Central. |
