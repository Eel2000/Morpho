# Platform views and the camera: design

**Status: accepted (2026-12-09), revised 2026-12-11: plugins (§8), the camera moved to M6 (§10), synchronisation (§14).** Nothing here is built yet. The decisions in §8, §13 and §14 are settled; §14 replaces §13's decision 2. This design is milestone **M5** ([architecture.md](architecture.md) §17).

Morpho draws every control with Skia into a single surface. Some features can't be drawn that way, because the platform owns the pixels: a live camera preview, a map, a web page, video. This document designs a **platform view**: a native view (an Android `View` or an iOS `UIView`) that sits inside Morpho's layout, follows it, and stays below Morpho's own drawing. The first plugin built on it is a web view (§12, M5e).

This is approach **A** from the camera discussion: the native view sits under the Skia surface, and Morpho leaves a transparent hole where it goes. The camera itself takes approach **B** in milestone M6: once Skia draws on the GPU, camera frames become GPU textures that Morpho draws like an image, with no copy and no hole (§10). Views that are not a stream of frames (web pages, maps, ads, payment buttons) stay platform views.

**Contents**

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [What app code looks like](#2-what-app-code-looks-like)
3. [How it works: the hole](#3-how-it-works-the-hole)
4. [Core: the platform view node](#4-core-the-platform-view-node)
5. [Android](#5-android)
6. [iOS](#6-ios)
7. [Desktop preview and tests](#7-desktop-preview-and-tests)
8. [Plugins: how a crate reaches the platform](#8-plugins-how-a-crate-reaches-the-platform)
9. [Permissions](#9-permissions)
10. [The camera plugin (milestone M6)](#10-the-camera-plugin-milestone-m6)
11. [Limits](#11-limits)
12. [Phases](#12-phases)
13. [Decisions](#13-decisions)
14. [Staying in step: synchronised composition](#14-staying-in-step-synchronised-composition)

## 1. Goals and non-goals

**Goals**

- A native view placed by Morpho's layout like any other view: padding, `frame`, stacks, scrolling and sheets all apply to it.
- Morpho controls can be drawn **on top** of it: a toolbar or a floating button over a web page or a map.
- Touches reach the native view where nothing in Morpho takes them (scrolling a web page, panning a map).
- Apps that use no platform view pay nothing: the surface stays opaque and nothing changes in the frame loop.
- `morpho-core` stays free of platform crates. It only knows that "a platform view of kind K goes in this rectangle".
- The same mechanism serves web views first (M5e), then maps, ads and payment buttons. Camera and video don't need it from M6, where their frames are drawn as GPU textures (§10). It is also the first real test of the native-control seam ([architecture.md](architecture.md) §6, milestone M2.5).

**Non-goals (for this design)**

- Morpho content drawn **under** a platform view and showing through it (the native view is always opaque in its rectangle).
- Rotations, skews and 3D transforms of a platform view. Translation and clipping are supported, and so are opacity and scale on iOS (§11).
- Replacing Morpho's controls with native ones. That is the wider M2.5 / handlers work; this design does not need it.
- The camera and its frame analysis (QR codes, ML): milestone M6, with GPU textures (§10).

## 2. What app code looks like

```rust
use morpho_camera::{camera_preview, CameraController, Lens};

#[component]
fn scan_page() -> impl View {
    let camera = remember(|| CameraController::new(Lens::Back));
    let last = state(None::<Photo>);

    zstack((
        camera_preview(&camera)                     // drawn by Morpho (M6, §10)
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

This app code shows the plugin API with the camera, which ships in M6 (§10). There, `camera_preview` is a node that draws the camera's latest frame as a GPU texture; app code is the same either way. A plugin whose view stays native, such as `morpho-webview`'s `web_view`, is a `platform_view("morpho.webview", ..)` under the hood. Apps never write that line themselves; plugins do.

## 3. How it works: the hole

```
  what the user sees            how it is stacked (back to front)
 ┌───────────────────┐
 │   Morpho toolbar  │          3. Morpho's surface, translucent:
 │ ┌───────────────┐ │             draws everything, and clears to
 │ │               │ │             transparent where a platform view is
 │ │   web page    │ │          2. native views, positioned by Morpho
 │ │               │ │             (the web view)
 │ └───────────────┘ │          1. the window background
 └───────────────────┘
```

1. Layout gives the platform view node a rectangle, like any node.
2. When painting, the node **clears** its rectangle to transparent (`BlendMode::Clear`) instead of drawing. Anything painted **after** it in the tree (a button in a later `zstack` child) is drawn on top as usual.
3. At the end of the frame, core gives the host the list of visible platform views: their id, kind, rectangle and clip. The host creates, moves, clips, shows or hides the native views to match.
4. The native views sit **below** Morpho's surface in the platform's view tree, so they show through the hole.
5. Morpho's surface switches to a **translucent** format only while at least one platform view exists. Otherwise it stays opaque, as today.
6. Morpho's frame and the native views' new positions reach the screen **in the same displayed frame** (§14). Without that, the hole and the view drift apart by a frame while scrolling.

This is the same idea as Flutter's "hybrid composition" and Android's media-overlay surfaces. It keeps the native view fully native: a web page or a map renders straight to the screen with no copying.

## 4. Core: the platform view node

### The view

```rust
/// A native view of a kind a plugin registered, placed by Morpho's layout.
pub fn platform_view(kind: &'static str, params: PlatformParams) -> PlatformView;
```

- `kind` names a factory the host knows (§8), for example `"morpho.webview"`.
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
- A scroll that contains a platform view still scrolls when the drag starts on the view. The drag starts in Morpho only if the native view doesn't take it, which matches how Android and iOS nest native scrolling. A native view that takes only pinches, not one-finger drags, leaves the scroll working over it.

## 5. Android

**Two ways to show Morpho's frame.** Android composites a `SurfaceView`'s buffer and the window's views separately, so moving a native view and posting a Morpho frame can land one frame apart. While platform views exist, the host therefore switches Morpho's frame into the view hierarchy, so that one Android frame carries both (§14):

| | No platform view (today) | Platform views on screen, Android 10+ | Platform views on screen, Android 8 and 9 |
|---|---|---|---|
| Morpho draws into | `MorphoSurfaceView` (its own layer) | an `ImageReader`, shown by `MorphoImageView` in the window | `MorphoSurfaceView`, translucent |
| Native views and Morpho in step | n/a | yes, same window frame | no, up to one frame apart |

**The view tree.** `MorphoActivity`'s content becomes a `MorphoRootLayout` (a `FrameLayout`):

```
MorphoRootLayout (morpho_root)      ← touches and the keyboard (§5, Touches)
├── FrameLayout (platform_views)     ← native views, positioned by Morpho
├── MorphoImageView                  ← Morpho's frame while platform views exist (Android 10+)
└── MorphoSurfaceView                ← Morpho's frame otherwise
```

Only one of the last two shows at a time. Input moves from `MorphoSurfaceView` to `MorphoRootLayout`, so it does not depend on which one is showing.

**The image path (Android 10+).** `MorphoImageView` is a plain transparent `View` drawn by the window's renderer. It owns an `ImageReader` (`RGBA_8888`, usage `CPU_WRITE_OFTEN | GPU_SAMPLED_IMAGE`, 3 images). Rust gets the reader's `Surface` as its `ANativeWindow` and draws into it exactly as into the `SurfaceView` today (`lock`, Skia's CPU raster, `unlockAndPost`). In `onDraw`, the view draws the latest image with `Bitmap.wrapHardwareBuffer`: no copy, the GPU samples the buffer. This is the `FlutterImageView` technique of Flutter's hybrid composition (§14).

**The translucent fallback (Android 8 and 9).** `wrapHardwareBuffer` needs Android 10. Below it, the host keeps the `SurfaceView`:

- `MorphoSurfaceView.setZOrderMediaOverlay(true)` puts its surface above the window, and therefore above the native views.
- The holder's format is `PixelFormat.TRANSLUCENT`, so the cleared hole shows the window, and the native views in it, through.

**Switching.** The host switches when the first platform view appears and switches back when the last one goes, never while one is on screen. The new surface gets its first frame in the same turn, and the old one is hidden only after that frame is on screen (`ViewTreeObserver.registerFrameCommitCallback`), so the switch shows no blank frame. A `SurfaceView` that changes its Z order recreates its surface; the frame loop already handles a new surface (as on rotation).

**Placing views.** `MorphoPlatformViews.apply(ops)` (a Kotlin class in `morpho-android`) runs on the UI thread with each frame:

- `Create`: looks up the factory by `kind` (§8), creates the `View` and adds it to `platform_views`.
- `Place`: sets `translationX/Y` and the layout size in physical pixels. The clip is applied with `clipBounds`, and the corner radius with a `ViewOutlineProvider` and `clipToOutline`. `visible` sets `visibility`.
- `Dispose`: removes the view and calls the factory's `dispose`.

**Touches.** `MorphoRootLayout.dispatchTouchEvent` sends each `ACTION_DOWN` to Rust first. If Rust reports `Unhandled`, the root passes that gesture to its children, so the platform view's container gets it; otherwise Rust gets the whole gesture. `MorphoImageView` is not clickable, so it never takes a touch. This needs one change to the JNI touch call: it returns whether Rust handled the press, in the next JNI protocol version.

**Staying in step.** On the image path, Rust posts the frame, the host acquires that image and applies the frame's ops in the same main-thread turn, and the next window frame draws both. On the fallback they can be one frame apart. §14 has the details.

## 6. iOS

**The view tree.** The root view controller's view gets a container below Morpho's Metal view:

```
UIView (root)
├── UIView (platform_views)          ← native views
└── MorphoMetalView (CAMetalLayer)   ← on top
```

**Translucency.** While platform views exist, `layer.setOpaque(false)` and Morpho's frames are cleared to transparent (today they are cleared to the window colour). Core Animation composites the Metal layer over the native views. While platform views exist, Morpho's frame is shown through a plain `CALayer`'s `contents` instead of the Metal layer, so it moves with the native views (§14).

**Placing views.** `Place` sets the view's `frame` in points, `layer.masksToBounds`, and `layer.cornerRadius`. A clip smaller than the frame uses a container view with `clipsToBounds`. Opacity and scale also map directly (`alpha`, `transform`), so iOS supports a little more than Android here (§11).

**Touches.** `MorphoMetalView` overrides `hitTest(_:with:)`. It asks Rust whether the point is over a Morpho node that takes touches. If not, it returns `nil`, and UIKit delivers the touch to the platform view below. The question runs synchronously on the main thread, which is where Morpho's state lives on iOS, so it is cheap.

**Staying in step.** A `CAMetalLayer` shows a drawable as soon as it is ready, outside Core Animation transactions, so a `CATransaction` alone does not hold the Metal frame back. A layer's `contents`, on the other hand, changes in the transaction like any other property: while platform views exist, Morpho's frame goes there, in the same transaction as the views' new frames (§14).

## 7. Desktop preview and tests

- **Desktop preview:** there is no native view. The node paints a placeholder instead of a hole: a grey rectangle with the kind's name, for example "web view". Layout is unchanged, so a screen with a web view can still be laid out in the preview.
- **Test host:** it records `PlatformViewOp`s like it records other host requests. Tests can check that a view is created once, is placed at the right rectangle and clip, is hidden under a sheet's scrim, and is disposed with its node. They can also check that touches over it are reported as unhandled while a button drawn over it still takes taps, and that a frame's ops are delivered with that frame (§14).
- **Sync check on phones:** a gallery page and an xtask command measure whether native views and Morpho's drawing stay in the same displayed frame while scrolling (§14).

## 8. Plugins: how a crate reaches the platform

*Revised on 2026-12-11: iOS plugin code in Swift, events, lifecycle, R8 rules, typed values, tests and the desktop, and a plugin API version (decisions at the end of this section).*

A plugin is an ordinary crate: `morpho-webview` first, later `morpho-maps`, and `morpho-camera` in M6 (which uses calls, events and textures rather than a platform view). It has up to four parts:

| Part | Where | What |
|---|---|---|
| Rust API | `src/` | The public views, controllers and functions, built on `platform_view`, `host_call` and `host_events` |
| Android | `android/`: Kotlin, a Gradle library module like `morpho-android`'s | One `MorphoPlugin` subclass: view factories, call handlers, lifecycle hooks. Its R8 rules in `android/proguard.txt` |
| iOS | `ios/`: Swift files | One `MorphoPlugin` subclass, the same shape as the Kotlin one |
| Desktop | Rust, behind `cfg(not(any(target_os = "android", target_os = "ios")))` | Optional answers for the desktop preview |

Swift on iOS, like Kotlin on Android, lets a plugin use Swift-only SDKs (StoreKit 2 and many recent ones), which `objc2` can't call, and lets iOS developers write the language they know.

**The native side.** Each platform has one base class in the host library, so a plugin's native code looks the same on both:

```kotlin
class WebViewPlugin : MorphoPlugin() {
    override val apiVersion = 1
    override fun onAttach(host: PluginHost) {
        host.registerView("morpho.webview") { context, params -> WebViewHolder(context, params, host) }
    }
    override fun onCall(method: String, args: Params, reply: Reply) {
        when (method) {
            "clear_cookies" -> { CookieManager.getInstance().removeAllCookies(null); reply.ok() }
            else -> reply.notImplemented()
        }
    }
}
```

```swift
@objc(MorphoWebViewPlugin)
final class WebViewPlugin: MorphoPlugin {
    override var apiVersion: Int { 1 }
    override func onAttach(_ host: PluginHost) {
        host.registerView("morpho.webview") { params in WebViewHolder(params, host) }
    }
    override func onCall(_ method: String, _ args: Params, _ reply: Reply) {
        reply.notImplemented()
    }
}
```

`reply` can be answered later, from any thread. On iOS, `MorphoPlugin` is an `NSObject` subclass in the host's Swift files, and Rust calls its `@objc` methods with `objc2`, so no C glue is written per plugin.

**Registering.** Plugins register on startup, from the app builder M3b adds: `app(root).plugin(morpho_webview::plugin())`. `plugin()` returns a `Plugin` with the plugin's name, its native class names (`dev.morpho.webview.WebViewPlugin`, `MorphoWebViewPlugin`) and its API version. The Android host loads the Kotlin class by name and the iOS host with `NSClassFromString`, so neither the activity nor the app delegate is edited.

**Calls: `host_call`, typed.** Request and response, for things like taking a photo or clearing cookies:

```rust
#[derive(Serialize)]
struct Load { url: String }

let page: PageInfo = host_call("morpho.webview", "load", &Load { url }).await?;
```

Arguments and answers are `serde` types, encoded into `Params`: strings, numbers, booleans, lists and maps, which become `Bundle`-like maps in Kotlin and `NSDictionary` in Swift. No code generation in v1. Large data, such as a photo, is still passed as a file in `paths::cache_dir()`, never as bytes. On Android the call goes through JNI and the answer comes back to the UI thread through the path `StateSender` uses; on iOS, Rust calls the Swift object on the main thread and the answer comes back the same way.

**Events: `host_events`.** For things the platform starts: a web page's title changes, a position arrives, a push token is issued.

```rust
let titles = host_events::<TitleChanged>("morpho.webview", "title");   // a Stream
```

- The native side calls `host.emit("title", params)` from any thread, or `host.emitForView(viewId, ..)` for one platform view's events; Rust then uses `view_events(id, ..)`.
- Events reach the UI thread in order.
- Dropping the stream unsubscribes. The plugin's `onSubscribe` and `onUnsubscribe` hooks let it start and stop the work (GPS, for example) only while someone listens.

**Lifecycle and system callbacks.** The hosts forward to every plugin what the system sends to the app:

- **Android:** `onResume`, `onPause`, `onDestroy`, `onNewIntent`, `onActivityResult` and `onRequestPermissionsResult` from `MorphoActivity`. A plugin starts an activity for a result with `host.startActivityForResult(intent) { result -> .. }`, which takes a request code no other plugin uses.
- **iOS:** from the app and scene delegates in the host's Swift files: launch options, URLs opened with the app, the push token or its failure, user activities, and moving to the background and foreground.

The forwarding code lives in `morpho-android` and `morpho-ios`, not in the app's templates, so adding a callback later needs no template change (architecture.md §19).

**R8 in release builds.** R8 removes classes that only reflection uses. Each plugin ships `android/proguard.txt` with its rules, and xtask also writes `-keep` rules for every registered plugin class, its constructor and the methods JNI calls. A release build that forgot a rule therefore still finds the plugin.

**Tests and the desktop preview.**

- **Test host:** `test_host.plugin("morpho.webview").on_call("load", |args| ..)` answers calls, and `.emit("title", ..)` sends events, so a plugin's Rust side and the screens that use it are tested without a phone.
- **Desktop:** a plugin may give desktop answers in Rust. Without them, `host_call` returns `HostCallError::Unsupported`, `host_events` is an empty stream, and a platform view shows its placeholder (§7). The preview keeps running.

**Versions.** Each plugin declares the plugin API version its native code was written for. At startup the host compares it with the versions it supports and stops with a message naming the plugin, its version and the supported range, instead of failing later on a missing method. This version is separate from the hosts' JNI protocol version.

**Using any native library.** *Added 2026-12-12.* The point of plugins is that an app can use any Android or iOS library, not only those a Morpho plugin wraps. No framework that isn't native gets that for free: some glue is always written. Morpho keeps it short, in the library's own language, and inside the app, with three levels:

1. **Native dependencies, declared by the app.** Almost every SDK (maps, Firebase, payments) is a Maven artifact or a Swift package. The app lists them in its `Cargo.toml`; a plugin crate can list its own the same way, and xtask merges them.

   ```toml
   [package.metadata.morpho]
   android.dependencies = ["com.google.android.gms:play-services-maps:19.0.0"]
   ios.packages = [
       { url = "https://github.com/stripe/stripe-ios", from = "24.0.0", products = ["StripePaymentSheet"] },
   ]
   ```

2. **Native code in the app, with no crate.** An app may have its own `android/` (Kotlin) and `ios/` (Swift) folders with `MorphoPlugin` subclasses, built like a plugin crate's. A Google Maps screen is a factory and a few calls in each language, next to the app's Rust code, with nothing to publish. Its Rust side registers it with `app(root).plugin(Plugin::local("app.maps"))`. Crates (`morpho-maps`, ..) are for sharing a plugin between apps.

3. **Rust only, for those who prefer it.** `platform::android()` gives the `JNIEnv`, the `Activity` and the context; `platform::ios()` gives the root `UIViewController` and the window. With the `jni` crate and the `objc2-*` framework crates (the iOS host already uses `objc2-ui-kit`), an app calls platform APIs without Kotlin or Swift. Swift-only APIs still need level 2.

*Proposed on 2026-12-12 ([plugin-generator.md](plugin-generator.md)):* `cargo xtask plugin add` generates the plugin itself (Kotlin and Swift that call the library, and a typed Rust API) into the app's `plugins/` folder, like Entity Framework migrations, and the developer registers it in Rust. A Rust developer then writes only Rust; levels 2 and 3 become escape hatches.

This is the approach Microsoft now recommends for .NET MAUI too (a thin native wrapper exposing what the app needs) after years of generated bindings that were fragile to maintain.

**Building.**

- **Android:** the `cargo xtask android` fast path finds each plugin's `android/` folder, and the app's own, with `cargo metadata`, as it already does for `morpho-android`, and compiles them with kotlinc. As soon as the app or a plugin declares Maven dependencies, xtask builds through the Gradle path instead, which resolves them, their transitive dependencies, AAR resources and manifests. The fast path stays for apps without dependencies. `morpho new` will add plugin modules to `settings.gradle.kts`.
- **iOS:** xtask links the app with `swiftc` and the host's Swift files, and adds the plugins' and the app's `ios/*.swift` to that call. They share one Swift module in v1, so plugin type names carry a prefix, and xtask stops with a clear error on a duplicate. **Swift packages** are the hard part, because Morpho builds without an Xcode project. The plan: xtask writes a small `Package.swift` that depends on the declared packages, builds it for the simulator or the device with `xcodebuild`, and links the resulting products and their resources into the app. This is the first thing M5d proves (§12), on CI's macOS runner. A library shipped only as an `.xcframework` is placed in `ios/Frameworks` and linked directly.

**Later: plugins of other ecosystems.** Flutter and React Native plugins have their native half already written. A compatibility layer imitating Flutter's `MethodChannel` and platform view registry would let Morpho reuse that Kotlin and Swift as is, with only the thin Dart side rewritten in Rust. It is a large, separate project with compatibility to maintain; not planned.

**Decisions (2026-12-11)**

1. iOS plugin code is Swift, compiled by xtask with the app; Rust reaches it through the Objective-C runtime.
2. `host_events` streams for events the platform starts, per plugin or per platform view.
3. The hosts forward lifecycle and system callbacks to plugins.
4. R8 rules from each plugin, plus rules xtask writes for every registered plugin.
5. Typed values with `serde`, which `morpho-core` takes as a new dependency (without `derive`).
6. Plugin answers in the test host, and `Unsupported` on the desktop.
7. A plugin API version, checked at startup.
8. *(2026-12-12)* Native dependencies (Maven, Swift packages) declared in `Cargo.toml` by apps and plugins; Gradle path when there are Maven dependencies; Swift packages through a generated `Package.swift` and `xcodebuild`.
9. *(2026-12-12)* Apps can hold native code (`android/`, `ios/`) without a plugin crate.
10. *(2026-12-12)* `platform::android()` and `platform::ios()` give Rust the native handles.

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
- **Declarations:** the app lists what it uses in its `Cargo.toml`, under `[package.metadata.morpho]`: `permissions = ["camera"]`, with an iOS reason text such as `camera_reason = ".."`. xtask writes `<uses-permission>` into the Android manifest and the `NS*UsageDescription` keys into `Info.plist`. On iOS, a missing reason makes the system kill the app, so the build fails if one is missing.
- Desktop and the test host answer `Granted`. A test can set any answer.

## 10. The camera plugin (milestone M6)

**Moved to M6 on 2026-12-11.** The camera is a stream of frames. Once Skia draws on the GPU (M6), Morpho can draw those frames itself as textures: no copy, no hole, no synchronisation, and the preview gets rounded corners, scrims, blur and filters like any image. M5 builds the platform-view seam for the views that can't work that way. The app API below is unchanged; only the implementation moved.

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
    pub fn focus_at(&self, point: Point);     // tap to focus, in the preview's coordinates
    pub fn state(&self) -> State<CameraState>;          // Starting, Running, Error(..)
    pub async fn take_photo(&self) -> Result<Photo, CameraError>;
    pub fn frames(&self, format: FrameFormat, size: (u32, u32)) -> Frames;  // analysis, latest frame only
}

pub fn camera_preview(camera: &CameraController) -> impl View;

pub struct Photo { path: PathBuf, width: u32, height: u32 }  // a JPEG in cache_dir()
```

**The preview: frames as GPU textures**

- **Android (CameraX):** the `Preview` use case writes into a `SurfaceTexture` that Morpho owns. On the raster thread, each new frame is latched into an OpenGL external texture and wrapped as a Skia image; the GPU's sampler converts YUV to RGB. The camera's transform (rotation, mirroring for the front lens, crop) comes with each frame and is applied when drawing.
- **iOS (AVFoundation):** an `AVCaptureVideoDataOutput` delivers `CVPixelBuffer`s, which `CVMetalTextureCache` turns into Metal textures without a copy. Skia draws them, converting YUV on the GPU.
- **Pacing:** a new camera frame marks the preview node dirty, so Morpho redraws at the camera's rate (usually 30 fps), and only that node's area when nothing else changed.
- **Touches:** pinch to zoom and tap to focus are Morpho gestures on the preview node, which call `set_zoom` and `focus_at`.

**Photos.** `take_photo` uses `ImageCapture.takePicture` (Android) and `AVCapturePhotoOutput` (iOS) to write a file in the cache folder, and answers through `host_call` when it is saved. The camera closes in the background and reopens on return, from the lifecycle events the hosts already send. On iOS the session starts and stops on its own queue, never on the main thread.

**Analysis: `frames()`.** For QR codes and ML, a separate small stream (for example 640x480, luma only) goes to a worker thread, not the UI thread:

- **Latest frame only:** a one-slot channel where a new frame replaces an unread one, so analysis never builds up latency or memory.
- **Buffers returned quickly:** each frame is copied into a reused buffer and the camera's image is released at once, because CameraX stalls while an image is held.
- **No JNI per frame on Android:** Rust reads the analysis frames directly with the NDK's `AImageReader`.
- Results go back to the UI with `StateSender`.

**Gallery.** A "Camera" page: the preview filling the screen with rounded corners under a Morpho toolbar, a lens switch and a shutter button over it, the last photo shown with `image(photo.path)`, and a QR scan mode using `frames()`. It also covers the "permission denied" state with a button to `open_settings()`.

**Why not a platform view.** The version accepted on 2026-12-09 put CameraX's `PreviewView` and an `AVCaptureVideoPreviewLayer` in the hole. That works, but it brings the hole's limits (no scrim, no rounded clip on Android, the synchronisation of §14) to the one plugin that doesn't need them, and it would have been rebuilt with textures right after M6.

## 11. Limits

| Limit | Why |
|---|---|
| Nothing in Morpho can show **through** a platform view or be drawn **under** it and seen | The native view is opaque in its hole |
| A scrim or a sheet's dimming can't cover a platform view: the view is hidden while a modal layer is over it | The scrim is drawn in Morpho's surface, but the hole would show the native view undimmed |
| Rotation, skew and 3D transforms are not applied (Android also ignores opacity and scale) | Kept simple in V1; iOS maps opacity and scale |
| On Android 8 and 9, during fast scrolling, the view can trail Morpho's drawing by one frame | These versions keep the translucent `SurfaceView`, whose buffer reaches the screen apart from the window (§14) |
| While a platform view is on screen, the whole surface is alpha-blended | The cost of translucency. It is small on modern GPUs and ends when the last platform view goes |
| While a platform view is on screen on Android 10+, Morpho's frame goes through the window's renderer | One full-screen textured draw per frame, no copy (§14). It ends when the last platform view goes |

## 12. Phases

These are milestone **M5**. Each phase is its own branch and pull request into `phase/m5`, with tests, a gallery page, a check on the phone and a docs update; `phase/m5` goes to `staging` with the maintainer's approval (CONTRIBUTING.md).

1. **M5a, core seam.** `platform_view`, `PlatformViewOp` delivered with its frame (§14), `DrawCmd::Hole`, hit transparency, the test host and the desktop placeholder. Core tests.
2. **M5b, Android host.** `MorphoRootLayout` with input moved into it, `MorphoPlatformViews`, the image path and the switch to it, the Android 8 and 9 fallback, touch fall-through (next JNI protocol version). Checked with a plain coloured Android `View` and a `TextView` as a test factory in the gallery: scroll it, clip it, draw a button over it, put a sheet over it. The sync check passes on the A15 and the Note20.
3. **M5c, iOS host.** The same on the simulator, with Morpho's frame as layer contents while platform views exist. The sync check passes on the simulator.
4. **M5d, plugins and permissions.** It starts with the risk: a Swift package (Stripe's, which has resources) built through a generated `Package.swift` and linked into a simulator app, on CI's macOS runner. Then native dependencies in `Cargo.toml` (Gradle path on Android), native code in the app, `platform::android()` and `platform::ios()`, `app(..).plugin(..)`, the Kotlin and Swift `MorphoPlugin` base classes, typed `host_call`, `host_events`, lifecycle forwarding, R8 rules, plugin answers in the test host, the plugin API version check, Swift plugin files in the xtask iOS build, the permissions API, manifest declarations in xtask.
5. **M5e, `morpho-webview`, the first plugin.** Android's `WebView` and iOS's `WKWebView`, both system components, so nothing is downloaded. `web_view(&controller)` with `load(url)`, `go_back()` and a `state()` with the title, progress and whether it can go back. The gallery's Web page shows a page under a Morpho toolbar, with a floating button over it and a sheet opened over it. Checked on the A15, the Note20 and the iOS simulator.

The camera is not in M5: it moves to M6, after GPU rendering (§10).

M5a to M5c are M2.5 in practice: they prove the native seam with a real use instead of throwaway handlers.

## 13. Decisions

These were open questions; all were settled on 2026-12-09 as recommended.

1. **CameraX and other Maven dependencies:** xtask downloads the jars/AARs a plugin lists once and caches them, as it does for kotlinc, so the fast build path keeps working without Gradle. The download is part of phase 5. *With the camera in M6, this moves to M6; `morpho-webview` needs no download. Replaced on 2026-12-12 by §8 decision 8: Maven dependencies go through the Gradle path.*
2. **One-frame lag on Android:** accepted for V1. If it shows on a phone, the surface post will wait for the UI thread to apply that frame's ops. *Replaced on 2026-12-11 by §14: no lag on Android 10+, and this decision only for Android 8 and 9. Waiting before the post would not have helped: the `SurfaceView`'s buffer and the window reach the screen separately.*
3. **Where plugins live:** in this repository (`crates/morpho-camera`) until the API settles.
4. **Where permissions are declared:** `[package.metadata.morpho]` in the app's `Cargo.toml`; no new file.
5. **Scrims over platform views:** the platform view is hidden while a modal layer is over it. Revisit if it looks wrong on a phone.

## 14. Staying in step: synchronised composition

**Status: accepted (2026-12-11).** Replaces §13 decision 2.

### The problem

A platform view is two pictures that must move together: the hole, with everything Morpho draws around and over it, and the native view the host places in it. If they reach the screen in different displayed frames, a scroll shows it: the native view trails or leads its hole, a strip of window background opens at one edge, and the view covers Morpho's drawing at the other. At a fling speed of 1,000 px/s that strip is about 16 px wide at 60 Hz and 8 px at 120 Hz. Transitions (a page sliding in with a map on it) show the same tear.

### What the hosts do today

The first version of §5 and §6 assumed things the code does not do:

- **Android.** Morpho has no raster thread yet (architecture.md §8 plans one). Each frame is recorded and drawn on the main thread, in the NDK choreographer callback, with Skia's CPU raster straight into the `SurfaceView`'s buffer, then posted. That buffer goes to the system compositor on its own path. Native views move with the window's next frame, which the window's render thread draws into a different buffer. The two paths are independent, so nothing makes them land on the same vsync. Holding the post back, the old decision 2, does not change that.
- **iOS.** Also the main thread: Skia's CPU raster into a shared `MTLBuffer`, a blit into the drawable, then `commandBuffer.presentDrawable(..)`. A drawable presented that way is shown as soon as the GPU is done, outside Core Animation transactions, so wrapping the view moves in a `CATransaction` does not hold the Metal frame back.

### The rule in core

- A frame's `PlatformViewOp`s are handed to the host **with that frame's display list, in one call**. They are never queued for a later turn.
- The host draws and presents the frame, then applies the ops, **in the same main-thread turn**. Nothing in between posts a message, waits for another thread or returns to the run loop.
- Each `Place` carries the frame number, for logs and the sync check below.

The rule is about frames, not threads, so it still holds when the raster thread arrives.

### Android: Morpho's frame in the window (Android 10+)

While platform views exist, Morpho draws into an `ImageReader` that `MorphoImageView` shows in the window (§5). One main-thread turn then does:

1. Rust records the frame and draws it into the reader's `Surface` (`lock`, Skia, `unlockAndPost`), the same code as for the `SurfaceView`.
2. `MorphoImageView.frame()` acquires the image that was just posted, wraps its `HardwareBuffer` in a `Bitmap` and invalidates itself.
3. `MorphoPlatformViews.apply(ops)` sets each native view's translation, size, clip, outline and visibility.
4. The next traversal records both, and the window's render thread draws them into **one window buffer**. They cannot reach the screen apart, whatever the timing.

**Buffers.** The reader has 3 images: one Rust draws into, one the render thread may still be sampling, one on screen. An image is closed only after a later window frame has been committed (`registerFrameCommitCallback`), never while the render thread could still read it.

**Native views that are `SurfaceView`s** (some map and video SDKs): their content is theirs and needs no sync, and Android moves their surface with the window frame that moved the view. To confirm on the A15 and the Note20 with the sync check, using a `SurfaceView` test factory. If one trails, the plugin uses the SDK's `TextureView` mode where it has one.

**Cost.** While a platform view is on screen, the window's renderer draws one full-screen textured quad per frame: no copy and no upload. Morpho's frame reaches the screen through the window, like any Android view, instead of through its own layer. The `SurfaceView`'s buffers are released in this mode, so memory stays about the same.

**Why this technique.** It is the one Flutter's hybrid composition uses on Android (`FlutterImageView`: an `ImageReader` drawn in `onDraw`). Flutter's cost there was moving its raster work onto the platform thread, which lowered its frame rate. Morpho already draws on the main thread, so it pays nothing for that.

| Option | In step? | Needs | Verdict |
|---|---|---|---|
| `SurfaceView`, post held until the ops are applied (old decision 2) | No: the buffer and the window still reach the screen separately | API 26 | Rejected |
| `TextureView` for Morpho | Usually: its new frame reaches the window through a main-thread message, which can come after the traversal that moves the views | API 26 | Rejected: depends on message order |
| **`ImageReader` shown by a `View`** | **Yes: one window buffer** | **API 29** | **Chosen** |
| `SurfaceSyncGroup` | Yes | API 34 | Rejected: made for occasional syncs such as a resize; per-frame use is unproven |
| Morpho's buffer in a `SurfaceControl` transaction applied with the window's draw (`AttachedSurfaceControl.applyTransactionOnDraw`) | Yes, and Morpho keeps its own layer | API 31 | Kept for the raster thread (below) |

**Android 8 and 9** keep the translucent `SurfaceView` (§5). There, the view can be one frame apart from its hole; this is the only case left for the old decision 2. Both test phones run Android 13 and 14.

### iOS: Morpho's frame as layer contents

The same idea as on Android: while platform views exist, Morpho's frame leaves its own presentation path and becomes an ordinary layer property, so Core Animation commits it with the views.

**The layers.** `MorphoMetalView` gets a plain `CALayer`, `contentsLayer`, above the Metal layer and the same size. While platform views exist, the Metal layer is hidden and `contentsLayer` shows the frame. Otherwise `contentsLayer` is empty and hidden, and nothing changes from today.

**One `CADisplayLink` tick:**

1. Rust records the frame and Skia's CPU raster draws it straight into an `IOSurface` (BGRA, locked for writing, then unlocked). Today the raster writes into a shared `MTLBuffer` that is then blitted; here there is no blit and no Metal command buffer.
2. Inside `CATransaction.setDisableActions(true)`, the host sets `contentsLayer.contents` to that surface, then applies the frame's ops to the native views.
3. The run loop commits the transaction: Morpho's frame and the views' new frames reach the screen together.

**Surfaces.** A pool of 3 `IOSurface`s, used in turn: Core Animation does not show a change when `contents` is set to the same surface twice, and a surface may still be on screen while the next frame is drawn. A surface is reused only after two later commits.

**Fallback.** Showing an `IOSurface` as `contents` is widely used (WebKit, Firefox) but not documented by Apple, and developers report that it depended on the device with non-RGB formats; Morpho's frames are BGRA. The sync check runs on the simulator and on an iPhone. If a device does not show the surface, the host wraps the same pixels in a `CGImage` instead, which costs one copy per frame but behaves the same way in the transaction.

**Cost.** No GPU work for Morpho's frame in this mode: Core Animation composites the surface directly. The blit and the Metal drawable of the normal path are skipped, and the surfaces take about the same memory as the drawables.

**Why not `presentsWithTransaction`.** It also syncs a Metal drawable with the transaction, but it changes Metal's presentation for the whole layer and is reported to make frame pacing uneven (decision 2). The `contents` path keeps the normal Metal path untouched and switches only while platform views exist.

### When the raster thread arrives

architecture.md §8 plans a GPU raster thread, built in milestone M6. Frames will then be presented off the main thread, and both hosts need another way to keep the rule:

- **Android:** the raster thread puts Morpho's buffer in a `SurfaceControl` transaction, and the main thread applies it with the window's next draw (`applyTransactionOnDraw`, Android 12+), next to the view moves. Older versions wait for the raster thread while platform views are on screen.
- **iOS:** the raster thread renders with Metal into an `IOSurface`-backed texture, and the main thread sets it as `contentsLayer.contents` with the views' moves once that frame is done, so the `contents` path stays.

That choice is made with the raster thread. Nothing in core or in plugins changes.

### Measuring it: the sync check

- **Gallery page.** A test factory view, plain green, inside a scroll, on a page whose window background is pure blue. Morpho draws a 2 px magenta frame exactly around the hole.
- **`cargo xtask android sync-check`** opens that page, flings it with `adb shell input swipe` while `adb shell screenrecord` records, then reads every recorded frame. A frame is **out of step** if blue shows inside the magenta frame (the hole moved, the view did not) or green shows outside it (the reverse). It prints the frames recorded, the frames out of step, the widest gap in pixels and the frame-time spread.
- **`cargo xtask ios sync-check`** does the same with `xcrun simctl io booted recordVideo` on the simulator. On an iPhone, a screen recording is passed to the same reader.
- Reading the video needs `ffmpeg` on the developer's machine. It is not a build dependency: the command says how to install it when it is missing.
- **Passes when** 10 flings show no frame out of step on the A15, the Note20 and the iOS simulator. The Android 8 and 9 fallback is measured on an emulator, to document its lag.

### Decisions

Answered on 2026-12-11: 1, 3, 4, 5 and 6 accepted as recommended; 2 reworked, then accepted.

1. **Android:** the image path on Android 10+, the translucent `SurfaceView` with up to one frame of lag on Android 8 and 9. *Accepted.*
2. **iOS:** `presentsWithTransaction` only while platform views exist was rejected. Instead, Morpho's frame goes into a layer's `contents` as an `IOSurface` while platform views exist, as on Android. *Accepted.*
3. **The rule in core** (ops travel with their frame and are applied in the same turn) is fixed now; how each host keeps it with a raster thread is decided with the raster thread. *Accepted.*
4. **Input moves to `MorphoRootLayout` for every app,** not only while platform views exist, so there is one input path. *Accepted.*
5. **The sync check** as xtask commands using `ffmpeg` when installed, and part of M5b's and M5c's checks. *Accepted.*
6. **The camera moves to M6** with GPU textures (§10), and **`morpho-webview` is M5's first plugin** (§12): it needs no download and proves platform views where they are really needed. *Accepted.*
