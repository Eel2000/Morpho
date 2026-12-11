//! Fingers on the view.

use super::with_host;

// `MotionEvent` masked actions.
const ACTION_DOWN: i32 = 0;
const ACTION_UP: i32 = 1;
const ACTION_MOVE: i32 = 2;
const ACTION_CANCEL: i32 = 3;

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
