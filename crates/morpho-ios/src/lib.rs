//! iOS host (docs/hosts.md). A small Swift layer (`ios/main.swift`) owns the
//! window and a `UIView`, and forwards size, safe area, touches and display
//! link ticks to Rust over a C ABI. Rust runs the app on the main thread and
//! draws with Skia's CPU raster path into a buffer that the view shows; the
//! Metal surface replaces the copy later.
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

/// Touch phases passed to `morpho_touch`.
pub mod phase {
    pub const DOWN: i32 = 0;
    pub const MOVE: i32 = 1;
    pub const UP: i32 = 2;
    pub const CANCEL: i32 = 3;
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
            extern "C" fn morpho_create(frame_request: extern "C" fn()) {
                $crate::host::create($root, frame_request)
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
    use super::phase;
    use morpho_core::app::App;
    use morpho_core::layout::Insets;
    use morpho_core::view::View;
    use morpho_core::Size;
    use morpho_skia::{PixelFormat, Renderer};
    use std::cell::{Cell, RefCell};

    struct Host {
        ui: App,
        renderer: Renderer,
        scale: f32,
    }

    thread_local! {
        static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
        static FRAME_REQUEST: Cell<Option<extern "C" fn()>> = const { Cell::new(None) };
    }

    /// Asks the Swift view to start its display link. Main thread only.
    fn request_frame() {
        if let Some(f) = FRAME_REQUEST.with(Cell::get) {
            f();
        }
    }

    fn with_host<R>(f: impl FnOnce(&mut Host) -> R) -> Option<R> {
        HOST.with(|h| h.borrow_mut().as_mut().map(f))
    }

    pub fn create<V: View>(root: impl FnOnce() -> V, frame_request: extern "C" fn()) {
        std::panic::set_hook(Box::new(|info| eprintln!("morpho panic: {info}")));
        FRAME_REQUEST.with(|c| c.set(Some(frame_request)));
        let renderer = Renderer::new();
        let ui = App::new(root(), renderer.text());
        ui.on_frame_request(request_frame);
        super::wake::install_wake_hook(request_frame);
        HOST.with(|h| {
            *h.borrow_mut() = Some(Host {
                ui,
                renderer,
                scale: 1.0,
            })
        });
        request_frame();
    }

    pub fn resize(width: f32, height: f32, scale: f32) {
        with_host(|h| {
            h.scale = scale;
            h.ui.resize(Size::new(width, height));
        });
        request_frame();
    }

    pub fn safe_area(left: f32, top: f32, right: f32, bottom: f32) {
        with_host(|h| h.ui.set_safe_area(Insets::new(left, top, right, bottom)));
        request_frame();
    }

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

    pub fn needs_frame() -> bool {
        with_host(|h| h.ui.needs_frame()).unwrap_or(false)
    }

    /// Runs a frame and draws it as premultiplied BGRA (little-endian
    /// `premultipliedFirst` for Core Graphics).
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
}
