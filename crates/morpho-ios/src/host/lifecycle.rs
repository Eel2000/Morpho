//! Active, inactive, in the background: the scene's state, from
//! `crate::view::MorphoSceneObserver`.

use super::{invalidate, with_host, IN_BACKGROUND};

/// Active and in front: draw.
pub const ACTIVE: i32 = 0;
/// Visible but not taking input (Control Center, an alert, the app switcher).
pub const INACTIVE: i32 = 1;
/// Not visible: no frames until the app is active again.
pub const BACKGROUND: i32 = 2;

/// The app's state changed (one of the constants above). Nothing is drawn
/// in the background; becoming active redraws.
pub(crate) fn changed(state: i32) {
    IN_BACKGROUND.set(state == BACKGROUND);
    match state {
        ACTIVE => invalidate(),
        BACKGROUND => {
            with_host(|h| h.ui.pointer_cancel());
        }
        _ => {}
    }
}
