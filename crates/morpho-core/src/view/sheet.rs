//! The sheet's frame, which the finger can move: detents and drag to
//! dismiss (docs/app-basics.md §4). The view builds the sheet's nodes; the
//! app moves them ([`SheetCtl`], `app/sheets.rs`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::{AnyView, AnyViewState, Cx, Present, View};
use crate::layer::Transition;
use crate::layout::{Align, Alignment, Modifier};
use crate::tree::{Kind, NodeId, StackProps};
use crate::Color;

/// The widest a sheet gets; wider windows centre it.
const MAX_WIDTH: f32 = 640.0;

/// A height a sheet can rest at. Dragging moves it between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Detent {
    /// Half the height the sheet has: the window inside the safe area,
    /// above the keyboard.
    Medium,
    /// All of that height.
    Large,
    /// This fraction of that height.
    Fraction(f32),
    /// This many logical pixels, at most all of that height.
    Height(f32),
}

impl Detent {
    /// The sheet's height at this detent, given the height it has.
    pub(crate) fn resolve(self, available: f32) -> f32 {
        let available = available.max(0.0);
        let h = match self {
            Detent::Medium => available * 0.5,
            Detent::Large => available,
            Detent::Fraction(f) => available * f,
            Detent::Height(h) => h,
        };
        h.clamp(0.0, available)
    }
}

/// What the app moves a sheet with. Shared by the sheet's view, which
/// keeps it current, and the app, which sets the height and drives drags.
pub(crate) struct SheetCtl {
    /// The sheet's outer node, whose height the app sets.
    pub node: NodeId,
    detents: RefCell<Vec<Detent>>,
    /// A drag down past the lowest detent closes it.
    pub interactive_dismiss: Cell<bool>,
    /// Which height it rests at, into [`SheetCtl::heights`].
    pub resting: Cell<usize>,
    /// The height last set; `None` while it fits its content.
    pub height: Cell<Option<f32>>,
    /// The height moving to a detent after the finger let go.
    pub settle: Cell<Option<Transition>>,
    /// A finger holds it.
    pub dragging: Cell<bool>,
}

impl SheetCtl {
    /// True when the sheet has no detents and is as tall as its content.
    pub fn fits(&self) -> bool {
        self.detents.borrow().is_empty()
    }

    /// The heights it can rest at, lowest first, given the height it has.
    /// Empty while it fits its content.
    pub fn heights(&self, available: f32) -> Vec<f32> {
        let mut heights: Vec<f32> = self
            .detents
            .borrow()
            .iter()
            .map(|d| d.resolve(available))
            .collect();
        heights.sort_by(f32::total_cmp);
        heights.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        heights
    }

    /// The frame's modifiers at this height (`None`: fit the content).
    pub fn modifiers(height: Option<f32>) -> Vec<Modifier> {
        vec![Modifier::SizeIn {
            min_w: None,
            max_w: Some(MAX_WIDTH),
            min_h: height,
            max_h: height,
        }]
    }
}

/// A sheet's frame around the app's content: the surface with rounded top
/// corners, the drag handle, and a filler that carries the surface under
/// the navigation bar. Built by [`super::ViewExt::sheet`]; set its detents
/// with [`Present::detents`].
pub struct SheetFrame<W> {
    content: W,
    handle: AnyView,
    filler: AnyView,
    surface: Color,
    radius: f32,
    detents: Vec<Detent>,
    interactive_dismiss: bool,
}

impl<W: std::fmt::Debug> std::fmt::Debug for SheetFrame<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SheetFrame")
            .field("content", &self.content)
            .field("surface", &self.surface)
            .field("radius", &self.radius)
            .field("detents", &self.detents)
            .field("interactive_dismiss", &self.interactive_dismiss)
            .finish_non_exhaustive()
    }
}

/// What a [`SheetFrame`] keeps between builds.
pub struct SheetFrameState<S> {
    frame: NodeId,
    column: NodeId,
    content: S,
    handle: AnyViewState,
    filler: AnyViewState,
    ctl: Rc<SheetCtl>,
}

impl<S: std::fmt::Debug> std::fmt::Debug for SheetFrameState<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SheetFrameState")
            .field("frame", &self.frame)
            .field("content", &self.content)
            .finish_non_exhaustive()
    }
}

impl<W> SheetFrame<W> {
    pub(super) fn new(
        content: W,
        handle: AnyView,
        filler: AnyView,
        surface: Color,
        radius: f32,
    ) -> Self {
        Self {
            content,
            handle,
            filler,
            surface,
            radius,
            detents: Vec::new(),
            interactive_dismiss: true,
        }
    }

    /// The column holding the handle and the content: the surface. With
    /// detents it fills the height the app gives the frame.
    fn column_modifiers(&self) -> Vec<Modifier> {
        vec![
            Modifier::FillMax {
                width: Some(1.0),
                height: (!self.detents.is_empty()).then_some(1.0),
            },
            Modifier::Background(self.surface),
            Modifier::CornerRadius(self.radius),
        ]
    }
}

impl<V, W> Present<V, SheetFrame<W>> {
    /// The heights the sheet rests at; it opens at the lowest. Dragging
    /// moves it between them, and down past the lowest closes it. Without
    /// detents a sheet is as tall as its content.
    pub fn detents(mut self, detents: impl AsRef<[Detent]>) -> Self {
        if let Some(sheet) = self.content_mut() {
            sheet.detents = detents.as_ref().to_vec();
        }
        self
    }

    /// `false`: the user cannot close the sheet. A drag down springs
    /// back, and a tap outside or back does nothing. The app closes it by
    /// setting its state.
    pub fn interactive_dismiss(mut self, on: bool) -> Self {
        if let Some(sheet) = self.content_mut() {
            sheet.interactive_dismiss = on;
        }
        let style = self.style_mut();
        style.dismiss_on_scrim_tap = on;
        style.dismiss_on_back = on;
        self
    }
}

impl<W: View> View for SheetFrame<W> {
    type State = SheetFrameState<W::State>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let frame = cx.tree.insert(Kind::ZStack {
            alignment: Alignment::TOP_CENTER,
        });
        cx.tree.set_modifiers(frame, SheetCtl::modifiers(None));
        let (filler_node, filler) = self.filler.build(cx);
        let column = cx.tree.insert(Kind::VStack(StackProps {
            cross: Align::Center,
            ..StackProps::default()
        }));
        cx.tree.set_modifiers(column, self.column_modifiers());
        let (handle_node, handle) = self.handle.build(cx);
        let (content_node, content) = self.content.build(cx);
        cx.tree.set_children(column, &[handle_node, content_node]);
        cx.tree.set_children(frame, &[filler_node, column]);
        let ctl = Rc::new(SheetCtl {
            node: frame,
            detents: RefCell::new(self.detents.clone()),
            interactive_dismiss: Cell::new(self.interactive_dismiss),
            resting: Cell::new(0),
            height: Cell::new(None),
            settle: Cell::new(None),
            dragging: Cell::new(false),
        });
        cx.sheets.push(Rc::downgrade(&ctl));
        (
            frame,
            SheetFrameState {
                frame,
                column,
                content,
                handle,
                filler,
                ctl,
            },
        )
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.filler.rebuild(&prev.filler, &mut state.filler, cx);
        self.handle.rebuild(&prev.handle, &mut state.handle, cx);
        self.content.rebuild(&prev.content, &mut state.content, cx);
        let column = [AnyView::node(&state.handle), W::node(&state.content)];
        if cx.tree.children(state.column) != column {
            cx.tree.set_children(state.column, &column);
        }
        let frame = [AnyView::node(&state.filler), state.column];
        if cx.tree.children(state.frame) != frame {
            cx.tree.set_children(state.frame, &frame);
        }
        if self.surface != prev.surface
            || self.radius != prev.radius
            || self.detents.is_empty() != prev.detents.is_empty()
        {
            cx.tree.set_modifiers(state.column, self.column_modifiers());
        }
        let ctl = &state.ctl;
        if self.detents != prev.detents {
            *ctl.detents.borrow_mut() = self.detents.clone();
            if self.detents.is_empty() {
                ctl.height.set(None);
                ctl.settle.set(None);
                cx.tree
                    .set_modifiers(state.frame, SheetCtl::modifiers(None));
            }
        }
        ctl.interactive_dismiss.set(self.interactive_dismiss);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.content.teardown(state.content, cx);
        self.handle.teardown(state.handle, cx);
        self.filler.teardown(state.filler, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        state.frame
    }
}
