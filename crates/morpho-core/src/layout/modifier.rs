use super::Constraints;
use crate::Color;

/// Per-side spacing.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Insets {
    /// Space on the left.
    pub left: f32,
    /// Space above.
    pub top: f32,
    /// Space on the right.
    pub right: f32,
    /// Space below.
    pub bottom: f32,
}

impl Insets {
    /// The same space on every side.
    pub const fn all(v: f32) -> Self {
        Self::new(v, v, v, v)
    }

    /// `horizontal` on the left and right, `vertical` above and below.
    pub const fn symmetric(horizontal: f32, vertical: f32) -> Self {
        Self::new(horizontal, vertical, horizontal, vertical)
    }

    /// Each side's space.
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Left plus right.
    pub fn horizontal(&self) -> f32 {
        self.left + self.right
    }

    /// Top plus bottom.
    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
}

/// Position along one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    /// At the start: the left, or the top.
    #[default]
    Start,
    /// Centred.
    Center,
    /// At the end: the right, or the bottom.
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
    /// Horizontal position.
    pub x: Align,
    /// Vertical position.
    pub y: Align,
}

impl Alignment {
    /// Top left (top right in right-to-left layouts, later).
    pub const TOP_START: Self = Self::new(Align::Start, Align::Start);
    /// Top, centred horizontally.
    pub const TOP_CENTER: Self = Self::new(Align::Center, Align::Start);
    /// Centred on both axes.
    pub const CENTER: Self = Self::new(Align::Center, Align::Center);
    /// Bottom, centred horizontally.
    pub const BOTTOM_CENTER: Self = Self::new(Align::Center, Align::End);
    /// Bottom right.
    pub const BOTTOM_END: Self = Self::new(Align::End, Align::End);

    /// An alignment from its horizontal and vertical positions.
    pub const fn new(x: Align, y: Align) -> Self {
        Self { x, y }
    }
}

/// How stack children share the main axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Arrangement {
    /// Packed at the start.
    #[default]
    Start,
    /// Packed in the centre.
    Center,
    /// Packed at the end.
    End,
    /// Spread out: the first child at the start, the last at the end, equal gaps between.
    SpaceBetween,
    /// Spread out with equal space around each child (half a gap at each end).
    SpaceAround,
    /// Spread out with equal gaps between children and at both ends.
    SpaceEvenly,
}

/// A layout step wrapped around a control. The list is stored in DSL order:
/// each modifier wraps everything written before it, so the *last* one is the
/// outermost layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modifier {
    /// Space around the content, inside its box.
    Padding(Insets),
    /// Coerces the incoming constraints (`None` keeps the incoming value).
    SizeIn {
        /// The smallest width, or the incoming one.
        min_w: Option<f32>,
        /// The largest width, or the incoming one.
        max_w: Option<f32>,
        /// The smallest height, or the incoming one.
        min_h: Option<f32>,
        /// The largest height, or the incoming one.
        max_h: Option<f32>,
    },
    /// Fills the given fraction of the available space on an axis.
    FillMax {
        /// The fraction of the available width to fill (0 to 1), if any.
        width: Option<f32>,
        /// The fraction of the available height to fill (0 to 1), if any.
        height: Option<f32>,
    },
    /// Shifts the content without changing the size.
    Offset {
        /// How far right, in logical pixels.
        x: f32,
        /// How far down, in logical pixels.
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
        /// The line's width.
        width: f32,
        /// Its colour.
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
    /// The same padding on every side.
    pub fn padding(v: f32) -> Self {
        Self::Padding(Insets::all(v))
    }

    /// Exactly `w` by `h` logical pixels.
    pub fn size(w: f32, h: f32) -> Self {
        Self::SizeIn {
            min_w: Some(w),
            max_w: Some(w),
            min_h: Some(h),
            max_h: Some(h),
        }
    }

    /// Exactly `w` logical pixels wide.
    pub fn width(w: f32) -> Self {
        Self::SizeIn {
            min_w: Some(w),
            max_w: Some(w),
            min_h: None,
            max_h: None,
        }
    }

    /// Exactly `h` logical pixels tall.
    pub fn height(h: f32) -> Self {
        Self::SizeIn {
            min_w: None,
            max_w: None,
            min_h: Some(h),
            max_h: Some(h),
        }
    }

    /// All the available width.
    pub fn fill_max_width() -> Self {
        Self::FillMax {
            width: Some(1.0),
            height: None,
        }
    }

    /// All the available height.
    pub fn fill_max_height() -> Self {
        Self::FillMax {
            width: None,
            height: Some(1.0),
        }
    }

    /// All the available space.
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
