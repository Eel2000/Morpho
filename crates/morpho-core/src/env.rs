//! Environment values: facts about the window that hosts report and
//! components read (docs/hosts.md §5). Reading one in a component body makes
//! it run again when the value changes.

use std::cell::Cell;

use crate::layout::Insets;
use crate::runtime::State;

// The initialiser is const; the lint misfires on some targets.
#[allow(clippy::missing_const_for_thread_local)]
mod tls {
    use super::{Cell, Insets, State};
    thread_local! {
        pub(super) static SAFE_AREA: Cell<Option<State<Insets>>> = const { Cell::new(None) };
    }
}
use tls::SAFE_AREA;

fn safe_area_state() -> State<Insets> {
    SAFE_AREA.with(|slot| {
        slot.get().unwrap_or_else(|| {
            // Unowned: the first read may happen inside a component.
            let state = State::new_unowned(Insets::default());
            slot.set(Some(state));
            state
        })
    })
}

/// The parts of the window covered by the status bar, navigation bar and
/// display cutouts, in logical pixels. Zero on the desktop.
///
/// The root view is laid out inside this area unless it uses
/// `.ignores_safe_area()`; then use this value to pad what must stay visible.
pub fn safe_area() -> Insets {
    safe_area_state().get()
}

/// Called by [`crate::app::App::set_safe_area`]. Only notifies readers when the
/// value changed.
pub(crate) fn set_safe_area(insets: Insets) {
    let state = safe_area_state();
    if state.with(|current| *current != insets) {
        state.set(insets);
    }
}
