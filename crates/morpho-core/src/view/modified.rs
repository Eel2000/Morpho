//! Modifiers on views: `.padding(16).background(Color::WHITE).corner_radius(12)`.

use super::{Clickable, Cx, View};
use crate::layout::{Alignment, Insets, Modifier};
use crate::tree::NodeId;
use crate::Color;

/// A view with modifiers, in DSL order (each wraps everything before it).
pub struct Modified<V> {
    view: V,
    modifiers: Vec<Modifier>,
}

pub struct ModifiedState<S> {
    inner: S,
    node: NodeId,
    /// Modifiers the view itself put on its node (a button's padding), kept
    /// in front of ours.
    base: Vec<Modifier>,
}

impl<V: View> View for Modified<V> {
    type State = ModifiedState<V::State>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (node, inner) = self.view.build(cx);
        let base = cx.tree.modifiers(node).to_vec();
        cx.tree
            .set_modifiers(node, [&base[..], &self.modifiers].concat());
        (node, ModifiedState { inner, node, base })
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, &mut state.inner, cx);
        let node = V::node(&state.inner);
        let current = cx.tree.modifiers(node);
        if node != state.node {
            // The view replaced its node (a branch changed): start again on the new one.
            state.node = node;
            state.base = current.to_vec();
        } else if !current.starts_with(&[&state.base[..], &prev.modifiers].concat()) {
            // The view set new modifiers of its own (a button's colour).
            // Anything after ours belongs to views around this one (an outer
            // `.clickable(..).padding(..)`), which put theirs back.
            state.base = current.to_vec();
        } else if self.modifiers == prev.modifiers {
            return;
        }
        cx.tree
            .set_modifiers(node, [&state.base[..], &self.modifiers].concat());
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.view.teardown(state.inner, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        state.node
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
    fn width(width: f32) => Modifier::width(width);
    fn height(height: f32) => Modifier::height(height);
    fn fill_max_width() => Modifier::fill_max_width();
    fn fill_max_height() => Modifier::fill_max_height();
    fn fill_max_size() => Modifier::fill_max_size();
    /// Moves the content without changing its size.
    fn offset(x: f32, y: f32) => Modifier::Offset { x, y };
    /// Share of the leftover space in a stack.
    fn weight(weight: f32) => Modifier::Weight(weight);
    /// Position inside the parent stack.
    fn align(alignment: Alignment) => Modifier::Align(alignment);
    fn background(color: Color) => Modifier::Background(color);
    fn border(width: f32, color: Color) => Modifier::Border { width, color };
    fn corner_radius(radius: f32) => Modifier::CornerRadius(radius);
    /// On the root view: draw under the status bar, navigation bar and
    /// cutouts. Read [`crate::env::safe_area`] to keep content clear of them.
    fn ignores_safe_area() => Modifier::IgnoresSafeArea;
}
