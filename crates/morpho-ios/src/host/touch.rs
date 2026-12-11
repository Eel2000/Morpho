//! Fingers on the view, in points.

use super::frame::needs_frame;
use super::{request_frame, with_host, VIEW};

/// One finger, in points.
pub(crate) fn update(phase: i32, x: f32, y: f32) {
    use crate::view::phase;
    // A touch may move the selection: when it lifts (a tap), or while it
    // is down (a long press, a handle drag). The keyboard hears
    // `selectionWillChange` as the finger goes down, while the editor still
    // holds the old selection, and `selectionDidChange` once it lifts.
    if phase == phase::DOWN {
        crate::input::begin_touch();
    }
    with_host(|h| match phase {
        phase::DOWN => h.ui.pointer_down(x, y),
        phase::MOVE => h.ui.pointer_move(x, y),
        phase::UP => h.ui.pointer_up(x, y),
        _ => h.ui.pointer_cancel(),
    });
    if phase != phase::DOWN && phase != phase::MOVE {
        super::text_input::flush();
        crate::input::end_touch();
    }
    if needs_frame() {
        request_frame();
    }
}

/// Ends the touch in progress (the app is leaving the screen).
pub(crate) fn cancel() {
    let view = VIEW.with_borrow(|v| v.clone());
    if let Some(v) = view {
        v.cancel_touch();
    }
}
