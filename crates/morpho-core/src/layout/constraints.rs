use crate::Size;

/// Size limits a parent passes to a child. `max_*` may be `f32::INFINITY`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constraints {
    /// The smallest width allowed.
    pub min_w: f32,
    /// The largest width allowed (may be infinite).
    pub max_w: f32,
    /// The smallest height allowed.
    pub min_h: f32,
    /// The largest height allowed (may be infinite).
    pub max_h: f32,
}

impl Constraints {
    /// Constraints from their four bounds.
    pub const fn new(min_w: f32, max_w: f32, min_h: f32, max_h: f32) -> Self {
        Self {
            min_w,
            max_w,
            min_h,
            max_h,
        }
    }

    /// Exactly `size` on both axes.
    pub const fn tight(size: Size) -> Self {
        Self::new(size.width, size.width, size.height, size.height)
    }

    /// Anything from zero up to `size`.
    pub const fn loose(size: Size) -> Self {
        Self::new(0.0, size.width, 0.0, size.height)
    }

    /// No limits at all.
    pub const fn unbounded() -> Self {
        Self::new(0.0, f32::INFINITY, 0.0, f32::INFINITY)
    }

    /// Whether the largest width is finite.
    pub fn has_bounded_width(&self) -> bool {
        self.max_w.is_finite()
    }

    /// Whether the largest height is finite.
    pub fn has_bounded_height(&self) -> bool {
        self.max_h.is_finite()
    }

    /// True when both axes are fixed. A node measured like this cannot change
    /// its own size, so it is a relayout boundary.
    pub fn is_tight(&self) -> bool {
        self.min_w == self.max_w && self.min_h == self.max_h
    }

    /// The closest size that satisfies these constraints.
    pub fn constrain(&self, size: Size) -> Size {
        Size::new(
            size.width.clamp(self.min_w, self.max_w),
            size.height.clamp(self.min_h, self.max_h),
        )
    }

    /// Same maximums, minimums reset to zero.
    pub fn loosen(&self) -> Self {
        Self::new(0.0, self.max_w, 0.0, self.max_h)
    }

    /// Shrinks the limits by `dw` / `dh` (padding). Infinite maximums stay infinite.
    pub fn deflate(&self, dw: f32, dh: f32) -> Self {
        Self::new(
            (self.min_w - dw).max(0.0),
            (self.max_w - dw).max(0.0),
            (self.min_h - dh).max(0.0),
            (self.max_h - dh).max(0.0),
        )
    }
}
