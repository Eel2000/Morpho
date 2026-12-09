# Platform views and the camera: design

**Status: proposal.** Nothing here is built yet. This document is to be read and accepted before any code is written.

Morpho draws every control with Skia into a single surface. Some features can't be drawn that way, because the platform owns the pixels: a live camera preview, a map, a web page, video. This document designs a **platform view**: a native view (an Android `View` or an iOS `UIView`) that sits inside Morpho's layout, follows it, and stays below Morpho's own drawing. The camera is the first plugin built on it.

This is approach **A** from the camera discussion: the native view sits under the Skia surface, and Morpho leaves a transparent hole where it goes. The other approach, **B** (copying camera frames into Skia), is kept only for scanning and is out of scope here.

**Contents**

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [What app code looks like](#2-what-app-code-looks-like)
3. [How it works: the hole](#3-how-it-works-the-hole)
4. [Core: the platform view node](#4-core-the-platform-view-node)
5. [Android](#5-android)
6. [iOS](#6-ios)
7. [Desktop preview and tests](#7-desktop-preview-and-tests)
8. [Plugins: how a crate adds a platform view](#8-plugins-how-a-crate-adds-a-platform-view)
9. [Permissions](#9-permissions)
10. [The camera plugin](#10-the-camera-plugin)
11. [Limits](#11-limits)
12. [Phases](#12-phases)
13. [Open questions](#13-open-questions)

## 1. Goals and non-goals

**Goals**

- A native view placed by Morpho's layout like any other view: padding, `frame`, stacks, scrolling and sheets all apply to it.
- Morpho controls can be drawn **on top** of it: a shutter button, a scan frame or a toolbar over the camera.
- Touches reach the native view where nothing in Morpho takes them (pinch to zoom on the preview, tap to focus).
- Apps that use no platform view pay nothing: the surface stays opaque and nothing changes in the frame loop.
- `morpho-core` stays free of platform crates. It only knows that "a platform view of kind K goes in this rectangle".
- The same mechanism serves the camera, and later maps, web views and video. It is also the first real test of the native-control seam ([architecture.md](architecture.md) §6, milestone M2.5).

**Non-goals (for this design)**

- Morpho content drawn **under** a platform view and showing through it (the native view is always opaque in its rectangle).
- Rotations, skews and 3D transforms of a platform view. Translation and clipping are supported, and so are opacity and scale on iOS (§11).
- Replacing Morpho's controls with native ones. That is the wider M2.5 / handlers work; this design does not need it.
- Camera frame analysis (QR codes, ML). That is approach B, a later plugin.

## 2. What app code looks like

```rust
use morpho_camera::{camera_preview, CameraController, Lens};

#[component]
fn scan_page() -> impl View {
    let camera = remember(|| CameraController::new(Lens::Back));
    let last = state(None::<Photo>);

    zstack((
        camera_preview(&camera)                     // the platform view
            .fill_max_size()
            .ignores_safe_area(),
        vstack((
            spacer(),
            button("Take photo", move || {
                spawn(async move {
                    if let Ok(photo) = camera.take_photo().await {
                        last.set(Some(photo));
                    }
                });
            })
            .padding(24.0),
        )),
    ))
    .task(async move {
        if permissions::request(Permission::Camera).await.is_granted() {
            camera.start();
        }
    })
}
```

Under the hood, `camera_preview` is a `platform_view("morpho.camera.preview", ..)`. Apps never write that line themselves; plugins do.

## 3. How it works: the hole

```
  what the user sees            how it is stacked (back to front)
 ┌───────────────────┐
 │   Morpho toolbar  │          3. Morpho's surface, translucent:
 │ ┌───────────────┐ │             draws everything, and clears to
 │ │               │ │             transparent where a platform view is
 │ │ camera preview│ │          2. native views, positioned by Morpho
 │ │      (O)      │ │             (the camera preview)
 │ └───────────────┘ │          1. the window background
 └───────────────────┘
```

1. Layout gives the platform view node a rectangle, like any node.
2. When painting, the node **clears** its rectangle to transparent (`BlendMode::Clear`) instead of drawing. Anything painted **after** it in the tree (a button in a later `zstack` child) is drawn on top as usual.
3. At the end of the frame, core gives the host the list of visible platform views: their id, kind, rectangle and clip. The host creates, moves, clips, shows or hides the native views to match.
4. The native views sit **below** Morpho's surface in the platform's view tree, so they show through the hole.
5. Morpho's surface switches to a **translucent** format only while at least one platform view exists. Otherwise it stays opaque, as today.

This is the same idea as Flutter's "hybrid composition" and Android's media-overlay surfaces. It keeps the native view fully native: the camera stack renders straight to the screen with no copying.

## 4. Core: the platform view node

### The view

```rust
/// A native view of a kind a plugin registered, placed by Morpho's layout.
pub fn platform_view(kind: &'static str, params: PlatformParams) -> PlatformView;
```

- `kind` names a factory the host knows (§8), for example `"morpho.camera.preview"`.
- `params` is a small key/value map (`PlatformParams`, values are strings, numbers or booleans) sent to the native side on creation and whenever it changes. The camera uses it for the controller's id.
- Size: a platform view has no intrinsic size. It takes the constraints' minimum unless `frame` or `fill_max_*` says otherwise, and its own `aspect_ratio(..)` hint if it has one (the camera gives its sensor ratio).

### The node

`PlatformView` builds a tree node with:

- A stable `PlatformViewId` (a counter in `Cx`), kept across rebuilds while the node lives. Teardown releases it.
- A paint command `DrawCmd::Hole { rect, radius }`, which the Skia backend paints as a clear with `BlendMode::Clear` (inside the current clip, rounded if the node has a `corner_radius`).

### What the host receives

At the end of each frame, after layout and paint, `App` compares this frame's platform views with the last frame's and sends only the changes:

```rust
pub enum PlatformViewOp {
    Create  { id: PlatformViewId, kind: &'static str, params: PlatformParams },
    Update  { id: PlatformViewId, params: PlatformParams },   // only when params changed
    Place   { id: PlatformViewId, frame: Rect, clip: Rect, radius: f32, visible: bool },
    Dispose { id: PlatformViewId },
}
```

- `frame` is the node's rectangle in window coordinates (logical pixels). `clip` is the intersection of every clip above it: scrolls, sheets, `clip_shape`. `visible` is false when the clip is empty or when the node is under a modal layer's scrim. A view under a scrim is hidden, because the scrim can't be drawn over a native view in the hole.
- Ops are batched into one call per frame, sent with the frame. A frame with no change sends nothing.
- A platform view that scrolls off screen (in a lazy stack) is disposed with its node, like any other.

### Hit testing

- A platform view node is **hit-transparent** in Morpho: if a touch lands on it and no Morpho node above it takes the touch, `App::pointer_down` returns `Unhandled`.
- The host then lets the touch fall through to the native view below (§5, §6). Morpho never forwards touches itself.
- A scroll that contains a platform view still scrolls when the drag starts on the view. The drag starts in Morpho only if the native view doesn't take it, which matches how Android and iOS nest native scrolling. A camera preview takes pinches, not one-finger drags, so a scroll still works over it.

## 5. Android

**The view tree.** `MorphoActivity`'s content becomes a `FrameLayout`:

```
FrameLayout (morpho_root)
├── FrameLayout (platform_views)     ← native views, positioned by Morpho
└── MorphoSurfaceView                ← last child: on top for touches
```

**The translucent surface.** A `SurfaceView`'s surface normally sits **behind** the window, so views in the window would cover it. While platform views exist:

- `MorphoSurfaceView.setZOrderMediaOverlay(true)` puts its surface above the window, and therefore above the native views.
- The holder's format is `PixelFormat.TRANSLUCENT`, so the cleared hole shows the window, and the native views in it, through.

When the last platform view goes, both switch back (opaque, normal Z order). Changing the Z order recreates the surface. The host does it before the next frame, and the frame loop already handles a new surface (as on rotation). The surface only changes when the first platform view appears and when the last one goes, never while one is on screen.

**Placing views.** `MorphoPlatformViews.apply(ops)` (a Kotlin class in `morpho-android`) runs on the UI thread with each frame:

- `Create`: looks up the factory by `kind` (§8), creates the `View` and adds it to `platform_views`.
- `Place`: sets `translationX/Y` and the layout size in physical pixels. The clip is applied with `clipBounds`, and the corner radius with a `ViewOutlineProvider` and `clipToOutline`. `visible` sets `visibility`.
- `Dispose`: removes the view and calls the factory's `dispose`.

**Touches.** `MorphoSurfaceView.onTouchEvent` returns `false` for an `ACTION_DOWN` that Rust reports as `Unhandled`. Android then offers the event to the sibling below, the platform view's container, and the rest of that gesture goes there. This needs one change to the JNI touch call: it returns whether Rust handled the press. That is JNI protocol 7.

**Staying in step.** Native views are moved on the UI thread, while Skia's frame is posted from the raster thread. They can be one frame apart while scrolling. V1 accepts this, and Flutter's hybrid composition has the same lag. If it shows on a phone, the fix is to hold the surface `post` until the UI thread has applied the ops for that frame (§13).

## 6. iOS

**The view tree.** The root view controller's view gets a container below Morpho's Metal view:

```
UIView (root)
├── UIView (platform_views)          ← native views
└── MorphoMetalView (CAMetalLayer)   ← on top
```

**Translucency.** While platform views exist, `layer.setOpaque(false)` and Morpho's frames are cleared to transparent (today they are cleared to the window colour). Core Animation composites the Metal layer over the native views.

**Placing views.** `Place` sets the view's `frame` in points, `layer.masksToBounds`, and `layer.cornerRadius`. A clip smaller than the frame uses a container view with `clipsToBounds`. Opacity and scale also map directly (`alpha`, `transform`), so iOS supports a little more than Android here (§11).

**Touches.** `MorphoMetalView` overrides `hitTest(_:with:)`. It asks Rust whether the point is over a Morpho node that takes touches. If not, it returns `nil`, and UIKit delivers the touch to the platform view below. The question runs synchronously on the main thread, which is where Morpho's state lives on iOS, so it is cheap.

**Staying in step.** Both the Metal present and the view moves happen on the main thread in the same run-loop turn. Wrapping both in one `CATransaction` keeps them in the same displayed frame.

## 7. Desktop preview and tests

- **Desktop preview:** there is no native view. The node paints a placeholder instead of a hole: a grey rectangle with the kind's name, for example "camera preview". Layout is unchanged, so a camera screen can still be laid out in the preview.
- **Test host:** it records `PlatformViewOp`s like it records other host requests. Tests can check that a view is created once, is placed at the right rectangle and clip, is hidden under a sheet's scrim, and is disposed with its node. They can also check that touches over it are reported as unhandled while a button drawn over it still takes taps.

## 8. Plugins: how a crate adds a platform view

A plugin is an ordinary crate: `morpho-camera`, and later `morpho-maps` or `morpho-webview`. It has three parts:

| Part | Where | What |
|---|---|---|
| Rust API | `src/` | The public view (`camera_preview`) and controller, built on `platform_view` and `host_call` |
| Android | `android/` folder: Kotlin, a Gradle library module like `morpho-android`'s | A `PlatformViewFactory` and the call handlers |
| iOS | Rust with `objc2`, behind `cfg(target_os = "ios")` | The same factory and handlers, in Rust |

**Registering.** Plugins register on startup, from the app builder M3b adds: `app(root).plugin(morpho_camera::plugin())`. On Android, the plugin's Kotlin class registers its factory with `MorphoPlatformViews.register("morpho.camera.preview", factory)`. Rust tells the host which plugin classes to load by name, so the activity never needs editing. On iOS, the plugin's `objc2` factory registers directly.

**Calling the platform: `host_call`.** Plugins need request/response calls too (take a photo, switch the lens):

```rust
pub async fn host_call(plugin: &'static str, method: &'static str, args: PlatformParams)
    -> Result<PlatformParams, HostCallError>;
```

On Android, the call goes through JNI to the plugin's Kotlin handler, which answers later from any thread. The answer comes back to the UI thread through the same path `StateSender` uses. On iOS, Rust calls the plugin's Rust code directly, and the `host_call` wrapper only adds the async boundary. Values are deliberately simple (strings, numbers, booleans, file paths). Large data, such as a photo, is passed as a file in `paths::cache_dir()`, never as bytes through JNI.

**Building.** The `cargo xtask android` fast path finds each plugin's `android/` folder with `cargo metadata`, as it already does for `morpho-android`, and compiles it with kotlinc. Plugins with Maven dependencies, such as CameraX, need the Gradle path or a cached-jar step in xtask (§13). `morpho new` will add the plugin module to `settings.gradle.kts`.

## 9. Permissions

These live in `morpho-core` as a small async API, implemented by each host. Every plugin that needs a permission uses it.

```rust
pub enum Permission { Camera, Microphone, Photos, Location, Notifications }
pub enum PermissionStatus { Granted, Denied, DeniedForever, Restricted }

pub async fn request(p: Permission) -> PermissionStatus;   // asks if needed
pub fn status(p: Permission) -> PermissionStatus;          // never asks
pub fn open_settings();                                    // the app's page in Settings
```

- **Android:** `requestPermissions` from `MorphoActivity`, and `onRequestPermissionsResult` sends the answer to Rust. `DeniedForever` means the user denied it and `shouldShowRequestPermissionRationale` is false.
- **iOS:** each permission's own API (`AVCaptureDevice.requestAccess` for the camera). `Restricted` comes from parental controls.
- **Declarations:** the app lists what it uses in its manifest file (for example `morpho.toml`: `permissions = ["camera"]`, with an iOS reason text). xtask writes `<uses-permission>` into the Android manifest and the `NS*UsageDescription` keys into `Info.plist`. On iOS, a missing reason makes the system kill the app, so the build fails if one is missing.
- Desktop and the test host answer `Granted`. A test can set any answer.

## 10. The camera plugin

**API**

```rust
pub struct CameraController { /* Clone; a handle to the native session */ }

impl CameraController {
    pub fn new(lens: Lens) -> Self;
    pub fn start(&self);                      // opens the camera; needs the permission
    pub fn stop(&self);
    pub fn set_lens(&self, lens: Lens);       // Back, Front
    pub fn set_flash(&self, flash: Flash);    // Off, On, Auto
    pub fn set_zoom(&self, ratio: f32);
    pub fn state(&self) -> State<CameraState>;          // Starting, Running, Error(..)
    pub async fn take_photo(&self) -> Result<Photo, CameraError>;
}

pub fn camera_preview(camera: &CameraController) -> impl View;

pub struct Photo { path: PathBuf, width: u32, height: u32 }  // a JPEG in cache_dir()
```

**Android: CameraX**

- `PreviewView` (in `PERFORMANCE` mode, which uses a `SurfaceView`) is the platform view. `Preview`, `ImageCapture` and the lifecycle are bound to `MorphoActivity`, so the camera closes in the background and reopens on return by itself.
- `take_photo` calls `ImageCapture.takePicture` to a file in the cache folder and answers through `host_call` when it is saved.
- Pinch to zoom and tap to focus are handled by the native view (§4, hit testing).

**iOS: AVFoundation**

- An `AVCaptureSession` with an `AVCaptureVideoPreviewLayer` in a `UIView` is the platform view, and `AVCapturePhotoOutput` takes photos. All of this is system frameworks, so nothing is downloaded.
- The session starts and stops on its own queue, never on the main thread. It stops when the app goes to the background, using the lifecycle events the host already sends.

**Gallery.** A "Camera" page: the preview filling the screen under a Morpho toolbar, a lens switch and a shutter button over it, and the last photo shown with `image(photo.path)`. It also covers the "permission denied" state with a button to `open_settings()`.

## 11. Limits

| Limit | Why |
|---|---|
| Nothing in Morpho can show **through** a platform view or be drawn **under** it and seen | The native view is opaque in its hole |
| A scrim or a sheet's dimming can't cover a platform view: the view is hidden while a modal layer is over it | The scrim is drawn in Morpho's surface, but the hole would show the native view undimmed |
| Rotation, skew and 3D transforms are not applied (Android also ignores opacity and scale) | Kept simple in V1; iOS maps opacity and scale |
| During fast scrolling on Android, the view can trail Morpho's drawing by one frame | The raster thread and the UI thread present separately (§5) |
| While a platform view is on screen, the whole surface is alpha-blended | The cost of translucency. It is small on modern GPUs and ends when the last platform view goes |

## 12. Phases

Each phase is its own branch and pull request into `staging`, with tests, a gallery page, a check on the phone and a docs update.

1. **Core seam.** `platform_view`, `PlatformViewOp`, `DrawCmd::Hole`, hit transparency, the test host and the desktop placeholder. Core tests.
2. **Android host.** The `FrameLayout` tree, the translucent switch, `MorphoPlatformViews`, touch fall-through (JNI protocol 7). Checked with a plain coloured Android `View` and a `TextView` as a test factory in the gallery: scroll it, clip it, draw a button over it, put a sheet over it.
3. **iOS host.** The same on the simulator.
4. **Plugins and permissions.** `app(..).plugin(..)`, `host_call`, the permissions API, manifest declarations in xtask.
5. **`morpho-camera`.** CameraX and AVFoundation, the gallery Camera page, checked on the A15 and the Note20. iOS is checked on an iPhone once the iPhone host runs, because the simulator has no camera.

Phases 1 to 3 are M2.5 in practice: they prove the native seam with a real use instead of throwaway handlers.

## 13. Open questions

1. **CameraX is a Maven dependency.** The xtask fast path builds without Gradle. Options: (a) plugins with Maven dependencies always build through Gradle; (b) xtask downloads and caches the listed jars/AARs once, like it does for kotlinc. (b) keeps the fast loop, but it is a download and needs your approval. **Recommendation: (b).**
2. **One-frame lag on Android.** Accept it in V1 (recommended), or sync the surface post with the UI thread from the start.
3. **Where plugins live.** In this repository (`crates/morpho-camera`) until the API settles (recommended), or as separate repositories from the start.
4. **Manifest file.** Is `morpho.toml` the right home for permissions, or `[package.metadata.morpho]` in the app's `Cargo.toml`? The latter needs no new file (recommended).
5. **Scrims over platform views.** Hiding the view under a modal layer is simple but visible. The alternative is a native dimming view placed by the host above the platform view. Start with hiding (recommended), and revisit if it looks wrong.
