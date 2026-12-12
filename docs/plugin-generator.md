# Plugin generator: any Android or iOS library, used from Rust: design

**Status: approach accepted (2026-12-12): Morpho generates plugins, not bindings.** Nothing here is built yet. The other decisions in §8 are still to settle. This replaces the generated-bindings idea discussed the same day.

A Morpho developer adds an Android or iOS library to the project, and Morpho **generates a plugin** for it: the Kotlin and Swift that call the library, and a typed Rust API over them. The developer registers the plugin in Rust, in the app's shared entry point, as an Android developer would in an `Activity` or an iOS developer in an `AppDelegate`, and calls it from Rust. They never write Kotlin or Swift.

It works like Entity Framework migrations: a command reads the source of truth and writes ordinary, readable files into the project (a `plugins/` folder), which are committed, reviewed and run like any other code. When the library changes, the command is run again and git shows what changed.

## Contents

1. [At the root: what each platform allows](#1-at-the-root-what-each-platform-allows)
2. [What the developer does](#2-what-the-developer-does)
3. [What is generated](#3-what-is-generated)
4. [What crosses the boundary](#4-what-crosses-the-boundary)
5. [Updating a plugin](#5-updating-a-plugin)
6. [Compared with bindings](#6-compared-with-bindings)
7. [Phases](#7-phases)
8. [Decisions to settle](#8-decisions-to-settle)

## 1. At the root: what each platform allows

There are only three doors from native code into a platform library:

| Door | What it reaches | Limit |
|---|---|---|
| **JNI** (Android) | Any Java or Kotlin class, by name, at run time | Untyped; every call is looked up by string; R8 renames or removes what it can't see is used; Kotlin features (`suspend`, default arguments, companions) are compiler conventions JNI knows nothing about |
| **Objective-C runtime** (iOS) | Any Objective-C class and method, by selector, at run time | Untyped; nothing for Swift-only APIs |
| **The platform's own compiler** (kotlinc, swiftc) | Everything, including Swift-only APIs, `suspend`, generics, default arguments | Needs source code in that language |

Bindings (what JNIgen, cinterop or objc2 do) work through the first two doors and must re-describe, in the caller's language, every type and convention of the library. That is why they are large and fragile, and why Swift-only APIs stay out of reach: Swift has no run-time door, only its compiler.

The third door has none of those limits, and it is the one every Android and iOS developer already uses. So Morpho uses it: it **generates Kotlin and Swift source**, the platform compilers check it against the real library, and only plain values cross between that code and Rust, through the one channel the hosts already have (`host_call` and `host_events`, [platform-views.md](platform-views.md) §8). Morpho never re-describes a library's types in Rust.

## 2. What the developer does

**1. Add the library.**

```sh
cargo xtask plugin add messaging \
    --android com.google.firebase:firebase-messaging:24.1.0 --android-api FirebaseMessaging \
    --ios https://github.com/firebase/firebase-ios-sdk@11.0.0:FirebaseMessaging --ios-api Messaging
```

xtask resolves the library (Gradle on Android, a generated `Package.swift` on iOS), reads the public API of the classes named in `--*-api`, and writes `plugins/messaging/` (§3). The dependency itself is recorded in `plugins/messaging/plugin.toml`, so the app's `Cargo.toml` doesn't change.

**2. Register it, in Rust, in the app's entry point.** The hosts forward the `Activity` and `AppDelegate` callbacks to a Rust entry point shared by both platforms:

```rust
mod plugins;   // the generated folder

#[morpho::app]
fn app() -> App {
    App::new(root)
        .plugin(plugins::messaging::plugin())
        .on_open_url(|url| router().open(url))
}
```

**3. Use it.**

```rust
let token = plugins::messaging::get_token().await?;
plugins::messaging::subscribe_to_topic("news").await?;
let mut messages = plugins::messaging::messages();        // a Stream
```

## 3. What is generated

```
plugins/messaging/
├── plugin.toml                ← the libraries, versions and selected API; the input to regeneration
├── api.snapshot.json          ← the API as read at generation time (like EF's model snapshot)
├── mod.rs                     ← the typed Rust API, over host_call and host_events
├── android/MessagingPlugin.kt ← a MorphoPlugin that calls the library
├── ios/MessagingPlugin.swift  ← the same for iOS
└── custom/                    ← the developer's own additions; never touched by the generator
```

For each public method of the selected classes, the generator writes one Kotlin branch, one Swift branch and one Rust function. For `getToken`:

```kotlin
// android/MessagingPlugin.kt (generated)
"get_token" -> FirebaseMessaging.getInstance().token
    .addOnSuccessListener { reply.ok(Params.of("value" to it)) }
    .addOnFailureListener { reply.error(it) }
```

```swift
// ios/MessagingPlugin.swift (generated)
case "get_token":
    Messaging.messaging().token { token, error in
        if let error { reply.error(error) } else { reply.ok(["value": token ?? ""]) }
    }
```

```rust
// mod.rs (generated)
pub async fn get_token() -> Result<String, PluginError> {
    host_call::<_, Value<String>>("messaging", "get_token", &()).await.map(|v| v.value)
}
```

The generator knows a fixed set of **API shapes** and writes the native code for each:

| Shape in the library | Generated native code | Rust API |
|---|---|---|
| Method returning a value | Call, `reply.ok(value)` | `async fn` |
| Play Services `Task`, Kotlin `suspend`, completion handler, Swift `async` | Listener, coroutine, closure or `Task {}` that replies | `async fn` |
| Thrown exception, `NSError`, Swift `throws` | `reply.error(..)` | `Err(PluginError)` |
| Listener or delegate set on an object | An implementation that calls `host.emit(..)` | `Stream` |
| Abstract or open class, interface, protocol the app passes to the library (`LocationCallback`, `WebViewClient`, a delegate) | A subclass or conformance that forwards each method to Rust (§3a) | Handlers: event, sync or async |
| Component the system creates by itself (`FirebaseMessagingService`, a `BroadcastReceiver`, a Worker) | A subclass, its manifest entry, and a headless start of Rust (§3b) | `#[morpho::handler]` functions |
| Object returned and used later (a session, a player) | Kept native in a handle table | An opaque `Handle<T>` passed back to later calls |

A declaration that fits no shape is **not** generated; it is listed in `plugin.toml` under `skipped`, with the reason. The developer can add it by hand in `custom/`, the escape hatch.

The Android and iOS halves have the same Rust API only where the libraries match. Where they differ, each function is generated under `#[cfg(target_os = ..)]`, and a common function is written in `custom/` in Rust.

### 3a. Subclasses and delegates the app creates

Many libraries take an object the app must create: an abstract class (`LocationCallback`), an open class with methods to override (`WebViewClient`), an interface, or on iOS a delegate protocol. The generator writes the subclass or conformance in Kotlin or Swift, and each overridden method calls Rust. What it calls depends on the method:

| The method | Generated forwarding | Rust side |
|---|---|---|
| Returns nothing (`onLocationResult`) | `host.emit(..)` | A `Stream`, or a closure given at creation |
| Returns a value the library needs now (`shouldOverrideUrlLoading` returns a `Boolean`) | A **synchronous** call into Rust, on the calling thread | A closure `Fn(Args) -> R + Send` |
| Receives a completion handler to call later (many iOS delegates) | Keeps the handler, calls it when Rust answers | An `async` closure |

Synchronous calls run the Rust closure on the thread the library calls from. On the main thread, which is Morpho's UI thread, the closure may read state. On another thread, the closure is `Send` and does not touch UI state; it must answer quickly. If no closure was given, the generated method keeps the library's default behaviour (it calls `super`, or returns the documented default).

```rust
let callback = plugins::location::LocationCallback::new()
    .on_location_result(|result| update_position(result));      // event
let client = plugins::web::WebViewClient::new()
    .should_override_url_loading(|req| !req.url.starts_with("https://pay."));  // sync, returns bool
```

### 3b. Components the system creates

Some classes are never created by the app: the system creates them, by the name in the manifest, sometimes **when the app isn't running**. `FirebaseMessagingService` is the typical case: a push arrives, Android starts the process, creates the service and calls `onMessageReceived`, with no activity and no UI. Services, `BroadcastReceiver`s, `ContentProvider`s and WorkManager `Worker`s work the same way.

The generator writes three things for such a component:

1. **The subclass,** which forwards each overridden method to Rust as in §3a.
2. **Its manifest entry** (with the library's intent filters and permissions), merged into the app's manifest at build time.
3. **A headless start.** The subclass loads Morpho's native library and starts the Rust runtime **without the UI**: no window, no component tree, only the background executor and the I/O crates (storage, SQLite, HTTP). Then it calls the Rust handler.

Because the app's `App` builder runs only with the UI, handlers for system components are registered statically, so they exist from the first instruction of a cold start:

```rust
#[morpho::handler(plugins::messaging::MessageReceived)]
async fn on_message(msg: plugins::messaging::RemoteMessage) {
    db().insert(&msg)?;                         // works without UI
    notifications::show(&msg.title, &msg.body);
}
```

`#[morpho::handler]` places the function in a link-time registry that the headless start reads; if the UI is running, the same handler runs on the existing runtime. The system's time limits still apply (a message service has a few seconds; long work goes to a `Worker`), and the generated code documents them on each handler.

**On iOS** most of these are delegate protocols on objects that exist while the app runs (the notification center's delegate, the app delegate's push callbacks), so §3a covers them: the host's Swift files forward them to Rust. The exception is code iOS runs in **another process**, an app extension such as a Notification Service Extension that edits a push before it is shown. That needs its own small app target linking the Rust library; xtask can generate it, in a later phase (§7).

**What stays skipped:** `final` classes (they can't be subclassed, and libraries don't ask for them), constructors that need objects the generator can't build from values, and methods whose parameters fit no shape. Each is listed in `plugin.toml` with the reason.

## 4. What crosses the boundary

Only values: strings, numbers, booleans, lists, maps, and plain data types (Kotlin data classes, Swift structs with stored properties), encoded with `serde` into the hosts' `Params` ([platform-views.md](platform-views.md) §8). Objects never cross: they stay on the native side, and Rust holds a handle. This is what keeps the generated code small and the boundary stable: it is the same few message types for every library, whatever the library's own types are.

The cost is one message per call instead of a direct call. That is fine for SDK work (tokens, payments, sign-in, analytics), which is not called thousands of times per frame. Hot paths (camera frames, audio buffers) stay in dedicated plugins such as M6's camera, which pass buffers.

## 5. Updating a plugin

`cargo xtask plugin update messaging --android ..:24.2.0` re-reads the library, compares with `api.snapshot.json`, rewrites the generated files and prints what changed: methods added, removed or with new signatures. Git shows the diff, as with a new migration, and the developer reviews it like any change. Files in `custom/` are never rewritten; if they call something that disappeared, the Kotlin, Swift or Rust compiler says so.

A normal build never runs the generator: it compiles the committed files. Builds stay as fast as today, and the generator's work happens only when a library is added or updated.

## 6. Compared with bindings

| | Generated bindings | Plugin generator |
|---|---|---|
| What is generated | Rust types for the library's classes | Kotlin and Swift that call the library, plus a small Rust API |
| Swift-only APIs | Need an extra `@objc` wrapper layer, with gaps | Called directly by generated Swift |
| Kotlin `suspend`, defaults, generics | Re-implemented over JNI | Handled by kotlinc |
| Checked against the real library | At run time | At compile time, by the platform compilers |
| What Morpho maintains | A type translator per platform | A fixed set of shapes (§3) and their templates |
| When it runs | Every build where something changed | Only on `plugin add` and `plugin update` |
| What the developer sees | Generated code outside the project | Readable files in `plugins/`, in git |

## 7. Phases

1. **Spike.** By hand, write what the generator would produce for Firebase Messaging's `getToken`, `subscribeToTopic` and incoming messages; register it from Rust in an example and check it on the A15 and the iOS simulator. This fixes the generated shape before any generator exists. Needs M5d's plugin channel and native dependencies.
2. **The Rust entry point** (`#[morpho::app]`) with the forwarded `Activity` and `AppDelegate` callbacks, and **the headless start** with `#[morpho::handler]` (§3b), checked with a push received while the app is closed.
3. **`plugin add` on Android:** reading class files and Kotlin metadata, the shapes of §3, Kotlin and Rust templates.
4. **`plugin add` on iOS:** reading `.swiftinterface` and Objective-C headers, Swift templates. App extensions (Notification Service Extension) after that.
5. **`plugin update`** with the snapshot and the change report.

Phases 1 and 2 belong with M5d; 3 to 5 are a milestone after M5.

## 8. Decisions to settle

1. **Generate plugins (Kotlin, Swift and a Rust API), not bindings.** *Accepted (2026-12-12).*
2. **Generated files are committed in `plugins/`**, regenerated only by `plugin add` and `plugin update`, never by a normal build; `custom/` is the developer's. *Recommended.*
3. **Only values and handles cross the boundary,** through `host_call` and `host_events`. *Recommended.*
4. **A fixed set of shapes (§3);** what fits none is listed as skipped, not guessed. *Recommended.*
5. **A Rust entry point shared by both platforms** where plugins are registered and system callbacks arrive. *Recommended.*
6. **Start with the hand-written spike** for Firebase Messaging, then the generator. *Recommended.*
7. **Subclasses and delegates (§3a):** void methods become events, methods returning a value become synchronous Rust closures on the calling thread, completion handlers become async closures; without a closure, the library's default behaviour. *Accepted (2026-12-12).*
8. **System components (§3b):** generated subclass and manifest entry, a headless Rust start without UI, handlers registered with `#[morpho::handler]`. *Accepted (2026-12-12).*
