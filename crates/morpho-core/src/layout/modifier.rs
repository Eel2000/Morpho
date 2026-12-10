use super::Constraints;
use crate::Color;

/// Per-side spacing.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Insets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Insets {
    pub const fn all(v: f32) -> Self {
        Self::new(v, v, v, v)
    }

    pub const fn symmetric(horizontal: f32, vertical: f32) -> Self {
        Self::new(horizontal, vertical, horizontal, vertical)
    }

    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn horizontal(&self) -> f32 {
        self.left + self.right
    }

    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
}

/// Position along one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

impl Align {
    /// Offset of an item of size `item` inside `space`.
    pub fn offset(self, space: f32, item: f32) -> f32 {
        match self {
            Align::Start => 0.0,
            Align::Center => (space - item) / 2.0,
            Align::End => space - item,
        }
    }
}

/// Position on both axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Alignment {
    pub x: Align,
    pub y: Align,
}

impl Alignment {
    pub const TOP_START: Self = Self::new(Align::Start, Align::Start);
    pub const TOP_CENTER: Self = Self::new(Align::Center, Align::Start);
    pub const CENTER: Self = Self::new(Align::Center, Align::Center);
    pub const BOTTOM_CENTER: Self = Self::new(Align::Center, Align::End);
    pub const BOTTOM_END: Self = Self::new(Align::End, Align::End);

    pub const fn new(x: Align, y: Align) -> Self {
        Self { x, y }
    }
}

/// How stack children share the main axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Arrangement {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

/// A layout step wrapped around a control. The list is stored in DSL order:
/// each modifier wraps everything written before it, so the *last* one is the
/// outermost layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modifier {
    Padding(Insets),
    /// Coerces the incoming constraints (`None` keeps the incoming value).
    SizeIn {
        min_w: Option<f32>,
        max_w: Option<f32>,
        min_h: Option<f32>,
        max_h: Option<f32>,
    },
    /// Fills the given fraction of the available space on an axis.
    FillMax {
        width: Option<f32>,
        height: Option<f32>,
    },
    /// Shifts the content without changing the size.
    Offset {
        x: f32,
        y: f32,
    },
    /// Parent data: share of the leftover main-axis space in a stack.
    Weight(f32),
    /// Parent data: alignment inside a stack or `zstack`.
    Align(Alignment),
    /// Parent data: in a `zstack`, measure at the stack's final size.
    MatchParentSize,
    /// Fills the box of everything written before it. Does not change layout.
    Background(Color),
    /// Outlines the box of everything written before it, inside its edges.
    Border {
        width: f32,
        color: Color,
    },
    /// Corner radius for this node's backgrounds and borders.
    CornerRadius(f32),
    /// On the root view: lay out under the system bars and cutouts instead of
    /// inside the safe area. No effect elsewhere yet (docs/hosts.md §5).
    IgnoresSafeArea,
    /// Where a pressed `.clickable` view (or a button) draws its Material
    /// ripple: over the box of everything before it, clipped to the node's
    /// corner radius, in this colour at the pressed-state opacity. Does not
    /// change layout. Added by [`crate::view::Clickable`] and [`crate::view::Button`].
    Ripple(Color),
    /// How a press on the node with the `Ripple` before it shows (the
    /// platform's way when absent). Does not change layout.
    Press(crate::view::PressEffect),
    /// Material's shadows for this elevation (dp) under the box of
    /// everything before it. Does not change layout.
    Elevation(f32),
    /// A shadow under the box of everything before it. Does not change
    /// layout.
    Shadow(crate::view::Shadow),
    /// Where the press effect of the tappable view around this one draws
    /// (a tab's icon pill rather than the whole tab). Does not change
    /// layout.
    PressTarget,
    /// Draws the node and its subtree as one group at this opacity (0 to
    /// 1). Does not change layout or input.
    Opacity(f32),
    /// Draws the node and its subtree this many times larger around its
    /// centre. Does not change layout or input.
    Scale(f32),
    /// Draws the node and its subtree turned this many degrees clockwise
    /// around its centre. Does not change layout or input.
    Rotation(f32),
}

impl Modifier {
    pub fn padding(v: f32) -> Self {
        Self::Padding(Insets::all(v))
    }

    pub fn size(w: f32, h: f32) -> Self {
        Self::SizeIn {
            min_w: Some(w),
            max_w: Some(w),
            min_h: Some(h),
            max_h: Some(h),
        }
    }

    pub fn width(w: f32) -> Self {
        Self::SizeIn {
            min_w: Some(w),
            max_w: Some(w),
            min_h: None,
            max_h: None,
        }
    }

    pub fn height(h: f32) -> Self {
        Self::SizeIn {
            min_w: None,
            max_w: None,
            min_h: Some(h),
            max_h: Some(h),
        }
    }

    pub fn fill_max_width() -> Self {
        Self::FillMax {
            width: Some(1.0),
            height: None,
        }
    }

    pub fn fill_max_height() -> Self {
        Self::FillMax {
            width: None,
            height: Some(1.0),
        }
    }

    pub fn fill_max_size() -> Self {
        Self::FillMax {
            width: Some(1.0),
            height: Some(1.0),
        }
    }
}

/// Applies a `SizeIn` step to incoming constraints, like Compose's `sizeIn`:
/// requested values are coerced into what the parent allows.
pub(crate) fn size_in(
    c: Constraints,
    min_w: Option<f32>,
    max_w: Option<f32>,
    min_h: Option<f32>,
    max_h: Option<f32>,
) -> Constraints {
    let co = |v: Option<f32>, lo: f32, hi: f32, keep: f32| v.map_or(keep, |v| v.clamp(lo, hi));
    let min_w = co(min_w, c.min_w, c.max_w, c.min_w);
    let max_w = co(max_w, c.min_w, c.max_w, c.max_w).max(min_w);
    let min_h = co(min_h, c.min_h, c.max_h, c.min_h);
    let max_h = co(max_h, c.min_h, c.max_h, c.max_h).max(min_h);
    Constraints::new(min_w, max_w, min_h, max_h)
}
