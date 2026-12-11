//! The activity's state.

use super::invalidate;

// `dev.morpho.Lifecycle`.
const RESUMED: i32 = 0;

/// `nativeLifecycle`: see `dev.morpho.Lifecycle`.
pub fn lifecycle(state: i32) {
    if state == RESUMED {
        invalidate();
    }
}
