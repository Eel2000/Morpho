//! What a focused field asks of the platform keyboard (text-ime.md §8, §9),
//! and what the app tells the host bridge.

use crate::Rect;

/// Which keyboard layout to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Keyboard {
    #[default]
    Text,
    Email,
    Url,
    Number,
    Decimal,
    Phone,
}

/// The label of the keyboard's action key, and what it does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Submit {
    /// Done in a single-line field, newline in a multiline one.
    #[default]
    Default,
    Done,
    /// Moves focus to the next field.
    Next,
    Search,
    Send,
    Go,
}

/// Automatic capitalisation by the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Capitalization {
    None,
    Characters,
    Words,
    #[default]
    Sentences,
}

/// Everything the keyboard needs to know about the focused field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct InputConfig {
    pub keyboard: Keyboard,
    pub submit: Submit,
    pub multiline: bool,
    pub autocorrect: bool,
    pub capitalization: Capitalization,
    /// A password: no suggestions, no learning, masked.
    pub secure: bool,
}

/// What the app asks of the host's keyboard bridge. Hosts take them with
/// `App::take_ime_requests` after each event and frame, outside any call
/// into the app.
#[derive(Clone, Debug, PartialEq)]
pub enum ImeRequest {
    /// A field gained focus: open a keyboard session `session` with `config`
    /// and show the keyboard (Android `restartInput` + `showSoftInput`, iOS a
    /// new input view that becomes first responder).
    Show { session: u64, config: InputConfig },
    /// No field has focus: hide the keyboard and end the session.
    Hide,
    /// The text changed under the keyboard (app code, a filter, undo): the
    /// keyboard must drop what it knows (Android `restartInput`, iOS
    /// `textWillChange` / `textDidChange`).
    Restart { session: u64 },
    /// Selection or composing range moved (Android `updateSelection`). UTF-16
    /// offsets. `keyboard` is true when the keyboard made the change itself,
    /// so iOS sends no `selectionDidChange` for it.
    Update {
        session: u64,
        selection: (usize, usize),
        composing: Option<(usize, usize)>,
        keyboard: bool,
    },
    /// Show the platform's own edit menu (iOS `UIEditMenuInteraction`) at
    /// `rect`, the selection's bounds in window coordinates, offering
    /// `actions`. Only hosts that use [`crate::app::TextGestures::Ios`] get
    /// it; Android's menu is drawn by Morpho.
    ShowMenu {
        session: u64,
        rect: Rect,
        actions: Vec<EditAction>,
    },
    /// Hide the platform's edit menu.
    HideMenu,
    /// Put `text` on the clipboard (Copy or Cut from the edit menu).
    SetClipboard(String),
    /// Paste from the edit menu: read the clipboard and pass its text to
    /// `App::ime_paste(session, ..)`.
    Paste { session: u64 },
}

/// An edit menu item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditAction {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

impl EditAction {
    /// The item's label (English for now).
    pub fn label(self) -> &'static str {
        match self {
            EditAction::Cut => "Cut",
            EditAction::Copy => "Copy",
            EditAction::Paste => "Paste",
            EditAction::SelectAll => "Select all",
        }
    }
}

/// The focused field, as the keyboard sees it: UTF-16 offsets, window
/// coordinates in logical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct ImeSnapshot {
    pub session: u64,
    pub text: String,
    pub selection: (usize, usize),
    pub composing: Option<(usize, usize)>,
    /// The caret (or the selection's focus end) in the window.
    pub caret: Rect,
    /// The field's frame in the window.
    pub frame: Rect,
}
