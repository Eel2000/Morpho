//! The keyboard bridge (docs/text-ime.md §9): `MorphoTextInputView`, an
//! invisible `UIView` conforming to `UITextInput`, over the focused field.
//! Rust's editor is the only copy of the text; every UIKit call becomes an
//! editor command or a query of its state.
//!
//! Each keyboard session gets a new input view (UIKit ties keyboard state to
//! the view's identity, Flutter issue 79031). The view is sized to the field
//! and its tint is clear: Morpho draws the caret and selection itself.
//!
//! Positions are UTF-16 offsets, the unit of `NSString`.

use std::cell::{Cell, OnceCell, RefCell};

use morpho_core::edit::{
    Capitalization, Command, EditAction, ImeRequest, InputConfig, Keyboard, Selection, Submit,
    Utf16Idx,
};
use morpho_core::Rect;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSComparisonResult, NSInteger, NSRange, NSString, NSUndoManager};
use objc2_ui_kit::{
    NSWritingDirection, UIColor, UIEditMenuConfiguration, UIEditMenuInteraction,
    UIEditMenuInteractionAnimating, UIEditMenuInteractionDelegate, UIKeyInput, UIKeyboardType,
    UIPasteboard, UIReturnKeyType, UITextAutocapitalizationType, UITextAutocorrectionType,
    UITextInput, UITextInputDelegate, UITextInputStringTokenizer, UITextInputTokenizer,
    UITextInputTraits, UITextLayoutDirection, UITextPosition, UITextRange, UITextSelectionRect,
    UITextSmartInsertDeleteType, UITextSpellCheckingType, UIView,
};

use crate::host;

// --- Positions and ranges ---

/// Logs a `UITextInput` call (or a notification to the keyboard) under the
/// `morpho::ime` target, in debug builds (text-ime.md §12, recording traces):
/// `log stream --level debug --predicate 'category == "morpho::ime"'`.
macro_rules! trace {
    ($($arg:tt)*) => {
        log::debug!(target: "morpho::ime", $($arg)*)
    };
}

define_class!(
    // SAFETY: UITextPosition has no subclassing requirements; no Drop impl.
    #[unsafe(super(UITextPosition))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<usize>]
    pub struct MorphoTextPosition;
);

impl MorphoTextPosition {
    fn new(mtm: MainThreadMarker, offset: usize) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::new(offset));
        // SAFETY: NSObject's `init`.
        unsafe { msg_send![super(this), init] }
    }

    fn offset(&self) -> usize {
        self.ivars().get()
    }
}

pub struct RangeIvars {
    start: Retained<MorphoTextPosition>,
    end: Retained<MorphoTextPosition>,
}

define_class!(
    // SAFETY: UITextRange has no subclassing requirements; no Drop impl.
    #[unsafe(super(UITextRange))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RangeIvars]
    pub struct MorphoTextRange;

    impl MorphoTextRange {
        #[unsafe(method_id(start))]
        fn start(&self) -> Retained<UITextPosition> {
            Retained::into_super(self.ivars().start.clone())
        }

        #[unsafe(method_id(end))]
        fn end(&self) -> Retained<UITextPosition> {
            Retained::into_super(self.ivars().end.clone())
        }

        #[unsafe(method(isEmpty))]
        fn is_empty(&self) -> bool {
            self.ivars().start.offset() == self.ivars().end.offset()
        }
    }
);

impl MorphoTextRange {
    fn new(mtm: MainThreadMarker, a: usize, b: usize) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RangeIvars {
            start: MorphoTextPosition::new(mtm, a.min(b)),
            end: MorphoTextPosition::new(mtm, a.max(b)),
        });
        // SAFETY: NSObject's `init`.
        unsafe { msg_send![super(this), init] }
    }

    fn offsets(&self) -> (usize, usize) {
        (self.ivars().start.offset(), self.ivars().end.offset())
    }
}

fn offset_of(position: &UITextPosition) -> usize {
    position
        .downcast_ref::<MorphoTextPosition>()
        .map_or(0, MorphoTextPosition::offset)
}

fn offsets_of(range: &UITextRange) -> (usize, usize) {
    range
        .downcast_ref::<MorphoTextRange>()
        .map_or((0, 0), MorphoTextRange::offsets)
}

// --- Undo ---

pub struct UndoIvars {
    view: Weak<MorphoTextInputView>,
}

define_class!(
    // SAFETY: NSUndoManager has no subclassing requirements; no Drop impl.
    // Only the four methods below are used: the editor keeps the history.
    #[unsafe(super(NSUndoManager))]
    #[thread_kind = MainThreadOnly]
    #[ivars = UndoIvars]
    pub struct MorphoUndoManager;

    impl MorphoUndoManager {
        #[unsafe(method(canUndo))]
        fn can_undo(&self) -> bool {
            self.history().0
        }

        #[unsafe(method(canRedo))]
        fn can_redo(&self) -> bool {
            self.history().1
        }

        #[unsafe(method(undo))]
        fn undo(&self) {
            trace!("undo");
            self.run(Command::Undo);
        }

        #[unsafe(method(redo))]
        fn redo(&self) {
            trace!("redo");
            self.run(Command::Redo);
        }
    }
);

impl MorphoUndoManager {
    fn new(view: &MorphoTextInputView) -> Retained<Self> {
        let this = Self::alloc(view.mtm()).set_ivars(UndoIvars {
            view: Weak::from(view),
        });
        // SAFETY: NSUndoManager's `init`.
        unsafe { msg_send![super(this), init] }
    }

    /// Whether the editor can undo and redo.
    fn history(&self) -> (bool, bool) {
        self.ivars()
            .view
            .load()
            .and_then(|v| host::text_input::history(v.ivars().session))
            .unwrap_or((false, false))
    }

    fn run(&self, command: Command) {
        if let Some(view) = self.ivars().view.load() {
            view.command(|_| Some(command));
        }
    }
}

// --- The input view ---

pub struct InputIvars {
    session: u64,
    config: InputConfig,
    delegate: RefCell<Option<Weak<ProtocolObject<dyn UITextInputDelegate>>>>,
    tokenizer: OnceCell<Retained<UITextInputStringTokenizer>>,
    /// The field as the keyboard was last told it. Queries answer from
    /// this, so `selectionWillChange` / `textWillChange` see the old state
    /// and the matching `DidChange` the new one, as UIKit expects: a change
    /// the keyboard did not make (a tap, app code) is applied to the editor
    /// before the host hears of it. Without this, a double tap that selects
    /// the word holding the caret had the keyboard put back the half word
    /// before the caret over the selection.
    shown: RefCell<Option<morpho_core::edit::ImeSnapshot>>,
    /// The system edit menu, made the first time it shows.
    menu: OnceCell<Retained<UIEditMenuInteraction>>,
    /// What the menu points at: the selection, in this view's coordinates.
    menu_target: Cell<CGRect>,
    /// Hands undo and redo to the editor, made the first time UIKit asks.
    undo: OnceCell<Retained<MorphoUndoManager>>,
}

define_class!(
    // SAFETY: UIView has no subclassing requirements; no Drop impl.
    #[unsafe(super(UIView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = InputIvars]
    pub struct MorphoTextInputView;

    impl MorphoTextInputView {
        #[unsafe(method(canBecomeFirstResponder))]
        fn can_become_first_responder(&self) -> bool {
            true
        }

        // The edit menu's items (and their keyboard shortcuts) come to the
        // first responder: this view.

        #[unsafe(method(canPerformAction:withSender:))]
        fn can_perform_action(&self, action: Sel, _sender: Option<&AnyObject>) -> bool {
            // ⌘Z and ⇧⌘Z are the system menu's Undo and Redo: UIKit checks
            // `undo:` here, then runs the undo manager of the first responder
            // that says yes to `undoManager`. Without that yes it takes the
            // root view's, which is empty.
            let undo = action == sel!(undo:);
            if action == sel!(undoManager) {
                true
            } else if undo || action == sel!(redo:) {
                host::text_input::history(self.ivars().session)
                    .is_some_and(|(can_undo, can_redo)| if undo { can_undo } else { can_redo })
            } else {
                match edit_action_for(action) {
                    // Asked live, for ⌘V with no touch since the last copy;
                    // `hasStrings` shows no prompt.
                    // SAFETY: the general pasteboard, on the main thread.
                    Some(EditAction::Paste) => unsafe {
                        UIPasteboard::generalPasteboard().hasStrings()
                    },
                    Some(a) => host::text_input::edit_actions().contains(&a),
                    None => false,
                }
            }
        }

        #[unsafe(method(undo:))]
        fn undo(&self, _sender: Option<&AnyObject>) {
            trace!("undo:");
            self.command(|_| Some(Command::Undo));
        }

        #[unsafe(method(redo:))]
        fn redo(&self, _sender: Option<&AnyObject>) {
            trace!("redo:");
            self.command(|_| Some(Command::Redo));
        }

        // Shake and three-finger undo, and the keyboard's own checks, go
        // through the undo manager. Key commands would not do: the system
        // menu's ⌘Z takes the keys first.
        #[unsafe(method_id(undoManager))]
        fn undo_manager(&self) -> Option<Retained<NSUndoManager>> {
            let undo = self.ivars().undo.get_or_init(|| MorphoUndoManager::new(self));
            Some(Retained::into_super(undo.clone()))
        }

        #[unsafe(method(cut:))]
        fn cut(&self, _sender: Option<&AnyObject>) {
            trace!("cut:");
            host::text_input::edit_action(self.ivars().session, EditAction::Cut);
        }

        #[unsafe(method(copy:))]
        fn copy(&self, _sender: Option<&AnyObject>) {
            trace!("copy:");
            host::text_input::edit_action(self.ivars().session, EditAction::Copy);
        }

        #[unsafe(method(paste:))]
        fn paste(&self, _sender: Option<&AnyObject>) {
            trace!("paste:");
            // Read here, inside the system's Paste: no "Allow Paste?" prompt.
            // SAFETY: the general pasteboard, on the main thread.
            let text = unsafe { UIPasteboard::generalPasteboard().string() };
            if let Some(text) = text {
                host::text_input::paste(self.ivars().session, text.to_string());
            }
        }

        #[unsafe(method(selectAll:))]
        fn select_all(&self, _sender: Option<&AnyObject>) {
            trace!("selectAll:");
            host::text_input::edit_action(self.ivars().session, EditAction::SelectAll);
        }
    }

    unsafe impl UIEditMenuInteractionDelegate for MorphoTextInputView {
        #[unsafe(method(editMenuInteraction:targetRectForConfiguration:))]
        fn menu_target_rect(
            &self,
            _interaction: &UIEditMenuInteraction,
            _configuration: &UIEditMenuConfiguration,
        ) -> CGRect {
            self.ivars().menu_target.get()
        }

        #[unsafe(method(editMenuInteraction:willDismissMenuForConfiguration:animator:))]
        fn menu_will_dismiss(
            &self,
            _interaction: &UIEditMenuInteraction,
            _configuration: &UIEditMenuConfiguration,
            _animator: &ProtocolObject<dyn UIEditMenuInteractionAnimating>,
        ) {
            host::text_input::edit_menu_dismissed();
        }
    }

    unsafe impl NSObjectProtocol for MorphoTextInputView {}

    unsafe impl UIKeyInput for MorphoTextInputView {
        #[unsafe(method(hasText))]
        fn has_text(&self) -> bool {
            self.snapshot().is_some_and(|s| !s.text.is_empty())
        }

        #[unsafe(method(insertText:))]
        fn insert_text(&self, text: &NSString) {
            let text = text.to_string();
            trace!("insertText {text:?}");
            let session = self.ivars().session;
            if text == "\n" && !self.ivars().config.multiline {
                host::text_input::action(session);
            } else {
                self.command(|_| Some(Command::commit(text)));
            }
        }

        #[unsafe(method(deleteBackward))]
        fn delete_backward(&self) {
            trace!("deleteBackward");
            self.command(|_| {
                Some(Command::Backspace { word: false })
            });
        }
    }

    unsafe impl UITextInputTraits for MorphoTextInputView {
        #[unsafe(method(keyboardType))]
        fn keyboard_type(&self) -> UIKeyboardType {
            match self.ivars().config.keyboard {
                Keyboard::Text => UIKeyboardType::Default,
                Keyboard::Email => UIKeyboardType::EmailAddress,
                Keyboard::Url => UIKeyboardType::URL,
                Keyboard::Number => UIKeyboardType::NumberPad,
                Keyboard::Decimal => UIKeyboardType::DecimalPad,
                Keyboard::Phone => UIKeyboardType::PhonePad,
            }
        }

        #[unsafe(method(returnKeyType))]
        fn return_key_type(&self) -> UIReturnKeyType {
            match self.ivars().config.submit {
                Submit::Default if self.ivars().config.multiline => UIReturnKeyType::Default,
                Submit::Default | Submit::Done => UIReturnKeyType::Done,
                Submit::Next => UIReturnKeyType::Next,
                Submit::Search => UIReturnKeyType::Search,
                Submit::Send => UIReturnKeyType::Send,
                Submit::Go => UIReturnKeyType::Go,
            }
        }

        #[unsafe(method(autocapitalizationType))]
        fn autocapitalization_type(&self) -> UITextAutocapitalizationType {
            match self.ivars().config.capitalization {
                Capitalization::None => UITextAutocapitalizationType::None,
                Capitalization::Characters => UITextAutocapitalizationType::AllCharacters,
                Capitalization::Words => UITextAutocapitalizationType::Words,
                Capitalization::Sentences => UITextAutocapitalizationType::Sentences,
            }
        }

        #[unsafe(method(autocorrectionType))]
        fn autocorrection_type(&self) -> UITextAutocorrectionType {
            if self.ivars().config.autocorrect {
                UITextAutocorrectionType::Default
            } else {
                UITextAutocorrectionType::No
            }
        }

        #[unsafe(method(spellCheckingType))]
        fn spell_checking_type(&self) -> UITextSpellCheckingType {
            if self.ivars().config.autocorrect {
                UITextSpellCheckingType::Default
            } else {
                UITextSpellCheckingType::No
            }
        }

        /// Off: when the caret sits inside a word and the selection moves,
        /// the keyboard commits the half word before the caret, and smart
        /// insert then adds a space to keep it apart from the rest of the
        /// word ("milk" became "m ilk").
        #[unsafe(method(smartInsertDeleteType))]
        fn smart_insert_delete_type(&self) -> UITextSmartInsertDeleteType {
            UITextSmartInsertDeleteType::No
        }

        #[unsafe(method(isSecureTextEntry))]
        fn is_secure_text_entry(&self) -> bool {
            self.ivars().config.secure
        }
    }

    unsafe impl UITextInput for MorphoTextInputView {
        // Text.

        #[unsafe(method_id(textInRange:))]
        fn text_in_range(&self, range: &UITextRange) -> Option<Retained<NSString>> {
            // `?` does not work directly in a `define_class!` body.
            (|| -> Option<Retained<NSString>> {
                let snap = self.snapshot()?;
                let (a, b) = offsets_of(range);
                Some(NSString::from_str(&utf16_slice(&snap.text, a, b)))
            })()
        }

        #[unsafe(method(replaceRange:withText:))]
        fn replace_range(&self, range: &UITextRange, text: &NSString) {
            let (a, b) = offsets_of(range);
            let text = text.to_string();
            trace!("replaceRange {a}..{b} {text:?}");
            self.command(move |e| {
                Some(Command::Replace {
                    range: e.from_utf16(Utf16Idx(a))..e.from_utf16(Utf16Idx(b)),
                    text,
                })
            });
        }

        // Selection and marked text.

        #[unsafe(method_id(selectedTextRange))]
        fn selected_text_range(&self) -> Option<Retained<UITextRange>> {
            // `?` does not work directly in a `define_class!` body.
            (|| -> Option<Retained<UITextRange>> {
                let snap = self.snapshot()?;
                let (a, b) = snap.selection;
                Some(Retained::into_super(MorphoTextRange::new(self.mtm(), a, b)))
            })()
        }

        #[unsafe(method(setSelectedTextRange:))]
        fn set_selected_text_range(&self, range: Option<&UITextRange>) {
            let Some(range) = range else { return };
            let (a, b) = offsets_of(range);
            trace!("setSelectedTextRange {a}..{b}");
            self.command(move |e| {
                Some(Command::SetSelection(Selection::new(
                    e.from_utf16(Utf16Idx(a)),
                    e.from_utf16(Utf16Idx(b)),
                )))
            });
        }

        #[unsafe(method_id(markedTextRange))]
        fn marked_text_range(&self) -> Option<Retained<UITextRange>> {
            // `?` does not work directly in a `define_class!` body.
            (|| -> Option<Retained<UITextRange>> {
                let (a, b) = self.snapshot()?.composing?;
                Some(Retained::into_super(MorphoTextRange::new(self.mtm(), a, b)))
            })()
        }

        #[unsafe(method_id(markedTextStyle))]
        fn marked_text_style(&self) -> Option<Retained<objc2_foundation::NSDictionary>> {
            None
        }

        #[unsafe(method(setMarkedTextStyle:))]
        fn set_marked_text_style(&self, _style: Option<&objc2_foundation::NSDictionary>) {}

        #[unsafe(method(setMarkedText:selectedRange:))]
        fn set_marked_text(&self, text: Option<&NSString>, selected: NSRange) {
            let text = text.map(|t| t.to_string()).unwrap_or_default();
            trace!("setMarkedText {text:?} {selected:?}");
            // The caret goes to the end of the range selected inside the
            // marked text (UTF-16 there, chars for the editor).
            let caret16 = (selected.location + selected.length).min(text.encode_utf16().count());
            let cursor = String::from_utf16_lossy(&text.encode_utf16().take(caret16).collect::<Vec<_>>())
                .chars()
                .count() as isize;
            self.command(move |_| {
                Some(Command::SetComposing { text, cursor })
            });
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            trace!("unmarkText");
            self.command(|_| Some(Command::FinishComposing));
        }

        // Positions.

        #[unsafe(method_id(beginningOfDocument))]
        fn beginning_of_document(&self) -> Retained<UITextPosition> {
            Retained::into_super(MorphoTextPosition::new(self.mtm(), 0))
        }

        #[unsafe(method_id(endOfDocument))]
        fn end_of_document(&self) -> Retained<UITextPosition> {
            let len = self.len16();
            Retained::into_super(MorphoTextPosition::new(self.mtm(), len))
        }

        #[unsafe(method_id(textRangeFromPosition:toPosition:))]
        fn text_range(&self, from: &UITextPosition, to: &UITextPosition) -> Option<Retained<UITextRange>> {
            let len = self.len16();
            let (a, b) = (offset_of(from).min(len), offset_of(to).min(len));
            Some(Retained::into_super(MorphoTextRange::new(self.mtm(), a, b)))
        }

        #[unsafe(method_id(positionFromPosition:offset:))]
        fn position_offset(&self, position: &UITextPosition, offset: NSInteger) -> Option<Retained<UITextPosition>> {
            self.moved(offset_of(position) as isize + offset)
        }

        #[unsafe(method_id(positionFromPosition:inDirection:offset:))]
        fn position_direction(
            &self,
            position: &UITextPosition,
            direction: UITextLayoutDirection,
            offset: NSInteger,
        ) -> Option<Retained<UITextPosition>> {
            let from = offset_of(position);
            let vertical =
                direction == UITextLayoutDirection::Up || direction == UITextLayoutDirection::Down;
            // `return` does not work directly in a `define_class!` body.
            if vertical {
                // Lines as laid out (soft wraps), keeping the x.
                let rows = if direction == UITextLayoutDirection::Up { -offset } else { offset };
                host::text_input::position_by_rows(self.ivars().session, from, rows)
                    .and_then(|to| self.moved(to as isize))
            } else {
                let delta = if direction == UITextLayoutDirection::Left { -offset } else { offset };
                self.moved(from as isize + delta)
            }
        }

        #[unsafe(method(comparePosition:toPosition:))]
        fn compare_position(&self, a: &UITextPosition, b: &UITextPosition) -> NSComparisonResult {
            match offset_of(a).cmp(&offset_of(b)) {
                std::cmp::Ordering::Less => NSComparisonResult::Ascending,
                std::cmp::Ordering::Equal => NSComparisonResult::Same,
                std::cmp::Ordering::Greater => NSComparisonResult::Descending,
            }
        }

        #[unsafe(method(offsetFromPosition:toPosition:))]
        fn offset_between(&self, from: &UITextPosition, to: &UITextPosition) -> NSInteger {
            offset_of(to) as NSInteger - offset_of(from) as NSInteger
        }

        #[unsafe(method_id(positionWithinRange:farthestInDirection:))]
        fn farthest(&self, range: &UITextRange, direction: UITextLayoutDirection) -> Option<Retained<UITextPosition>> {
            let (a, b) = offsets_of(range);
            let back = direction == UITextLayoutDirection::Left || direction == UITextLayoutDirection::Up;
            Some(Retained::into_super(MorphoTextPosition::new(self.mtm(), if back { a } else { b })))
        }

        #[unsafe(method_id(characterRangeByExtendingPosition:inDirection:))]
        fn extend(&self, position: &UITextPosition, direction: UITextLayoutDirection) -> Option<Retained<UITextRange>> {
            // "To its farthest extent": the keyboard reads the text around
            // the caret through this. With one character it took the half
            // word before a caret inside a word for a whole word.
            let p = offset_of(position).min(self.len16());
            let back = direction == UITextLayoutDirection::Left || direction == UITextLayoutDirection::Up;
            let (a, b) = if back { (0, p) } else { (p, self.len16()) };
            Some(Retained::into_super(MorphoTextRange::new(self.mtm(), a, b)))
        }

        // Writing direction: logical order in V1 (text-ime.md §6).

        #[unsafe(method(baseWritingDirectionForPosition:inDirection:))]
        fn base_writing_direction(&self, _position: &UITextPosition, _direction: NSInteger) -> NSWritingDirection {
            NSWritingDirection::Natural
        }

        #[unsafe(method(setBaseWritingDirection:forRange:))]
        fn set_base_writing_direction(&self, _direction: NSWritingDirection, _range: &UITextRange) {}

        // Geometry, in this view's coordinates.

        #[unsafe(method(firstRectForRange:))]
        fn first_rect(&self, range: &UITextRange) -> CGRect {
            let (a, b) = offsets_of(range);
            let session = self.ivars().session;
            let (Some(start), Some(end)) = (host::text_input::caret_at(session, a), host::text_input::caret_at(session, b)) else {
                return CGRect::ZERO;
            };
            let rect = if (start.y - end.y).abs() < 0.5 {
                Rect::new(start.x, start.y, (end.x - start.x).max(1.0), start.height)
            } else {
                Rect::new(start.x, start.y, 1.0, start.height)
            };
            self.local(rect)
        }

        #[unsafe(method(caretRectForPosition:))]
        fn caret_rect(&self, position: &UITextPosition) -> CGRect {
            match host::text_input::caret_at(self.ivars().session, offset_of(position)) {
                Some(r) => self.local(Rect::new(r.x - 1.0, r.y, 2.0, r.height)),
                None => CGRect::ZERO,
            }
        }

        #[unsafe(method_id(selectionRectsForRange:))]
        fn selection_rects(&self, _range: &UITextRange) -> Retained<NSArray<UITextSelectionRect>> {
            // Morpho draws the selection itself.
            NSArray::new()
        }

        #[unsafe(method_id(closestPositionToPoint:))]
        fn closest_position(&self, point: CGPoint) -> Option<Retained<UITextPosition>> {
            // `?` does not work directly in a `define_class!` body.
            (|| -> Option<Retained<UITextPosition>> {
                let p = self.window_point(point);
                let offset = host::text_input::position_at(self.ivars().session, p.0, p.1)?;
                Some(Retained::into_super(MorphoTextPosition::new(self.mtm(), offset)))
            })()
        }

        #[unsafe(method_id(closestPositionToPoint:withinRange:))]
        fn closest_position_within(&self, point: CGPoint, range: &UITextRange) -> Option<Retained<UITextPosition>> {
            // `?` does not work directly in a `define_class!` body.
            (|| -> Option<Retained<UITextPosition>> {
                let p = self.window_point(point);
                let offset = host::text_input::position_at(self.ivars().session, p.0, p.1)?;
                let (a, b) = offsets_of(range);
                Some(Retained::into_super(MorphoTextPosition::new(self.mtm(), offset.clamp(a, b))))
            })()
        }

        #[unsafe(method_id(characterRangeAtPoint:))]
        fn character_range_at(&self, point: CGPoint) -> Option<Retained<UITextRange>> {
            // `?` does not work directly in a `define_class!` body.
            (|| -> Option<Retained<UITextRange>> {
                let p = self.window_point(point);
                let offset = host::text_input::position_at(self.ivars().session, p.0, p.1)?;
                let end = (offset + 1).min(self.len16());
                Some(Retained::into_super(MorphoTextRange::new(self.mtm(), offset, end)))
            })()
        }

        // Delegate and tokenizer.

        #[unsafe(method_id(inputDelegate))]
        fn input_delegate(&self) -> Option<Retained<ProtocolObject<dyn UITextInputDelegate>>> {
            self.ivars().delegate.borrow().as_ref().and_then(Weak::load)
        }

        #[unsafe(method(setInputDelegate:))]
        fn set_input_delegate(&self, delegate: Option<&ProtocolObject<dyn UITextInputDelegate>>) {
            *self.ivars().delegate.borrow_mut() = delegate.map(Weak::from);
        }

        #[unsafe(method_id(tokenizer))]
        fn tokenizer(&self) -> Retained<ProtocolObject<dyn UITextInputTokenizer>> {
            let tokenizer = self.ivars().tokenizer.get_or_init(|| {
                let responder: &objc2_ui_kit::UIResponder = self;
                // SAFETY: the view conforms to UITextInput; the tokenizer
                // keeps a weak reference to it.
                unsafe {
                    UITextInputStringTokenizer::initWithTextInput(
                        UITextInputStringTokenizer::alloc(self.mtm()),
                        responder,
                    )
                }
            });
            ProtocolObject::from_retained(tokenizer.clone())
        }
    }
);

impl MorphoTextInputView {
    /// A new, invisible input view for `session`, over `frame` (window
    /// points).
    fn new(
        mtm: MainThreadMarker,
        session: u64,
        config: InputConfig,
        frame: Rect,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(InputIvars {
            session,
            config,
            delegate: RefCell::new(None),
            tokenizer: OnceCell::new(),
            shown: RefCell::new(None),
            menu: OnceCell::new(),
            menu_target: Cell::new(CGRect::ZERO),
            undo: OnceCell::new(),
        });
        // SAFETY: `initWithFrame:` is UIView's designated initializer.
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: cg(frame)] };
        // UIKit draws no caret or selection: Morpho does.
        // SAFETY: setting a colour on a view we own, on the main thread.
        unsafe { view.setTintColor(Some(&UIColor::clearColor())) };
        view.setBackgroundColor(Some(&UIColor::clearColor()));
        view.setUserInteractionEnabled(false);
        view
    }

    fn snapshot(&self) -> Option<morpho_core::edit::ImeSnapshot> {
        let mut shown = self.ivars().shown.borrow_mut();
        if shown.is_none() {
            *shown = self.live();
        }
        shown.clone()
    }

    fn live(&self) -> Option<morpho_core::edit::ImeSnapshot> {
        host::text_input::snapshot().filter(|s| s.session == self.ivars().session)
    }

    /// Catches up with the editor, telling the keyboard nothing (it made
    /// the change).
    fn refresh(&self) {
        *self.ivars().shown.borrow_mut() = self.live();
    }

    /// Runs a keyboard command, then catches up.
    fn command(&self, build: impl FnOnce(&morpho_core::edit::Editor) -> Option<Command>) -> bool {
        let done = host::text_input::command(self.ivars().session, build);
        self.refresh();
        done
    }

    fn len16(&self) -> usize {
        self.snapshot().map_or(0, |s| s.text.encode_utf16().count())
    }

    /// A position, or nil outside the text (as UIKit expects).
    fn moved(&self, offset: isize) -> Option<Retained<UITextPosition>> {
        (0..=self.len16() as isize)
            .contains(&offset)
            .then(|| Retained::into_super(MorphoTextPosition::new(self.mtm(), offset as usize)))
    }

    /// A window rectangle in this view's coordinates.
    fn local(&self, r: Rect) -> CGRect {
        let origin = self.frame().origin;
        CGRect::new(
            CGPoint::new(r.x as f64 - origin.x, r.y as f64 - origin.y),
            CGSize::new(r.width as f64, r.height as f64),
        )
    }

    fn window_point(&self, p: CGPoint) -> (f32, f32) {
        let origin = self.frame().origin;
        ((p.x + origin.x) as f32, (p.y + origin.y) as f32)
    }

    /// Shows the system edit menu over `rect` (window points).
    fn show_menu(&self, rect: Rect) {
        let target = self.local(rect);
        self.ivars().menu_target.set(target);
        let menu = self.ivars().menu.get_or_init(|| {
            let delegate: &ProtocolObject<dyn UIEditMenuInteractionDelegate> =
                ProtocolObject::from_ref(self);
            let menu = UIEditMenuInteraction::initWithDelegate(
                UIEditMenuInteraction::alloc(self.mtm()),
                Some(delegate),
            );
            self.addInteraction(ProtocolObject::from_ref(&*menu));
            menu
        });
        let point = CGPoint::new(target.origin.x + target.size.width / 2.0, target.origin.y);
        // SAFETY: a nil identifier is allowed.
        let config = unsafe {
            UIEditMenuConfiguration::configurationWithIdentifier_sourcePoint(
                None,
                point,
                self.mtm(),
            )
        };
        trace!("-> presentEditMenu");
        menu.presentEditMenuWithConfiguration(&config);
    }

    fn hide_menu(&self) {
        if let Some(menu) = self.ivars().menu.get() {
            menu.dismissMenu();
        }
    }

    fn notify_text_change(&self) {
        if let Some(delegate) = self.ivars().delegate.borrow().as_ref().and_then(Weak::load) {
            let me: &ProtocolObject<dyn UITextInput> = ProtocolObject::from_ref(self);
            trace!("-> textWillChange");
            delegate.textWillChange(Some(me));
            self.refresh();
            trace!("-> textDidChange");
            delegate.textDidChange(Some(me));
        } else {
            self.refresh();
        }
    }

    fn notify_selection_change(&self) {
        if let Some(delegate) = self.ivars().delegate.borrow().as_ref().and_then(Weak::load) {
            let me: &ProtocolObject<dyn UITextInput> = ProtocolObject::from_ref(self);
            // During a touch the keyboard keeps the state it had when the
            // finger went down; `end_touch` tells it the new one.
            let touching =
                WILL_SENT.with_borrow(|v| v.as_ref().is_some_and(|v| std::ptr::eq(&**v, self)));
            if touching {
                return;
            }
            trace!("-> selectionWillChange");
            delegate.selectionWillChange(Some(me));
            self.refresh();
            trace!("-> selectionDidChange");
            delegate.selectionDidChange(Some(me));
        } else {
            self.refresh();
        }
    }
}

fn cg(r: Rect) -> CGRect {
    CGRect::new(
        CGPoint::new(r.x as f64, r.y as f64),
        CGSize::new(r.width as f64, r.height as f64),
    )
}

/// The edit menu item a responder action stands for.
fn edit_action_for(action: Sel) -> Option<EditAction> {
    [
        (sel!(cut:), EditAction::Cut),
        (sel!(copy:), EditAction::Copy),
        (sel!(paste:), EditAction::Paste),
        (sel!(selectAll:), EditAction::SelectAll),
    ]
    .into_iter()
    .find(|&(s, _)| s == action)
    .map(|(_, a)| a)
}

/// UTF-16 units `a..b` of `text`, clamped.
fn utf16_slice(text: &str, a: usize, b: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (a, b) = (a.min(units.len()), b.min(units.len()));
    String::from_utf16_lossy(&units[a.min(b)..b.max(a)])
}

// --- Requests from the app ---

thread_local! {
    /// The input view of the current session.
    static INPUT: RefCell<Option<Retained<MorphoTextInputView>>> = const { RefCell::new(None) };
    /// `selectionWillChange` went out before a touch reached the app; the
    /// matching `selectionDidChange` is still owed.
    static WILL_SENT: RefCell<Option<Retained<MorphoTextInputView>>> = const { RefCell::new(None) };
}

/// As a finger goes down, before the app sees it: tells the keyboard the
/// selection will change while the editor still holds the old one. The
/// keyboard commits its word in progress from this callback, and those edits
/// must land on the old selection, not on the one the touch sets (a double
/// tap had the keyboard write the half word before the old caret over the
/// new selection; a long press had its space land inside the pressed word).
/// Selection updates wait until [`end_touch`], as the finger lifts.
pub(crate) fn begin_touch() {
    if WILL_SENT.with_borrow(Option::is_some) {
        return; // a second finger
    }
    // A touch may open the edit menu: does it offer Paste? `hasStrings`
    // does not read the clipboard, so it shows no prompt.
    // SAFETY: the general pasteboard, on the main thread.
    host::text_input::set_clipboard_has_text(unsafe {
        UIPasteboard::generalPasteboard().hasStrings()
    });
    let view = INPUT.with_borrow(|v| v.clone());
    if let Some(view) = view {
        if let Some(delegate) = view.ivars().delegate.borrow().as_ref().and_then(Weak::load) {
            let me: &ProtocolObject<dyn UITextInput> = ProtocolObject::from_ref(&*view);
            trace!("-> selectionWillChange");
            delegate.selectionWillChange(Some(me));
            WILL_SENT.set(Some(view.clone()));
        }
    }
}

/// After the touch and the keyboard requests it caused: the owed
/// `selectionDidChange`, if no selection update sent it.
pub(crate) fn end_touch() {
    if let Some(view) = WILL_SENT.take() {
        view.refresh();
        if let Some(delegate) = view.ivars().delegate.borrow().as_ref().and_then(Weak::load) {
            let me: &ProtocolObject<dyn UITextInput> = ProtocolObject::from_ref(&*view);
            trace!("-> selectionDidChange");
            delegate.selectionDidChange(Some(me));
        }
    }
}

/// Carries out the app's keyboard requests. Called after a frame with the
/// host not borrowed: UIKit calls back into the input view synchronously.
pub(crate) fn apply(requests: Vec<ImeRequest>, parent: &UIView) {
    let mtm = MainThreadMarker::from(parent);
    for request in requests {
        match request {
            ImeRequest::Show { session, config } => {
                let current = INPUT.with_borrow(|v| v.clone());
                if let Some(view) = current.as_ref().filter(|v| v.ivars().session == session) {
                    view.becomeFirstResponder();
                    continue;
                }
                let frame = host::text_input::snapshot().map_or(Rect::default(), |s| s.frame);
                let view = MorphoTextInputView::new(mtm, session, config, frame);
                parent.addSubview(&view);
                view.becomeFirstResponder();
                INPUT.set(Some(view));
                // The old view goes after the new one took the keyboard, so
                // the keyboard does not flicker.
                if let Some(old) = current {
                    old.removeFromSuperview();
                }
            }
            ImeRequest::Hide => {
                if let Some(view) = INPUT.take() {
                    view.resignFirstResponder();
                    view.removeFromSuperview();
                }
            }
            ImeRequest::Restart { session } => with_input(session, |v| v.notify_text_change()),
            ImeRequest::Update {
                session, keyboard, ..
            } => {
                // Never around the keyboard's own edits (Flutter issue 133908).
                if keyboard {
                    with_input(session, |v| v.refresh());
                } else {
                    with_input(session, |v| v.notify_selection_change());
                }
                if let Some(snap) = host::text_input::snapshot() {
                    with_input(session, |v| v.setFrame(cg(snap.frame)));
                }
            }
            ImeRequest::ShowMenu { session, rect, .. } => {
                with_input(session, |v| v.show_menu(rect));
            }
            ImeRequest::HideMenu => {
                let view = INPUT.with_borrow(|v| v.clone());
                if let Some(view) = view {
                    view.hide_menu();
                }
            }
            ImeRequest::SetClipboard(text) => {
                // SAFETY: the general pasteboard, on the main thread.
                unsafe {
                    UIPasteboard::generalPasteboard().setString(Some(&NSString::from_str(&text)));
                }
            }
            ImeRequest::Paste { session } => {
                // Not sent on iOS (Paste comes through `paste:`); a read here
                // would prompt.
                // SAFETY: the general pasteboard, on the main thread.
                if let Some(text) = unsafe { UIPasteboard::generalPasteboard().string() } {
                    host::text_input::paste(session, text.to_string());
                }
            }
        }
    }
}

fn with_input(session: u64, f: impl FnOnce(&MorphoTextInputView)) {
    let view = INPUT.with_borrow(|v| v.clone());
    if let Some(view) = view.filter(|v| v.ivars().session == session) {
        f(&view);
    }
}
