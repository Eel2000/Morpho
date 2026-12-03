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

/// The JNI protocol spoken with the Kotlin host. Must equal
/// `MorphoNative.PROTOCOL_VERSION`; bump both when a native signature or its
/// meaning changes.
pub const PROTOCOL_VERSION: i32 = 2;

/// Convert tightly packed BGRA pixels to RGBA, writing `rows` rows of `width`
/// pixels into `dst`, where each destination row starts every `dst_stride`
/// pixels (the window buffer stride can be wider than its width).
pub fn bgra_to_rgba_rows(src: &[u8], width: usize, rows: usize, dst: &mut [u8], dst_stride: usize) {
    for y in 0..rows {
        let s = &src[y * width * 4..(y + 1) * width * 4];
        let d = &mut dst[y * dst_stride * 4..y * dst_stride * 4 + width * 4];
        let (s_px, _) = s.as_chunks::<4>();
        let (d_px, _) = d.as_chunks_mut::<4>();
        for (d, s) in d_px.iter_mut().zip(s_px) {
            *d = [s[2], s[1], s[0], s[3]];
        }
    }
}

/// Defines the JNI entry points of `dev.morpho.MorphoNative` for an app whose
/// root view comes from `root` (a function returning `impl View`). Expands to
/// nothing on other targets.
#[macro_export]
macro_rules! main {
    ($root:expr) => {
        #[cfg(target_os = "android")]
        const _: () = {
            use $crate::jni::{jclass, jfloat, jint, jobject, JNIEnv};

            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_morpho_MorphoNative_nativeCreate(
                _env: *mut JNIEnv,
                _class: jclass,
                density: jfloat,
            ) -> jint {
                $crate::create($root, density)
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
        };
    };
}

#[cfg(target_os = "android")]
pub use host::{
    create, density, destroy, insets, lifecycle, surface_changed, surface_destroyed, touch,
};
#[cfg(target_os = "android")]
#[doc(hidden)]
pub use jni_sys as jni;

#[cfg(target_os = "android")]
mod host {
    use super::{bgra_to_rgba_rows, PROTOCOL_VERSION};
    use jni_sys::{jobject, JNIEnv};
    use morpho_core::app::App;
    use morpho_core::layout::Insets;
    use morpho_core::view::View;
    use morpho_core::Size;
    use morpho_skia::Renderer;
    use ndk::{hardware_buffer_format::HardwareBufferFormat, native_window::NativeWindow};
    use std::cell::{Cell, RefCell};
    use std::ffi::{c_char, c_int, c_void, CString};
    use std::sync::Once;

    // `MotionEvent` masked actions.
    const ACTION_DOWN: i32 = 0;
    const ACTION_UP: i32 = 1;
    const ACTION_MOVE: i32 = 2;
    const ACTION_CANCEL: i32 = 3;

    // `dev.morpho.Lifecycle`.
    const RESUMED: i32 = 0;

    /// The running app. Everything happens on the main thread: JNI calls from
    /// the activity and choreographer callbacks alike.
    struct Host {
        ui: App,
        renderer: Renderer,
        window: Option<NativeWindow>,
        /// Device pixels per logical pixel (`DisplayMetrics.density`).
        scale: f32,
        /// System bars and cutouts, device pixels: left, top, right, bottom.
        insets: [i32; 4],
        /// Redraw even if the app has nothing to recompose (new size, density…).
        dirty: bool,
    }

    // FRAME_POSTED and HAS_WINDOW live outside HOST because state changes
    // request frames while the host is borrowed (a tap handler runs inside
    // `pointer_up`). The initialisers are const; the lint misfires on them.
    #[allow(clippy::missing_const_for_thread_local)]
    mod tls {
        use super::{Cell, Host, RefCell};
        thread_local! {
            pub(super) static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
            pub(super) static FRAME_POSTED: Cell<bool> = const { Cell::new(false) };
            pub(super) static HAS_WINDOW: Cell<bool> = const { Cell::new(false) };
        }
    }
    use tls::{FRAME_POSTED, HAS_WINDOW, HOST};

    fn with_host(f: impl FnOnce(&mut Host)) {
        HOST.with_borrow_mut(|host| {
            if let Some(host) = host {
                f(host);
            }
        });
    }

    /// Ask the choreographer for one frame, unless one is already coming or
    /// there is nothing to draw into. Frames are never requested while idle.
    fn request_frame() {
        if FRAME_POSTED.get() || !HAS_WINDOW.get() {
            return;
        }
        FRAME_POSTED.set(true);
        // SAFETY: called on the main thread, which has a looper (and so a
        // choreographer); the callback ignores `data`.
        unsafe {
            let choreographer = ndk_sys::AChoreographer_getInstance();
            #[allow(deprecated)] // the 64-bit variant needs API 29; ours is 26
            ndk_sys::AChoreographer_postFrameCallback(
                choreographer,
                Some(on_frame),
                std::ptr::null_mut(),
            );
        }
    }

    unsafe extern "C" fn on_frame(_frame_time_nanos: std::ffi::c_long, _data: *mut c_void) {
        FRAME_POSTED.set(false);
        with_host(|host| {
            if host.dirty || host.ui.needs_frame() {
                draw(host);
            }
        });
    }

    fn draw(host: &mut Host) {
        host.dirty = false;
        let Some(window) = &host.window else {
            return;
        };
        let _ = window.set_buffers_geometry(0, 0, Some(HardwareBufferFormat::R8G8B8A8_UNORM));
        let (w, h) = (window.width(), window.height());
        if w <= 0 || h <= 0 {
            return;
        }
        let scale = host.scale;
        host.ui
            .resize(Size::new(w as f32 / scale, h as f32 / scale));
        let [left, top, right, bottom] = host.insets.map(|px| px as f32 / scale);
        host.ui.set_safe_area(Insets::new(left, top, right, bottom));
        let list = host.ui.frame();
        let Some(pixels) = host.renderer.render_bgra(&list, w, h, scale) else {
            return;
        };
        let Ok(mut guard) = window.lock(None) else {
            return;
        };
        let stride = guard.stride();
        let rows = guard.height().min(h as usize);
        let width = guard.width().min(w as usize);
        if let Some(buf) = guard.bytes() {
            // SAFETY: the window buffer is plain bytes that we fully overwrite below.
            let dst: &mut [u8] =
                unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), buf.len()) };
            bgra_to_rgba_rows(&pixels, width, rows, dst, stride);
        }
    }

    /// Marks the host for a redraw and schedules a frame.
    fn invalidate() {
        with_host(|host| host.dirty = true);
        request_frame();
    }

    /// `nativeCreate`: builds the app. Returns [`PROTOCOL_VERSION`] for the
    /// Kotlin side to check.
    pub fn create<V: View>(root: impl FnOnce() -> V, density: f32) -> i32 {
        install_panic_hook();
        let renderer = Renderer::new();
        let ui = App::new(root(), renderer.text());
        ui.on_frame_request(request_frame);
        HOST.set(Some(Host {
            ui,
            renderer,
            window: None,
            scale: density.max(0.1),
            insets: [0; 4],
            dirty: true,
        }));
        PROTOCOL_VERSION
    }

    /// `nativeSurfaceChanged`: takes the (new or resized) window and draws into
    /// it right away, so the first frame is ready when the surface shows.
    ///
    /// # Safety
    /// `env` and `surface` must be the live JNI env and `android.view.Surface`.
    pub unsafe fn surface_changed(env: *mut JNIEnv, surface: jobject) {
        // SAFETY: guaranteed by the caller.
        let window = unsafe { NativeWindow::from_surface(env, surface) };
        HAS_WINDOW.set(window.is_some());
        with_host(|host| {
            host.window = window;
            draw(host);
        });
    }

    /// `nativeSurfaceDestroyed`: releases the window before returning, as
    /// Android requires. The app keeps running; only drawing stops.
    pub fn surface_destroyed() {
        HAS_WINDOW.set(false);
        with_host(|host| host.window = None);
    }

    /// `nativeTouch`: one pointer, coordinates in device pixels.
    pub fn touch(action: i32, x: f32, y: f32) {
        with_host(|host| {
            let (x, y) = (x / host.scale, y / host.scale);
            match action {
                ACTION_DOWN => host.ui.pointer_down(x, y),
                ACTION_UP => host.ui.pointer_up(x, y),
                ACTION_MOVE => host.ui.pointer_move(x, y),
                ACTION_CANCEL => host.ui.pointer_cancel(),
                _ => {}
            }
        });
    }

    /// `nativeDensity`: the display density changed (configuration change).
    pub fn density(density: f32) {
        with_host(|host| host.scale = density.max(0.1));
        invalidate();
    }

    /// `nativeInsets`: the system bars and cutouts, in device pixels.
    pub fn insets(left: i32, top: i32, right: i32, bottom: i32) {
        with_host(|host| host.insets = [left, top, right, bottom]);
        invalidate();
    }

    /// `nativeLifecycle`: see `dev.morpho.Lifecycle`.
    pub fn lifecycle(state: i32) {
        if state == RESUMED {
            invalidate();
        }
    }

    /// `nativeDestroy`: the activity is gone; drop the app. A frame callback
    /// still in flight finds no host and does nothing.
    pub fn destroy() {
        HAS_WINDOW.set(false);
        HOST.set(None);
    }

    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }

    const ANDROID_LOG_ERROR: c_int = 6;

    fn log_error(message: &str) {
        let text = CString::new(message.replace('\0', "\\0")).unwrap_or_default();
        // SAFETY: both strings are valid and NUL-terminated.
        unsafe { __android_log_write(ANDROID_LOG_ERROR, c"Morpho".as_ptr(), text.as_ptr()) };
    }

    /// Panics abort at the JNI boundary; write the message and a backtrace to
    /// Logcat first so the crash is readable (docs/hosts.md §8).
    fn install_panic_hook() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            let previous = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                let backtrace = std::backtrace::Backtrace::force_capture();
                log_error(&format!("{info}\n{backtrace}"));
                previous(info);
            }));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swaps_channels_and_respects_stride() {
        // 2x2 image, BGRA. Destination stride is 3 pixels wide.
        let src = [
            1, 2, 3, 255, 4, 5, 6, 255, //
            7, 8, 9, 255, 10, 11, 12, 255,
        ];
        let mut dst = [0u8; 3 * 2 * 4];
        bgra_to_rgba_rows(&src, 2, 2, &mut dst, 3);
        assert_eq!(&dst[0..8], &[3, 2, 1, 255, 6, 5, 4, 255]);
        assert_eq!(&dst[8..12], &[0, 0, 0, 0]); // stride padding untouched
        assert_eq!(&dst[12..20], &[9, 8, 7, 255, 12, 11, 10, 255]);
    }
}
