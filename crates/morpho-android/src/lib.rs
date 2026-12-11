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
pub const PROTOCOL_VERSION: i32 = 11;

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
            ) {
                // SAFETY: called by the JVM with a live env and an int[] or null.
                unsafe { $crate::platform::platform_callback(env, id, code, data) }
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
    surface_changed, surface_destroyed, touch,
};
#[cfg(target_os = "android")]
#[doc(hidden)]
pub use jni_sys as jni;

#[cfg(target_os = "android")]
mod host {
    mod a11y;
    mod back;
    mod ime;
    mod paths;
    pub mod platform;
    pub use a11y::{accessibility_action, accessibility_enabled, accessibility_nodes};
    pub use ime::{ime_config, ime_edit, ime_state, ime_text, keyboard_inset};

    use super::PROTOCOL_VERSION;
    use jni_sys::{jobject, JNIEnv};
    use morpho_core::app::App;
    use morpho_core::layout::Insets;
    use morpho_core::view::IntoRoot;
    use morpho_core::Size;
    use morpho_skia::{PixelFormat, Renderer};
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
            pub(super) static WAKE_POSTED: Cell<bool> = const { Cell::new(false) };
            pub(super) static HAS_WINDOW: Cell<bool> = const { Cell::new(false) };
        }
    }
    use tls::{FRAME_POSTED, HAS_WINDOW, HOST, WAKE_POSTED};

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
        let mut wake = None;
        with_host(|host| {
            if host.dirty || host.ui.needs_frame() {
                draw(host);
            }
            if !host.ui.needs_frame() {
                wake = host.ui.wake_in();
            }
        });
        if let Some(seconds) = wake {
            wake_after(seconds);
        }
        // Outside the borrow: Kotlin may call straight back into Rust.
        ime::flush_requests();
        back::flush();
        a11y::flush();
    }

    /// The app wants a frame later with no input (the caret's blink): ask
    /// for one then. One wake at a time; a later frame sets the next.
    fn wake_after(seconds: f64) {
        if WAKE_POSTED.get() || !HAS_WINDOW.get() {
            return;
        }
        WAKE_POSTED.set(true);
        let millis = (seconds.max(0.0) * 1000.0).ceil() as std::ffi::c_long;
        // SAFETY: as in `request_frame`.
        unsafe {
            let choreographer = ndk_sys::AChoreographer_getInstance();
            #[allow(deprecated)] // the 64-bit variant needs API 29; ours is 26
            ndk_sys::AChoreographer_postFrameCallbackDelayed(
                choreographer,
                Some(on_blink_wake),
                std::ptr::null_mut(),
                millis,
            );
        }
    }

    unsafe extern "C" fn on_blink_wake(_frame_time_nanos: std::ffi::c_long, _data: *mut c_void) {
        WAKE_POSTED.set(false);
        request_frame();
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
        host.ui.set_scale(scale);
        let [left, top, right, bottom] = host.insets.map(|px| px as f32 / scale);
        host.ui.set_safe_area(Insets::new(left, top, right, bottom));
        let list = host.ui.frame();
        let Ok(mut guard) = window.lock(None) else {
            return;
        };
        // Draw straight into the window buffer (RGBA, `stride` pixels per
        // row): no frame-sized allocation or copy.
        let row_bytes = guard.stride() * 4;
        let (bw, bh) = (guard.width() as i32, guard.height() as i32);
        if let Some(buf) = guard.bytes() {
            // SAFETY: the window buffer is plain bytes that Skia fully
            // overwrites (every display list starts with a clear).
            let dst: &mut [u8] =
                unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), buf.len()) };
            host.renderer
                .render_into(&list, bw, bh, scale, PixelFormat::Rgba8, dst, row_bytes);
        }
    }

    /// Marks the host for a redraw and schedules a frame.
    fn invalidate() {
        with_host(|host| host.dirty = true);
        request_frame();
    }

    /// The write end of a pipe the main looper watches. Any thread writes a
    /// byte to it to get a frame scheduled on the main thread (tasks woken by
    /// other threads, values sent to states).
    static WAKE_FD: std::sync::OnceLock<c_int> = std::sync::OnceLock::new();

    /// Watches the wake pipe on the main looper (once per process) and points
    /// the runtime's wake hook at it. Called on the main thread.
    fn install_wake_hook() {
        let fd = *WAKE_FD.get_or_init(|| {
            let mut fds = [0 as c_int; 2];
            // SAFETY: `fds` has room for the two descriptors pipe2 writes.
            if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) } != 0 {
                return -1;
            }
            // SAFETY: called on the main thread, which has a looper; the
            // read end stays open for the life of the process.
            unsafe {
                let looper = ndk_sys::ALooper_forThread();
                ndk_sys::ALooper_addFd(
                    looper,
                    fds[0],
                    ndk_sys::ALOOPER_POLL_CALLBACK,
                    ndk_sys::ALOOPER_EVENT_INPUT as c_int,
                    Some(on_wake),
                    std::ptr::null_mut(),
                );
            }
            fds[1]
        });
        if fd < 0 {
            return;
        }
        morpho_core::runtime::set_wake_hook(move || {
            let byte = 1u8;
            // SAFETY: a one-byte write to our own non-blocking pipe. A full
            // pipe already has a wake-up pending, so a failed write is fine.
            unsafe { libc::write(fd, (&byte as *const u8).cast(), 1) };
        });
    }

    /// Main looper callback: drains the wake pipe and schedules a frame,
    /// which applies sent values and polls woken tasks. Without a window
    /// (the app is in the background) there are no frames, so it runs that
    /// work now; the next frame shows the result.
    unsafe extern "C" fn on_wake(fd: c_int, _events: c_int, _data: *mut c_void) -> c_int {
        let mut buf = [0u8; 64];
        // SAFETY: reading into a local buffer from our non-blocking pipe.
        while unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) } > 0 {}
        if HAS_WINDOW.get() {
            request_frame();
        } else {
            with_host(|host| host.ui.tick());
        }
        1 // keep watching
    }

    /// `nativeCreate`: builds the app. Returns [`PROTOCOL_VERSION`] for the
    /// Kotlin side to check.
    ///
    /// # Safety
    /// `env` and `context` must be the live JNI env and an `android.content.Context`.
    pub unsafe fn create<A: IntoRoot>(
        env: *mut JNIEnv,
        context: jobject,
        app: impl FnOnce() -> A,
        density: f32,
    ) -> i32 {
        install_panic_hook();
        install_logging();
        // SAFETY: guaranteed by the caller.
        unsafe { init_android_context(env, context) };
        // SAFETY: `env` is the live env of the main thread.
        unsafe { ime::init(env) };
        // SAFETY: as above.
        unsafe { back::init(env) };
        // SAFETY: as above.
        unsafe { a11y::init(env) };
        // SAFETY: as above; `context` is the live Context.
        unsafe { paths::init(env, context) };
        debug::wait_if_requested();
        let renderer = Renderer::new();
        let ui = App::new(app().into_root(), renderer.text());
        ui.on_frame_request(request_frame);
        install_wake_hook();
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

    /// `nativeAppearance`: light or dark, the wallpaper's palettes (Android
    /// 12+) for themes with dynamic colour, and the font scale.
    ///
    /// # Safety
    /// `env` must be the live JNI env and `palettes` a Java `int[]` or null.
    pub unsafe fn appearance(
        env: *mut JNIEnv,
        dark: bool,
        palettes: jni_sys::jintArray,
        font_scale: f32,
        reduce_motion: bool,
    ) {
        let colors = if palettes.is_null() {
            None
        } else {
            // SAFETY: the caller's contract; jni-sys's functions are set on a
            // live env.
            unsafe {
                let len = ((**env).GetArrayLength.unwrap())(env, palettes);
                let mut buf = vec![0i32; len.max(0) as usize];
                ((**env).GetIntArrayRegion.unwrap())(env, palettes, 0, len, buf.as_mut_ptr());
                let argb: Vec<u32> = buf.into_iter().map(|c| c as u32).collect();
                morpho_core::theme::Palettes::from_android(&argb)
            }
        };
        with_host(|host| {
            host.ui.set_appearance(if dark {
                morpho_core::theme::Appearance::Dark
            } else {
                morpho_core::theme::Appearance::Light
            });
            host.ui.set_dynamic_palettes(colors);
            host.ui.set_font_scale(font_scale);
            host.ui.set_reduce_motion(reduce_motion);
        });
        invalidate();
    }

    /// `nativeLifecycle`: see `dev.morpho.Lifecycle`.
    pub fn lifecycle(state: i32) {
        if state == RESUMED {
            invalidate();
        }
    }

    /// `nativeBack`: the back button or gesture. Closes what Morpho has open
    /// (a sheet, a dialog, the edit menu) and returns true, or returns false
    /// so the activity lets the system handle it.
    pub fn back() -> bool {
        let mut handled = false;
        with_host(|host| handled = host.ui.back());
        if handled {
            invalidate();
        }
        handled
    }

    /// `nativeDestroy`: the activity is gone; drop the app. A frame callback
    /// still in flight finds no host and does nothing.
    pub fn destroy() {
        HAS_WINDOW.set(false);
        HOST.set(None);
    }

    /// Gives crates that call Android APIs the `JavaVM` and the application
    /// `Context` through [`ndk_context`], once per process (the activity may
    /// be created again; the application outlives it).
    ///
    /// # Safety
    /// `env` and `context` must be the live JNI env and an `android.content.Context`.
    unsafe fn init_android_context(env: *mut JNIEnv, context: jobject) {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            // SAFETY: `env` is live; GetJavaVM and NewGlobalRef are always
            // present in the JNI function table.
            unsafe {
                let functions = &**env;
                let mut vm = std::ptr::null_mut();
                if (functions.GetJavaVM.unwrap())(env, &mut vm) != 0 || vm.is_null() {
                    log_error("Morpho: GetJavaVM failed; ndk-context is not set");
                    return;
                }
                // A global reference keeps the Context valid on every thread.
                let global = (functions.NewGlobalRef.unwrap())(env, context);
                ndk_context::initialize_android_context(vm.cast(), global.cast());
            }
        });
    }

    /// Sends `log` records to Logcat (tagged with their target) and the
    /// process's stdout and stderr to Logcat under the `stdout` tag, which
    /// Android otherwise discards. Once per process.
    fn install_logging() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            let level = if cfg!(debug_assertions) {
                log::LevelFilter::Debug
            } else {
                log::LevelFilter::Info
            };
            android_logger::init_once(android_logger::Config::default().with_max_level(level));
            redirect_stdio();
        });
    }

    /// Points file descriptors 1 and 2 at a pipe and copies its lines to
    /// Logcat from a background thread.
    fn redirect_stdio() {
        use std::io::{BufRead, BufReader};
        use std::os::fd::FromRawFd;

        let mut fds = [0 as c_int; 2];
        // SAFETY: `fds` has room for the two descriptors pipe2 writes; dup2
        // replaces 1 and 2 with the write end, which stays open for the life
        // of the process.
        unsafe {
            if libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
                return;
            }
            libc::dup2(fds[1], 1);
            libc::dup2(fds[1], 2);
        }
        // SAFETY: the read end is ours alone from here on.
        let reader = unsafe { std::fs::File::from_raw_fd(fds[0]) };
        let spawned = std::thread::Builder::new()
            .name("morpho-stdio".into())
            .spawn(move || {
                for line in BufReader::new(reader).split(b'\n').map_while(Result::ok) {
                    let text =
                        CString::new(line.into_iter().filter(|&b| b != 0).collect::<Vec<_>>())
                            .unwrap_or_default();
                    // SAFETY: both strings are valid and NUL-terminated.
                    unsafe {
                        __android_log_write(ANDROID_LOG_INFO, c"stdout".as_ptr(), text.as_ptr())
                    };
                }
            });
        if spawned.is_err() {
            log_error("Morpho: could not start the stdout thread");
        }
    }

    /// `cargo xtask android run --debug` (docs/debugging.md).
    mod debug {
        use std::ffi::{c_char, CStr};
        use std::time::{Duration, Instant};

        /// The system property `run --debug` sets to the package that should
        /// wait. Properties under `debug.` are writable from `adb shell`.
        const WAIT_PROPERTY: &CStr = c"debug.morpho.wait";
        const WAIT_LIMIT: Duration = Duration::from_secs(120);

        /// Holds the app in `nativeCreate` until a debugger attaches, when
        /// `debug.morpho.wait` names this process, so breakpoints in startup
        /// code (the root view, the first composition) hit.
        pub fn wait_if_requested() {
            let Some(wanted) = property(WAIT_PROPERTY) else {
                return;
            };
            if wanted.is_empty() || process_name().as_deref() != Some(wanted.as_str()) {
                return;
            }
            log::info!(target: "Morpho", "Waiting for a debugger to attach to {wanted}…");
            let start = Instant::now();
            while !debugger_attached() {
                if start.elapsed() > WAIT_LIMIT {
                    log::warn!(target: "Morpho", "No debugger after {WAIT_LIMIT:?}; starting");
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            log::info!(target: "Morpho", "Debugger attached");
        }

        fn property(name: &CStr) -> Option<String> {
            let mut value = [0 as c_char; 92]; // PROP_VALUE_MAX
                                               // SAFETY: `value` has room for PROP_VALUE_MAX bytes.
            let len = unsafe { libc::__system_property_get(name.as_ptr(), value.as_mut_ptr()) };
            // SAFETY: the property value is NUL-terminated.
            (len > 0).then(|| {
                unsafe { CStr::from_ptr(value.as_ptr()) }
                    .to_string_lossy()
                    .into_owned()
            })
        }

        /// The package name: Android names an app's process after it.
        fn process_name() -> Option<String> {
            let cmdline = std::fs::read("/proc/self/cmdline").ok()?;
            let name = cmdline.split(|&b| b == 0).next()?;
            Some(String::from_utf8_lossy(name).into_owned())
        }

        fn debugger_attached() -> bool {
            std::fs::read_to_string("/proc/self/status").is_ok_and(|status| {
                status
                    .lines()
                    .find_map(|line| line.strip_prefix("TracerPid:"))
                    .is_some_and(|pid| pid.trim() != "0")
            })
        }
    }

    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }

    const ANDROID_LOG_INFO: c_int = 4;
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
