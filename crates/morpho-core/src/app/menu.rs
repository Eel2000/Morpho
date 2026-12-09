//! The edit menu (text-ime.md §10): Cut, Copy, Paste and Select all for the
//! focused field. On Android Morpho draws it as a floating toolbar over the
//! selection; on iOS the host shows the system menu from
//! [`ImeRequest::ShowMenu`], whose Paste needs no "Allow Paste?" prompt.
//!
//! The menu opens when a touch selection ends (long press, double tap,
//! handle drag) and when the caret is tapped; it closes on typing, on a
//! touch anywhere else, and when focus moves.

use std::rc::Rc;

use super::{App, TextGestures};
use crate::edit::{ChangeOrigin, CharIdx, Command, EditAction, ImeRequest};
use crate::text::TextStyle;
use crate::view::Field;
use crate::{Color, DisplayList, DrawCmd, Rect};

/// Height of the toolbar (Material's text toolbar is 48 dp).
const BAR_HEIGHT: f32 = 48.0;
const ITEM_PADDING: f32 = 16.0;
const FONT_SIZE: f32 = 14.0;
/// Space between the selection and the toolbar.
const GAP: f32 = 8.0;
/// Space kept between the toolbar and the window edges.
const MARGIN: f32 = 8.0;
const RADIUS: f32 = 8.0;
/// How far below the text Android's handles reach.
const HANDLE_DEPTH: f32 = 22.0;

/// The edit menu's state, in [`super::ime::Ime`].
#[derive(Default)]
pub(super) struct Menu {
    /// The menu should show.
    pub(super) open: bool,
    /// It was open when the current touch went down (a tap on the caret
    /// toggles it).
    pub(super) was_open: bool,
    /// Android: the drawn items, window coordinates, for hit testing.
    items: Vec<(Rect, EditAction)>,
    /// Android: the item a finger went down on.
    pub(super) pressed: Option<EditAction>,
    /// iOS: what the host was last asked to show.
    sent: Option<(Rect, Vec<EditAction>)>,
    /// The host said the clipboard has no text (Paste is left out).
    clipboard_empty: bool,
}

impl App {
    // --- For hosts ---

    /// Whether the clipboard holds text, so the edit menu offers Paste.
    /// Assumed true until a host says otherwise.
    pub fn set_clipboard_has_text(&mut self, has_text: bool) {
        if self.ime.menu.clipboard_empty == has_text {
            self.ime.menu.clipboard_empty = !has_text;
            if self.ime.menu.open {
                self.repaint();
            }
        }
    }

    /// Runs an edit menu item on the focused field. False if `session` is
    /// stale. Copy and Cut ask the host to set the clipboard
    /// ([`ImeRequest::SetClipboard`]); Paste asks it to read the clipboard
    /// ([`ImeRequest::Paste`]).
    pub fn edit_action(&mut self, session: u64, action: EditAction) -> bool {
        if self.ime_session() != Some(session) {
            return false;
        }
        let Some(field) = self.ime.focus.clone() else {
            return false;
        };
        match action {
            EditAction::Copy | EditAction::Cut => {
                if field.is_secure() {
                    return true;
                }
                let (command, origin) = if action == EditAction::Cut {
                    // The text changes under the keyboard: it restarts.
                    (Command::Cut, ChangeOrigin::App)
                } else {
                    (Command::Copy, ChangeOrigin::Gesture)
                };
                let applied = field.apply(command, origin);
                if let Some(text) = applied.copied {
                    self.ime.requests.push(ImeRequest::SetClipboard(text));
                }
                if applied.changed {
                    self.field_changed(&field);
                }
                if action == EditAction::Cut {
                    self.ime.handles = false;
                }
                self.hide_menu();
            }
            EditAction::Paste => {
                self.ime.requests.push(ImeRequest::Paste { session });
                self.hide_menu();
            }
            EditAction::SelectAll => {
                if field
                    .apply(Command::SelectAll, ChangeOrigin::Gesture)
                    .changed
                {
                    self.field_changed(&field);
                }
                let collapsed = field.editor.borrow().selection().is_collapsed();
                self.ime.handles = !collapsed;
                // The menu stays, now offering Cut and Copy.
                self.show_menu();
            }
        }
        true
    }

    /// The clipboard's text, read by the host after [`ImeRequest::Paste`],
    /// replacing the focused field's selection.
    pub fn ime_paste(&mut self, session: u64, text: String) -> bool {
        if self.ime_session() != Some(session) {
            return false;
        }
        let Some(field) = self.ime.focus.clone() else {
            return false;
        };
        // App origin: the keyboard did not type it, so it restarts.
        if field.apply(Command::Paste(text), ChangeOrigin::App).changed {
            self.field_changed(&field);
        }
        self.ime.handles = false;
        self.hide_menu();
        true
    }

    /// The system dismissed its edit menu (iOS): Morpho's state follows.
    pub fn edit_menu_dismissed(&mut self) {
        self.ime.menu.open = false;
        self.ime.menu.sent = None;
    }

    /// What the edit menu offers for the focused field now: Cut and Copy
    /// over a selection (not in a secure field), Paste unless the clipboard
    /// is empty, Select all unless everything is selected. For a platform
    /// menu's `canPerformAction:`.
    pub fn edit_actions(&self) -> Vec<EditAction> {
        self.menu_actions()
    }

    // --- Inside the app ---

    pub(super) fn show_menu(&mut self) {
        if self.ime.focus.is_some() {
            self.ime.menu.open = true;
            self.repaint();
        }
    }

    pub(super) fn hide_menu(&mut self) {
        if self.ime.menu.open {
            self.ime.menu.open = false;
            self.repaint();
        }
        self.ime.menu.items.clear();
    }

    /// The items the menu offers for the focused field now.
    pub(super) fn menu_actions(&self) -> Vec<EditAction> {
        let Some(field) = &self.ime.focus else {
            return Vec::new();
        };
        let editor = field.editor.borrow();
        let selection = editor.selection();
        let len = editor.len_chars();
        let paste = !self.ime.menu.clipboard_empty;
        let mut actions = Vec::new();
        if !selection.is_collapsed() && !field.is_secure() {
            actions.extend([EditAction::Cut, EditAction::Copy]);
        }
        if paste {
            actions.push(EditAction::Paste);
        }
        let all = selection.start() == CharIdx(0) && selection.end() == CharIdx(len);
        if len > 0 && !all {
            actions.push(EditAction::SelectAll);
        }
        actions
    }

    /// The selection's bounds (or the caret) in window coordinates, clipped
    /// to the field.
    fn menu_anchor(&self, field: &Rc<Field>) -> Option<Rect> {
        let node = field.node.get();
        if !self.cx.tree.contains(node) {
            return None;
        }
        let content = self.cx.tree.content_box(node);
        let selection = field.editor.borrow().selection();
        let at = |pos| {
            let r = field.caret_rect(content, pos);
            let x = (content.x + r.x).clamp(content.x, content.x + content.width);
            (x, content.y + r.y, content.y + r.y + r.height)
        };
        let (x0, top0, bottom0) = at(selection.start());
        let (x1, top1, bottom1) = at(selection.end());
        let (left, right) = (x0.min(x1), x0.max(x1));
        let (top, bottom) = (top0.min(top1), bottom0.max(bottom1));
        Some(Rect::new(left, top, right - left, bottom - top))
    }

    /// The item under (x, y) on the drawn menu.
    pub(super) fn menu_at(&self, x: f32, y: f32) -> Option<EditAction> {
        if !self.ime.menu.open {
            return None;
        }
        self.ime
            .menu
            .items
            .iter()
            .find(|(r, _)| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
            .map(|&(_, action)| action)
    }

    /// Draws Android's floating toolbar over everything else.
    pub(super) fn paint_menu(&mut self, list: &mut DisplayList) {
        self.ime.menu.items.clear();
        if !self.ime.menu.open || self.ime.gestures != TextGestures::Android {
            return;
        }
        let Some(field) = self.ime.focus.clone() else {
            return;
        };
        let actions = self.menu_actions();
        let Some(anchor) = self.menu_anchor(&field).filter(|_| !actions.is_empty()) else {
            return;
        };
        let style = TextStyle {
            size: FONT_SIZE,
            color: Color::TEXT,
            bold: true,
            ..TextStyle::default()
        };
        let labels: Vec<_> = actions
            .iter()
            .map(|a| {
                let size = self.cx.text.measure(a.label(), &style, f32::INFINITY);
                (*a, size)
            })
            .collect();
        let width: f32 = labels
            .iter()
            .map(|(_, s)| s.width + 2.0 * ITEM_PADDING)
            .sum();

        // Above the selection, or below it (and its handles) if there is
        // no room above.
        let top_limit = self.safe_area.top + MARGIN;
        let above = anchor.y - GAP - BAR_HEIGHT;
        let y = if above >= top_limit {
            above
        } else {
            anchor.y + anchor.height + HANDLE_DEPTH + GAP
        };
        let max_x = (self.size.width - MARGIN - width).max(MARGIN);
        let x = (anchor.x + anchor.width / 2.0 - width / 2.0).clamp(MARGIN, max_x);
        let bar = Rect::new(x, y, width, BAR_HEIGHT);

        // A soft shadow, then the bar.
        for (spread, alpha) in [(3.0, 14), (1.5, 22)] {
            list.push(DrawCmd::FillRoundRect {
                rect: Rect::new(
                    bar.x - spread,
                    bar.y - spread + 2.0,
                    bar.width + 2.0 * spread,
                    bar.height + 2.0 * spread,
                ),
                radius: RADIUS + spread,
                color: Color::rgba(0, 0, 0, alpha),
            });
        }
        list.push(DrawCmd::FillRoundRect {
            rect: bar,
            radius: RADIUS,
            color: Color::WHITE,
        });
        let mut item_x = bar.x;
        for (action, size) in labels {
            let item = Rect::new(item_x, bar.y, size.width + 2.0 * ITEM_PADDING, BAR_HEIGHT);
            if self.ime.menu.pressed == Some(action) {
                list.push(DrawCmd::FillRect {
                    rect: item,
                    color: Color::rgba(0, 0, 0, 20),
                });
            }
            list.push(DrawCmd::Text {
                text: action.label().to_string(),
                rect: Rect::new(
                    item.x + ITEM_PADDING,
                    item.y + (BAR_HEIGHT - size.height) / 2.0,
                    size.width + 1.0,
                    size.height,
                ),
                style,
            });
            self.ime.menu.items.push((item, action));
            item_x += item.width;
        }
    }

    /// iOS: asks the host to show, move or hide the system menu. From
    /// `sync_ime`.
    pub(super) fn sync_menu(&mut self) {
        if self.ime.gestures != TextGestures::Ios {
            return;
        }
        let wanted = match (&self.ime.focus, self.ime.menu.open) {
            (Some(field), true) => {
                let actions = self.menu_actions();
                self.menu_anchor(&field.clone())
                    .filter(|_| !actions.is_empty())
                    .map(|rect| (rect, actions))
            }
            _ => None,
        };
        if wanted == self.ime.menu.sent {
            return;
        }
        match &wanted {
            Some((rect, actions)) => self.ime.requests.push(ImeRequest::ShowMenu {
                session: self.ime.session,
                rect: *rect,
                actions: actions.clone(),
            }),
            None => self.ime.requests.push(ImeRequest::HideMenu),
        }
        self.ime.menu.sent = wanted;
    }
}
