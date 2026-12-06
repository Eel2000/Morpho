//! iOS host (docs/hosts.md). A small Swift layer (`ios/main.swift` in this
//! crate) owns the window and a `UIView`, and forwards size, scale, safe
//! area, touches, lifecycle and display link ticks to Rust over a C ABI. Rust
//! runs the app on the main thread and draws with Skia's CPU raster path into
//! a buffer that the view shows; the Metal surface replaces the copy later.
//!
//! An app crate declares its root view with:
//!
//! ```ignore
//! morpho_ios::main!(my_app);   // fn my_app() -> impl View
//! ```
//!
//! which defines the `morpho_*` functions declared in `ios/Morpho.h`.
//! `cargo xtask ios run --app NAME` builds the crate as a static library and
//! links it with the Swift host.

#[cfg(target_os = "ios")]
pub mod wake;

/// The C protocol spoken with the Swift host. Must equal `protocolVersion`
/// in `ios/main.swift`; bump both when a function's signature or meaning
/// changes.
pub const PROTOCOL_VERSION: i32 = 1;

/// Touch phases passed to `morpho_touch`.
pub mod phase {
    pub const DOWN: i32 = 0;
    pub const MOVE: i32 = 1;
    pub const UP: i32 = 2;
    pub const CANCEL: i32 = 3;
}

/// Application states passed to `morpho_lifecycle`.
pub mod lifecycle {
    /// Active and in front: draw.
    pub const ACTIVE: i32 = 0;
    /// Visible but not taking input (Control Center, an alert, the app switcher).
    pub const INACTIVE: i32 = 1;
    /// Not visible: no frames until the app is active again.
    pub const BACKGROUND: i32 = 2;
}

/// Defines the C entry points of `ios/Morpho.h` for an app whose root view
/// comes from `root` (a function returning `impl View`). Expands to nothing
/// on other targets.
#[macro_export]
macro_rules! main {
    ($root:expr) => {
        #[cfg(target_os = "ios")]
        const _: () = {
            #[unsafe(no_mangle)]
            extern "C" fn morpho_create(
                frame_request: extern "C" fn(),
                log: extern "C" fn(*const ::std::ffi::c_char),
            ) -> i32 {
                $crate::host::create($root, frame_request, log)
            }

            #[unsafe(no_mangle)]
            extern "C" fn morpho_resize(width: f32, height: f32, scale: f32) {
                $crate::host::resize(width, height, scale)
            }

            #[unsafe(no_mangle)]
            extern "C" fn morpho_safe_area(left: f32, top: f32, right: f32, bottom: f32) {
                $crate::host::safe_area(left, top, right, bottom)
            }

            #[unsafe(no_mangle)]
            extern "C" fn morpho_touch(phase: i32, x: f32, y: f32) {
                $crate::host::touch(phase, x, y)
            }

            #[unsafe(no_mangle)]
            extern "C" fn morpho_lifecycle(state: i32) {
                $crate::host::lifecycle(state)
            }

            #[unsafe(no_mangle)]
            extern "C" fn morpho_needs_frame() -> bool {
                $crate::host::needs_frame()
            }

            /// # Safety
            /// `pixels` must be valid for writes of `row_bytes * height` bytes.
            #[unsafe(no_mangle)]
            unsafe extern "C" fn morpho_render(
                pixels: *mut u8,
                width: i32,
                height: i32,
                row_bytes: usize,
            ) -> bool {
                // SAFETY: forwarded from the caller's contract.
                unsafe { $crate::host::render(pixels, width, height, row_bytes) }
            }
        };
    };
}

#[cfg(target_os = "ios")]
#[doc(hidden)]
pub mod host {
    use super::{lifecycle, phase, PROTOCOL_VERSION};
    use morpho_core::app::App;
    use morpho_core::layout::Insets;
    use morpho_core::view::View;
    use morpho_core::Size;
    use morpho_skia::{PixelFormat, Renderer};
    use std::cell::{Cell, RefCell};
    use std::ffi::{c_char, CString};
    use std::sync::Once;

    /// The running app. Everything happens on the main thread.
    struct Host {
        ui: App,
        renderer: Renderer,
        /// Pixels per point (`UIScreen.scale`).
        scale: f32,
        /// Redraw even if the app has nothing to recompose (new size, resume…).
        dirty: bool,
    }

    // The callbacks and the background flag live outside HOST because state
    // changes request frames while the host is borrowed (a tap handler runs
    // inside `pointer_up`).
    thread_local! {
        static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
        static FRAME_REQUEST: Cell<Option<extern "C" fn()>> = const { Cell::new(None) };
        static IN_BACKGROUND: Cell<bool> = const { Cell::new(false) };
    }

    /// Set once, read by the panic hook on whichever thread panics.
    static LOG: std::sync::OnceLock<extern "C" fn(*const c_char)> = std::sync::OnceLock::new();

    /// Asks the Swift view to run its display link, unless the app is in the
    /// background. Main thread only.
    fn request_frame() {
        if IN_BACKGROUND.get() {
            return;
        }
        if let Some(f) = FRAME_REQUEST.get() {
            f();
        }
    }

    fn with_host<R>(f: impl FnOnce(&mut Host) -> R) -> Option<R> {
        HOST.with_borrow_mut(|h| h.as_mut().map(f))
    }

    /// Marks the host for a redraw and schedules a frame.
    fn invalidate() {
        with_host(|h| h.dirty = true);
        request_frame();
    }

    /// `morpho_create`: builds the app. Returns [`PROTOCOL_VERSION`] for the
    /// Swift side to check.
    pub fn create<V: View>(
        root: impl FnOnce() -> V,
        frame_request: extern "C" fn(),
        log: extern "C" fn(*const c_char),
    ) -> i32 {
        let _ = LOG.set(log);
        install_panic_hook();
        FRAME_REQUEST.set(Some(frame_request));
        let renderer = Renderer::new();
        let ui = App::new(root(), renderer.text());
        ui.on_frame_request(request_frame);
        super::wake::install_wake_hook(request_frame);
        HOST.set(Some(Host {
            ui,
            renderer,
            scale: 1.0,
            dirty: true,
        }));
        request_frame();
        PROTOCOL_VERSION
    }

    /// `morpho_resize`: the view's size in points and the screen scale.
    pub fn resize(width: f32, height: f32, scale: f32) {
        with_host(|h| {
            h.scale = scale.max(0.1);
            h.ui.resize(Size::new(width, height));
        });
        invalidate();
    }

    /// `morpho_safe_area`: status bar, home indicator and cutouts, in points.
    pub fn safe_area(left: f32, top: f32, right: f32, bottom: f32) {
        with_host(|h| h.ui.set_safe_area(Insets::new(left, top, right, bottom)));
        invalidate();
    }

    /// `morpho_touch`: one finger, in points.
    pub fn touch(phase: i32, x: f32, y: f32) {
        with_host(|h| match phase {
            phase::DOWN => h.ui.pointer_down(x, y),
            phase::MOVE => h.ui.pointer_move(x, y),
            phase::UP => h.ui.pointer_up(x, y),
            _ => h.ui.pointer_cancel(),
        });
        if needs_frame() {
            request_frame();
        }
    }

    /// `morpho_lifecycle`: see [`lifecycle`]. Nothing is drawn in the
    /// background; becoming active redraws.
    pub fn lifecycle(state: i32) {
        IN_BACKGROUND.set(state == lifecycle::BACKGROUND);
        match state {
            lifecycle::ACTIVE => invalidate(),
            lifecycle::BACKGROUND => {
                with_host(|h| h.ui.pointer_cancel());
            }
            _ => {}
        }
    }

    /// `morpho_needs_frame`: whether the display link should keep running.
    pub fn needs_frame() -> bool {
        !IN_BACKGROUND.get() && with_host(|h| h.dirty || h.ui.needs_frame()).unwrap_or(false)
    }

    /// `morpho_render`: runs a frame and draws it as premultiplied BGRA
    /// (little-endian `premultipliedFirst` for Core Graphics).
    ///
    /// # Safety
    /// `pixels` must be valid for writes of `row_bytes * height` bytes.
    pub unsafe fn render(pixels: *mut u8, width: i32, height: i32, row_bytes: usize) -> bool {
        if pixels.is_null() || width <= 0 || height <= 0 || row_bytes < width as usize * 4 {
            return false;
        }
        // SAFETY: the caller guarantees the buffer's size.
        let buf = unsafe { std::slice::from_raw_parts_mut(pixels, row_bytes * height as usize) };
        with_host(|h| {
            h.dirty = false;
            h.ui.set_scale(h.scale);
            let list = h.ui.frame();
            h.renderer.render_into(
                &list,
                width,
                height,
                h.scale,
                PixelFormat::Bgra8,
                buf,
                row_bytes,
            )
        })
        .unwrap_or(false)
    }

    fn log_error(message: &str) {
        if let Some(log) = LOG.get() {
            let text = CString::new(message.replace('\0', "\\0")).unwrap_or_default();
            log(text.as_ptr());
        }
    }

    /// Panics abort at the C boundary; send the message and a backtrace to
    /// the unified log first (`os_log` through the Swift host), so the crash
    /// is readable in Console.app or `xcrun simctl spawn booted log stream`.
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
