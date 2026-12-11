//! Drawing: the view's size, each frame on the Metal layer, and when the
//! display link may stop.

use morpho_core::Size;
use morpho_skia::PixelFormat;
use objc2_quartz_core::CAMetalLayer;

use super::{invalidate, request_frame, with_host, Host, IN_BACKGROUND};

pub(crate) fn configure_layer(layer: &CAMetalLayer) {
    with_host(|h| {
        if let Some(gpu) = &h.gpu {
            gpu.configure(layer);
        }
    });
}

/// The view's size in points and the screen scale.
pub(crate) fn resize(width: f32, height: f32, scale: f32) {
    with_host(|h| {
        h.scale = scale.max(0.1);
        h.ui.resize(Size::new(width, height));
    });
    invalidate();
}

/// Whether the display link should keep running.
pub(crate) fn needs_frame() -> bool {
    !IN_BACKGROUND.get() && with_host(|h| h.dirty || h.ui.needs_frame()).unwrap_or(false)
}

/// The display link stops: if the app wants a frame later with no input
/// (the caret's blink), wake it then on the main queue.
pub(crate) fn sleep() {
    if IN_BACKGROUND.get() {
        return;
    }
    if let Some(seconds) = with_host(|h| h.ui.wake_in()).flatten() {
        crate::wake::after(seconds, request_frame);
    }
}

/// Runs a frame and presents it on `layer`.
pub(crate) fn render(layer: &CAMetalLayer) {
    with_host(|h| {
        h.dirty = false;
        h.ui.set_scale(h.scale);
        let list = h.ui.frame();
        let Host {
            renderer,
            gpu,
            scale,
            ..
        } = h;
        let Some(gpu) = gpu else {
            return;
        };
        gpu.present(layer, |pixels, width, height, row_bytes| {
            renderer.render_into(
                &list,
                width,
                height,
                *scale,
                PixelFormat::Bgra8,
                pixels,
                row_bytes,
            )
        });
    });
}
