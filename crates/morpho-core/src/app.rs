//! The platform-neutral app: owns the view tree and turns host events into
//! frames. Hosts (Android, iOS, desktop) only forward size, pointer events and
//! draw the returned display list.

use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use crate::layout::{Alignment, Constraints, Insets, Modifier};
use crate::text::TextSystem;
use crate::tree::{Kind, NodeId};
use crate::view::{apply_pending, Cx, View};
use crate::{env, runtime, Color, DisplayList, DrawCmd, Size};

pub struct App {
    cx: Cx,
    /// A fixed container holding the root view, so the root view may replace
    /// its own node without the app noticing.
    root: NodeId,
    _root_state: Box<dyn Any>,
    size: Size,
    safe_area: Insets,
    background: Color,
    needs_frame: Rc<Cell<bool>>,
    /// Node under the pointer when it went down, if it has a tap handler.
    pressed: Option<NodeId>,
}

impl App {
    /// Builds `root`. `text` measures text for layout; it must match the
    /// renderer that draws the frames.
    pub fn new<V: View>(root: V, text: Rc<dyn TextSystem>) -> Self {
        let needs_frame = Rc::new(Cell::new(true));
        let flag = needs_frame.clone();
        runtime::set_frame_requester(move || flag.set(true));

        let mut cx = Cx::new(text);
        let container = cx.tree.insert(Kind::ZStack {
            alignment: Alignment::TOP_START,
        });
        let (view_node, state) = root.build(&mut cx);
        cx.tree.append_child(container, view_node);
        apply_pending(&mut cx);
        Self {
            cx,
            root: container,
            _root_state: Box::new((root, state)),
            size: Size::default(),
            safe_area: Insets::default(),
            background: Color::WHITE,
            needs_frame,
            pressed: None,
        }
    }

    /// Window size in logical pixels.
    pub fn resize(&mut self, size: Size) {
        if size != self.size {
            self.size = size;
            self.needs_frame.set(true);
        }
    }

    /// The window area covered by system bars and cutouts, logical pixels.
    /// The root view is laid out inside it unless it uses `.ignores_safe_area()`;
    /// components read it with [`crate::env::safe_area`].
    pub fn set_safe_area(&mut self, insets: Insets) {
        if insets != self.safe_area {
            self.safe_area = insets;
            env::set_safe_area(insets);
            self.needs_frame.set(true);
        }
    }

    /// Also calls `request` whenever state changes need a frame, so a host can
    /// schedule one (a vsync callback). Replaces any earlier hook.
    pub fn on_frame_request(&self, request: impl Fn() + 'static) {
        let flag = self.needs_frame.clone();
        runtime::set_frame_requester(move || {
            flag.set(true);
            request();
        });
    }

    /// True when state changed or the window changed since the last frame.
    pub fn needs_frame(&self) -> bool {
        self.needs_frame.get()
    }

    /// Recomposes what changed, lays out and paints. Logical pixels.
    pub fn frame(&mut self) -> DisplayList {
        self.needs_frame.set(false);
        runtime::recompose();
        apply_pending(&mut self.cx);
        self.place_in_safe_area();
        for error in self
            .cx
            .tree
            .layout(self.root, Constraints::tight(self.size))
        {
            eprintln!("morpho layout: {error}");
        }
        let mut list = DisplayList::new();
        list.push(DrawCmd::Clear(self.background));
        self.cx.tree.paint(self.root, &mut list);
        list
    }

    /// Pads the root container by the safe area, unless the root view opts out.
    fn place_in_safe_area(&mut self) {
        let tree = &mut self.cx.tree;
        let ignores = tree.children(self.root).first().is_some_and(|&view| {
            tree.modifiers(view)
                .iter()
                .any(|m| matches!(m, Modifier::IgnoresSafeArea))
        });
        let padding = if ignores || self.safe_area == Insets::default() {
            Vec::new()
        } else {
            vec![Modifier::Padding(self.safe_area)]
        };
        tree.set_modifiers(self.root, padding);
    }

    fn tappable_at(&self, x: f32, y: f32) -> Option<NodeId> {
        let taps = &self.cx.taps;
        self.cx
            .tree
            .hit_test(self.root, x, y, |id| taps.contains_key(&id))
    }

    /// A finger or mouse button went down at (x, y), logical pixels.
    pub fn pointer_down(&mut self, x: f32, y: f32) {
        self.pressed = self.tappable_at(x, y);
    }

    /// The pointer was released. A tap fires when it is released over the
    /// same control it went down on.
    pub fn pointer_up(&mut self, x: f32, y: f32) {
        let Some(pressed) = self.pressed.take() else {
            return;
        };
        if self.tappable_at(x, y) != Some(pressed) {
            return;
        }
        if let Some(handler) = self.cx.taps.get(&pressed).cloned() {
            (handler.borrow_mut())();
        }
    }

    /// The system took the pointer (a scroll, a gesture elsewhere).
    pub fn pointer_cancel(&mut self) {
        self.pressed = None;
    }
}

#[cfg(test)]
mod tests;
