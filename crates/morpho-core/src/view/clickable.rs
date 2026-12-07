//! `.clickable(..)`: makes any view tappable, with the Material press ripple.

use std::cell::RefCell;
use std::rc::Rc;

use super::{Cx, View};
use crate::layout::Modifier;
use crate::tree::NodeId;
use crate::Color;

/// A view that runs an action when tapped and shows a ripple while pressed,
/// as on Android: the ripple starts where the finger touches, grows to fill
/// the view (clipped to its corner radius) and fades out after release.
/// Inside a scroll the ripple waits 100 ms, so starting a drag does not
/// flash it.
///
/// The ripple covers everything written before `.clickable(..)`:
/// `.padding(16).background(..).corner_radius(12).clickable(..)` ripples
/// over the padded card; modifiers written after it are outside the ripple.
pub struct Clickable<V> {
    view: V,
    color: Color,
    on_tap: RefCell<Option<Box<dyn FnMut()>>>,
}

pub struct ClickableState<S> {
    inner: S,
    node: NodeId,
}

impl<V: View> Clickable<V> {
    pub(crate) fn new(view: V, on_tap: impl FnMut() + 'static) -> Self {
        Self {
            view,
            color: Color::TEXT,
            on_tap: RefCell::new(Some(Box::new(on_tap))),
        }
    }

    /// The ripple colour, drawn at 10% opacity (Material's pressed state).
    /// Default: the text colour, right on light backgrounds; use the
    /// content colour on dark or coloured ones (white on a filled card).
    pub fn ripple_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    fn take_callback(&self) -> Box<dyn FnMut()> {
        self.on_tap
            .borrow_mut()
            .take()
            .expect("a clickable value is built or rebuilt once")
    }

    /// Puts the ripple marker after the inner view's modifiers, or updates
    /// its colour. Rebuilding the inner view can replace the whole list,
    /// dropping the marker; this puts it back.
    fn mark(&self, prev: Option<Color>, node: NodeId, cx: &mut Cx) {
        let mut mods = cx.tree.modifiers(node).to_vec();
        let found = prev.and_then(|c| mods.iter().rposition(|m| *m == Modifier::Ripple(c)));
        match found {
            Some(i) if mods[i] == Modifier::Ripple(self.color) => return,
            Some(i) => mods[i] = Modifier::Ripple(self.color),
            None => mods.push(Modifier::Ripple(self.color)),
        }
        cx.tree.set_modifiers(node, mods);
    }
}

impl<V: View> View for Clickable<V> {
    type State = ClickableState<V::State>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (node, inner) = self.view.build(cx);
        self.mark(None, node, cx);
        cx.taps
            .insert(node, Rc::new(RefCell::new(self.take_callback())));
        (node, ClickableState { inner, node })
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, &mut state.inner, cx);
        let node = V::node(&state.inner);
        if node != state.node {
            // A branch replaced the node: move the handler to the new one.
            cx.taps.remove(&state.node);
            state.node = node;
            self.mark(None, node, cx);
            cx.taps
                .insert(node, Rc::new(RefCell::new(self.take_callback())));
            return;
        }
        self.mark(Some(prev.color), node, cx);
        // The inner view may have dropped the handler (a button's
        // teardown); otherwise swap in the latest closure.
        match cx.taps.get(&node) {
            Some(handler) => *handler.borrow_mut() = self.take_callback(),
            None => {
                cx.taps
                    .insert(node, Rc::new(RefCell::new(self.take_callback())));
            }
        }
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.view.teardown(state.inner, cx);
        cx.taps.remove(&state.node);
    }

    fn node(state: &Self::State) -> NodeId {
        state.node
    }
}
