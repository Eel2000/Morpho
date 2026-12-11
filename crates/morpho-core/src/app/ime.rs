//! Focus and the keyboard (text-ime.md §7): which field has focus, the
//! session the host's keyboard bridge talks to, and what the bridge is asked
//! to do.

use std::rc::Rc;

use super::select::{FieldTouch, TextGestures};
use super::App;
use crate::edit::{
    ChangeOrigin, CharIdx, Command, Editor, ImeRequest, ImeSnapshot, InputConfig, MoveUnit, Submit,
};
use crate::layout::Insets;
use crate::tree::{Axis, NodeId};
use crate::view::Field;
use crate::Rect;

/// Space kept between a revealed caret and the keyboard or the screen edge.
const REVEAL_MARGIN: f32 = 16.0;
/// How long the caret stays shown, then hidden, seconds (Android's
/// `Editor.BLINK`). It restarts shown on every edit, move and tap.
pub(super) const CARET_BLINK: f64 = 0.5;
/// The longest gap between the taps of a double tap, seconds (Android's
/// `DOUBLE_TAP_TIMEOUT`).
const DOUBLE_TAP_TIMEOUT: f64 = 0.3;
/// How far apart the taps of a double tap may land, logical pixels
/// (Android's `DOUBLE_TAP_SLOP`).
const DOUBLE_TAP_SLOP: f32 = 100.0;

/// Focus and keyboard state of an app.
#[derive(Default)]
pub(super) struct Ime {
    pub(super) focus: Option<Rc<Field>>,
    /// Increases with every focus change; the bridge passes it back so a
    /// late call meant for an earlier field is ignored.
    pub(super) session: u64,
    pub(super) requests: Vec<ImeRequest>,
    /// Height of the keyboard over the bottom of the window, logical pixels.
    pub(super) keyboard: f32,
    /// Scroll the focused caret into view after the next layout.
    pub(super) reveal: bool,
    /// The field a pointer went down on.
    pub(super) pressed: Option<NodeId>,
    /// When the caret last restarted its blink, app clock seconds.
    pub(super) caret_since: f64,
    /// When the caret next turns on or off, while one shows.
    pub(super) next_blink: Option<f64>,
    /// The last tap on a field: its node, time and place, to spot a double
    /// tap.
    pub(super) last_tap: Option<(NodeId, f64, (f32, f32))>,
    /// Which platform's text gestures and handles to follow.
    pub(super) gestures: TextGestures,
    /// Selection handles show while the focused field's selection, made by
    /// touch, is not collapsed.
    pub(super) handles: bool,
    /// A finger on a field that may become a long press or a handle drag.
    pub(super) touch: Option<FieldTouch>,
    /// The edit menu.
    pub(super) menu: super::menu::Menu,
    /// The x a run of up and down moves keeps, with where the last one
    /// left the caret (a move from anywhere else starts a new run).
    pub(super) goal_x: Option<(CharIdx, f32)>,
}

impl App {
    // --- For hosts ---

    /// Follows `gestures` for taps, long presses and selection handles in
    /// text fields. Android's by default; the iOS host sets
    /// [`TextGestures::Ios`].
    pub fn set_text_gestures(&mut self, gestures: TextGestures) {
        self.ime.gestures = gestures;
    }

    /// What the keyboard bridge must do, oldest first. Hosts call this after
    /// every event and frame, outside any call into the app (the bridge may
    /// call back synchronously, for example `onCreateInputConnection`).
    pub fn take_ime_requests(&mut self) -> Vec<ImeRequest> {
        self.sync_ime();
        self.sync_menu();
        std::mem::take(&mut self.ime.requests)
    }

    /// The current keyboard session, if a field has focus.
    pub fn ime_session(&self) -> Option<u64> {
        self.ime.focus.as_ref().map(|_| self.ime.session)
    }

    /// What the keyboard should look like for the focused field.
    pub fn ime_config(&self) -> Option<InputConfig> {
        self.ime.focus.as_ref().map(|f| f.input_config())
    }

    /// Reads the focused field's editor, for keyboard queries and unit
    /// conversions. `None` if `session` is not the current one.
    pub fn with_ime_editor<R>(&self, session: u64, f: impl FnOnce(&Editor) -> R) -> Option<R> {
        let field = self.ime_field(session)?;
        let editor = field.editor.borrow();
        Some(f(&editor))
    }

    /// The focused field as the keyboard sees it.
    pub fn ime_snapshot(&self) -> Option<ImeSnapshot> {
        let field = self.ime.focus.as_ref()?;
        let node = field.node.get();
        if !self.cx.tree.contains(node) {
            return None;
        }
        let content = self.cx.tree.content_box(node);
        let focus = field.editor.borrow().selection().focus;
        let r = field.caret_rect(content, focus);
        let caret = Rect::new(content.x + r.x, content.y + r.y, r.width, r.height);
        let editor = field.editor.borrow();
        let sel = editor.selection();
        let utf16 = |p: CharIdx| editor.to_utf16(p).0;
        Some(ImeSnapshot {
            session: self.ime.session,
            text: editor.text(),
            selection: (utf16(sel.anchor), utf16(sel.focus)),
            composing: editor.composing().map(|c| (utf16(c.start), utf16(c.end))),
            caret,
            frame: self.cx.tree.frame(node),
        })
    }

    /// The caret rectangle at UTF-16 offset `pos` of the focused field, in
    /// window coordinates (iOS `caretRectForPosition:`).
    pub fn ime_caret_at(&self, session: u64, pos: usize) -> Option<Rect> {
        let field = self.ime_field(session)?;
        let node = field.node.get();
        if !self.cx.tree.contains(node) {
            return None;
        }
        let content = self.cx.tree.content_box(node);
        let pos = field.editor.borrow().from_utf16(crate::edit::Utf16Idx(pos));
        let r = field.caret_rect(content, pos);
        Some(Rect::new(
            content.x + r.x,
            content.y + r.y,
            r.width,
            r.height,
        ))
    }

    /// The UTF-16 offset of the caret position nearest to a window point
    /// (iOS `closestPositionToPoint:`).
    pub fn ime_position_at(&self, session: u64, x: f32, y: f32) -> Option<usize> {
        let field = self.ime_field(session)?;
        let node = field.node.get();
        if !self.cx.tree.contains(node) {
            return None;
        }
        let content = self.cx.tree.content_box(node);
        let pos = field.position_at(content, x - content.x, y - content.y);
        Some(field.editor.borrow().to_utf16(pos).0)
    }

    /// Applies a keyboard command to the focused field. False (and nothing
    /// happens) if `session` is stale.
    pub fn ime_command(&mut self, session: u64, command: Command) -> bool {
        let Some(field) = self.ime_field(session).cloned() else {
            if cfg!(debug_assertions) {
                eprintln!("morpho: keyboard call for ended session {session} ignored: {command:?}");
            }
            return false;
        };
        // Typing closes the edit menu; the keyboard marking or finishing a
        // word (Samsung Keyboard does after a selection) does not.
        let quiet = matches!(
            command,
            Command::SetComposingRegion(_)
                | Command::FinishComposing
                | Command::BeginBatch
                | Command::EndBatch
                | Command::Copy
        );
        // Line moves follow the layout (soft-wrapped lines).
        let command = match command {
            Command::Move {
                unit: unit @ (MoveUnit::Line | MoveUnit::Row),
                direction,
                extend,
            } => self
                .layout_move(unit, direction, extend)
                .map_or(command, Command::SetSelection),
            command => command,
        };
        let applied = field.apply(command, ChangeOrigin::Keyboard);
        if applied.changed {
            self.field_changed(&field);
            if !quiet {
                self.hide_menu();
            }
        }
        if applied.submit {
            self.submit(&field);
        }
        true
    }

    /// The keyboard's action key (Android `performEditorAction`, iOS return
    /// key in a single-line field).
    pub fn ime_action(&mut self, session: u64) -> bool {
        let Some(field) = self.ime_field(session).cloned() else {
            return false;
        };
        self.submit(&field);
        true
    }

    /// How far the keyboard covers the bottom of the window, logical
    /// pixels. The root is laid out above it and the focused field scrolls
    /// into view.
    pub fn set_keyboard_inset(&mut self, bottom: f32) {
        let bottom = bottom.max(0.0);
        if bottom != self.ime.keyboard {
            self.ime.keyboard = bottom;
            self.ime.reveal = true;
            self.needs_frame.set(true);
        }
    }

    /// Takes focus away from the focused field and hides the keyboard.
    pub fn blur(&mut self) {
        if let Some(field) = self.ime.focus.take() {
            self.ime.handles = false;
            self.hide_menu();
            self.unfocus(&field);
            self.ime.session += 1;
            self.ime.requests.push(ImeRequest::Hide);
        }
    }

    // --- Inside the app ---

    fn ime_field(&self, session: u64) -> Option<&Rc<Field>> {
        self.ime
            .focus
            .as_ref()
            .filter(|_| session == self.ime.session)
    }

    pub(super) fn field_at(&self, x: f32, y: f32) -> Option<NodeId> {
        let fields = &self.cx.fields;
        self.hit(x, y, |id| fields.contains_key(&id))
    }

    /// A tap on a field: focus it and put the caret under the finger. A
    /// second tap close by, soon after, selects the word under it.
    pub(super) fn tap_field(&mut self, node: NodeId, x: f32, y: f32) {
        let Some(field) = self.cx.fields.get(&node).cloned() else {
            return;
        };
        let now = (self.clock)();
        let double = self.ime.last_tap.take().is_some_and(|(n, t, (px, py))| {
            n == node && now - t <= DOUBLE_TAP_TIMEOUT && (x - px).hypot(y - py) <= DOUBLE_TAP_SLOP
        });
        // The caret before this tap, if the field already had focus.
        let caret_before = self
            .ime
            .focus
            .as_ref()
            .filter(|f| Rc::ptr_eq(f, &field))
            .map(|f| f.editor.borrow().selection())
            .filter(|s| s.is_collapsed())
            .map(|s| s.focus);
        self.focus(&field);
        let content = self.cx.tree.content_box(node);
        let pos = field.position_at(content, x - content.x, y - content.y);
        let applied = if double {
            field.select_word(pos)
        } else {
            // A third tap starts over.
            self.ime.last_tap = Some((node, now, (x, y)));
            let pos = if self.ime.gestures == TextGestures::Ios {
                field.word_edge_near(pos)
            } else {
                pos
            };
            // A tap on the caret toggles the edit menu.
            if caret_before == Some(pos) && !self.ime.menu.was_open {
                self.show_menu();
            }
            field.place_caret(pos)
        };
        self.ime.handles = double;
        if double {
            self.show_menu();
        }
        if applied.changed {
            self.field_changed(&field);
        }
        self.restart_blink();
    }

    /// Shows the caret now and restarts its blink.
    pub(super) fn restart_blink(&mut self) {
        self.ime.caret_since = (self.clock)();
    }

    /// Sets the focused field's caret on or off for this frame and notes
    /// when it next flips. Before paint.
    pub(super) fn blink_caret(&mut self) {
        self.ime.next_blink = None;
        let Some(field) = &self.ime.focus else {
            return;
        };
        if !field.editor.borrow().selection().is_collapsed() {
            return;
        }
        let since = (self.clock)() - self.ime.caret_since;
        let phases = (since.max(0.0) / CARET_BLINK).floor();
        field.caret_on.set((phases as u64).is_multiple_of(2));
        self.ime.next_blink = Some(self.ime.caret_since + (phases + 1.0) * CARET_BLINK);
    }

    /// True once the caret is due to flip.
    pub(super) fn blink_due(&self) -> bool {
        self.ime.next_blink.is_some_and(|t| (self.clock)() >= t)
    }

    /// Gives `field` focus and opens a keyboard session for it. Focusing
    /// the focused field again asks to show the keyboard (it may have been
    /// dismissed) in the same session.
    pub(super) fn focus(&mut self, field: &Rc<Field>) {
        let same = self
            .ime
            .focus
            .as_ref()
            .is_some_and(|f| Rc::ptr_eq(f, field));
        if !same {
            if let Some(old) = self.ime.focus.take() {
                self.unfocus(&old);
            }
            self.ime.session += 1;
            self.ime.handles = false;
            self.hide_menu();
            field.focused.set(true);
            let node = field.node.get();
            self.cx.tree.set_modifiers(node, field.modifiers());
            // The new session starts from the current state.
            field.editor.borrow_mut().take_update();
            self.ime.focus = Some(field.clone());
        }
        self.restart_blink();
        self.ime.requests.push(ImeRequest::Show {
            session: self.ime.session,
            config: field.input_config(),
        });
        self.ime.reveal = true;
        self.repaint();
    }

    fn unfocus(&mut self, field: &Rc<Field>) {
        if field
            .apply(Command::FinishComposing, ChangeOrigin::Gesture)
            .changed
        {
            self.field_changed(field);
        }
        field.focused.set(false);
        field.editor.borrow_mut().take_update();
        let node = field.node.get();
        if self.cx.tree.contains(node) {
            self.cx.tree.set_modifiers(node, field.modifiers());
        }
        self.repaint();
    }

    /// A field's text or selection changed: lay it out again and repaint.
    pub(super) fn field_changed(&mut self, field: &Rc<Field>) {
        self.restart_blink();
        let node = field.node.get();
        if self.cx.tree.contains(node) {
            self.cx.tree.invalidate(node);
        }
        self.ime.reveal = true;
        self.repaint();
    }

    /// The action key or Enter in a single-line field.
    fn submit(&mut self, field: &Rc<Field>) {
        let submit = field.input_config().submit;
        if submit == Submit::Next {
            let node = field.node.get();
            let order = self.fields_in_order(self.root_of(node));
            let next = order
                .iter()
                .position(|&n| n == node)
                .and_then(|i| order.get(i + 1))
                .and_then(|n| self.cx.fields.get(n))
                .cloned();
            match next {
                Some(next) => {
                    self.focus(&next);
                    let end = CharIdx(next.editor.borrow().len_chars());
                    if next.place_caret(end).changed {
                        self.field_changed(&next);
                    }
                }
                None => self.blur(),
            }
            field.submit();
            return;
        }
        field.submit();
        if matches!(submit, Submit::Default | Submit::Done) {
            self.blur();
        }
    }

    /// Fields in layout order (depth first) under `root` (the root view or
    /// one layer), for `Submit::Next`.
    fn fields_in_order(&self, root: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if self.cx.fields.contains_key(&id) {
                out.push(id);
            }
            stack.extend(self.cx.tree.children(id).iter().rev());
        }
        out
    }

    /// Turns editor changes into requests; ends focus on a field that left
    /// the tree.
    pub(super) fn sync_ime(&mut self) {
        let Some(field) = self.ime.focus.clone() else {
            return;
        };
        let node = field.node.get();
        let alive = self
            .cx
            .fields
            .get(&node)
            .is_some_and(|f| Rc::ptr_eq(f, &field));
        if !alive {
            self.ime.focus = None;
            field.focused.set(false);
            self.ime.session += 1;
            self.ime.requests.push(ImeRequest::Hide);
            return;
        }
        let update = field.editor.borrow_mut().take_update();
        if let Some(update) = update {
            let session = self.ime.session;
            if update.needs_restart() {
                self.ime.requests.push(ImeRequest::Restart { session });
            } else {
                let editor = field.editor.borrow();
                let utf16 = |p: CharIdx| editor.to_utf16(p).0;
                let sel = editor.selection();
                self.ime.requests.push(ImeRequest::Update {
                    session,
                    selection: (utf16(sel.anchor), utf16(sel.focus)),
                    composing: editor.composing().map(|c| (utf16(c.start), utf16(c.end))),
                    keyboard: update.origin == ChangeOrigin::Keyboard,
                });
            }
        }
    }

    /// The root's padding: the safe area, and the keyboard at the bottom.
    pub(super) fn root_insets(&self, ignores_safe_area: bool) -> Insets {
        let mut insets = if ignores_safe_area {
            Insets::default()
        } else {
            self.safe_area
        };
        insets.bottom = insets.bottom.max(self.ime.keyboard);
        insets
    }

    /// Scrolls the scroll containers around the focused field so its caret
    /// is clear of the keyboard and the screen edges. After layout.
    pub(super) fn reveal_focus(&mut self) {
        if !std::mem::take(&mut self.ime.reveal) {
            return;
        }
        let Some(field) = self.ime.focus.clone() else {
            return;
        };
        let node = field.node.get();
        if !self.cx.tree.contains(node) {
            return;
        }
        let content = self.cx.tree.content_box(node);
        let focus = field.editor.borrow().selection().focus;
        let caret = field.caret_rect(content, focus);
        let (mut top, mut bottom) = (content.y + caret.y, content.y + caret.y + caret.height);
        let window_top = self.safe_area.top + REVEAL_MARGIN;
        let window_bottom =
            self.size.height - self.safe_area.bottom.max(self.ime.keyboard) - REVEAL_MARGIN;
        // From the field out: a text area scrolls its own text first, then
        // each scroll around it, each keeping the caret inside what it
        // shows of the window.
        let mut moved = false;
        let mut cur = Some(node);
        while let Some(id) = cur {
            if self.cx.tree.scroll_axis(id) == Some(Axis::Vertical) {
                let view = self.cx.tree.content_box(id);
                let (visible_top, visible_bottom) = if id == node {
                    (view.y, view.y + view.height)
                } else {
                    (
                        window_top.max(view.y),
                        window_bottom.min(view.y + view.height),
                    )
                };
                let delta = if bottom > visible_bottom {
                    bottom - visible_bottom
                } else if top < visible_top {
                    top - visible_top
                } else {
                    0.0
                };
                if delta != 0.0 {
                    let by = self.cx.tree.scroll_by(id, delta);
                    moved |= by != 0.0;
                    top -= by;
                    bottom -= by;
                }
            }
            cur = self.cx.tree.parent(id);
        }
        if moved {
            self.repaint();
        }
    }
}
