//! `text_field(state)`: an editable text field bound to a `State<String>`
//! (text-ime.md §5, §10). The editing itself is [`Editor`]; this view draws
//! it and keeps it in step with the bound state. Focus and the keyboard are
//! the app's ([`crate::app::App`]).

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};

use super::component::{queue, Pending};
use super::{Cx, View};
use crate::edit::{
    Applied, Capitalization, ChangeOrigin, CharIdx, Command, Editor, FieldConfig, InputConfig,
    Keyboard, Selection, Submit, TextFilter,
};
use crate::layout::{Constraints, Insets, Modifier};
use crate::runtime::{Scope, State};
use crate::text::{TextAlign, TextStyle, TextSystem};
use crate::tree::{Content, Kind, NodeId};
use crate::{Color, DisplayList, DrawCmd, Rect, Size};

/// Compose's default `TextField` width.
const DEFAULT_WIDTH: f32 = 280.0;
const CARET_WIDTH: f32 = 2.0;
/// The field's outline at rest.
fn border() -> Color {
    crate::theme::colors().outline
}
/// The hint shown while the field is empty.
fn placeholder() -> Color {
    crate::theme::colors().outline
}
const SELECTION_ALPHA: u8 = 0x40;
/// The floating label's size once it has moved up (Material's body small).
const LABEL_SMALL: f32 = 12.0;
/// How long the label takes to float up or settle back.
const LABEL_FLOAT: f64 = 0.15;

/// How a text field is drawn (controls.md §5). Each look draws them its
/// own way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextFieldStyle {
    /// An outline round the field: Material's outlined text field, iOS's
    /// rounded border.
    #[default]
    Outlined,
    /// A filled box: Material's filled text field (a line under it), or
    /// iOS's grey rounded field (as in a search bar).
    Filled,
    /// No box at all: the text alone.
    Plain,
}

/// An editable field: `text_field(draft).placeholder("Title")`.
///
/// The bound state always holds what the field shows, composing text
/// included (as in SwiftUI and Compose); setting it from code replaces the
/// field's text and moves the caret to the end. Tap the field to focus it
/// and open the keyboard.
pub struct TextField {
    binding: State<String>,
    props: FieldProps,
    on_submit: RefCell<Option<Box<dyn FnMut()>>>,
}

impl std::fmt::Debug for TextField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextField")
            .field("binding", &self.binding)
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
struct FieldProps {
    style: TextStyle,
    placeholder: String,
    input: InputConfig,
    max_length: Option<usize>,
    filter: Option<TextFilter>,
    /// Lines a multiline field is tall at least.
    lines: usize,
    /// Lines a multiline field grows to at most; past them its text
    /// scrolls inside it.
    max_lines: Option<usize>,
    field_style: TextFieldStyle,
    label: Option<String>,
    supporting: Option<String>,
    error: Option<String>,
    look: crate::env::Look,
}

impl PartialEq for FieldProps {
    fn eq(&self, other: &Self) -> bool {
        self.style == other.style
            && self.placeholder == other.placeholder
            && self.input == other.input
            && self.max_length == other.max_length
            && self.lines == other.lines
            && self.max_lines == other.max_lines
            && self.field_style == other.field_style
            && self.label == other.label
            && self.supporting == other.supporting
            && self.error == other.error
            && self.look == other.look
            && match (&self.filter, &other.filter) {
                (None, None) => true,
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                _ => false,
            }
    }
}

/// An editable text field bound to `binding`.
pub fn text_field(binding: State<String>) -> TextField {
    TextField {
        binding,
        props: FieldProps {
            style: TextStyle::default(),
            placeholder: String::new(),
            input: InputConfig {
                autocorrect: true,
                ..InputConfig::default()
            },
            max_length: None,
            filter: None,
            lines: 1,
            max_lines: None,
            field_style: TextFieldStyle::Outlined,
            label: None,
            supporting: None,
            error: None,
            look: crate::env::look(),
        },
        on_submit: RefCell::new(None),
    }
}

/// A password field: masked, no suggestions, no learning.
pub fn secure_field(binding: State<String>) -> TextField {
    text_field(binding).secure()
}

impl TextField {
    /// Grey text shown while the field is empty.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.props.placeholder = text.into();
        self
    }

    /// The text's size, in logical pixels.
    pub fn font_size(mut self, size: f32) -> Self {
        self.props.style.size = size;
        self
    }

    /// The text's colour.
    pub fn color(mut self, color: Color) -> Self {
        self.props.style.color = color;
        self
    }

    /// Several lines: Enter inserts a newline, and the field grows with its
    /// text, `lines` tall at least.
    pub fn multiline(mut self, lines: usize) -> Self {
        self.props.input.multiline = true;
        self.props.lines = lines.max(1);
        self
    }

    /// How the field is drawn. See [`TextFieldStyle`].
    pub fn text_field_style(mut self, style: TextFieldStyle) -> Self {
        self.props.field_style = style;
        self
    }

    /// What the field is for. On Material it sits in the field while it is
    /// empty and floats up, smaller, once it is focused or filled (the
    /// placeholder then shows). On iOS it stands in for a missing
    /// placeholder.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.props.label = Some(label.into());
        self
    }

    /// A short line of help under the field.
    pub fn supporting_text(mut self, text: impl Into<String>) -> Self {
        self.props.supporting = Some(text.into());
        self
    }

    /// Marks the field invalid: its outline, line and label turn to the
    /// error colour and `message` shows under it, in place of the
    /// supporting text. `None` clears it.
    pub fn error(mut self, message: impl Into<Option<String>>) -> Self {
        self.props.error = message.into();
        self
    }

    /// A multiline field grows with its text up to `lines` lines; past
    /// them it stops growing and its text scrolls inside it (a drag on it,
    /// or the caret moving, scrolls it). Without this it grows with all
    /// its text.
    ///
    /// ```ignore
    /// text_field(note).multiline(3).max_lines(8)
    /// ```
    pub fn max_lines(mut self, lines: usize) -> Self {
        self.props.max_lines = Some(lines.max(1));
        self
    }

    /// Which keyboard layout to show.
    pub fn keyboard(mut self, keyboard: Keyboard) -> Self {
        self.props.input.keyboard = keyboard;
        self
    }

    /// The keyboard's action key. `Submit::Next` moves focus to the next
    /// field; the others run [`on_submit`](Self::on_submit).
    pub fn submit_label(mut self, submit: Submit) -> Self {
        self.props.input.submit = submit;
        self
    }

    /// Runs when the user presses the keyboard's action key (or Enter in a
    /// single-line field).
    pub fn on_submit(self, on_submit: impl FnMut() + 'static) -> Self {
        *self.on_submit.borrow_mut() = Some(Box::new(on_submit));
        self
    }

    /// The most characters (grapheme clusters) the field takes. Counted on
    /// committed text, so composing input may pass it until converted.
    pub fn max_length(mut self, max: usize) -> Self {
        self.props.max_length = Some(max);
        self
    }

    /// Transforms committed text before it goes in, for example keeping
    /// only digits: `.filter(|s| s.chars().filter(char::is_ascii_digit).collect())`.
    pub fn filter(mut self, filter: impl Fn(&str) -> String + 'static) -> Self {
        self.props.filter = Some(Rc::new(filter));
        self
    }

    /// Keyboard suggestions and autocorrect (on by default).
    pub fn autocorrect(mut self, on: bool) -> Self {
        self.props.input.autocorrect = on;
        self
    }

    /// What the keyboard capitalises on its own.
    pub fn capitalization(mut self, capitalization: Capitalization) -> Self {
        self.props.input.capitalization = capitalization;
        self
    }

    /// Masks the text and turns off suggestions and learning.
    pub fn secure(mut self) -> Self {
        self.props.input.secure = true;
        self.props.input.autocorrect = false;
        self.props.input.capitalization = Capitalization::None;
        self
    }

    fn take_submit(&self) -> Option<Box<dyn FnMut()>> {
        self.on_submit.borrow_mut().take()
    }
}

/// The field shared by the view, the tree (measure and paint) and the app
/// (focus, keyboard).
pub(crate) struct Field {
    pub(crate) editor: RefCell<Editor>,
    binding: Cell<State<String>>,
    /// What the field last wrote to the binding, so the state's change
    /// coming back is not applied again (loop guard, text-ime.md §5).
    written: RefCell<String>,
    props: RefCell<FieldProps>,
    on_submit: RefCell<Option<Box<dyn FnMut()>>>,
    text: Rc<dyn TextSystem>,
    pub(crate) node: Cell<NodeId>,
    pub(crate) focused: Cell<bool>,
    /// The blinking caret's phase, set by the app before each paint.
    pub(crate) caret_on: Cell<bool>,
    /// Horizontal scroll of a single-line field, keeping the caret in view.
    scroll_x: Cell<f32>,
    /// Vertical scroll of a multiline field taller than its `max_lines`:
    /// the tree's offset for its node, mirrored here by the tree.
    pub(crate) scroll_y: Cell<f32>,
    /// How much taller its text is than the field shows (0 when it fits).
    pub(crate) overflow: Cell<f32>,
    /// The floating label's move: from, to, and when it started.
    label_motion: Cell<Option<(f32, f32, f64)>>,
    /// A value the app set, applied after `recompose`.
    pending: RefCell<Option<String>>,
    scope: RefCell<Option<Scope>>,
}

impl fmt::Debug for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Field")
            .field("editor", &self.editor.borrow())
            .field("focused", &self.focused.get())
            .finish_non_exhaustive()
    }
}

impl Field {
    fn editor_config(props: &FieldProps) -> FieldConfig {
        FieldConfig {
            multiline: props.input.multiline,
            max_length: props.max_length,
            filter: props.filter.clone(),
        }
    }

    pub(crate) fn input_config(&self) -> InputConfig {
        self.props.borrow().input
    }

    /// Applies a command, writes the new text to the binding, and says what
    /// happened. The caller re-lays out and repaints the node.
    pub(crate) fn apply(&self, command: Command, origin: ChangeOrigin) -> Applied {
        let applied = self.editor.borrow_mut().apply(command, origin);
        if applied.changed {
            self.sync_binding();
        }
        applied
    }

    /// Writes the editor's text to the bound state if it changed.
    fn sync_binding(&self) {
        let text = self.editor.borrow().text();
        if *self.written.borrow() != text {
            *self.written.borrow_mut() = text.clone();
            let binding = self.binding.get();
            if binding.is_alive() {
                binding.set(text);
            }
        }
    }

    /// Runs the submit action; false if there is none.
    pub(crate) fn submit(&self) -> bool {
        let mut handler = self.on_submit.borrow_mut().take();
        let ran = handler.as_mut().map(|f| f()).is_some();
        // The handler may have been replaced by a rebuild while it ran.
        let mut slot = self.on_submit.borrow_mut();
        if slot.is_none() {
            *slot = handler;
        }
        ran
    }

    fn line_height(&self) -> f32 {
        let style = self.props.borrow().style;
        self.text.measure("", &style, f32::INFINITY).height
    }

    fn measure(&self, c: Constraints) -> Size {
        let props = self.props.borrow();
        let width = if c.max_w.is_finite() {
            DEFAULT_WIDTH.clamp(c.min_w, c.max_w)
        } else {
            DEFAULT_WIDTH.max(c.min_w)
        };
        let line = self.line_height();
        let (height, text_h) = if props.input.multiline {
            let (shown, _) = self.shown();
            let text_h = self.text.measure(&shown, &props.style, width).height;
            let grown = text_h.max(line * props.lines as f32);
            let height = match props.max_lines {
                Some(max) => grown.min(line * max.max(props.lines) as f32),
                None => grown,
            };
            (height, text_h)
        } else {
            (line, 0.0)
        };
        let size = c.constrain(Size::new(width, height));
        // What does not fit scrolls (the tree reads this after measuring).
        self.overflow.set((text_h - size.height).max(0.0));
        size
    }

    /// The space between the field's box and its text, per style and
    /// look.
    fn inner_padding(props: &FieldProps) -> Insets {
        use crate::env::Look;
        match (props.field_style, props.look) {
            (TextFieldStyle::Filled, Look::Material) if props.label.is_some() => {
                Insets::new(16.0, 24.0, 16.0, 8.0)
            }
            (TextFieldStyle::Plain, _) => Insets::symmetric(0.0, 8.0),
            _ => Insets::symmetric(16.0, 14.0),
        }
    }

    /// Room outside the box: above it for an outlined field's floating
    /// label, below it for the supporting or error line.
    fn outer_padding(props: &FieldProps) -> Insets {
        let floats_on_edge = props.label.is_some()
            && props.look == crate::env::Look::Material
            && props.field_style == TextFieldStyle::Outlined;
        let below = props.error.is_some() || props.supporting.is_some();
        Insets::new(
            0.0,
            if floats_on_edge { 8.0 } else { 0.0 },
            0.0,
            if below { 20.0 } else { 0.0 },
        )
    }

    /// The text drawn and measured (bullets in a secure field), and whether
    /// its offsets are chars rather than UTF-16 units of the editor's text.
    /// What screen readers read of the field: its label (or placeholder),
    /// its text (bullets when secure), whether it is secure, and its
    /// error or supporting line.
    pub(crate) fn accessibility(&self) -> (String, String, bool, String) {
        let props = self.props.borrow();
        let label = props
            .label
            .clone()
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| props.placeholder.clone());
        let below = props
            .error
            .clone()
            .or_else(|| props.supporting.clone())
            .unwrap_or_default();
        drop(props);
        let (shown, secure) = self.shown();
        (label, shown, secure, below)
    }

    fn shown(&self) -> (String, bool) {
        let editor = self.editor.borrow();
        if self.props.borrow().input.secure {
            ("\u{2022}".repeat(editor.len_chars()), true)
        } else {
            (editor.text(), false)
        }
    }

    /// The offset of `pos` in the shown text.
    fn shown_offset(&self, pos: CharIdx, secure: bool) -> usize {
        if secure {
            pos.0
        } else {
            self.editor.borrow().to_utf16(pos).0
        }
    }

    /// The layout width the text gets inside a content box this wide.
    fn layout_width(&self, width: f32) -> f32 {
        if self.props.borrow().input.multiline {
            width
        } else {
            f32::INFINITY
        }
    }

    /// The caret position for a point in the content box (`x`, `y` from its
    /// top-left corner).
    pub(crate) fn position_at(&self, content: Rect, x: f32, y: f32) -> CharIdx {
        let (shown, secure) = self.shown();
        let style = self.props.borrow().style;
        let x = x + self.scroll_x.get();
        let y = y + self.scroll_y.get();
        let offset = self
            .text
            .hit_test(&shown, &style, self.layout_width(content.width), x, y);
        let editor = self.editor.borrow();
        let pos = if secure {
            CharIdx(offset.min(editor.len_chars()))
        } else {
            editor.from_utf16(crate::edit::Utf16Idx(offset))
        };
        // A tap lands between whole characters.
        if editor.is_grapheme_boundary(pos) {
            pos
        } else {
            editor.prev_grapheme(pos)
        }
    }

    /// The caret rectangle of `pos`, relative to the content box (the
    /// horizontal scroll applied).
    pub(crate) fn caret_rect(&self, content: Rect, pos: CharIdx) -> Rect {
        let (shown, secure) = self.shown();
        let style = self.props.borrow().style;
        let offset = self.shown_offset(pos, secure);
        let r = self
            .text
            .caret_rect(&shown, &style, self.layout_width(content.width), offset);
        Rect::new(
            r.x - self.scroll_x.get(),
            r.y - self.scroll_y.get(),
            r.width,
            r.height,
        )
    }

    /// Scrolls a single-line field so the caret shows.
    fn reveal_caret(&self, content: Rect) {
        if self.props.borrow().input.multiline {
            self.scroll_x.set(0.0);
            return;
        }
        let (shown, secure) = self.shown();
        let style = self.props.borrow().style;
        let focus = self.editor.borrow().selection().focus;
        let x = self
            .text
            .caret_rect(
                &shown,
                &style,
                f32::INFINITY,
                self.shown_offset(focus, secure),
            )
            .x;
        let text_w = self.text.measure(&shown, &style, f32::INFINITY).width;
        let room = (content.width - CARET_WIDTH).max(0.0);
        let mut scroll = self.scroll_x.get();
        if x - scroll > room {
            scroll = x - room;
        } else if x < scroll {
            scroll = x;
        }
        // No empty space after the end of the text.
        scroll = scroll
            .min((text_w + CARET_WIDTH - content.width).max(0.0))
            .max(0.0);
        self.scroll_x.set(scroll);
    }

    /// Draws the field's text, selection, composing underline and caret
    /// inside `content`.
    pub(crate) fn paint(&self, content: Rect, list: &mut DisplayList) {
        self.reveal_caret(content);
        let props = self.props.borrow().clone();
        let mut style = props.style;
        // Text in no colour of its own takes the theme's, light or dark,
        // as a `text` view's does (`tree/paint.rs`).
        if style.color == Color::TEXT {
            style.color = crate::theme::colors().on_surface;
        }
        let (shown, secure) = self.shown();
        let width = self.layout_width(content.width);
        let (selection, composing) = {
            let editor = self.editor.borrow();
            (editor.selection(), editor.composing())
        };
        let scroll = self.scroll_x.get();
        let origin = (content.x - scroll, content.y - self.scroll_y.get());
        let at = |r: Rect| Rect::new(r.x + origin.0, r.y + origin.1, r.width, r.height);

        // Outside the clip: the label, the filled line, the text under.
        let floated = self.paint_decorations(content, list);
        list.push(DrawCmd::PushClip {
            rect: content,
            radius: 0.0,
        });
        let focused = self.focused.get();
        if focused && !selection.is_collapsed() {
            let range = self.shown_offset(selection.start(), secure)
                ..self.shown_offset(selection.end(), secure);
            let c = crate::theme::colors().primary;
            for r in self.text.selection_rects(&shown, &style, width, range) {
                list.push(DrawCmd::FillRect {
                    rect: at(r),
                    color: Color::rgba(c.r, c.g, c.b, SELECTION_ALPHA),
                });
            }
        }
        let text_rect = |w: f32, h: f32| Rect::new(origin.0, origin.1, w, h);
        // With a floating label, the placeholder shows once the label is
        // up; on iOS a label stands in for a missing placeholder.
        let hint = match &props.label {
            Some(label)
                if props.placeholder.is_empty() && props.look == crate::env::Look::Cupertino =>
            {
                label.clone()
            }
            _ => props.placeholder.clone(),
        };
        if shown.is_empty() {
            if !hint.is_empty() && floated >= 1.0 {
                let style = TextStyle {
                    color: placeholder(),
                    align: TextAlign::Start,
                    ..style
                };
                let size = self.text.measure(&hint, &style, width);
                list.push(DrawCmd::Text {
                    text: hint,
                    rect: text_rect(size.width, size.height),
                    style,
                });
            }
        } else {
            let style = TextStyle {
                align: TextAlign::Start,
                ..style
            };
            let size = self.text.measure(&shown, &style, width);
            list.push(DrawCmd::Text {
                text: shown.clone(),
                rect: text_rect(
                    if props.input.multiline {
                        width
                    } else {
                        size.width
                    },
                    size.height,
                ),
                style,
            });
        }
        if let Some(c) = composing {
            let range = self.shown_offset(c.start, secure)..self.shown_offset(c.end, secure);
            for r in self.text.selection_rects(&shown, &style, width, range) {
                list.push(DrawCmd::FillRect {
                    rect: at(Rect::new(r.x, r.y + r.height - 2.0, r.width, 1.5)),
                    color: style.color,
                });
            }
        }
        if focused && selection.is_collapsed() && self.caret_on.get() {
            let r = self.caret_rect(content, selection.focus);
            list.push(DrawCmd::FillRect {
                rect: Rect::new(
                    content.x + r.x - CARET_WIDTH / 2.0,
                    content.y + r.y,
                    CARET_WIDTH,
                    r.height,
                ),
                color: crate::theme::colors().primary,
            });
        }
        list.push(DrawCmd::PopClip);
    }

    /// The field's own decoration: an outline that thickens in the accent
    /// colour while focused (Material's outlined text field).
    pub(crate) fn modifiers(&self) -> Vec<Modifier> {
        use crate::env::Look;
        let props = self.props.borrow();
        let c = crate::theme::colors();
        let focused = self.focused.get();
        let accent = if props.error.is_some() {
            c.error
        } else {
            c.primary
        };
        let (width, color) = if focused {
            (2.0, accent)
        } else if props.error.is_some() {
            (1.0, c.error)
        } else {
            (1.0, border())
        };
        let mut m = vec![Modifier::Padding(Self::inner_padding(&props))];
        // Outer layers paint first: the border goes over the fill.
        match (props.field_style, props.look) {
            (TextFieldStyle::Outlined, _) => {
                m.push(Modifier::Border { width, color });
                m.push(Modifier::Background(c.surface));
                m.push(Modifier::CornerRadius(8.0));
            }
            (TextFieldStyle::Filled, Look::Material) => {
                m.push(Modifier::Background(c.surface_container_highest));
                m.push(Modifier::CornerRadius(4.0));
            }
            (TextFieldStyle::Filled, Look::Cupertino) => {
                m.push(Modifier::Background(c.fill));
                m.push(Modifier::CornerRadius(10.0));
            }
            (TextFieldStyle::Plain, _) => {}
        }
        let outer = Self::outer_padding(&props);
        if outer != Insets::all(0.0) {
            m.push(Modifier::Padding(outer));
        }
        m
    }

    /// How far the label has floated up (0 resting in the field, 1 small
    /// above the text), moving on towards where it belongs. Asks for frames
    /// while it moves.
    fn label_float(&self) -> f32 {
        let goal = if self.focused.get() || self.editor.borrow().len_chars() > 0 {
            1.0
        } else {
            0.0
        };
        let now = crate::animation::frame_time();
        let curve = crate::layer::Curve::STANDARD;
        let at = |(from, to, start): (f32, f32, f64)| {
            let t = ((now - start) / LABEL_FLOAT).clamp(0.0, 1.0) as f32;
            (from + (to - from) * curve.apply(t), t)
        };
        let mut motion = self.label_motion.get().unwrap_or((goal, goal, now));
        if goal != motion.1 {
            motion = if crate::animation::reduce_motion() {
                (goal, goal, now)
            } else {
                (at(motion).0, goal, now)
            };
            self.label_motion.set(Some(motion));
        } else if self.label_motion.get().is_none() {
            self.label_motion.set(Some(motion));
        }
        let (value, t) = at(motion);
        if t < 1.0 {
            crate::runtime::request_frame();
        }
        value
    }

    /// The floating label, the filled field's line, and the supporting or
    /// error text: what a field draws around its text, outside its clip.
    /// Returns how far the label has floated (1 without a floating label).
    fn paint_decorations(&self, content: Rect, list: &mut DisplayList) -> f32 {
        use crate::env::Look;
        let props = self.props.borrow().clone();
        let c = crate::theme::colors();
        let pad = Self::inner_padding(&props);
        let frame = Rect::new(
            content.x - pad.left,
            content.y - pad.top,
            content.width + pad.left + pad.right,
            content.height + pad.top + pad.bottom,
        );
        let focused = self.focused.get();
        let error = props.error.is_some();
        let accent = if error { c.error } else { c.primary };
        // Material's filled field: a line along its bottom.
        if props.field_style == TextFieldStyle::Filled && props.look == Look::Material {
            let line = if focused || error { 2.0 } else { 1.0 };
            list.push(DrawCmd::FillRect {
                rect: Rect::new(frame.x, frame.y + frame.height - line, frame.width, line),
                color: if focused || error {
                    accent
                } else {
                    c.on_surface_variant
                },
            });
        }
        // The line under the box: the error, else the supporting text.
        if let Some(below) = props.error.clone().or(props.supporting.clone()) {
            let style = TextStyle {
                size: if props.look == Look::Cupertino {
                    13.0
                } else {
                    12.0
                },
                color: if error { c.error } else { c.on_surface_variant },
                align: TextAlign::Start,
                ..TextStyle::DEFAULT
            };
            let size = self.text.measure(&below, &style, frame.width);
            let x = if props.field_style == TextFieldStyle::Plain {
                frame.x
            } else {
                frame.x + 16.0
            };
            list.push(DrawCmd::Text {
                text: below,
                rect: Rect::new(x, frame.y + frame.height + 4.0, size.width, size.height),
                style,
            });
        }
        // Material's floating label; on iOS the label is the placeholder.
        let Some(label) = props.label.clone().filter(|_| props.look == Look::Material) else {
            return 1.0;
        };
        let p = self.label_float();
        let size = props.style.size + (LABEL_SMALL - props.style.size) * p;
        let floated_y = match props.field_style {
            TextFieldStyle::Outlined => frame.y - LABEL_SMALL * 1.25 / 2.0,
            TextFieldStyle::Filled => frame.y + 8.0,
            TextFieldStyle::Plain => frame.y - LABEL_SMALL * 1.25,
        };
        let y = content.y + (floated_y - content.y) * p;
        let color = if error {
            c.error
        } else if focused {
            accent
        } else {
            c.on_surface_variant
        };
        let style = TextStyle {
            size,
            color,
            align: TextAlign::Start,
            ..props.style
        };
        let measured = self.text.measure(&label, &style, f32::INFINITY);
        if props.field_style == TextFieldStyle::Outlined && p > 0.0 {
            // The outline opens behind the label as it rises.
            list.push(DrawCmd::FillRect {
                rect: Rect::new(
                    content.x - 4.0,
                    y,
                    (measured.width + 8.0) * p,
                    measured.height,
                ),
                color: c.surface,
            });
        }
        list.push(DrawCmd::Text {
            text: label,
            rect: Rect::new(content.x, y, measured.width, measured.height),
            style,
        });
        p
    }

    /// A password field: its words are hidden.
    pub(crate) fn is_secure(&self) -> bool {
        self.props.borrow().input.secure
    }

    /// Moves the caret to `pos` (a tap), as a gesture.
    pub(crate) fn place_caret(&self, pos: CharIdx) -> Applied {
        self.apply(
            Command::SetSelection(Selection::caret(pos)),
            ChangeOrigin::Gesture,
        )
    }

    /// The nearer edge of the word around `pos`, or `pos` itself when it is
    /// not inside a word (between words, in spaces or punctuation). A tie
    /// goes to the end. A secure field has no visible words: `pos`.
    pub(crate) fn word_edge_near(&self, pos: CharIdx) -> CharIdx {
        if self.props.borrow().input.secure {
            return pos;
        }
        let editor = self.editor.borrow();
        let word = editor.word_at(pos);
        let inside = word.start < pos && pos < word.end;
        if !inside
            || !editor
                .slice(word.clone())
                .chars()
                .any(char::is_alphanumeric)
        {
            return pos;
        }
        if pos.0 - word.start.0 < word.end.0 - pos.0 {
            word.start
        } else {
            word.end
        }
    }

    /// Selects the word at `pos` (a double tap). A secure field selects
    /// everything: its words are hidden.
    pub(crate) fn select_word(&self, pos: CharIdx) -> Applied {
        let range = {
            let editor = self.editor.borrow();
            if self.props.borrow().input.secure {
                CharIdx(0)..CharIdx(editor.len_chars())
            } else {
                editor.word_at(pos)
            }
        };
        self.apply(
            Command::SetSelection(Selection::new(range.start, range.end)),
            ChangeOrigin::Gesture,
        )
    }
}

/// Lets the tree draw a field (its content is live, not a snapshot).
#[derive(Clone)]
pub struct FieldPaint(pub(crate) Rc<Field>);

impl fmt::Debug for FieldPaint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl PartialEq for FieldPaint {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Pending for Field {
    fn apply(&self, cx: &mut Cx) {
        let Some(text) = self.pending.borrow_mut().take() else {
            return;
        };
        if *self.written.borrow() == text {
            return;
        }
        *self.written.borrow_mut() = text.clone();
        self.editor.borrow_mut().set_text(text);
        // The editor may have normalised it (newlines in a single line).
        self.sync_binding();
        let node = self.node.get();
        if cx.tree.contains(node) {
            cx.tree.invalidate(node);
        }
    }
}

fn field_kind(field: &Rc<Field>) -> Kind {
    let field = Rc::downgrade(field);
    Kind::Leaf(Box::new(move |c: Constraints| match field.upgrade() {
        Some(field) => field.measure(c),
        None => c.constrain(Size::default()),
    }))
}

/// What a [`TextField`] keeps between builds.
pub struct TextFieldState {
    field: Rc<Field>,
}

impl std::fmt::Debug for TextFieldState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextFieldState").finish_non_exhaustive()
    }
}

impl View for TextField {
    type State = TextFieldState;

    fn build(&self, cx: &mut Cx) -> (NodeId, TextFieldState) {
        let initial = self.binding.with_untracked(String::clone);
        let editor = Editor::with_text(Field::editor_config(&self.props), &initial);
        let id = cx.tree.insert(Kind::Spacer);
        let field = Rc::new(Field {
            editor: RefCell::new(editor),
            binding: Cell::new(self.binding),
            written: RefCell::new(initial),
            props: RefCell::new(self.props.clone()),
            on_submit: RefCell::new(self.take_submit()),
            text: cx.text.clone(),
            node: Cell::new(id),
            focused: Cell::new(false),
            caret_on: Cell::new(true),
            scroll_x: Cell::new(0.0),
            scroll_y: Cell::new(0.0),
            overflow: Cell::new(0.0),
            label_motion: Cell::new(None),
            pending: RefCell::new(None),
            scope: RefCell::new(None),
        });
        // The editor's text may differ from the state's (normalised).
        field.sync_binding();
        start_binding_scope(&field);
        cx.tree.set_kind(id, field_kind(&field));
        cx.tree.set_modifiers(id, field.modifiers());
        cx.tree
            .set_content(id, Some(Content::Field(FieldPaint(field.clone()))));
        cx.fields.insert(id, field.clone());
        (id, TextFieldState { field })
    }

    fn rebuild(&self, prev: &Self, state: &mut TextFieldState, cx: &mut Cx) {
        let field = &state.field;
        if let Some(handler) = self.take_submit() {
            *field.on_submit.borrow_mut() = Some(handler);
        }
        if self.props != prev.props {
            *field.props.borrow_mut() = self.props.clone();
            field
                .editor
                .borrow_mut()
                .set_config(Field::editor_config(&self.props));
            // A new style, label or error changes its box.
            cx.tree.set_modifiers(field.node.get(), field.modifiers());
            cx.tree.invalidate(field.node.get());
        }
        if self.binding != prev.binding {
            field.binding.set(self.binding);
            start_binding_scope(field);
        }
    }

    fn teardown(&self, state: TextFieldState, cx: &mut Cx) {
        cx.fields.remove(&state.field.node.get());
        state.field.scope.borrow_mut().take();
    }

    fn node(state: &TextFieldState) -> NodeId {
        state.field.node.get()
    }
}

/// Watches the bound state: a value the field did not write itself is the
/// app's, and replaces the field's text after `recompose`.
fn start_binding_scope(field: &Rc<Field>) {
    let weak = Rc::downgrade(field);
    let scope = Scope::new(move || {
        let Some(field) = weak.upgrade() else { return };
        let binding = field.binding.get();
        if !binding.is_alive() {
            return;
        }
        let value = binding.with(String::clone);
        if *field.written.borrow() != value {
            *field.pending.borrow_mut() = Some(value);
            let queued: Weak<dyn Pending> = weak.clone();
            queue(queued);
        }
    });
    *field.scope.borrow_mut() = Some(scope);
}

#[cfg(test)]
#[path = "../app/text_area_tests.rs"]
mod text_area_tests;

#[cfg(test)]
#[path = "../app/field_style_tests.rs"]
mod field_style_tests;
