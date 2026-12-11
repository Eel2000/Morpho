//! Drawing: frames from the choreographer, the window to draw into, and
//! waking later for the caret's blink.

use jni_sys::{jobject, JNIEnv};
use morpho_core::layout::Insets;
use morpho_core::Size;
use morpho_skia::PixelFormat;
use ndk::{hardware_buffer_format::HardwareBufferFormat, native_window::NativeWindow};
use std::ffi::c_void;

use super::{a11y, back, ime, with_host, Host, FRAME_POSTED, HAS_WINDOW, WAKE_POSTED};

/// Ask the choreographer for one frame, unless one is already coming or
/// there is nothing to draw into. Frames are never requested while idle.
pub(super) fn request_frame() {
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
