//! Android host (docs/hosts.md). A thin Kotlin layer (`android/`, package
//! `dev.morpho`) owns the `Activity` and a `SurfaceView` and forwards the
//! surface, touches, density and lifecycle to Rust over JNI. Rust runs the app
//! on the main thread, schedules frames with `AChoreographer` only when
//! something changed, and draws with Skia's CPU raster path into the window.
//!
//! An app crate (a `cdylib`) declares its root view with:
//!
//! ```ignore
//! morpho_android::main!(my_app);   // fn my_app() -> impl View
//! ```
//!
//! which defines the `Java_dev_morpho_MorphoNative_*` functions the Kotlin
//! side calls. Its manifest names the library for `MorphoActivity` to load.
//!
//! The app is a plain Rust crate, so existing crates work as they do anywhere:
//!
//! - [`ndk_context`] holds the `JavaVM` and the application `Context`, which
//!   crates that call Android APIs look up (`cpal`, `webbrowser`, `keyring`,
//!   anything built on the `jni` crate).
//! - `log` records go to Logcat, tagged with their target; `println!`,
//!   `eprintln!` and `dbg!` go there too, tagged `stdout`.
//! - `cargo xtask android run --debug` attaches LLDB (docs/debugging.md).

/// The JNI protocol spoken with the Kotlin host. Must equal
/// `MorphoNative.PROTOCOL_VERSION`; bump both when a native signature or its
/// meaning changes.
pub const PROTOCOL_VERSION: i32 = 13;

/// Defines the JNI entry points of `dev.morpho.MorphoNative` for an app whose
/// root view comes from `root` (a function returning `impl View`). Expands to
/// nothing on other targets.
#[macro_export]
macro_rules! main {
    ($root:expr) => {
        #[cfg(target_os = "android")]
        const _: () = {
            use $crate::jni::{
                jboolean, jclass, jfloat, jint, jintArray, jlong, jobject, jstring, JNIEnv,
            };

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeCreate(
                env: *mut JNIEnv,
                _class: jclass,
                context: jobject,
                density: jfloat,
            ) -> jint {
                // SAFETY: called by the JVM with a live env and Context.
                // `$root` runs inside `create`, after the app's folders are set:
                // `app(..).provide(Db::open("notes.db"))` opens its file there.
                unsafe { $crate::create(env, context, || $root, density) }
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeSurfaceChanged(
                env: *mut JNIEnv,
                _class: jclass,
                surface: jobject,
            ) {
                // SAFETY: called by the JVM with a live env and Surface.
                unsafe { $crate::surface_changed(env, surface) }
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeSurfaceDestroyed(
                _env: *mut JNIEnv,
                _class: jclass,
            ) {
                $crate::surface_destroyed()
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeTouch(
                _env: *mut JNIEnv,
                _class: jclass,
                action: jint,
                x: jfloat,
                y: jfloat,
            ) {
                $crate::touch(action, x, y)
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeDensity(
                _env: *mut JNIEnv,
                _class: jclass,
                density: jfloat,
            ) {
                $crate::density(density)
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeInsets(
                _env: *mut JNIEnv,
                _class: jclass,
                left: jint,
                top: jint,
                right: jint,
                bottom: jint,
            ) {
                $crate::insets(left, top, right, bottom)
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeAppearance(
                env: *mut JNIEnv,
                _class: jclass,
                dark: jboolean,
                palettes: jintArray,
                font_scale: jfloat,
                reduce_motion: jboolean,
            ) {
                // SAFETY: `env` is the live JNI env of this call and
                // `palettes` a Java int array or null.
                unsafe {
                    $crate::appearance(env, dark != 0, palettes, font_scale, reduce_motion != 0)
                }
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeLocale(
                env: *mut JNIEnv,
                _class: jclass,
                locale: jstring,
                utc_offset: jint,
            ) {
                // SAFETY: `env` is the live JNI env of this call and
                // `locale` a Java string.
                unsafe { $crate::locale(env, locale, utc_offset) }
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeLifecycle(
                _env: *mut JNIEnv,
                _class: jclass,
                state: jint,
            ) {
                $crate::lifecycle(state)
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeDestroy(
                _env: *mut JNIEnv,
                _class: jclass,
            ) {
                $crate::destroy()
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeKeyboardInset(
                _env: *mut JNIEnv,
                _class: jclass,
                bottom: jint,
            ) {
                $crate::keyboard_inset(bottom)
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeImeConfig(
                env: *mut JNIEnv,
                _class: jclass,
                session: jlong,
            ) -> jintArray {
                // SAFETY: called by the JVM with a live env.
                unsafe { $crate::ime_config(env, session) }
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeImeText(
                env: *mut JNIEnv,
                _class: jclass,
                session: jlong,
            ) -> jstring {
                // SAFETY: called by the JVM with a live env.
                unsafe { $crate::ime_text(env, session) }
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeImeState(
                env: *mut JNIEnv,
                _class: jclass,
                session: jlong,
            ) -> jintArray {
                // SAFETY: called by the JVM with a live env.
                unsafe { $crate::ime_state(env, session) }
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeImeEdit(
                env: *mut JNIEnv,
                _class: jclass,
                session: jlong,
                op: jint,
                text: jstring,
                a: jint,
                b: jint,
            ) -> jboolean {
                // SAFETY: called by the JVM with a live env and a String or null.
                unsafe { $crate::ime_edit(env, session, op, text, a, b) }
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeAccessibilityEnabled(
                _env: *mut JNIEnv,
                _class: jclass,
                enabled: jboolean,
            ) {
                $crate::accessibility_enabled(enabled != 0)
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeAccessibilityNodes(
                env: *mut JNIEnv,
                _class: jclass,
            ) -> jstring {
                // SAFETY: called by the JVM with a live env.
                unsafe { $crate::accessibility_nodes(env) }
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeAccessibilityAction(
                _env: *mut JNIEnv,
                _class: jclass,
                id: jlong,
                action: jint,
            ) -> jboolean {
                $crate::accessibility_action(id, action) as jboolean
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeCallback(
                env: *mut JNIEnv,
                _class: jclass,
                id: jlong,
                code: jint,
                data: jintArray,
                text: jstring,
            ) {
                // SAFETY: called by the JVM with a live env, an int[] or
                // null, and a String or null.
                unsafe { $crate::platform::platform_callback(env, id, code, data, text) }
            }

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeBack(
                _env: *mut JNIEnv,
                _class: jclass,
            ) -> jboolean {
                $crate::back() as jboolean
            }
        };
    };
}

/// Calls into the Android platform, for Morpho's plugin crates.
#[cfg(target_os = "android")]
pub use host::platform;
#[cfg(target_os = "android")]
pub use host::{
    accessibility_action, accessibility_enabled, accessibility_nodes, appearance, back, create,
    density, destroy, ime_config, ime_edit, ime_state, ime_text, insets, keyboard_inset, lifecycle,
    locale, surface_changed, surface_destroyed, touch,
};
#[cfg(target_os = "android")]
#[doc(hidden)]
pub use jni_sys as jni;

#[cfg(target_os = "android")]
mod host;
