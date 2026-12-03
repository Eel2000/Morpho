//! Android host glue. M0 uses a `NativeActivity` (no Kotlin yet): Rust owns the
//! event loop, renders the shared demo scene with Skia's CPU raster path and
//! copies the pixels into the window. The Kotlin `Activity`, EGL/GL surface and
//! `AChoreographer` frame loop from docs/hosts.md replace this later.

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

#[cfg(target_os = "android")]
mod app {
    use super::bgra_to_rgba_rows;
    use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
    use ndk::{hardware_buffer_format::HardwareBufferFormat, native_window::NativeWindow};
    use std::time::Duration;

    fn draw(window: &NativeWindow) {
        let _ = window.set_buffers_geometry(0, 0, Some(HardwareBufferFormat::R8G8B8A8_UNORM));
        let (w, h) = (window.width(), window.height());
        if w <= 0 || h <= 0 {
            return;
        }
        let scene = morpho_core::demo::m0_scene(w as f32, h as f32);
        let Some(pixels) = morpho_skia::render_bgra(&scene, w, h) else {
            return;
        };
        let Ok(mut guard) = window.lock(None) else {
            return;
        };
        let stride = guard.stride();
        let rows = (guard.height() as usize).min(h as usize);
        let width = (guard.width() as usize).min(w as usize);
        if let Some(buf) = guard.bytes() {
            // SAFETY: the window buffer is plain bytes that we fully overwrite below.
            let dst: &mut [u8] =
                unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), buf.len()) };
            bgra_to_rgba_rows(&pixels, width, rows, dst, stride);
        }
    }

    #[no_mangle]
    fn android_main(app: AndroidApp) {
        let mut redraw = false;
        let mut quit = false;
        while !quit {
            // Idle app: block until an event arrives; draw only when asked.
            app.poll_events(Some(Duration::from_secs(3600)), |event| {
                if let PollEvent::Main(main) = event {
                    match main {
                        MainEvent::InitWindow { .. }
                        | MainEvent::WindowResized { .. }
                        | MainEvent::RedrawNeeded { .. }
                        | MainEvent::GainedFocus => redraw = true,
                        MainEvent::Destroy => quit = true,
                        _ => {}
                    }
                }
            });
            // Every input event must be answered, or Android declares the app
            // frozen (ANR) about five seconds after the first touch. Touch handling
            // comes with M1; until then, report each event as unhandled.
            if let Ok(mut events) = app.input_events_iter() {
                while events.next(|_| InputStatus::Unhandled) {}
            }
            if redraw {
                redraw = false;
                if let Some(window) = app.native_window() {
                    draw(&window);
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
