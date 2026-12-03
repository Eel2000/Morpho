//! Android host. M0/M1 use a `NativeActivity` (no Kotlin yet): Rust owns the
//! event loop, runs the app, renders with Skia's CPU raster path and copies
//! the pixels into the window. The Kotlin `Activity`, EGL/GL surface and
//! `AChoreographer` frame loop from docs/hosts.md replace this later.
//!
//! An app crate (a `cdylib`) starts itself with:
//!
//! ```ignore
//! morpho_android::main!(my_app);   // fn my_app() -> impl View
//! ```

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

/// Defines the `android_main` entry point that runs `root` (a function
/// returning the app's root view). Expands to nothing on other targets.
#[macro_export]
macro_rules! main {
    ($root:expr) => {
        #[cfg(target_os = "android")]
        #[no_mangle]
        fn android_main(app: $crate::AndroidApp) {
            $crate::run(app, $root);
        }
    };
}

#[cfg(target_os = "android")]
pub use host::{run, AndroidApp};

#[cfg(target_os = "android")]
mod host {
    use super::bgra_to_rgba_rows;
    use android_activity::input::{InputEvent, MotionAction};
    pub use android_activity::AndroidApp;
    use android_activity::{InputStatus, MainEvent, PollEvent};
    use morpho_core::app::App;
    use morpho_core::view::View;
    use morpho_core::Size;
    use morpho_skia::Renderer;
    use ndk::{hardware_buffer_format::HardwareBufferFormat, native_window::NativeWindow};
    use std::time::Duration;

    /// Device pixels per logical pixel (Android's density / 160 dpi).
    fn density_scale(app: &AndroidApp) -> f32 {
        app.config().density().map_or(1.0, |dpi| dpi as f32 / 160.0)
    }

    fn draw(window: &NativeWindow, ui: &mut App, renderer: &Renderer, scale: f32) {
        let _ = window.set_buffers_geometry(0, 0, Some(HardwareBufferFormat::R8G8B8A8_UNORM));
        let (w, h) = (window.width(), window.height());
        if w <= 0 || h <= 0 {
            return;
        }
        ui.resize(Size::new(w as f32 / scale, h as f32 / scale));
        let list = ui.frame();
        let Some(pixels) = renderer.render_bgra(&list, w, h, scale) else {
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

    /// Runs the app until the activity is destroyed.
    pub fn run<V: View>(app: AndroidApp, root: impl FnOnce() -> V) {
        let renderer = Renderer::new();
        let mut ui = App::new(root(), renderer.text());
        let mut scale = density_scale(&app);
        let mut redraw = false;
        let mut quit = false;
        while !quit {
            // Idle app: block until an event arrives; draw only when something changed.
            let timeout = if ui.needs_frame() {
                Duration::ZERO
            } else {
                Duration::from_secs(3600)
            };
            app.poll_events(Some(timeout), |event| {
                if let PollEvent::Main(main) = event {
                    match main {
                        MainEvent::InitWindow { .. }
                        | MainEvent::WindowResized { .. }
                        | MainEvent::RedrawNeeded { .. }
                        | MainEvent::ConfigChanged { .. }
                        | MainEvent::GainedFocus => redraw = true,
                        MainEvent::Destroy => quit = true,
                        _ => {}
                    }
                }
            });
            if redraw {
                scale = density_scale(&app);
            }

            // Every input event must be answered, or Android declares the app
            // frozen (ANR) about five seconds after the first touch.
            if let Ok(mut events) = app.input_events_iter() {
                while events.next(|event| match event {
                    InputEvent::MotionEvent(motion) => {
                        let p = motion.pointer_at_index(0);
                        let (x, y) = (p.x() / scale, p.y() / scale);
                        match motion.action() {
                            MotionAction::Down => ui.pointer_down(x, y),
                            MotionAction::Up => ui.pointer_up(x, y),
                            MotionAction::Cancel => ui.pointer_cancel(),
                            _ => {}
                        }
                        InputStatus::Handled
                    }
                    _ => InputStatus::Unhandled,
                }) {}
            }

            if redraw || ui.needs_frame() {
                redraw = false;
                if let Some(window) = app.native_window() {
                    draw(&window, &mut ui, &renderer, scale);
                }
            }
        }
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
