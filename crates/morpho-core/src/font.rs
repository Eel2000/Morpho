//! Fonts (docs/polish.md §3): the platforms' text styles, weights, the
//! system font size, and font files bundled with the app.
//!
//! ```ignore
//! app(root)
//!     .font(FontFamily::new("Inter").regular(include_bytes!("../assets/fonts/Inter-Regular.ttf"))
//!                                   .bold(include_bytes!("../assets/fonts/Inter-Bold.ttf")))
//!     .theme(Theme::platform().font_family("Inter"))
//!
//! text("Settings").font(Font::Title)
//! text("12 new").font_weight(FontWeight::MEDIUM).italic()
//! ```
//!
//! `morpho-draw` keeps the families (names and bytes), which the renderer
//! loads; this module adds what depends on the platform: its text styles and
//! the size the user asked for.

use std::cell::Cell;

use crate::env::{look, Look};
use crate::runtime::State;

pub use morpho_draw::font::{
    default_family, families, family_id, family_name, fonts_generation, register_family, FontFace,
    FontFamily, FontFamilyId, FontWeight,
};

/// A text style of the platform's type scale. Each maps to the closest
/// style of each platform: Material 3's type scale on Android, iOS's text
/// styles (Dynamic Type) on iOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Font {
    /// Material headline large, 32; iOS large title, 34.
    LargeTitle,
    /// Material headline medium, 28; iOS title 1, 28.
    Title,
    /// Material headline small, 24; iOS title 2, 22.
    Title2,
    /// Material title large, 22; iOS title 3, 20.
    Title3,
    /// Material title medium, 16 medium; iOS headline, 17 semibold.
    Headline,
    /// Material body large, 16; iOS body, 17.
    Body,
    /// Material body medium, 14; iOS callout, 16.
    Callout,
    /// Material title small, 14 medium; iOS subheadline, 15.
    Subheadline,
    /// Material body small, 12; iOS footnote, 13.
    Footnote,
    /// Material label medium, 12 medium; iOS caption 1, 12.
    Caption,
    /// Material label small, 11 medium; iOS caption 2, 11.
    Caption2,
}

impl Font {
    /// Size (before the system's font size) and weight in `look`.
    pub fn metrics(self, look: Look) -> (f32, FontWeight) {
        use FontWeight as W;
        let (m, i) = match self {
            Font::LargeTitle => ((32.0, W::REGULAR), (34.0, W::REGULAR)),
            Font::Title => ((28.0, W::REGULAR), (28.0, W::REGULAR)),
            Font::Title2 => ((24.0, W::REGULAR), (22.0, W::REGULAR)),
            Font::Title3 => ((22.0, W::REGULAR), (20.0, W::REGULAR)),
            Font::Headline => ((16.0, W::MEDIUM), (17.0, W::SEMIBOLD)),
            Font::Body => ((16.0, W::REGULAR), (17.0, W::REGULAR)),
            Font::Callout => ((14.0, W::REGULAR), (16.0, W::REGULAR)),
            Font::Subheadline => ((14.0, W::MEDIUM), (15.0, W::REGULAR)),
            Font::Footnote => ((12.0, W::REGULAR), (13.0, W::REGULAR)),
            Font::Caption => ((12.0, W::MEDIUM), (12.0, W::REGULAR)),
            Font::Caption2 => ((11.0, W::MEDIUM), (11.0, W::REGULAR)),
        };
        match look {
            Look::Material => m,
            Look::Cupertino => i,
        }
    }

    /// Size and weight here: in the current look, scaled by the system's
    /// font size.
    pub fn resolve(self) -> (f32, FontWeight) {
        let (size, weight) = self.metrics(look());
        (size * font_scale(), weight)
    }
}

#[allow(clippy::missing_const_for_thread_local)]
mod tls {
    use super::{Cell, State};
    thread_local! {
        pub(super) static SCALE: Cell<Option<State<f32>>> = const { Cell::new(None) };
    }
}

fn scale_state() -> State<f32> {
    tls::SCALE.with(|slot| {
        slot.get().unwrap_or_else(|| {
            let state = State::new_unowned(1.0);
            slot.set(Some(state));
            state
        })
    })
}

/// How much larger the user wants text (Android's font scale, iOS's
/// Dynamic Type), capped at 2: `Font` styles are scaled by it. Reading it
/// in a body makes it run again when it changes.
pub fn font_scale() -> f32 {
    scale_state().get()
}

pub(crate) fn set_font_scale(scale: f32) {
    let scale = if scale.is_finite() {
        scale.clamp(0.5, 2.0)
    } else {
        1.0
    };
    let state = scale_state();
    if state.with(|s| *s != scale) {
        state.set(scale);
        crate::runtime::invalidate_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::set_look;

    #[test]
    fn styles_map_to_each_platform_and_follow_the_system_size() {
        set_look(Look::Material);
        assert_eq!(Font::Body.resolve(), (16.0, FontWeight::REGULAR));
        set_look(Look::Cupertino);
        assert_eq!(Font::Headline.resolve(), (17.0, FontWeight::SEMIBOLD));
        set_font_scale(1.5);
        assert_eq!(Font::Body.resolve().0, 25.5);
        set_font_scale(9.0);
        assert_eq!(font_scale(), 2.0, "capped");
    }
}
