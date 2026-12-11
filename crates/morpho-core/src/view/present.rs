//! `view.present(content, style, on_dismiss)`: puts `content` on a layer
//! above the whole app while it is `Some`. The building block for sheets,
//! dialogs and pushed screens (docs/app-basics.md §2.1).

use std::cell::RefCell;
use std::rc::Rc;

use super::{Cx, TapHandler, View};
use crate::layer::{LayerId, LayerStyle};
use crate::tree::NodeId;

/// A view that presents `content` on its own layer while it is `Some`.
/// Built by [`super::ViewExt::present`].
///
/// - Turning `Some` builds the content on a new layer above everything
///   shown, which plays its enter transition.
/// - Turning `None` tears the content down at once (its state is freed, its
///   tasks cancelled); its drawing stays, taking no input, while the exit
///   transition plays.
/// - Tearing this view down removes its layers at once.
pub struct Present<V, W> {
    view: V,
    content: Option<W>,
    style: LayerStyle,
    on_dismiss: Rc<dyn Fn()>,
}

impl<V: std::fmt::Debug, W: std::fmt::Debug> std::fmt::Debug for Present<V, W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Present")
            .field("view", &self.view)
            .field("content", &self.content)
            .field("style", &self.style)
            .finish_non_exhaustive()
    }
}

/// What a [`Present`] keeps between builds.
pub struct PresentState<S, W: View> {
    inner: S,
    shown: Option<(W::State, LayerId)>,
    /// Layers this view hid that may still be playing their exit transition.
    leaving: Vec<LayerId>,
    dismiss: TapHandler,
}

impl<S: std::fmt::Debug, W: View> std::fmt::Debug for PresentState<S, W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PresentState")
            .field("inner", &self.inner)
            .field("leaving", &self.leaving)
            .finish_non_exhaustive()
    }
}

impl<V, W> Present<V, W> {
    pub(super) fn new(
        view: V,
        content: Option<W>,
        style: LayerStyle,
        on_dismiss: impl Fn() + 'static,
    ) -> Self {
        Self {
            view,
            content,
            style,
            on_dismiss: Rc::new(on_dismiss),
        }
    }

    /// The content, while it is shown, for builders that adjust it.
    pub(super) fn content_mut(&mut self) -> Option<&mut W> {
        self.content.as_mut()
    }

    /// The layer's style, for builders that adjust it.
    pub(super) fn style_mut(&mut self) -> &mut LayerStyle {
        &mut self.style
    }

    fn handler(&self) -> Box<dyn FnMut()> {
        let on_dismiss = Rc::clone(&self.on_dismiss);
        Box::new(move || on_dismiss())
    }
}

fn show<W: View>(
    content: &W,
    style: LayerStyle,
    dismiss: &TapHandler,
    cx: &mut Cx,
) -> (W::State, LayerId) {
    let (node, state) = content.build(cx);
    (state, cx.add_layer(node, style, Rc::clone(dismiss)))
}

impl<V: View, W: View> View for Present<V, W> {
    type State = PresentState<V::State, W>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (node, inner) = self.view.build(cx);
        let dismiss: TapHandler = Rc::new(RefCell::new(self.handler()));
        let shown = self
            .content
            .as_ref()
            .map(|c| show(c, self.style, &dismiss, cx));
        (
            node,
            PresentState {
                inner,
                shown,
                leaving: Vec::new(),
                dismiss,
            },
        )
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, &mut state.inner, cx);
        *state.dismiss.borrow_mut() = self.handler();
        // Layers that finished leaving are gone from the window.
        state
            .leaving
            .retain(|id| cx.layers.iter().any(|l| l.id == *id));
        // `shown` is `Some` exactly when `prev.content` was.
        match (&self.content, &prev.content, state.shown.as_mut()) {
            (Some(new), Some(old), Some((s, _))) => new.rebuild(old, s, cx),
            (Some(new), _, None) => state.shown = Some(show(new, self.style, &state.dismiss, cx)),
            (None, Some(old), Some(_)) => {
                let (s, layer) = state.shown.take().unwrap();
                old.teardown(s, cx);
                cx.hide_layer(layer);
                state.leaving.push(layer);
            }
            _ => {}
        }
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.view.teardown(state.inner, cx);
        // Gone with its presenter: no exit transition.
        if let (Some(content), Some((s, layer))) = (&self.content, state.shown) {
            content.teardown(s, cx);
            cx.remove_layer(layer);
        }
        for layer in state.leaving {
            cx.remove_layer(layer);
        }
    }

    fn node(state: &Self::State) -> NodeId {
        V::node(&state.inner)
    }
}
