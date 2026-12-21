//! The editor (text-ime.md §4): text, selection and composing range, changed
//! only through [`Command`]s.

use std::fmt;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use ropey::Rope;
use unicode_segmentation::UnicodeSegmentation;

use super::units::{self, ByteIdx, CharIdx, Selection, Utf16Idx};

/// How long consecutive typing keeps merging into one undo step.
const UNDO_MERGE: Duration = Duration::from_secs(1);

/// Transforms committed text before it goes into a field.
pub type TextFilter = Rc<dyn Fn(&str) -> String>;

/// A field's editing rules.
#[derive(Clone, Default)]
pub struct FieldConfig {
    /// Allow newlines. A single-line field turns pasted or committed newlines
    /// into spaces, and [`Command::InsertNewline`] asks for submit instead.
    pub multiline: bool,
    /// The most characters (grapheme clusters) the field holds. Applied to
    /// committed text only, never while the keyboard is composing.
    pub max_length: Option<usize>,
    /// Transforms committed text before it goes in, for example keeping only
    /// digits. Runs on each committed insertion, never while composing.
    pub filter: Option<TextFilter>,
}

impl fmt::Debug for FieldConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FieldConfig")
            .field("multiline", &self.multiline)
            .field("max_length", &self.max_length)
            .field("filter", &self.filter.is_some())
            .finish()
    }
}

/// What a [`Command::Move`] moves by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveUnit {
    /// One grapheme cluster: what the user sees as one character.
    Grapheme,
    /// One word (Unicode word boundaries).
    Word,
    /// To the start or end of the line. The app resolves it against the
    /// field's layout (soft-wrapped lines); the editor alone uses the line
    /// between newlines.
    Line,
    /// One line up (`Backward`) or down, keeping the caret's x; to the start
    /// or end of the text from the first or last line. Resolved against the
    /// layout like `Line`; the editor alone keeps the column of the hard
    /// line.
    Row,
    /// To the start or end of the paragraph (the text between newlines); at
    /// the boundary already, on to the previous or next one.
    Paragraph,
    /// To the start or end of the whole text.
    Document,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Which way a [`Command::Move`] goes.
pub enum Direction {
    /// Towards the start of the text.
    Backward,
    /// Towards the end of the text.
    Forward,
}

/// Who caused a change. It decides how the keyboard is told (text-ime.md §7):
/// echoing the keyboard's own edits back as a restart breaks suggestions.
/// Ordered by how strongly the keyboard must be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChangeOrigin {
    /// The keyboard itself (commit, compose, delete-surrounding).
    Keyboard,
    /// A tap, a drag of a selection handle, a menu item, a hardware key.
    Gesture,
    /// A filter or length limit changed committed text.
    Filter,
    /// App code set the text.
    App,
}

/// Platform-neutral editing commands (text-ime.md §4). The bridges translate
/// platform quirks (relative cursors, UTF-16 counts) before building them.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Replace the composing range (or the selection) with `text`, mark it as
    /// composing, and put the caret `cursor` chars from the start of `text`.
    SetComposing {
        /// The composing text.
        text: String,
        /// Where the caret goes, in chars from the start of `text` (may be negative or past its
        /// end).
        cursor: isize,
    },
    /// Replace the composing range (or the selection) with `text`, end the
    /// composition, and put the caret `cursor` chars from the start of `text`.
    Commit {
        /// The committed text.
        text: String,
        /// Where the caret goes, in chars from the start of `text` (may be negative or past its
        /// end).
        cursor: isize,
    },
    /// Mark existing text as composing; an empty range ends composition.
    SetComposingRegion(Range<CharIdx>),
    /// Keep the composed text, end the composition.
    FinishComposing,
    /// Replace any range (autocorrect, iOS `replaceRange`).
    Replace {
        /// The range to replace.
        range: Range<CharIdx>,
        /// What replaces it.
        text: String,
    },
    /// Delete `before` chars before the selection and `after` chars after it.
    DeleteSurrounding {
        /// Chars to delete before the selection.
        before: usize,
        /// Chars to delete after it.
        after: usize,
    },
    /// Select this range (an empty one puts the caret).
    SetSelection(Selection),
    /// Delete the selection, or the grapheme (or word) before the caret.
    Backspace {
        /// Delete a word instead of a grapheme.
        word: bool,
    },
    /// Delete the selection, or the grapheme (or word) after the caret.
    DeleteForward {
        /// Delete a word instead of a grapheme.
        word: bool,
    },
    /// A newline in a multiline field; otherwise a submit request.
    InsertNewline,
    /// Move the caret (or the selection's moving end).
    Move {
        /// By how much.
        unit: MoveUnit,
        /// Which way.
        direction: Direction,
        /// Extend the selection instead of moving the caret (Shift held).
        extend: bool,
    },
    /// Select all the text.
    SelectAll,
    /// Delete the selection and return it in [`Applied::copied`].
    Cut,
    /// Return the selection in [`Applied::copied`].
    Copy,
    /// Insert clipboard text (read by the host) over the selection.
    Paste(String),
    /// Undo the last change (or batch of changes).
    Undo,
    /// Redo the last undone change.
    Redo,
    /// Start a batch: changes until [`Command::EndBatch`] undo together.
    BeginBatch,
    /// End the batch started by [`Command::BeginBatch`].
    EndBatch,
    /// Replace all text and put the caret at the end (the app set the bound
    /// state).
    SetText(String),
}

impl Command {
    /// Commit `text` with the caret after it.
    pub fn commit(text: impl Into<String>) -> Self {
        let text = text.into();
        let cursor = text.chars().count() as isize;
        Self::Commit { text, cursor }
    }

    /// Compose `text` with the caret after it.
    pub fn compose(text: impl Into<String>) -> Self {
        let text = text.into();
        let cursor = text.chars().count() as isize;
        Self::SetComposing { text, cursor }
    }
}

/// What applying a command did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    /// Text, selection or composing range changed.
    pub changed: bool,
    /// The user asked to submit (newline in a single-line field).
    pub submit: bool,
    /// Text to put on the clipboard (`Cut`, `Copy`).
    pub copied: Option<String>,
    /// Refused, for example undo while a batch edit is open.
    pub rejected: bool,
}

/// What to tell the keyboard once a change (or a whole batch) is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImeUpdate {
    /// The strongest origin among the changes it covers.
    pub origin: ChangeOrigin,
    /// The editor revision after the changes.
    pub revision: u64,
}

impl ImeUpdate {
    /// The keyboard's view of the text is stale: Android `restartInput`, iOS
    /// `textWillChange` / `textDidChange`.
    pub fn needs_restart(&self) -> bool {
        self.origin >= ChangeOrigin::Filter
    }
}

#[derive(Clone)]
struct Snapshot {
    text: Rope,
    selection: Selection,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Insert,
    Delete,
    /// Part of a composition still open: always merges, so a composed word
    /// is one step.
    Composing,
    Other,
}

struct UndoEntry {
    before: Snapshot,
    after: Snapshot,
    /// The text revision `after` was taken at; a later edit merges only if
    /// the text did not change in between and the caret did not move.
    after_text_revision: u64,
    kind: EditKind,
    at: Instant,
}

/// Text, selection and composing range, with undo, filters and keyboard
/// notifications.
pub struct Editor {
    text: Rope,
    selection: Selection,
    composing: Option<Range<usize>>,
    config: FieldConfig,
    undo: Vec<UndoEntry>,
    redo: Vec<UndoEntry>,
    revision: u64,
    /// Increases on text changes only (undo merging).
    text_revision: u64,
    batch_depth: u32,
    pending: Option<ImeUpdate>,
    /// Set by `splice` during a command.
    text_changed: bool,
}

impl fmt::Debug for Editor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Editor")
            .field("text", &self.text.to_string())
            .field("selection", &self.selection)
            .field("composing", &self.composing)
            .field("revision", &self.revision)
            .finish_non_exhaustive()
    }
}

impl Editor {
    /// An empty editor with this configuration.
    pub fn new(config: FieldConfig) -> Self {
        Self {
            text: Rope::new(),
            selection: Selection::default(),
            composing: None,
            config,
            undo: Vec::new(),
            redo: Vec::new(),
            revision: 0,
            text_revision: 0,
            batch_depth: 0,
            pending: None,
            text_changed: false,
        }
    }

    /// An editor holding `text` (newlines normalised), caret at the end, no
    /// undo history.
    pub fn with_text(config: FieldConfig, text: &str) -> Self {
        let mut editor = Self::new(config);
        editor.text = Rope::from_str(&editor.sanitize(text));
        editor.selection = Selection::caret(CharIdx(editor.text.len_chars()));
        editor
    }

    // --- Reading ---

    /// The whole text.
    pub fn text(&self) -> String {
        self.text.to_string()
    }

    /// Length in chars.
    pub fn len_chars(&self) -> usize {
        self.text.len_chars()
    }

    /// The length in UTF-16 code units, as platform text APIs count.
    pub fn len_utf16(&self) -> Utf16Idx {
        Utf16Idx(self.text.len_utf16_cu())
    }

    /// The text in `range` (clamped).
    pub fn slice(&self, range: Range<CharIdx>) -> String {
        let (start, end) = self.clamp_range(range);
        self.text.slice(start..end).to_string()
    }

    /// The selection (the caret when it is empty).
    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// The selected text.
    pub fn selected_text(&self) -> String {
        self.slice(self.selection.range())
    }

    /// The range being composed by the keyboard, if any.
    pub fn composing(&self) -> Option<Range<CharIdx>> {
        self.composing
            .as_ref()
            .map(|c| CharIdx(c.start)..CharIdx(c.end))
    }

    /// The keyboard is still composing; the text includes uncommitted input.
    pub fn is_composing(&self) -> bool {
        self.composing.is_some()
    }

    /// Increases on every change of text, selection or composing range.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The field's configuration: kind, keyboard, limits.
    pub fn config(&self) -> &FieldConfig {
        &self.config
    }

    /// Changes the configuration; the text stays.
    pub fn set_config(&mut self, config: FieldConfig) {
        self.config = config;
    }

    /// Whether there is a change to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is an undone change to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    // --- Units ---

    /// A char position as a UTF-16 position.
    pub fn to_utf16(&self, pos: CharIdx) -> Utf16Idx {
        units::char_to_utf16(&self.text, pos)
    }

    /// Clamped to the text; a position inside a surrogate pair snaps to the
    /// start of that character.
    pub fn from_utf16(&self, pos: Utf16Idx) -> CharIdx {
        units::utf16_to_char(&self.text, pos)
    }

    /// A char position as a byte offset in the UTF-8 text.
    pub fn to_byte(&self, pos: CharIdx) -> ByteIdx {
        units::char_to_byte(&self.text, pos)
    }

    /// A byte offset as a char position.
    pub fn from_byte(&self, pos: ByteIdx) -> CharIdx {
        units::byte_to_char(&self.text, pos)
    }

    /// The grapheme cluster boundary before `pos`.
    pub fn prev_grapheme(&self, pos: CharIdx) -> CharIdx {
        CharIdx(units::prev_grapheme(self.text.slice(..), pos.0))
    }

    /// The grapheme cluster boundary after `pos`.
    pub fn next_grapheme(&self, pos: CharIdx) -> CharIdx {
        CharIdx(units::next_grapheme(self.text.slice(..), pos.0))
    }

    /// The word segment at `pos` (Unicode word bounds), for a double tap:
    /// the segment that starts at or spans `pos`, or at a paragraph end the
    /// one before it. A run of spaces is a segment too. Empty in an empty
    /// paragraph.
    pub fn word_at(&self, pos: CharIdx) -> Range<CharIdx> {
        let pos = pos.0.min(self.len_chars());
        let (start, end) = self.paragraph(pos);
        let para = self.text.slice(start..end).to_string();
        let mut at = start;
        let mut last = pos..pos;
        for segment in para.split_word_bounds() {
            if segment.chars().all(|c| c == '\n' || c == '\r') {
                break; // the paragraph's line break
            }
            let next = at + segment.chars().count();
            if pos < next {
                return CharIdx(at)..CharIdx(next);
            }
            last = at..next;
            at = next;
        }
        CharIdx(last.start)..CharIdx(last.end)
    }

    /// Whether `pos` sits between two grapheme clusters (the caret may only rest there after a user
    /// gesture).
    pub fn is_grapheme_boundary(&self, pos: CharIdx) -> bool {
        units::is_grapheme_boundary(self.text.slice(..), pos.0)
    }

    // --- Changing ---

    /// The app set the text (the bound state changed): ends composition,
    /// replaces the text, puts the caret at the end, and asks the keyboard to
    /// restart.
    pub fn set_text(&mut self, text: impl Into<String>) -> Applied {
        self.apply(Command::SetText(text.into()), ChangeOrigin::App)
    }

    /// Applies `command`, from `origin`, and says what changed.
    pub fn apply(&mut self, command: Command, origin: ChangeOrigin) -> Applied {
        self.apply_at(command, origin, Instant::now())
    }

    /// [`apply`](Self::apply) at a given time, for undo merging in tests.
    pub fn apply_at(&mut self, command: Command, origin: ChangeOrigin, now: Instant) -> Applied {
        let before = Snapshot {
            text: self.text.clone(),
            selection: self.selection,
        };
        let before_text_revision = self.text_revision;
        let before_composing = self.composing.clone();
        self.text_changed = false;
        let mut origin = origin;
        let mut kind = EditKind::Other;
        let mut out = Applied::default();
        let mut record_undo = true;

        match command {
            Command::SetComposing { text, cursor } => {
                let range = self.replace_target();
                let text = self.sanitize(&text);
                let n = self.splice(range.clone(), &text);
                self.composing = (n > 0).then(|| range.start..range.start + n);
                self.selection = Selection::caret(self.offset(range.start, cursor));
                kind = EditKind::Composing;
            }
            Command::Commit { text, cursor } => {
                let was_composing = self.composing.is_some();
                let range = self.replace_target();
                let (committed, filtered) = self.committed(range.clone(), &text);
                let n = self.splice(range.clone(), &committed);
                self.composing = None;
                let cursor = map_cursor(cursor, text.chars().count(), n);
                self.selection = Selection::caret(self.offset(range.start, cursor));
                if filtered {
                    origin = origin.max(ChangeOrigin::Filter);
                }
                kind = if was_composing {
                    EditKind::Composing
                } else {
                    EditKind::Insert
                };
            }
            Command::SetComposingRegion(range) => {
                if self.finish_composing() {
                    origin = origin.max(ChangeOrigin::Filter);
                }
                let (start, end) = self.clamp_range(range);
                self.composing = (start < end).then_some(start..end);
                kind = EditKind::Insert;
            }
            Command::FinishComposing => {
                if self.finish_composing() {
                    origin = origin.max(ChangeOrigin::Filter);
                }
                kind = EditKind::Insert;
            }
            Command::Replace { range, text } => {
                let (start, end) = self.clamp_range(range);
                let (text, filtered) = self.committed(start..end, &text);
                // The iOS keyboard "accepts" the word around the caret
                // with its own text when the selection is about to move;
                // that must not pull a caret inside the word to its end.
                let same = self.text.slice(start..end) == text.as_str();
                let n = if same {
                    end - start
                } else {
                    self.splice(start..end, &text)
                };
                let map = |p: CharIdx| {
                    CharIdx(if p.0 <= start || same {
                        p.0
                    } else if p.0 >= end {
                        p.0 - (end - start) + n
                    } else {
                        start + n
                    })
                };
                self.selection.anchor = map(self.selection.anchor);
                self.selection.focus = map(self.selection.focus);
                if filtered {
                    origin = origin.max(ChangeOrigin::Filter);
                }
            }
            Command::DeleteSurrounding { before, after } => {
                let Range { start, end } = self.selection.range();
                let after_end = end.0.saturating_add(after).min(self.len_chars());
                self.splice(end.0..after_end, "");
                let before_start = start.0.saturating_sub(before);
                self.splice(before_start..start.0, "");
                let removed = start.0 - before_start;
                self.selection.anchor.0 -= removed;
                self.selection.focus.0 -= removed;
                kind = EditKind::Delete;
            }
            Command::SetSelection(selection) => {
                let len = self.len_chars();
                self.selection = Selection {
                    anchor: CharIdx(selection.anchor.0.min(len)),
                    focus: CharIdx(selection.focus.0.min(len)),
                    affinity: selection.affinity,
                };
            }
            Command::Backspace { word } => {
                self.delete(Direction::Backward, word, &mut origin);
                kind = EditKind::Delete;
            }
            Command::DeleteForward { word } => {
                self.delete(Direction::Forward, word, &mut origin);
                kind = EditKind::Delete;
            }
            Command::InsertNewline => {
                if self.finish_composing() {
                    origin = origin.max(ChangeOrigin::Filter);
                }
                if self.config.multiline {
                    let range = self.selection.start().0..self.selection.end().0;
                    let (text, filtered) = self.committed(range.clone(), "\n");
                    let n = self.splice(range.clone(), &text);
                    self.selection = Selection::caret(CharIdx(range.start + n));
                    if filtered {
                        origin = origin.max(ChangeOrigin::Filter);
                    }
                    kind = EditKind::Insert;
                } else {
                    out.submit = true;
                }
            }
            Command::Move {
                unit,
                direction,
                extend,
            } => {
                if self.finish_composing() {
                    origin = origin.max(ChangeOrigin::Filter);
                }
                let sel = self.selection;
                if !extend && !sel.is_collapsed() && unit == MoveUnit::Grapheme {
                    self.selection = Selection::caret(match direction {
                        Direction::Backward => sel.start(),
                        Direction::Forward => sel.end(),
                    });
                } else {
                    let to = CharIdx(self.move_target(sel.focus.0, unit, direction));
                    self.selection = if extend {
                        Selection::new(sel.anchor, to)
                    } else {
                        Selection::caret(to)
                    };
                }
            }
            Command::SelectAll => {
                self.selection = Selection::new(CharIdx(0), CharIdx(self.len_chars()));
            }
            Command::Copy => {
                if !self.selection.is_collapsed() {
                    out.copied = Some(self.selected_text());
                }
            }
            Command::Cut => {
                if !self.selection.is_collapsed() {
                    if self.finish_composing() {
                        origin = origin.max(ChangeOrigin::Filter);
                    }
                    out.copied = Some(self.selected_text());
                    let Range { start, end } = self.selection.range();
                    self.splice(start.0..end.0, "");
                    self.selection = Selection::caret(start);
                }
            }
            Command::Paste(text) => {
                if self.finish_composing() {
                    origin = origin.max(ChangeOrigin::Filter);
                }
                let range = self.selection.start().0..self.selection.end().0;
                let (text, filtered) = self.committed(range.clone(), &text);
                let n = self.splice(range.clone(), &text);
                self.selection = Selection::caret(CharIdx(range.start + n));
                if filtered {
                    origin = origin.max(ChangeOrigin::Filter);
                }
            }
            Command::Undo | Command::Redo => {
                record_undo = false;
                if self.batch_depth > 0 {
                    out.rejected = true;
                } else {
                    let undo = command == Command::Undo;
                    let (from, to) = if undo {
                        (&mut self.undo, &mut self.redo)
                    } else {
                        (&mut self.redo, &mut self.undo)
                    };
                    match from.pop() {
                        Some(mut entry) => {
                            entry.kind = EditKind::Other;
                            let target = if undo { &entry.before } else { &entry.after };
                            self.text = target.text.clone();
                            self.selection = target.selection;
                            self.composing = None;
                            self.text_changed = true;
                            self.text_revision += 1;
                            to.push(entry);
                            // Not text the keyboard typed: it restarts.
                            origin = origin.max(ChangeOrigin::Filter);
                        }
                        None => out.rejected = true,
                    }
                }
            }
            Command::BeginBatch => {
                self.batch_depth += 1;
            }
            Command::EndBatch => {
                self.batch_depth = self.batch_depth.saturating_sub(1);
            }
            Command::SetText(text) => {
                self.composing = None;
                let text = self.sanitize(&text);
                let len = self.len_chars();
                let n = self.splice(0..len, &text);
                self.selection = Selection::caret(CharIdx(n));
                origin = origin.max(ChangeOrigin::App);
            }
        }

        let changed = self.text_changed
            || self.selection != before.selection
            || self.composing != before_composing;
        if changed {
            self.revision += 1;
            let origin = match self.pending {
                Some(p) => p.origin.max(origin),
                None => origin,
            };
            self.pending = Some(ImeUpdate {
                origin,
                revision: self.revision,
            });
            if self.text_changed && record_undo {
                self.record(kind, before, before_text_revision, now);
            }
            if self.composing.is_none() {
                // A finished composition becomes ordinary typing, which
                // merges with the next word only within the time limit.
                if let Some(last) = self.undo.last_mut() {
                    if last.kind == EditKind::Composing {
                        last.kind = EditKind::Insert;
                    }
                }
            }
        }
        out.changed = changed;
        self.check_invariants();
        out
    }

    /// The update for the keyboard, once no batch is open.
    pub fn take_update(&mut self) -> Option<ImeUpdate> {
        if self.batch_depth > 0 {
            None
        } else {
            self.pending.take()
        }
    }

    // --- Internals ---

    fn clamp_range(&self, range: Range<CharIdx>) -> (usize, usize) {
        let len = self.len_chars();
        let a = range.start.0.min(len);
        let b = range.end.0.min(len);
        (a.min(b), a.max(b))
    }

    /// `start + offset`, clamped into the text.
    fn offset(&self, start: usize, offset: isize) -> CharIdx {
        let pos = (start as isize).saturating_add(offset).max(0) as usize;
        CharIdx(pos.min(self.len_chars()))
    }

    /// The composing range, else the selection.
    fn replace_target(&self) -> Range<usize> {
        match &self.composing {
            Some(c) => c.clone(),
            None => self.selection.start().0..self.selection.end().0,
        }
    }

    /// Replaces `range` with `text`; keeps the composing range in step (it
    /// ends if the edit overlaps it). Returns the inserted length in chars.
    fn splice(&mut self, range: Range<usize>, text: &str) -> usize {
        let n = text.chars().count();
        if range.is_empty() && n == 0 {
            return 0;
        }
        if !range.is_empty() {
            self.text.remove(range.clone());
        }
        self.text.insert(range.start, text);
        if !self.text_changed {
            self.text_changed = true;
            self.text_revision += 1;
        }
        if let Some(c) = &self.composing {
            if range.end <= c.start {
                let shift = |p: usize| p - range.len() + n;
                self.composing = Some(shift(c.start)..shift(c.end));
            } else if range.start >= c.end {
                // After the composing range: unchanged.
            } else {
                self.composing = None;
            }
        }
        n
    }

    /// Newlines normalised: `\n` only in a multiline field, spaces otherwise.
    fn sanitize(&self, text: &str) -> String {
        if !text.contains(['\r', '\n']) {
            return text.to_owned();
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if self.config.multiline {
            text
        } else {
            text.replace('\n', " ")
        }
    }

    /// `text` as it goes in over `range` once committed: newlines
    /// normalised, filtered, and cut to the length limit. The flag says it
    /// differs from what was sent.
    fn committed(&self, range: Range<usize>, text: &str) -> (String, bool) {
        let mut out = self.sanitize(text);
        if let Some(filter) = &self.config.filter {
            out = self.sanitize(&filter(&out));
        }
        if let Some(max) = self.config.max_length {
            let mut rest = self.text.slice(..range.start).to_string();
            rest.push_str(&self.text.slice(range.end..).to_string());
            let room = max.saturating_sub(rest.graphemes(true).count());
            if let Some((cut, _)) = out.grapheme_indices(true).nth(room) {
                out.truncate(cut);
            }
        }
        let changed = out != text;
        (out, changed)
    }

    /// Ends composition, running the filter and limit over the composed text.
    /// Returns whether they changed it.
    fn finish_composing(&mut self) -> bool {
        let Some(c) = self.composing.take() else {
            return false;
        };
        let composed = self.text.slice(c.clone()).to_string();
        let (text, filtered) = self.committed(c.clone(), &composed);
        if !filtered {
            return false;
        }
        let n = self.splice(c.clone(), &text);
        let map = |p: CharIdx| {
            CharIdx(if p.0 <= c.start {
                p.0
            } else if p.0 >= c.end {
                p.0 - c.len() + n
            } else {
                (c.start + n).min(p.0)
            })
        };
        self.selection.anchor = map(self.selection.anchor);
        self.selection.focus = map(self.selection.focus);
        true
    }

    fn delete(&mut self, direction: Direction, word: bool, origin: &mut ChangeOrigin) {
        if self.finish_composing() {
            *origin = (*origin).max(ChangeOrigin::Filter);
        }
        let sel = self.selection;
        let (start, end) = if !sel.is_collapsed() {
            (sel.start().0, sel.end().0)
        } else {
            let caret = sel.focus.0;
            let unit = if word {
                MoveUnit::Word
            } else {
                MoveUnit::Grapheme
            };
            let to = self.move_target(caret, unit, direction);
            (caret.min(to), caret.max(to))
        };
        self.splice(start..end, "");
        self.selection = Selection::caret(CharIdx(start));
    }

    /// The bounds of the paragraph (text between newlines) holding `pos`.
    fn paragraph(&self, pos: usize) -> (usize, usize) {
        let line = self.text.char_to_line(pos);
        let start = self.text.line_to_char(line);
        let slice = self.text.line(line);
        let mut len = slice.len_chars();
        if len > 0 && slice.char(len - 1) == '\n' {
            len -= 1;
        }
        (start, start + len)
    }

    fn move_target(&self, pos: usize, unit: MoveUnit, direction: Direction) -> usize {
        let len = self.len_chars();
        let text = self.text.slice(..);
        match (unit, direction) {
            (MoveUnit::Grapheme, Direction::Backward) => units::prev_grapheme(text, pos),
            (MoveUnit::Grapheme, Direction::Forward) => units::next_grapheme(text, pos),
            (MoveUnit::Word, Direction::Backward) => self.prev_word(pos),
            (MoveUnit::Word, Direction::Forward) => self.next_word(pos),
            (MoveUnit::Line, Direction::Backward) => self.paragraph(pos).0,
            (MoveUnit::Line, Direction::Forward) => self.paragraph(pos).1,
            (MoveUnit::Paragraph, Direction::Backward) => {
                let start = self.paragraph(pos).0;
                if pos == start && pos > 0 {
                    self.paragraph(pos - 1).0
                } else {
                    start
                }
            }
            (MoveUnit::Paragraph, Direction::Forward) => {
                let end = self.paragraph(pos).1;
                if pos == end && pos < len {
                    self.paragraph(pos + 1).1
                } else {
                    end
                }
            }
            (MoveUnit::Row, Direction::Backward) => {
                let (start, _) = self.paragraph(pos);
                if start == 0 {
                    0
                } else {
                    let (prev, prev_end) = self.paragraph(start - 1);
                    (prev + (pos - start)).min(prev_end)
                }
            }
            (MoveUnit::Row, Direction::Forward) => {
                let (start, end) = self.paragraph(pos);
                if end >= len {
                    len
                } else {
                    let (next, next_end) = self.paragraph(end + 1);
                    (next + (pos - start)).min(next_end)
                }
            }
            (MoveUnit::Document, Direction::Backward) => 0,
            (MoveUnit::Document, Direction::Forward) => len,
        }
    }

    /// Word segments of the paragraph holding `pos`, as char ranges.
    fn words(&self, pos: usize) -> (usize, usize, Vec<(usize, usize)>) {
        let (start, end) = self.paragraph(pos);
        let para = self.text.slice(start..end).to_string();
        let mut words = Vec::new();
        let mut chars = start;
        for segment in para.split_word_bounds() {
            let n = segment.chars().count();
            if !segment.chars().all(char::is_whitespace) {
                words.push((chars, chars + n));
            }
            chars += n;
        }
        (start, end, words)
    }

    /// Start of the word before `pos`; from a paragraph start, the end of
    /// the previous paragraph.
    fn prev_word(&self, pos: usize) -> usize {
        let (start, _, words) = self.words(pos);
        if pos == start {
            return pos.saturating_sub(1);
        }
        words
            .iter()
            .rev()
            .find(|w| w.0 < pos)
            .map_or(start, |w| w.0)
    }

    /// End of the word after `pos`; from a paragraph end, the start of the
    /// next paragraph.
    fn next_word(&self, pos: usize) -> usize {
        let (_, end, words) = self.words(pos);
        if pos == end {
            return (pos + 1).min(self.len_chars());
        }
        words.iter().find(|w| w.1 > pos).map_or(end, |w| w.1)
    }

    /// Merges or pushes an undo step for a text change.
    fn record(
        &mut self,
        kind: EditKind,
        before: Snapshot,
        before_text_revision: u64,
        now: Instant,
    ) {
        self.redo.clear();
        let after = Snapshot {
            text: self.text.clone(),
            selection: self.selection,
        };
        if let Some(last) = self.undo.last_mut() {
            let typing = |k: EditKind| matches!(k, EditKind::Insert | EditKind::Composing);
            let same_text = last.after_text_revision == before_text_revision;
            let same_caret = last.after.selection == before.selection;
            let merge = same_text
                && (last.kind == EditKind::Composing
                    || (same_caret
                        && now.saturating_duration_since(last.at) < UNDO_MERGE
                        && ((typing(last.kind) && typing(kind))
                            || (last.kind == EditKind::Delete && kind == EditKind::Delete))));
            if merge {
                last.after = after;
                last.after_text_revision = self.text_revision;
                last.kind = kind;
                last.at = now;
                return;
            }
        }
        self.undo.push(UndoEntry {
            before,
            after,
            after_text_revision: self.text_revision,
            kind,
            at: now,
        });
    }

    /// text-ime.md §4 invariants, in debug builds.
    fn check_invariants(&self) {
        if cfg!(debug_assertions) {
            let len = self.len_chars();
            assert!(self.selection.anchor.0 <= len && self.selection.focus.0 <= len);
            if let Some(c) = &self.composing {
                assert!(c.start < c.end && c.end <= len, "composing {c:?} in {len}");
            }
            if !self.config.multiline {
                assert!(
                    !self.text.chars().any(|c| c == '\n'),
                    "newline in a single-line field"
                );
            }
        }
    }
}

/// Moves a caret offset given relative to the sent text so it means the same
/// place in the committed text, when a filter changed the length.
fn map_cursor(cursor: isize, sent: usize, committed: usize) -> isize {
    if sent == committed {
        cursor
    } else if cursor >= sent as isize {
        cursor - sent as isize + committed as isize
    } else {
        cursor.min(committed as isize)
    }
}
