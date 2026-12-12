# Native bindings: any Android or iOS library, from Rust: design

**Status: proposed (2026-12-12).** Nothing here is built yet. The decisions to settle are in §9.

A Morpho developer should be able to add an Android or iOS library to the project and call it from Rust, without writing Kotlin or Swift. At build time, xtask reads the library, generates Rust APIs for the parts the app uses, generates whatever Kotlin or Swift glue the platform requires, and registers it with the host. The developer writes Rust; Morpho does the rest.

This builds on the plugin design ([platform-views.md](platform-views.md) §8): the generated glue uses the same `MorphoPlugin` registration, `host_call` and `host_events` machinery. Writing Kotlin or Swift by hand stays possible, as the escape hatch.

## Contents

1. [What app code looks like](#1-what-app-code-looks-like)
2. [Prior art](#2-prior-art)
3. [The pipeline](#3-the-pipeline)
4. [Android](#4-android)
5. [iOS](#5-ios)
6. [Integration that isn't an API](#6-integration-that-isnt-an-api)
7. [Limits](#7-limits)
8. [Phases](#8-phases)
9. [Decisions to settle](#9-decisions-to-settle)

## 1. What app code looks like

The app declares the libraries and the classes it calls:

```toml
[package.metadata.morpho.android]
dependencies = ["com.google.firebase:firebase-messaging:24.1.0"]
bind = ["com.google.firebase.messaging.FirebaseMessaging"]

[package.metadata.morpho.ios]
packages = [{ url = "https://github.com/firebase/firebase-ios-sdk", from = "11.0.0", products = ["FirebaseMessaging"] }]
bind = ["FIRMessaging"]
```

After `cargo xtask android build` or `ios build`, the generated APIs are in the `native` module of the app's crate:

```rust
#[cfg(target_os = "android")]
async fn push_token() -> Result<String, NativeError> {
    use native::android::com::google::firebase::messaging::FirebaseMessaging;
    FirebaseMessaging::get_instance()?.get_token().await   // a Play Services Task, awaited
}

#[cfg(target_os = "ios")]
async fn push_token() -> Result<String, NativeError> {
    use native::ios::FirebaseMessaging::FIRMessaging;
    FIRMessaging::messaging().token().await                 // a completion handler, awaited
}
```

The bindings are per platform, because the libraries are. A common API over both (`push::token()`) is ordinary Rust, written once by the app or by a shared `morpho-*` crate.

## 2. Prior art

The idea is proven on both platforms, by other languages:

- **Dart, Android: JNIgen.** Generates type-safe Dart bindings from compiled JAR and AAR files, through JNI. Kotlin `suspend` functions become async methods, by reading Kotlin's metadata. Java interfaces can be implemented in Dart, through a generated proxy. Global references are limited (50,000), so wrappers must be released.
- **Dart, iOS: FFIgen and swift2objc.** FFIgen generates bindings from Objective-C headers. For Swift, Dart's tooling generates an `@objc` wrapper around the Swift API and then binds the wrapper's Objective-C header; direct Swift interop is still experimental.
- **Kotlin Multiplatform, iOS.** cinterop generates Kotlin bindings from Objective-C headers. Pure Swift dependencies are not supported. JetBrains' Swift package import is in alpha, and RevenueCat notes that a Swift package gives cinterop nothing to read, since Swift has no headers.
- **Qt 6.12, Android: QtJenny.** Generates C++ for Java APIs, including callbacks that implement a Java interface (through `java.lang.reflect.Proxy`) or extend a Java class.
- **Rust: java-spaghetti.** Generates Rust bindings from `.jar` files, as "mini-bindings" tailored to one project rather than whole-API crates. A fork, java-oxide, says it is stale on newer Rust versions.
- **Rust: objc2's header-translator.** The tool that generates the `objc2-*` framework crates from Apple's headers. Morpho's iOS host already uses those crates.
- **.NET MAUI.** Microsoft now recommends "Native Library Interop": a thin Kotlin or Swift wrapper that exposes only what the app needs, because traditional generated bindings need frequent manual fixes. Generated bindings work reliably on such simple wrappers.

The lesson from .NET: generating bindings for a whole SDK, then fixing them by hand, does not last. Morpho generates only the API the app lists (§3), from the exact library version, at every build where something changed, with nothing edited by hand. For what the generator can't express, Morpho generates the thin wrapper itself, which is the step .NET leaves to the developer.

## 3. The pipeline

`cargo xtask android|ios build` runs these steps before compiling Rust. Each step is cached by a hash of its inputs, so an unchanged project skips them.

1. **Resolve.** Android: Gradle resolves the Maven coordinates and their transitive dependencies, and xtask only reads the resulting list of JARs and AARs. iOS: xtask writes a `Package.swift` for the declared packages and builds it with `xcodebuild` (the risk M5d proves first, platform-views.md §12).
2. **Read the API.** Android: `.class` files and Kotlin metadata from the JARs and the AARs' `classes.jar`. iOS: the Objective-C headers of the built frameworks, and `.swiftinterface` files for Swift-only modules.
3. **Select.** Only the classes listed in `bind`, plus the types their public methods use, transitively, up to a depth limit; types beyond it become opaque handles. This keeps generated code and compile time proportional to what the app uses.
4. **Generate Rust** in `target/morpho/native/<platform>/`, included by the app as its `native` module. Names follow Rust conventions (`getToken` becomes `get_token`), nullable types become `Option`, exceptions and `NSError` become `Result`, and async shapes become `async fn` (§4, §5).
5. **Generate glue** where the platform needs real classes: Kotlin or Java subclasses and adapters on Android, `@objc` Swift wrappers on iOS. They are compiled with the app and register themselves with the host through `MorphoPlugin`, so the developer never sees them.
6. **Build** as today.

The generated code is not committed and not edited. A wrong binding is fixed in the generator, or worked around with hand-written Kotlin or Swift (the escape hatch).

## 4. Android

- **Calls.** Through JNI, on the calling thread; methods that touch views must be called on the main thread, which the generated code checks in debug builds.
- **Objects.** Each Java object is held by a global reference, released when the Rust value drops. Android limits global references, so long-lived collections of Java objects are avoided.
- **Async.** Kotlin `suspend` functions (found through Kotlin's metadata) and Play Services `Task`s become `async fn`: generated glue attaches a continuation or a listener that completes a Rust future.
- **Callbacks.** A Java interface is implemented by a Rust closure or trait object, through `java.lang.reflect.Proxy`, as JNIgen and QtJenny do. An abstract class (`FirebaseMessagingService`, `ContentObserver`) can't be proxied, so xtask generates a Kotlin subclass that forwards each overridden method to Rust.
- **Kotlin features.** Companion objects, top-level functions, default arguments (one Rust method per useful arity) and nullability are read from Kotlin's metadata. `Flow` becomes a Rust `Stream` in a later phase.
- **R8.** Every class and member the bindings reach is kept with generated `-keep` rules.

## 5. iOS

- **Objective-C APIs** (most SDKs, including Firebase): the headers are translated to `objc2` bindings, the same way the `objc2-*` framework crates are made. Completion handlers become `async fn`; `NSError**` parameters become `Result`; delegate protocols are implemented by Rust types through `objc2`'s class declarations.
- **Swift-only APIs** (StoreKit 2, many recent SDKs): Rust can't call Swift directly. xtask reads the module's `.swiftinterface`, generates a Swift wrapper class with `@objc` methods for each listed declaration, compiles it with the app, and binds the wrapper's generated header like any Objective-C API. This is swift2objc's approach. Supported first: classes, methods and properties with simple types, `async` functions, optional values, errors. Generic types, structs with methods, enums with associated values and protocols with associated types are bound only where a simple projection exists, otherwise skipped with a warning naming the declaration.
- **Threads.** UIKit calls stay on the main thread; Swift `async` functions are awaited on a task the wrapper starts, and the result returns to the UI thread like a `host_call` answer.

## 6. Integration that isn't an API

Calling a library is part of the work. Many SDKs also need things that are not calls. Firebase Messaging, for example, needs a service declared in the Android manifest, its `google-services.json` turned into resources, and on iOS the APNs token, an entitlement and `GoogleService-Info.plist`. Bindings don't cover these. Morpho handles them with declarations in `Cargo.toml` that xtask turns into manifest entries, generated subclasses, resources and entitlements:

```toml
[package.metadata.morpho.android]
services = [{ extends = "com.google.firebase.messaging.FirebaseMessagingService", handler = "push::on_message" }]
resources = ["google-services.json"]

[package.metadata.morpho.ios]
entitlements = { "aps-environment" = "development" }
resources = ["GoogleService-Info.plist"]
```

For common SDKs, a shared crate (`morpho-firebase`) can carry these declarations and the Rust facade, so an app only adds the crate.

## 7. Limits

| Limit | Why |
|---|---|
| Some Swift-only declarations are skipped | They have no `@objc` projection (§5). The escape hatch is a hand-written Swift wrapper |
| The first build after adding a library is slower | Resolution, reading and generation; later builds use the cache (§3) |
| Bindings follow the library's design, not Rust's | They are thin and per platform. A Rust-shaped, cross-platform API is a facade on top (§1) |
| Global references are limited on Android | Holding thousands of Java objects at once fails (§4) |
| The generator is a large, permanent piece of Morpho | JNIgen has been developed for years and still has breaking changes; Morpho takes on the same kind of work |

## 8. Phases

1. **Spike, Android.** Generate a binding for `FirebaseMessaging.getInstance().getToken()` from the resolved AARs, call it from a Morpho example and print the token on the A15. Start from java-spaghetti's class reader, or `cafebabe`. Measures generation and compile time.
2. **Spike, iOS.** The same through objc2's header-translator on FirebaseMessaging's headers, in the simulator, on CI's macOS runner. Needs M5d's Swift package step.
3. **Android generator:** calls, objects, async, interface callbacks, generated subclasses, R8 rules, the `services` and `resources` declarations.
4. **iOS generator, Objective-C:** calls, async, delegates, entitlements and resources.
5. **iOS generator, Swift-only:** generated `@objc` wrappers.
6. **`morpho-firebase`** as the first shared crate built only on generated bindings.

After M5d, which brings native dependencies and the plugin registration this builds on.

## 9. Decisions to settle

1. **Generated bindings are Morpho's main path to native libraries;** hand-written Kotlin and Swift in the app stays as the escape hatch. *Recommended.*
2. **Only listed classes are bound** (`bind` in `Cargo.toml`), with their dependent types to a depth limit. *Recommended.*
3. **Morpho writes its own generator in Rust,** starting from java-spaghetti's class reading and objc2's header-translator, rather than depending on Dart's tools. *Recommended.*
4. **Swift-only APIs through generated `@objc` wrappers,** after the Objective-C path works. *Recommended.*
5. **Non-API integration through `Cargo.toml` declarations** (`services`, `resources`, `entitlements`). *Recommended.*
6. **Where it goes in the roadmap:** its own milestone after M5, starting with the two spikes. Before or after M6 (GPU) is the maintainer's call; the spikes can run during M5 since they only need M5d's dependency step.
