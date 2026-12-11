//! The keyboard and the edit menu: what `crate::input`'s text input view
//! asks of the focused field, and the app's requests handed back to it.

use super::{request_frame, with_host, VIEW};

/// The focused field as the keyboard sees it.
pub(crate) fn snapshot() -> Option<morpho_core::edit::ImeSnapshot> {
    with_host(|h| h.ui.ime_snapshot()).flatten()
}

pub(crate) fn caret_at(session: u64, pos: usize) -> Option<morpho_core::Rect> {
    with_host(|h| h.ui.ime_caret_at(session, pos)).flatten()
}

pub(crate) fn position_by_rows(session: u64, pos: usize, rows: isize) -> Option<usize> {
    with_host(|h| h.ui.ime_position_by_rows(session, pos, rows)).flatten()
}

/// Whether the field can undo and redo, for the input view's undo manager.
pub(crate) fn history(session: u64) -> Option<(bool, bool)> {
    with_host(|h| {
        h.ui.with_ime_editor(session, |e| (e.can_undo(), e.can_redo()))
    })
    .flatten()
}

pub(crate) fn position_at(session: u64, x: f32, y: f32) -> Option<usize> {
    with_host(|h| h.ui.ime_position_at(session, x, y)).flatten()
}

/// Builds a command from the focused editor (for unit conversions) and
/// applies it. False if `session` ended.
pub(crate) fn command(
    session: u64,
    build: impl FnOnce(&morpho_core::edit::Editor) -> Option<morpho_core::edit::Command>,
) -> bool {
    let done = with_host(|h| {
        let command = h.ui.with_ime_editor(session, build).flatten()?;
        Some(h.ui.ime_command(session, command))
    })
    .flatten()
    .unwrap_or(false);
    request_frame();
    done
}

/// The return key in a single-line field.
pub(crate) fn action(session: u64) {
    with_host(|h| h.ui.ime_action(session));
    // `Next` focuses the next field now: hand its input view the keyboard
    // before returning, or keys typed before the next frame reach the old
    // view, whose session has ended, and are lost.
    flush();
    request_frame();
}

/// An edit menu item chosen on the system menu.
pub(crate) fn edit_action(session: u64, action: morpho_core::edit::EditAction) {
    with_host(|h| h.ui.edit_action(session, action));
    flush();
    request_frame();
}

/// What the edit menu can do now (`canPerformAction:withSender:`).
pub(crate) fn edit_actions() -> Vec<morpho_core::edit::EditAction> {
    with_host(|h| h.ui.edit_actions()).unwrap_or_default()
}

/// The clipboard's text, read for Paste.
pub(crate) fn paste(session: u64, text: String) {
    with_host(|h| h.ui.ime_paste(session, text));
    flush();
    request_frame();
}

pub(crate) fn set_clipboard_has_text(has_text: bool) {
    with_host(|h| h.ui.set_clipboard_has_text(has_text));
}

/// The system menu went away (an item was chosen, or a touch elsewhere).
pub(crate) fn edit_menu_dismissed() {
    with_host(|h| h.ui.edit_menu_dismissed());
}

/// Hands the app's keyboard requests to the input views, with the host not
/// borrowed (UIKit calls back synchronously).
pub(crate) fn flush() {
    let requests = with_host(|h| h.ui.take_ime_requests()).unwrap_or_default();
    if requests.is_empty() {
        return;
    }
    let view = VIEW.with_borrow(|v| v.clone());
    if let Some(view) = view {
        crate::input::apply(requests, &view);
    }
}
