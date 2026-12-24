//! What a focused field asks of the platform keyboard (text-ime.md §8, §9),
//! and what the app tells the host bridge.

use morpho_draw::Rect;

/// Which keyboard layout to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Keyboard {
    /// Letters, with suggestions.
    #[default]
    Text,
    /// An email address: `@` and `.` at hand.
    Email,
    /// A web address: `/` and `.` at hand.
    Url,
    /// Digits only.
    Number,
    /// Digits and a decimal separator.
    Decimal,
    /// A phone number: digits, `+`, `*` and `#`.
    Phone,
}

/// The label of the keyboard's action key, and what it does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Submit {
    /// Done in a single-line field, newline in a multiline one.
    #[default]
    Default,
    /// "Done": closes the keyboard.
    Done,
    /// Moves focus to the next field.
    Next,
    /// "Search".
    Search,
    /// "Send".
    Send,
    /// "Go": opens what the field holds (a web address).
    Go,
}

/// Automatic capitalisation by the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Capitalization {
    /// No automatic capitals.
    None,
    /// Every character in capitals.
    Characters,
    /// The first letter of each word.
    Words,
    /// The first letter of each sentence.
    #[default]
    Sentences,
}

/// Everything the keyboard needs to know about the focused field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct InputConfig {
    /// Which keyboard layout.
    pub keyboard: Keyboard,
    /// The action key's label and job.
    pub submit: Submit,
    /// Several lines: the return key adds a line.
    pub multiline: bool,
    /// Whether the keyboard corrects and suggests.
    pub autocorrect: bool,
    /// Automatic capitals.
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
    Show {
        /// The new keyboard session.
        session: u64,
        /// The focused field's keyboard settings.
        config: InputConfig,
    },
    /// No field has focus: hide the keyboard and end the session.
    Hide,
    /// The text changed under the keyboard (app code, a filter, undo): the
    /// keyboard must drop what it knows (Android `restartInput`, iOS
    /// `textWillChange` / `textDidChange`).
    Restart {
        /// The keyboard session.
        session: u64,
    },
    /// Selection or composing range moved (Android `updateSelection`). UTF-16
    /// offsets. `keyboard` is true when the keyboard made the change itself,
    /// so iOS sends no `selectionDidChange` for it.
    Update {
        /// The keyboard session.
        session: u64,
        /// The selection, in UTF-16 offsets (start, end).
        selection: (usize, usize),
        /// The composing range, if any.
        composing: Option<(usize, usize)>,
        /// Whether the keyboard made the change itself.
        keyboard: bool,
    },
    /// Show the platform's own edit menu (iOS `UIEditMenuInteraction`) at
    /// `rect`, the selection's bounds in window coordinates, offering
    /// `actions`. Only hosts that use `TextGestures::Ios` (in `morpho-core`) get
    /// it; Android's menu is drawn by Morpho.
    ShowMenu {
        /// The keyboard session.
        session: u64,
        /// The selection's bounds in the window.
        rect: Rect,
        /// The menu's items.
        actions: Vec<EditAction>,
    },
    /// Hide the platform's edit menu.
    HideMenu,
    /// Put `text` on the clipboard (Copy or Cut from the edit menu).
    SetClipboard(String),
    /// Paste from the edit menu: read the clipboard and pass its text to
    /// `App::ime_paste(session, ..)`.
    Paste {
        /// The keyboard session.
        session: u64,
    },
}

/// An edit menu item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditAction {
    /// Cut the selection to the clipboard.
    Cut,
    /// Copy the selection to the clipboard.
    Copy,
    /// Paste the clipboard over the selection.
    Paste,
    /// Select all the text.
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
    /// The keyboard session this snapshot belongs to.
    pub session: u64,
    /// The field's text, composing text included.
    pub text: String,
    /// The selection, in UTF-16 offsets (start, end).
    pub selection: (usize, usize),
    /// The composing range, if any.
    pub composing: Option<(usize, usize)>,
    /// The caret (or the selection's focus end) in the window.
    pub caret: Rect,
    /// The field's frame in the window.
    pub frame: Rect,
}
