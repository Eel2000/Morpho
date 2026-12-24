/// A size in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Size {
    /// The width.
    pub width: f32,
    /// The height.
    pub height: f32,
}

impl Size {
    /// A size `width` by `height`.
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// A rectangle in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    /// The left edge.
    pub x: f32,
    /// The top edge.
    pub y: f32,
    /// The width.
    pub width: f32,
    /// The height.
    pub height: f32,
}

impl Rect {
    /// The rectangle with its edges moved to the nearest device pixel, for
    /// `scale` device pixels per logical pixel.
    pub fn snapped(&self, scale: f32) -> Rect {
        let snap = |v: f32| (v * scale).round() / scale;
        let (x0, y0) = (snap(self.x), snap(self.y));
        let (x1, y1) = (snap(self.x + self.width), snap(self.y + self.height));
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// A rectangle from its top-left corner and size.
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// True if the point lies inside (edges included on the top-left only).
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }

    /// True if the two rectangles share some area.
    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }

    /// The area both rectangles cover (zero-sized if none).
    pub fn intersection(&self, other: &Rect) -> Rect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
    }

    /// Shrinks the rectangle by `d` on every side.
    pub fn inset(&self, d: f32) -> Rect {
        Rect::new(
            self.x + d,
            self.y + d,
            (self.width - 2.0 * d).max(0.0),
            (self.height - 2.0 * d).max(0.0),
        )
    }
}

/// A non-premultiplied sRGB colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    /// Red, 0 to 255.
    pub r: u8,
    /// Green, 0 to 255.
    pub g: u8,
    /// Blue, 0 to 255.
    pub b: u8,
    /// Alpha (opacity), 0 transparent to 255 opaque.
    pub a: u8,
}

impl Color {
    /// The same colour with alpha `a` (0 transparent to 255 opaque).
    pub const fn with_alpha(self, a: u8) -> Color {
        Color::rgba(self.r, self.g, self.b, a)
    }

    /// An opaque colour.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// A colour with alpha.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// White.
    pub const WHITE: Color = Color::rgb(255, 255, 255);
    /// Morpho's orange.
    pub const ORANGE: Color = Color::rgb(0xF7, 0x6B, 0x1C);
    /// Morpho's violet.
    pub const VIOLET: Color = Color::rgb(0x7B, 0x3F, 0xF2);
    /// Black.
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    /// Fully transparent.
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);
    /// The theme's text colour: text in this colour (the default) is drawn
    /// in `colors().on_surface` of the app's theme, light or dark.
    pub const TEXT: Color = Color::rgb(0x1C, 0x1B, 0x1F);
    /// Default accent for buttons (Material 3 baseline primary).
    pub const PRIMARY: Color = Color::rgb(0x67, 0x50, 0xA4);
}
