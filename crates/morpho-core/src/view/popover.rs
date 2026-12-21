//! `view.popover(show, content)`: a small panel next to a view, over the
//! rest of the app. Menus and pickers put their lists on the same layer.
//!
//! **In the tree** the panel is a presented layer that takes the input while
//! it shows, so a tap outside closes it and reaches nothing below; back
//! closes it too. The layer lays the panel out at the window's top left;
//! after layout the app moves it next to the view (`app/popup.rs`), below
//! it, or above when there is no room.

use std::cell::Cell;
use std::rc::Rc;

use super::{menu, zstack, Cx, Modified, Present, PresentState, Shadow, View, ViewExt, ZStack};
use crate::env::{look, Look};
use crate::layer::{Appearance, Curve, LayerStyle, Timing};
use crate::layout::Alignment;
use crate::runtime::State;
use crate::tree::NodeId;
use crate::Color;

/// Where the app finds a popup's button and list after layout, to put the
/// list next to the button.
#[doc(hidden)]
pub struct PopupCtl {
    pub(crate) anchor: Cell<Option<NodeId>>,
    pub(crate) list: Cell<Option<NodeId>>,
    pub(crate) look: Cell<Look>,
}

/// `anchor`, with `panel` on a layer placed next to it while it is `Some`.
/// A tap outside the panel or back sets `open` to false.
pub(crate) fn popup<V: View, W: View>(
    anchor: V,
    panel: Option<W>,
    open: State<bool>,
    look: Look,
) -> Present<Mark<V>, Mark<W>> {
    // A new one with each value: both marks note their node again whenever
    // the value is rebuilt, and the app holds it weakly.
    let ctl = Rc::new(PopupCtl {
        anchor: Cell::new(None),
        list: Cell::new(None),
        look: Cell::new(look),
    });
    let anchor = Mark {
        view: anchor,
        slot: Slot::Anchor(ctl.clone()),
    };
    let panel = panel.map(|view| Mark {
        view,
        slot: Slot::List(ctl),
    });
    Present::new(anchor, panel, popup_style(look), move || open.set(false))
}

/// A view with a panel next to it while a state is true. Built by
/// [`ViewExt::popover`].
pub struct Popover<V, W: View> {
    inner: Present<Mark<V>, Mark<Modified<ZStack<W>>>>,
}

impl<V, W: View> std::fmt::Debug for Popover<V, W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Popover").finish_non_exhaustive()
    }
}

/// What a [`Popover`] keeps between builds.
pub struct PopoverState<V: View, W: View> {
    inner: PresentState<V::State, Mark<Modified<ZStack<W>>>>,
}

impl<V: View, W: View> std::fmt::Debug for PopoverState<V, W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PopoverState").finish_non_exhaustive()
    }
}

impl<V: View, W: View> Popover<V, W> {
    /// The panel is a raised surface in the platform's menu colours.
    pub(super) fn new(view: V, show: State<bool>, content: impl FnOnce() -> W) -> Self {
        let look = look();
        let panel = show.get().then(|| {
            let shadow = Shadow::new(Color::rgba(0, 0, 0, 38));
            let (surface, edge, width, radius, shadow) = match look {
                Look::Material => (
                    menu::material::container(),
                    menu::material::EDGE,
                    1.0,
                    12.0,
                    shadow.offset(0.0, 2.0).blur(6.0),
                ),
                Look::Cupertino => (
                    menu::cupertino::menu(),
                    menu::cupertino::EDGE,
                    0.5,
                    13.0,
                    shadow.offset(0.0, 6.0).blur(16.0),
                ),
            };
            zstack(content())
                .background(surface)
                .border(width, edge)
                .shadow(shadow)
                .corner_radius(radius)
        });
        Popover {
            inner: popup(view, panel, show, look),
        }
    }
}

impl<V: View, W: View> View for Popover<V, W> {
    type State = PopoverState<V, W>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (node, inner) = self.inner.build(cx);
        (node, PopoverState { inner })
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.inner.rebuild(&prev.inner, &mut state.inner, cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.inner.teardown(state.inner, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        <Present<Mark<V>, Mark<Modified<ZStack<W>>>> as View>::node(&state.inner)
    }
}

/// Opaque to taps outside it (which close it), closed by back; it grows in
/// from a little smaller and fades in.
fn popup_style(look: Look) -> LayerStyle {
    let (hidden, enter, exit) = match look {
        Look::Material => (
            Appearance {
                scale: 0.85,
                opacity: 0.0,
                ..Appearance::SHOWN
            },
            Timing::new(0.15, Curve::EMPHASIZED_DECELERATE),
            Timing::new(0.1, Curve::EMPHASIZED_ACCELERATE),
        ),
        Look::Cupertino => (
            Appearance {
                scale: 0.6,
                opacity: 0.0,
                ..Appearance::SHOWN
            },
            Timing::new(0.3, Curve::IOS_EASE_OUT),
            Timing::new(0.2, Curve::IOS_EASE_OUT),
        ),
    };
    LayerStyle {
        alignment: Alignment::TOP_START,
        modal: true,
        scrim: None,
        dismiss_on_scrim_tap: true,
        dismiss_on_back: true,
        ignores_safe_area: true,
        hidden,
        enter,
        exit,
    }
}

enum Slot {
    Anchor(Rc<PopupCtl>),
    List(Rc<PopupCtl>),
}

/// A view whose node is written to its popup's control: the button's, or
/// the list's (which also makes the app place it).
pub(crate) struct Mark<V> {
    view: V,
    slot: Slot,
}

impl<V> Mark<V> {
    fn note(&self, node: NodeId, cx: &mut Cx) {
        match &self.slot {
            Slot::Anchor(ctl) => ctl.anchor.set(Some(node)),
            Slot::List(ctl) => {
                if ctl.list.replace(Some(node)).is_none() {
                    cx.popups.push(Rc::downgrade(ctl));
                }
            }
        }
    }
}

impl<V: View> View for Mark<V> {
    type State = V::State;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (node, state) = self.view.build(cx);
        self.note(node, cx);
        (node, state)
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, state, cx);
        self.note(V::node(state), cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        if let Slot::List(ctl) = &self.slot {
            ctl.list.set(None);
        }
        self.view.teardown(state, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        V::node(state)
    }
}
