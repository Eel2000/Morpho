//! Elevation and shadows (docs/polish.md §6, "Elevation and shadows"):
//! `.elevation(dp)` draws Material's two shadows for a level, `.shadow(..)`
//! any shadow.

use crate::Color;

/// A soft shadow under a view's box, like CSS `box-shadow`: moved by
/// `offset`, grown by `spread`, blurred over `blur` logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// The shadow's colour, its alpha included.
    pub color: Color,
    /// How far the shadow moves, right and down.
    pub offset: (f32, f32),
    /// How far its edge blurs.
    pub blur: f32,
    /// How much it grows on every side before blurring.
    pub spread: f32,
}

impl Shadow {
    /// A shadow in `color` straight under the view, unblurred: set the rest
    /// with the methods.
    pub fn new(color: Color) -> Self {
        Shadow {
            color,
            offset: (0.0, 0.0),
            blur: 0.0,
            spread: 0.0,
        }
    }

    /// Moves the shadow `x` right and `y` down.
    pub fn offset(mut self, x: f32, y: f32) -> Self {
        self.offset = (x, y);
        self
    }

    /// Blurs its edge over `blur` logical pixels.
    pub fn blur(mut self, blur: f32) -> Self {
        self.blur = blur.max(0.0);
        self
    }

    /// Grows it by `spread` on every side.
    pub fn spread(mut self, spread: f32) -> Self {
        self.spread = spread;
        self
    }

    /// The soft shadow iOS uses under floating controls (a glass button,
    /// a card): 12 % black, 2 down, 8 blurred.
    pub fn soft() -> Self {
        Shadow::new(Color::rgba(0, 0, 0, 31))
            .offset(0.0, 2.0)
            .blur(8.0)
    }

    /// Material 3's two shadows for an elevation in dp (0, 1, 3, 6, 8 and
    /// 12 are its levels; values between them blend): a tight key shadow
    /// and a wider ambient one, as Material Web draws them.
    pub fn material(elevation: f32) -> [Shadow; 2] {
        // (dp, key y, key blur, ambient y, ambient blur, ambient spread)
        const LEVELS: [(f32, f32, f32, f32, f32, f32); 6] = [
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            (1.0, 1.0, 2.0, 1.0, 3.0, 1.0),
            (3.0, 1.0, 2.0, 2.0, 6.0, 2.0),
            (6.0, 1.0, 3.0, 4.0, 8.0, 3.0),
            (8.0, 2.0, 3.0, 6.0, 10.0, 4.0),
            (12.0, 4.0, 4.0, 8.0, 12.0, 6.0),
        ];
        let e = elevation.clamp(0.0, 12.0);
        let i = LEVELS.iter().rposition(|l| l.0 <= e).unwrap_or(0).min(4);
        let (a, b) = (LEVELS[i], LEVELS[i + 1]);
        let t = ((e - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
        let mix = |x: f32, y: f32| x + (y - x) * t;
        // Below level 1 the shadows fade in rather than shrink to nothing.
        let fade = e.min(1.0);
        let alpha = |base: f32| (base * fade).round() as u8;
        [
            Shadow::new(Color::rgba(0, 0, 0, alpha(77.0)))
                .offset(0.0, mix(a.1, b.1))
                .blur(mix(a.2, b.2)),
            Shadow::new(Color::rgba(0, 0, 0, alpha(38.0)))
                .offset(0.0, mix(a.3, b.3))
                .blur(mix(a.4, b.4))
                .spread(mix(a.5, b.5)),
        ]
    }
}

#[cfg(test)]
#[path = "../app/shadow_tests.rs"]
mod tests;
