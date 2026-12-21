//! Modifiers on views: `.padding(16).background(Color::WHITE).corner_radius(12)`.

use super::navigation::{BarAction, BarEdit, BarPref};
use super::{
    AnyView, Button, Clickable, Cx, Dialog, Present, Provide, ScrollEffect, ScrollPhase,
    SheetFrame, View, VisualEffect,
};
use crate::layout::{Alignment, Insets, Modifier};
use crate::runtime::State;
use crate::tree::{NodeId, SegmentId};
use crate::Color;

/// A view with modifiers, in DSL order (each wraps everything before it).
#[derive(Debug)]
pub struct Modified<V> {
    view: V,
    modifiers: Vec<Modifier>,
}

#[derive(Debug)]
pub struct ModifiedState<S> {
    inner: S,
    segment: SegmentId,
}

impl<V: View> View for Modified<V> {
    type State = ModifiedState<V::State>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (node, inner) = self.view.build(cx);
        let segment = cx.tree.add_segment(node, &self.modifiers);
        (node, ModifiedState { inner, segment })
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, &mut state.inner, cx);
        if self.modifiers != prev.modifiers {
            let node = V::node(&state.inner);
            cx.tree.set_segment(node, state.segment, &self.modifiers);
        }
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.view.teardown(state.inner, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        V::node(&state.inner)
    }

    fn view_transition(&self) -> Option<crate::animation::Transition> {
        self.view.view_transition()
    }
}

macro_rules! modifier_methods {
    ($($(#[$doc:meta])* fn $name:ident($($arg:ident: $ty:ty),*) => $make:expr;)*) => {
        /// Modifier methods for every view. Each returns a [`Modified`] view;
        /// chaining keeps adding to the same list.
        pub trait ViewExt: View + Sized {
            /// Adds any layout or drawing modifier.
            fn modifier(self, modifier: Modifier) -> Modified<Self> {
                Modified { view: self, modifiers: vec![modifier] }
            }
            /// Runs `on_tap` when the view is tapped, with the Material
            /// press ripple over it. See [`Clickable`].
            fn clickable(self, on_tap: impl FnMut() + 'static) -> Clickable<Self> {
                Clickable::new(self, on_tap)
            }
            /// How the view comes in and goes out when the optional view
            /// around it (`cond.then(|| ..)`) changes:
            /// `.transition(Transition::fade().and(Transition::slide(Edge::Bottom)))`.
            /// See [`super::Transitioned`].
            fn transition(self, transition: crate::animation::Transition) -> super::Transitioned<Self> {
                super::Transitioned::new(self, transition)
            }
            /// Erases the view's type, so different views can come out of
            /// one expression (`match` arms). See [`AnyView`].
            fn any(self) -> AnyView {
                AnyView::new(self)
            }
            /// Shows `content()` in a sheet that slides up from the bottom
            /// while `show` is true: a Material modal bottom sheet with a
            /// drag handle, or an iOS sheet. A tap above it or back sets
            /// `show` to false.
            fn sheet<W: View>(
                self,
                show: State<bool>,
                content: impl FnOnce() -> W,
            ) -> Present<Self, SheetFrame<W>> {
                super::dialog::sheet(self, show, content)
            }
            /// A sheet while `item` is `Some`, built from the item: "edit
            /// this row". Closing it sets `item` to `None`. Like
            /// [`ViewExt::sheet`] otherwise.
            fn sheet_item<T: Clone + 'static, W: View>(
                self,
                item: State<Option<T>>,
                content: impl FnOnce(T) -> W,
            ) -> Present<Self, SheetFrame<W>> {
                super::dialog::sheet_item(self, item, content)
            }
            /// `content` over the whole window while `show` is true. It
            /// slides up, with no scrim; back sets `show` to false.
            fn full_screen_cover<W: View>(
                self,
                show: State<bool>,
                content: impl FnOnce() -> W,
            ) -> Present<Self, impl View> {
                super::dialog::full_screen_cover(self, show, content)
            }
            /// An alert while `show` is true: a Material dialog or an iOS
            /// alert with `title` and the buttons, drawn the platform's way
            /// (a [`crate::view::Role::Destructive`] one in red; `Cancel`
            /// left of the others on Material, at the bottom or on the left
            /// on iOS). Any button closes it; back runs
            /// the `Cancel` one. Add text with `.message(..)`.
            fn alert(
                self,
                show: State<bool>,
                title: impl Into<String>,
                actions: impl IntoIterator<Item = Button>,
            ) -> Present<Self, Dialog> {
                super::dialog::dialog(self, show, title.into(), actions, false)
            }
            /// A choice of actions while `show` is true: a Material bottom
            /// sheet of actions or an iOS action sheet. A tap outside or
            /// back closes it, running the `Cancel` button if there is one.
            fn confirmation_dialog(
                self,
                show: State<bool>,
                title: impl Into<String>,
                actions: impl IntoIterator<Item = Button>,
            ) -> Present<Self, Dialog> {
                super::dialog::dialog(self, show, title.into(), actions, true)
            }
            /// A small panel next to this view while `show` is true: below
            /// it, or above when there is no room, inside the window. A tap
            /// outside it or back sets `show` to false. For a few controls
            /// about this view (a calendar under a date); a list of actions
            /// is a [`crate::view::menu`].
            fn popover<W: View>(
                self,
                show: State<bool>,
                content: impl FnOnce() -> W,
            ) -> super::Popover<Self, W> {
                super::Popover::new(self, show, content)
            }
            /// Gives the view every touch that starts on it, from the finger
            /// going down until it lifts: a dial, a joystick, a signature.
            /// While it has the finger nothing scrolls, and views inside it
            /// get no taps. See [`super::TouchEvent`].
            fn on_touch(
                self,
                on_touch: impl FnMut(super::TouchEvent) + 'static,
            ) -> super::OnTouch<Self> {
                super::OnTouch::new(self, on_touch)
            }
            /// The title of this screen's bar, in a `navigation_stack`.
            fn navigation_title(self, title: impl Into<String>) -> BarPref<Self> {
                BarPref::new(self, BarEdit::Title(title.into()))
            }
            /// Actions at the end of this screen's bar, in a
            /// `navigation_stack`: drawn as text buttons in the platform's
            /// tint (a [`crate::view::Role::Destructive`] one in red).
            fn toolbar(self, items: impl IntoIterator<Item = Button>) -> BarPref<Self> {
                let actions = items.into_iter().map(BarAction::from_button).collect();
                BarPref::new(self, BarEdit::Toolbar(actions))
            }
            /// Hides this screen's bar, in a `navigation_stack`.
            fn navigation_bar_hidden(self, hidden: bool) -> BarPref<Self> {
                BarPref::new(self, BarEdit::Hidden(hidden))
            }
            /// Shows `content` on a layer above the whole app while it is
            /// `Some`, styled and moved by `style`. `on_dismiss` runs when
            /// the user dismisses it (a tap on the scrim, back), if the
            /// style allows that; it should make `content` `None`. See
            /// [`Present`].
            ///
            /// The building block of sheets, dialogs and navigation; apps
            /// normally use those.
            fn present<W: View>(
                self,
                content: Option<W>,
                style: crate::layer::LayerStyle,
                on_dismiss: impl Fn() + 'static,
            ) -> Present<Self, W> {
                Present::new(self, content, style, on_dismiss)
            }
            /// Makes `value` readable with [`crate::view::use_ctx`] in every
            /// component built inside this view, hiding a value of the same
            /// type provided further up (a fake database in a preview).
            fn provide<T: Clone + 'static>(self, value: T) -> Provide<Self> {
                Provide::new(self, value)
            }
            /// Gives this view and what is inside it another theme's
            /// colours (`colors()` there reads it): an accent for one
            /// screen, a dark card in a light app. The design (Material or
            /// Cupertino) stays the app's.
            fn theme(self, theme: crate::theme::Theme) -> Provide<Self> {
                Provide::new(self, theme)
            }
            /// Inside a scroll, draws the view according to where it sits
            /// in the visible area: `effect` gets a [`ScrollPhase`] and
            /// returns a [`VisualEffect`] (opacity, scale, rotation,
            /// offset). It runs as the view is painted, so scrolling never
            /// runs a body. Rows that fade as they leave:
            /// `.scroll_effect(|p| VisualEffect::IDENTITY.opacity(1.0 - p.progress().abs()))`.
            /// Drawing only: layout and taps keep the view's place.
            fn scroll_effect(
                self,
                effect: impl Fn(ScrollPhase) -> VisualEffect + 'static,
            ) -> ScrollEffect<Self> {
                ScrollEffect::new(self, effect)
            }
            /// Inside a scroll, moves the view at `speed` times the
            /// scroll's speed: 1 scrolls normally, 0.5 at half speed (a
            /// header image behind the content), 0 stays put. Drawing only.
            fn parallax(self, speed: f32) -> ScrollEffect<Self> {
                ScrollEffect::parallax(self, speed)
            }
            /// What screen readers call the view, read instead of the text
            /// inside it. Chain the other `accessibility_*` methods on the
            /// result. See [`crate::accessibility`].
            fn accessibility_label(self, label: impl Into<String>) -> super::Accessible<Self> {
                super::Accessible::new(self).accessibility_label(label)
            }
            /// What the view does, read after its label.
            fn accessibility_hint(self, hint: impl Into<String>) -> super::Accessible<Self> {
                super::Accessible::new(self).accessibility_hint(hint)
            }
            /// The view's value, read after its label.
            fn accessibility_value(self, value: impl Into<String>) -> super::Accessible<Self> {
                super::Accessible::new(self).accessibility_value(value)
            }
            /// What the view is: a heading, a button, a switch…
            fn accessibility_role(
                self,
                role: crate::accessibility::AccessibilityRole,
            ) -> super::Accessible<Self> {
                super::Accessible::new(self).accessibility_role(role)
            }
            /// Hides the view and what is inside it from screen readers
            /// (decoration).
            fn accessibility_hidden(self, hidden: bool) -> super::Accessible<Self> {
                super::Accessible::new(self).accessibility_hidden(hidden)
            }
            $(
                $(#[$doc])*
                fn $name(self, $($arg: $ty),*) -> Modified<Self> {
                    self.modifier($make)
                }
            )*
        }

        impl<V: View> ViewExt for V {}

        // Same names as inherent methods, which take precedence over the trait's,
        // so `.padding(..).background(..)` stays one flat `Modified`.
        impl<V: View> Modified<V> {
            /// Adds any layout or drawing modifier.
            pub fn modifier(mut self, modifier: Modifier) -> Self {
                self.modifiers.push(modifier);
                self
            }
            $(
                $(#[$doc])*
                pub fn $name(self, $($arg: $ty),*) -> Self {
                    self.modifier($make)
                }
            )*
        }
    };
}

modifier_methods! {
    /// The same space on every side.
    fn padding(all: f32) => Modifier::Padding(Insets::all(all));
    /// Different space per side.
    fn padding_insets(insets: Insets) => Modifier::Padding(insets);
    /// A fixed size (coerced into what the parent allows).
    fn size(width: f32, height: f32) => Modifier::size(width, height);
    /// A fixed width.
    fn width(width: f32) => Modifier::width(width);
    /// A fixed height.
    fn height(height: f32) => Modifier::height(height);
    /// All the width the parent allows.
    fn fill_max_width() => Modifier::fill_max_width();
    /// All the height the parent allows.
    fn fill_max_height() => Modifier::fill_max_height();
    /// All the space the parent allows.
    fn fill_max_size() => Modifier::fill_max_size();
    /// Moves the content without changing its size.
    fn offset(x: f32, y: f32) => Modifier::Offset { x, y };
    /// Share of the leftover space in a stack.
    fn weight(weight: f32) => Modifier::Weight(weight);
    /// Position inside the parent stack.
    fn align(alignment: Alignment) => Modifier::Align(alignment);
    /// Fills the box of everything written before it.
    fn background(color: Color) => Modifier::Background(color);
    /// Outlines the box of everything written before it, inside its edges.
    fn border(width: f32, color: Color) => Modifier::Border { width, color };
    /// Rounds the corners of the backgrounds, borders and shadows.
    fn corner_radius(radius: f32) => Modifier::CornerRadius(radius);
    /// On the root view: draw under the status bar, navigation bar and
    /// cutouts. Read [`crate::env::safe_area`] to keep content clear of them.
    fn ignores_safe_area() => Modifier::IgnoresSafeArea;
    /// Draws the view at this opacity (0 to 1), as one group. Drawing only:
    /// it keeps its place and still takes taps.
    fn opacity(opacity: f32) => Modifier::Opacity(opacity);
    /// Draws the view this many times larger around its centre. Drawing
    /// only: layout and taps keep its own size.
    fn scale(scale: f32) => Modifier::Scale(scale);
    /// Draws the view turned this many degrees clockwise around its
    /// centre. Drawing only.
    fn rotation(degrees: f32) => Modifier::Rotation(degrees);
    /// Marks where the press effect of the tappable view around this one
    /// draws: the icon's pill in a navigation bar tab, rather than the
    /// whole tab.
    fn press_target() => Modifier::PressTarget;
    /// Lifts the view off the screen: Material 3's shadows for an
    /// elevation in dp (levels 0, 1, 3, 6, 8 and 12) under the box of
    /// everything written before it, with its corner radius:
    /// `.background(..).corner_radius(12.0).elevation(3.0)`.
    fn elevation(dp: f32) => Modifier::Elevation(dp);
    /// Any shadow under the box of everything written before it:
    /// `.shadow(Shadow::soft())`, or
    /// `Shadow::new(color).offset(0.0, 4.0).blur(12.0)`.
    fn shadow(shadow: crate::view::Shadow) => Modifier::Shadow(shadow);
}
