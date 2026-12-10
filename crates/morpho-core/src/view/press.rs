//! How a pressed control reacts (docs/polish.md §5, "Press feedback"):
//! Material's ripple, bounded or round an icon; a colour that shows while
//! pressed (iOS rows); dimming (iOS buttons); a spring scale (iOS 26's
//! interactive controls); and Material 3 Expressive's pressed shape.

use crate::Color;

/// What a press does, on the pressed view or on the part of it marked
/// with [`ViewExt::press_target`](super::ViewExt::press_target) (a tab's
/// icon pill). Combine with [`PressEffect::and`]:
///
/// ```ignore
/// card().clickable(open).press_effect(PressEffect::scale(0.97).and(PressEffect::ripple()))
/// ```
///
/// Without one, a control reacts the platform's way: Material's ripple on
/// Android, dimming on iOS. Every effect fades in at once and out after
/// release; scales and shapes move on a spring, so they bounce back.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PressEffect {
    pub(crate) ripple: Option<RippleKind>,
    pub(crate) ripple_color: Option<Color>,
    pub(crate) scale: Option<f32>,
    pub(crate) dim: Option<f32>,
    pub(crate) highlight: Option<Color>,
    pub(crate) corner: Option<f32>,
    pub(crate) lift: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RippleKind {
    /// From the finger, clipped to the view's shape.
    Bounded,
    /// From the centre, round, not clipped: icon buttons.
    Unbounded,
}

impl PressEffect {
    /// Nothing visible (the tap still works).
    pub fn none() -> Self {
        Self::default()
    }

    /// Material's ripple: it spreads from the finger and is clipped to the
    /// view's corners.
    pub fn ripple() -> Self {
        PressEffect {
            ripple: Some(RippleKind::Bounded),
            ..Self::default()
        }
    }

    /// A round ripple from the view's centre that may spill past it, for
    /// icon buttons.
    pub fn unbounded_ripple() -> Self {
        PressEffect {
            ripple: Some(RippleKind::Unbounded),
            ..Self::default()
        }
    }

    /// The ripple's colour (drawn at Material's 10 % pressed opacity).
    pub fn ripple_color(mut self, color: Color) -> Self {
        self.ripple_color = Some(color);
        self
    }

    /// Shrinks (below 1) or grows the view while pressed, and springs back
    /// on release.
    pub fn scale(scale: f32) -> Self {
        PressEffect {
            scale: Some(scale.max(0.0)),
            ..Self::default()
        }
    }

    /// Fades the view by `amount` (0 to 1) while pressed: iOS's
    /// highlighted buttons (0.65).
    pub fn dim(amount: f32) -> Self {
        PressEffect {
            dim: Some(amount.clamp(0.0, 1.0)),
            ..Self::default()
        }
    }

    /// Fills the view with `color` while pressed, behind its content: an
    /// iOS row's grey highlight, or a colour change.
    pub fn highlight(color: Color) -> Self {
        PressEffect {
            highlight: Some(color),
            ..Self::default()
        }
    }

    /// Moves the view's corner radius to `radius` while pressed: Material 3
    /// Expressive's pressed shape (a pill squares off a little).
    pub fn morph(radius: f32) -> Self {
        PressEffect {
            corner: Some(radius.max(0.0)),
            ..Self::default()
        }
    }

    /// Raises the view by `dp` of elevation while pressed: its shadow grows
    /// as if it came up to meet the finger, and settles back on release.
    pub fn lift(dp: f32) -> Self {
        PressEffect {
            lift: Some(dp.max(0.0)),
            ..Self::default()
        }
    }

    /// Both effects; where both set the same thing, `other` wins.
    pub fn and(self, other: PressEffect) -> Self {
        PressEffect {
            ripple: other.ripple.or(self.ripple),
            ripple_color: other.ripple_color.or(self.ripple_color),
            scale: other.scale.or(self.scale),
            dim: other.dim.or(self.dim),
            highlight: other.highlight.or(self.highlight),
            corner: other.corner.or(self.corner),
            lift: other.lift.or(self.lift),
        }
    }

    /// The platform's reaction when a view sets none: Material's ripple,
    /// or iOS's dimming.
    pub(crate) fn platform(look: crate::env::Look) -> Self {
        match look {
            crate::env::Look::Material => Self::ripple(),
            crate::env::Look::Cupertino => Self::dim(0.65),
        }
    }
}

#[cfg(test)]
#[path = "../app/press_tests.rs"]
mod tests;
