//! VoiceOver: the app's semantics, read by `crate::a11y`, and its double tap.

use super::frame::needs_frame;
use super::{request_frame, with_host, HOST};

/// What VoiceOver reads (points).
pub(crate) fn nodes() -> Vec<morpho_core::accessibility::AccessibilityNode> {
    HOST.with_borrow(|h| h.as_ref().map(|h| h.ui.accessibility_nodes()))
        .unwrap_or_default()
}

/// VoiceOver's double tap on node `id`.
pub(crate) fn activate(id: u64) -> bool {
    let done = with_host(|h| {
        h.ui.accessibility_action(
            id,
            morpho_core::accessibility::AccessibilityAction::Activate,
        )
    })
    .unwrap_or(false);
    super::text_input::flush();
    if needs_frame() {
        request_frame();
    }
    done
}
