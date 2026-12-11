//! Themes and colour roles (docs/polish.md §2).
//!
//! Controls ask for a role (`colors().primary`, `colors().on_surface`), not
//! a colour: the same role is Material 3's baseline purple or the iOS system
//! blue, light or dark, from the app's accent or (Android 12+) from the
//! wallpaper.
//!
//! ```ignore
//! app(root).theme(Theme::platform().accent(Color::rgb(0x00, 0x6A, 0x60)).dynamic_color(true))
//!
//! #[component]
//! fn badge() -> impl View {
//!     let c = colors();
//!     text("New").color(c.on_primary).padding(4.0).background(c.primary)
//! }
//! ```
//!
//! **Reading** `colors()` or [`appearance()`] in a component body makes it
//! run again when the system switches between light and dark, or when the
//! wallpaper's colours change. Text without a colour of its own takes
//! `on_surface` when it is drawn, and the window `surface`.
//!
//! **Generated colours** (an accent, or the wallpaper's palettes) follow
//! Material 3's tonal-spot scheme: five tonal palettes, each role a tone of
//! one. Material computes tones in its HCT colour space; Morpho uses CIELAB
//! lightness and hue, which give the same tones and close hues. With no
//! accent, Material's baseline colours are used exactly.

use std::cell::{Cell, RefCell};

use crate::env::{look, Look};
use crate::runtime::State;
use crate::Color;

/// Light or dark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    /// Dark text on light backgrounds.
    #[default]
    Light,
    /// Light text on dark backgrounds.
    Dark,
}

/// How an app's controls look: the design, light or dark, and the colours.
/// Given to the app with `app(root).theme(..)`, or to part of it with
/// `.theme(..)` on a view (colours only).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Theme {
    look: Option<Look>,
    appearance: Option<Appearance>,
    accent: Option<Color>,
    dynamic_color: bool,
    font_family: Option<crate::font::FontFamilyId>,
}

impl Theme {
    /// The platform's own design (Material on Android, Cupertino on iOS),
    /// light or dark as the system is, its default colours.
    pub const fn platform() -> Self {
        Theme {
            look: None,
            appearance: None,
            accent: None,
            dynamic_color: false,
            font_family: None,
        }
    }

    /// Material 3 on every platform.
    pub const fn material() -> Self {
        Theme {
            look: Some(Look::Material),
            ..Theme::platform()
        }
    }

    /// Cupertino on every platform.
    pub const fn cupertino() -> Self {
        Theme {
            look: Some(Look::Cupertino),
            ..Theme::platform()
        }
    }

    /// The colour the scheme is made from: Material's palettes are
    /// generated from it; on iOS it replaces the system blue.
    pub const fn accent(mut self, accent: Color) -> Self {
        self.accent = Some(accent);
        self
    }

    /// Always light or always dark, whatever the system says.
    pub const fn appearance(mut self, appearance: Appearance) -> Self {
        self.appearance = Some(appearance);
        self
    }

    /// On Android 12 and later, Material colours from the wallpaper (the
    /// system's palettes) instead of the accent. No effect elsewhere.
    pub const fn dynamic_color(mut self, on: bool) -> Self {
        self.dynamic_color = on;
        self
    }

    /// The family every text uses unless it names one: a family bundled
    /// with `app(root).font(..)`.
    pub fn font_family(mut self, name: &str) -> Self {
        self.font_family = Some(crate::font::family_id(name));
        self
    }

    /// The design it asks for, if any.
    pub const fn look(&self) -> Option<Look> {
        self.look
    }
}

/// The colour roles controls and apps draw with. The names are Material 3's;
/// in the Cupertino look each holds the iOS system colour that plays that
/// part (`primary` is the tint, `on_surface` is `label`,
/// `on_surface_variant` is `secondaryLabel`, `surface_container_low` is
/// `secondarySystemBackground`…), plus three roles iOS needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorScheme {
    /// The brand colour: filled buttons, active states, links (iOS: the tint).
    pub primary: Color,
    /// Text and icons on `primary`.
    pub on_primary: Color,
    /// A softer fill in the brand colour: tonal buttons, selected chips.
    pub primary_container: Color,
    /// Text and icons on `primary_container`.
    pub on_primary_container: Color,
    /// A quieter accent beside `primary`.
    pub secondary: Color,
    /// Text and icons on `secondary`.
    pub on_secondary: Color,
    /// A softer fill of `secondary`: the navigation bar's selected pill.
    pub secondary_container: Color,
    /// Text and icons on `secondary_container`.
    pub on_secondary_container: Color,
    /// A contrasting accent, for balance.
    pub tertiary: Color,
    /// Text and icons on `tertiary`.
    pub on_tertiary: Color,
    /// A softer fill of `tertiary`.
    pub tertiary_container: Color,
    /// Text and icons on `tertiary_container`.
    pub on_tertiary_container: Color,
    /// Errors and destructive actions (iOS: `systemRed`).
    pub error: Color,
    /// Text and icons on `error`.
    pub on_error: Color,
    /// A softer fill for errors.
    pub error_container: Color,
    /// Text and icons on `error_container`.
    pub on_error_container: Color,
    /// The window and pages.
    pub surface: Color,
    /// Text and icons on `surface`.
    pub on_surface: Color,
    /// Secondary text and icons.
    pub on_surface_variant: Color,
    /// The lowest container: below cards, behind everything raised.
    pub surface_container_lowest: Color,
    /// A low container: cards on the page (iOS: `secondarySystemBackground`).
    pub surface_container_low: Color,
    /// The default container: menus, navigation bars.
    pub surface_container: Color,
    /// A high container: dialogs, sheets.
    pub surface_container_high: Color,
    /// The highest container: text field fills, switch tracks.
    pub surface_container_highest: Color,
    /// A dark surface on a light theme (and the reverse): snackbars, tooltips.
    pub inverse_surface: Color,
    /// Text and icons on `inverse_surface`.
    pub inverse_on_surface: Color,
    /// The brand colour on `inverse_surface`.
    pub inverse_primary: Color,
    /// Borders: outlined buttons and text fields.
    pub outline: Color,
    /// Quieter borders and dividers.
    pub outline_variant: Color,
    /// The shade behind a dialog or a sheet.
    pub scrim: Color,
    /// Hairlines between rows (`outline_variant` in Material; iOS's
    /// `separator`).
    pub separator: Color,
    /// Fills of small controls: a segmented control's track, a search
    /// field (iOS's `tertiarySystemFill`; Material's
    /// `surface_container_highest`).
    pub fill: Color,
    /// Behind inset grouped lists (iOS's `systemGroupedBackground`;
    /// Material's `surface_container_low`).
    pub grouped_background: Color,
}

const fn hex(v: u32) -> Color {
    Color::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

const fn hexa(v: u32, a: u8) -> Color {
    Color::rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, a)
}

impl ColorScheme {
    /// Material 3's baseline light scheme (seed `#6750A4`).
    pub const MATERIAL_LIGHT: ColorScheme = ColorScheme {
        primary: hex(0x6750A4),
        on_primary: hex(0xFFFFFF),
        primary_container: hex(0xEADDFF),
        on_primary_container: hex(0x21005D),
        secondary: hex(0x625B71),
        on_secondary: hex(0xFFFFFF),
        secondary_container: hex(0xE8DEF8),
        on_secondary_container: hex(0x1D192B),
        tertiary: hex(0x7D5260),
        on_tertiary: hex(0xFFFFFF),
        tertiary_container: hex(0xFFD8E4),
        on_tertiary_container: hex(0x31111D),
        error: hex(0xB3261E),
        on_error: hex(0xFFFFFF),
        error_container: hex(0xF9DEDC),
        on_error_container: hex(0x410E0B),
        surface: hex(0xFEF7FF),
        on_surface: hex(0x1D1B20),
        on_surface_variant: hex(0x49454F),
        surface_container_lowest: hex(0xFFFFFF),
        surface_container_low: hex(0xF7F2FA),
        surface_container: hex(0xF3EDF7),
        surface_container_high: hex(0xECE6F0),
        surface_container_highest: hex(0xE6E0E9),
        inverse_surface: hex(0x322F35),
        inverse_on_surface: hex(0xF5EFF7),
        inverse_primary: hex(0xD0BCFF),
        outline: hex(0x79747E),
        outline_variant: hex(0xCAC4D0),
        scrim: hex(0x000000),
        separator: hex(0xCAC4D0),
        fill: hex(0xE6E0E9),
        grouped_background: hex(0xF7F2FA),
    };

    /// Material 3's baseline dark scheme.
    pub const MATERIAL_DARK: ColorScheme = ColorScheme {
        primary: hex(0xD0BCFF),
        on_primary: hex(0x381E72),
        primary_container: hex(0x4F378B),
        on_primary_container: hex(0xEADDFF),
        secondary: hex(0xCCC2DC),
        on_secondary: hex(0x332D41),
        secondary_container: hex(0x4A4458),
        on_secondary_container: hex(0xE8DEF8),
        tertiary: hex(0xEFB8C8),
        on_tertiary: hex(0x492532),
        tertiary_container: hex(0x633B48),
        on_tertiary_container: hex(0xFFD8E4),
        error: hex(0xF2B8B5),
        on_error: hex(0x601410),
        error_container: hex(0x8C1D18),
        on_error_container: hex(0xF9DEDC),
        surface: hex(0x141218),
        on_surface: hex(0xE6E0E9),
        on_surface_variant: hex(0xCAC4D0),
        surface_container_lowest: hex(0x0F0D13),
        surface_container_low: hex(0x1D1B20),
        surface_container: hex(0x211F26),
        surface_container_high: hex(0x2B2930),
        surface_container_highest: hex(0x36343B),
        inverse_surface: hex(0xE6E0E9),
        inverse_on_surface: hex(0x322F35),
        inverse_primary: hex(0x6750A4),
        outline: hex(0x938F99),
        outline_variant: hex(0x49454F),
        scrim: hex(0x000000),
        separator: hex(0x49454F),
        fill: hex(0x36343B),
        grouped_background: hex(0x1D1B20),
    };

    /// iOS's system colours, light.
    pub const CUPERTINO_LIGHT: ColorScheme = ColorScheme {
        primary: hex(0x007AFF),
        on_primary: hex(0xFFFFFF),
        primary_container: hexa(0x007AFF, 38),
        on_primary_container: hex(0x007AFF),
        secondary: hex(0x8E8E93),
        on_secondary: hex(0xFFFFFF),
        secondary_container: hex(0xE5E5EA),
        on_secondary_container: hex(0x000000),
        tertiary: hex(0x5856D6),
        on_tertiary: hex(0xFFFFFF),
        tertiary_container: hexa(0x5856D6, 38),
        on_tertiary_container: hex(0x5856D6),
        error: hex(0xFF3B30),
        on_error: hex(0xFFFFFF),
        error_container: hexa(0xFF3B30, 38),
        on_error_container: hex(0xFF3B30),
        surface: hex(0xFFFFFF),
        on_surface: hex(0x000000),
        on_surface_variant: hexa(0x3C3C43, 153),
        surface_container_lowest: hex(0xFFFFFF),
        surface_container_low: hex(0xF2F2F7),
        surface_container: hex(0xF2F2F7),
        surface_container_high: hex(0xE5E5EA),
        surface_container_highest: hex(0xD1D1D6),
        inverse_surface: hex(0x1C1C1E),
        inverse_on_surface: hex(0xFFFFFF),
        inverse_primary: hex(0x0A84FF),
        outline: hex(0xC6C6C8),
        outline_variant: hexa(0x3C3C43, 74),
        scrim: hex(0x000000),
        separator: hexa(0x3C3C43, 74),
        fill: hexa(0x767680, 31),
        grouped_background: hex(0xF2F2F7),
    };

    /// iOS's system colours, dark.
    pub const CUPERTINO_DARK: ColorScheme = ColorScheme {
        primary: hex(0x0A84FF),
        on_primary: hex(0xFFFFFF),
        primary_container: hexa(0x0A84FF, 51),
        on_primary_container: hex(0x0A84FF),
        secondary: hex(0x8E8E93),
        on_secondary: hex(0xFFFFFF),
        secondary_container: hex(0x2C2C2E),
        on_secondary_container: hex(0xFFFFFF),
        tertiary: hex(0x5E5CE6),
        on_tertiary: hex(0xFFFFFF),
        tertiary_container: hexa(0x5E5CE6, 51),
        on_tertiary_container: hex(0x5E5CE6),
        error: hex(0xFF453A),
        on_error: hex(0xFFFFFF),
        error_container: hexa(0xFF453A, 51),
        on_error_container: hex(0xFF453A),
        surface: hex(0x000000),
        on_surface: hex(0xFFFFFF),
        on_surface_variant: hexa(0xEBEBF5, 153),
        surface_container_lowest: hex(0x000000),
        surface_container_low: hex(0x1C1C1E),
        surface_container: hex(0x1C1C1E),
        surface_container_high: hex(0x2C2C2E),
        surface_container_highest: hex(0x3A3A3C),
        inverse_surface: hex(0xF2F2F7),
        inverse_on_surface: hex(0x000000),
        inverse_primary: hex(0x007AFF),
        outline: hex(0x38383A),
        outline_variant: hexa(0x545458, 153),
        scrim: hex(0x000000),
        separator: hexa(0x545458, 153),
        fill: hexa(0x767680, 61),
        grouped_background: hex(0x000000),
    };

    /// Material 3's tonal-spot scheme from five palettes.
    pub fn from_palettes(p: &Palettes, appearance: Appearance) -> ColorScheme {
        let (pr, se, te, er, n, nv) = (
            &p.primary,
            &p.secondary,
            &p.tertiary,
            &p.error,
            &p.neutral,
            &p.neutral_variant,
        );
        match appearance {
            Appearance::Light => ColorScheme {
                primary: pr.tone(40.0),
                on_primary: pr.tone(100.0),
                primary_container: pr.tone(90.0),
                on_primary_container: pr.tone(10.0),
                secondary: se.tone(40.0),
                on_secondary: se.tone(100.0),
                secondary_container: se.tone(90.0),
                on_secondary_container: se.tone(10.0),
                tertiary: te.tone(40.0),
                on_tertiary: te.tone(100.0),
                tertiary_container: te.tone(90.0),
                on_tertiary_container: te.tone(10.0),
                error: er.tone(40.0),
                on_error: er.tone(100.0),
                error_container: er.tone(90.0),
                on_error_container: er.tone(10.0),
                surface: n.tone(98.0),
                on_surface: n.tone(10.0),
                on_surface_variant: nv.tone(30.0),
                surface_container_lowest: n.tone(100.0),
                surface_container_low: n.tone(96.0),
                surface_container: n.tone(94.0),
                surface_container_high: n.tone(92.0),
                surface_container_highest: n.tone(90.0),
                inverse_surface: n.tone(20.0),
                inverse_on_surface: n.tone(95.0),
                inverse_primary: pr.tone(80.0),
                outline: nv.tone(50.0),
                outline_variant: nv.tone(80.0),
                scrim: Color::BLACK,
                separator: nv.tone(80.0),
                fill: n.tone(90.0),
                grouped_background: n.tone(96.0),
            },
            Appearance::Dark => ColorScheme {
                primary: pr.tone(80.0),
                on_primary: pr.tone(20.0),
                primary_container: pr.tone(30.0),
                on_primary_container: pr.tone(90.0),
                secondary: se.tone(80.0),
                on_secondary: se.tone(20.0),
                secondary_container: se.tone(30.0),
                on_secondary_container: se.tone(90.0),
                tertiary: te.tone(80.0),
                on_tertiary: te.tone(20.0),
                tertiary_container: te.tone(30.0),
                on_tertiary_container: te.tone(90.0),
                error: er.tone(80.0),
                on_error: er.tone(20.0),
                error_container: er.tone(30.0),
                on_error_container: er.tone(90.0),
                surface: n.tone(6.0),
                on_surface: n.tone(90.0),
                on_surface_variant: nv.tone(80.0),
                surface_container_lowest: n.tone(4.0),
                surface_container_low: n.tone(10.0),
                surface_container: n.tone(12.0),
                surface_container_high: n.tone(17.0),
                surface_container_highest: n.tone(22.0),
                inverse_surface: n.tone(90.0),
                inverse_on_surface: n.tone(20.0),
                inverse_primary: pr.tone(40.0),
                outline: nv.tone(60.0),
                outline_variant: nv.tone(30.0),
                scrim: Color::BLACK,
                separator: nv.tone(30.0),
                fill: n.tone(22.0),
                grouped_background: n.tone(10.0),
            },
        }
    }

    /// The scheme a theme gives in `look` and `appearance`, with the
    /// wallpaper's palettes when the theme asks for them and the system
    /// has them.
    pub fn of(
        theme: &Theme,
        look: Look,
        appearance: Appearance,
        dynamic: Option<&Palettes>,
    ) -> ColorScheme {
        let dark = appearance == Appearance::Dark;
        match look {
            Look::Material => match (theme.dynamic_color, dynamic, theme.accent) {
                (true, Some(palettes), _) => Self::from_palettes(palettes, appearance),
                (_, _, Some(accent)) => {
                    Self::from_palettes(&Palettes::from_accent(accent), appearance)
                }
                _ if dark => Self::MATERIAL_DARK,
                _ => Self::MATERIAL_LIGHT,
            },
            Look::Cupertino => {
                let mut scheme = if dark {
                    Self::CUPERTINO_DARK
                } else {
                    Self::CUPERTINO_LIGHT
                };
                if let Some(accent) = theme.accent {
                    scheme.primary = accent;
                    scheme.primary_container = accent.with_alpha(if dark { 51 } else { 38 });
                    scheme.on_primary_container = accent;
                }
                scheme
            }
        }
    }
}

impl Color {
    /// The same colour with alpha `a` (0 transparent to 255 opaque).
    pub const fn with_alpha(self, a: u8) -> Color {
        Color::rgba(self.r, self.g, self.b, a)
    }
}

// --- Tonal palettes -----------------------------------------------------------

/// The tones of Android's system palettes, in the order of their shades
/// (`system_accent1_0`, `_10`, `_50`, `_100` … `_1000`).
pub const SHADE_TONES: [f32; 13] = [
    100.0, 99.0, 95.0, 90.0, 80.0, 70.0, 60.0, 50.0, 40.0, 30.0, 20.0, 10.0, 0.0,
];

/// A colour at every tone (lightness) from black (0) to white (100).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Palette {
    /// One hue and chroma (CIELAB LCh) at every lightness, the chroma
    /// lowered where the screen cannot show it.
    Hue {
        /// The hue angle, in degrees.
        hue: f32,
        /// How colourful it is (CIELAB chroma).
        chroma: f32,
    },
    /// Thirteen colours at [`SHADE_TONES`], the system's palettes;
    /// tones between are interpolated.
    Shades([Color; 13]),
}

impl Palette {
    /// The hue and chroma of `color`.
    pub fn of(color: Color) -> Palette {
        let (_, a, b) = lab(color);
        Palette::Hue {
            hue: b.atan2(a).to_degrees(),
            chroma: a.hypot(b),
        }
    }

    /// The colour at `tone`, from 0 (black) to 100 (white).
    pub fn tone(&self, tone: f32) -> Color {
        let tone = tone.clamp(0.0, 100.0);
        match *self {
            Palette::Hue { hue, chroma } => in_gamut(tone, hue.to_radians(), chroma),
            Palette::Shades(shades) => {
                let i = SHADE_TONES
                    .iter()
                    .position(|&t| t <= tone)
                    .unwrap_or(SHADE_TONES.len() - 1);
                if i == 0 || SHADE_TONES[i] == tone {
                    return shades[i];
                }
                let (hi, lo) = (SHADE_TONES[i - 1], SHADE_TONES[i]);
                let f = (tone - lo) / (hi - lo);
                let (l1, a1, b1) = lab(shades[i]);
                let (l2, a2, b2) = lab(shades[i - 1]);
                from_lab(l1 + (l2 - l1) * f, a1 + (a2 - a1) * f, b1 + (b2 - b1) * f)
                    .unwrap_or(shades[i])
            }
        }
    }
}

/// The five palettes of a Material scheme, and the error palette.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palettes {
    /// For the brand colour and its container.
    pub primary: Palette,
    /// For the secondary roles.
    pub secondary: Palette,
    /// For the tertiary roles.
    pub tertiary: Palette,
    /// Greys for surfaces and text.
    pub neutral: Palette,
    /// Greys with a tint, for outlines and secondary text.
    pub neutral_variant: Palette,
    /// For the error roles.
    pub error: Palette,
}

impl Palettes {
    /// Material's tonal-spot palettes from a seed colour: the seed's hue
    /// (at least moderately colourful) for the primary, a muted one for the
    /// secondary, the hue turned by 60° for the tertiary, near-greys for
    /// the neutrals.
    pub fn from_accent(accent: Color) -> Palettes {
        let (hue, chroma) = match Palette::of(accent) {
            Palette::Hue { hue, chroma } => (hue, chroma),
            Palette::Shades(_) => unreachable!(),
        };
        let at = |turn: f32, chroma: f32| Palette::Hue {
            hue: (hue + turn).rem_euclid(360.0),
            chroma,
        };
        Palettes {
            primary: at(0.0, chroma.max(48.0)),
            secondary: at(0.0, 16.0),
            tertiary: at(60.0, 24.0),
            neutral: at(0.0, 4.0),
            neutral_variant: at(0.0, 8.0),
            error: Palette::of(hex(0xB3261E)),
        }
    }

    /// Android's system palettes, as the Kotlin host reads them: 65 colours,
    /// 13 shades each of `system_accent1`, `accent2`, `accent3`, `neutral1`
    /// and `neutral2` (`0xAARRGGBB`).
    pub fn from_android(argb: &[u32]) -> Option<Palettes> {
        if argb.len() != 65 {
            return None;
        }
        let palette = |n: usize| {
            let mut shades = [Color::BLACK; 13];
            for (i, &c) in argb[n * 13..n * 13 + 13].iter().enumerate() {
                shades[i] = Color::rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
            }
            Palette::Shades(shades)
        };
        Some(Palettes {
            primary: palette(0),
            secondary: palette(1),
            tertiary: palette(2),
            neutral: palette(3),
            neutral_variant: palette(4),
            error: Palette::of(hex(0xB3261E)),
        })
    }
}

// --- CIELAB --------------------------------------------------------------------

const KAPPA: f32 = 24389.0 / 27.0;
const EPSILON: f32 = 216.0 / 24389.0;
const WHITE: (f32, f32, f32) = (0.950_47, 1.0, 1.088_83);

fn linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn gamma(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// A colour's CIELAB (D65) lightness and opponent axes.
fn lab(c: Color) -> (f32, f32, f32) {
    let (r, g, b) = (linear(c.r), linear(c.g), linear(c.b));
    let x = (0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b) / WHITE.0;
    let y = (0.212_672_9 * r + 0.715_152_2 * g + 0.072_175 * b) / WHITE.1;
    let z = (0.019_333_9 * r + 0.119_192 * g + 0.950_304_1 * b) / WHITE.2;
    let f = |t: f32| {
        if t > EPSILON {
            t.cbrt()
        } else {
            (KAPPA * t + 16.0) / 116.0
        }
    };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    (116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz))
}

/// The sRGB colour at CIELAB `l`, `a`, `b`, or `None` outside the screen's
/// gamut.
fn from_lab(l: f32, a: f32, b: f32) -> Option<Color> {
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let inv = |f: f32| {
        let f3 = f * f * f;
        if f3 > EPSILON {
            f3
        } else {
            (116.0 * f - 16.0) / KAPPA
        }
    };
    let y = if l > KAPPA * EPSILON {
        fy * fy * fy
    } else {
        l / KAPPA
    };
    let (x, y, z) = (inv(fx) * WHITE.0, y * WHITE.1, inv(fz) * WHITE.2);
    let r = 3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z;
    let g = -0.969_266 * x + 1.876_010_8 * y + 0.041_556 * z;
    let b = 0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z;
    let ok = |c: f32| (-0.001..=1.001).contains(&c);
    if !(ok(r) && ok(g) && ok(b)) {
        return None;
    }
    let byte = |c: f32| (gamma(c.clamp(0.0, 1.0)) * 255.0).round() as u8;
    Some(Color::rgb(byte(r), byte(g), byte(b)))
}

/// The colour at lightness `tone` and `hue` (radians), with as much of
/// `chroma` as the screen can show.
fn in_gamut(tone: f32, hue: f32, chroma: f32) -> Color {
    // The ends are exact: no hue survives at black or white.
    if tone <= 0.0 {
        return Color::BLACK;
    }
    if tone >= 100.0 {
        return Color::WHITE;
    }
    let at = |c: f32| from_lab(tone, c * hue.cos(), c * hue.sin());
    if let Some(color) = at(chroma) {
        return color;
    }
    let (mut lo, mut hi) = (0.0, chroma);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if at(mid).is_some() {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(lo).unwrap_or_else(|| {
        let v = (tone / 100.0 * 255.0).round() as u8;
        Color::rgb(v, v, v)
    })
}

// --- The app's theme and the system's appearance ---------------------------------

/// The last scheme computed, and what it was computed from.
type Cached = (Theme, Look, Appearance, Option<Palettes>, ColorScheme);

#[allow(clippy::missing_const_for_thread_local)]
mod tls {
    use super::{Appearance, Cached, Cell, Palettes, RefCell, State, Theme};
    thread_local! {
        pub(super) static THEME: Cell<Option<State<Theme>>> = const { Cell::new(None) };
        pub(super) static SYSTEM: Cell<Option<State<Appearance>>> = const { Cell::new(None) };
        pub(super) static DYNAMIC: Cell<Option<State<Option<Palettes>>>> = const { Cell::new(None) };
        pub(super) static CACHE: RefCell<Option<Cached>> = const { RefCell::new(None) };
    }
}

fn global<T: Clone + 'static>(
    slot: &'static std::thread::LocalKey<Cell<Option<State<T>>>>,
    init: impl FnOnce() -> T,
) -> State<T> {
    slot.with(|slot| {
        slot.get().unwrap_or_else(|| {
            // Unowned: the first read may happen inside a component.
            let state = State::new_unowned(init());
            slot.set(Some(state));
            state
        })
    })
}

fn theme_state() -> State<Theme> {
    global(&tls::THEME, Theme::platform)
}

fn system_state() -> State<Appearance> {
    global(&tls::SYSTEM, Appearance::default)
}

fn dynamic_state() -> State<Option<Palettes>> {
    global(&tls::DYNAMIC, || None)
}

/// Sets a theme input. When it changes, every component runs again: colours
/// are read in bodies and also while building views, which no state read
/// tracks, and themes change rarely.
fn set_if_changed<T: Clone + PartialEq + 'static>(state: State<T>, value: T) {
    if state.with(|current| *current != value) {
        state.set(value);
        crate::runtime::invalidate_all();
    }
}

/// The app's theme (`app(root).theme(..)`); [`Theme::platform`] unless set.
pub fn app_theme() -> Theme {
    theme_state().get()
}

/// Sets the app's theme; a theme that names a look also sets
/// [`crate::env::set_look`].
pub fn set_app_theme(theme: Theme) {
    if let Some(look) = theme.look {
        crate::env::set_look(look);
    }
    crate::font::set_default_family(theme.font_family);
    set_if_changed(theme_state(), theme);
}

/// Light or dark, as the system says (`App::set_appearance`).
pub fn system_appearance() -> Appearance {
    system_state().get()
}

pub(crate) fn set_system_appearance(appearance: Appearance) {
    set_if_changed(system_state(), appearance);
}

pub(crate) fn set_dynamic_palettes(palettes: Option<Palettes>) {
    set_if_changed(dynamic_state(), palettes);
}

/// `light` in a light app, `dark` in a dark one: for colours a scheme has
/// no role for (iOS's green switch, a translucent bar).
pub fn light_dark(light: Color, dark: Color) -> Color {
    match appearance() {
        Appearance::Light => light,
        Appearance::Dark => dark,
    }
}

/// The theme in effect where this is read: one given with `.theme(..)`
/// above, else the app's.
pub fn theme() -> Theme {
    crate::view::try_use_ctx::<Theme>().unwrap_or_else(app_theme)
}

/// Light or dark where this is read: the theme's, else the system's.
pub fn appearance() -> Appearance {
    theme().appearance.unwrap_or_else(system_appearance)
}

/// The colour roles where this is read (the theme above, the look, light
/// or dark). Reading it in a component body makes it run again when any of
/// those change.
pub fn colors() -> ColorScheme {
    scheme(theme())
}

/// The app's colours, ignoring themes given to subtrees: what the window
/// and unstyled text use.
pub(crate) fn app_colors() -> ColorScheme {
    scheme(app_theme())
}

fn scheme(theme: Theme) -> ColorScheme {
    let look = look();
    let appearance = theme.appearance.unwrap_or_else(system_appearance);
    let dynamic = if theme.dynamic_color {
        dynamic_state().get()
    } else {
        None
    };
    tls::CACHE.with(|cache| {
        if let Some((t, l, a, d, s)) = &*cache.borrow() {
            if *t == theme && *l == look && *a == appearance && *d == dynamic {
                return *s;
            }
        }
        let s = ColorScheme::of(&theme, look, appearance, dynamic.as_ref());
        *cache.borrow_mut() = Some((theme, look, appearance, dynamic, s));
        s
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lab_round_trips() {
        for c in [
            hex(0x6750A4),
            hex(0x007AFF),
            hex(0xB3261E),
            hex(0x777777),
            Color::WHITE,
        ] {
            let (l, a, b) = lab(c);
            let back = from_lab(l, a, b).unwrap();
            for (x, y) in [(back.r, c.r), (back.g, c.g), (back.b, c.b)] {
                assert!(x.abs_diff(y) <= 1, "{c:?} came back as {back:?}");
            }
        }
        assert!((lab(Color::WHITE).0 - 100.0).abs() < 0.1);
    }

    #[test]
    fn a_palette_from_an_accent_keeps_its_hue_at_each_tone() {
        let accent = hex(0x006A60);
        let (_, a0, b0) = lab(accent);
        let hue = b0.atan2(a0);
        let p = Palettes::from_accent(accent);
        for tone in [10.0, 40.0, 80.0, 90.0] {
            let c = p.primary.tone(tone);
            let (l, a, b) = lab(c);
            assert!((l - tone).abs() < 1.0, "tone {tone}: lightness {l}");
            let turned = (b.atan2(a) - hue).abs();
            assert!(
                turned < 0.12 || turned > std::f32::consts::TAU - 0.12,
                "tone {tone}"
            );
        }
        assert_eq!(p.primary.tone(100.0), Color::WHITE);
        assert_eq!(p.primary.tone(0.0), Color::BLACK);
    }

    #[test]
    fn shades_interpolate_between_their_tones() {
        let mut shades = [Color::BLACK; 13];
        for (i, t) in SHADE_TONES.iter().enumerate() {
            shades[i] = Palette::Hue {
                hue: 30.0,
                chroma: 0.0,
            }
            .tone(*t);
        }
        let p = Palette::Shades(shades);
        assert_eq!(p.tone(40.0), shades[8]);
        let between = lab(p.tone(98.0)).0;
        assert!((between - 98.0).abs() < 0.6, "{between}");
    }

    #[test]
    fn schemes_follow_look_appearance_and_accent() {
        let t = Theme::platform();
        let m = |a| ColorScheme::of(&t, Look::Material, a, None);
        assert_eq!(m(Appearance::Light), ColorScheme::MATERIAL_LIGHT);
        assert_eq!(m(Appearance::Dark).surface, hex(0x141218));
        let c = ColorScheme::of(&t, Look::Cupertino, Appearance::Dark, None);
        assert_eq!(c.primary, hex(0x0A84FF));
        let teal = hex(0x006A60);
        let ios = ColorScheme::of(&t.accent(teal), Look::Cupertino, Appearance::Light, None);
        assert_eq!(ios.primary, teal);
        let generated = ColorScheme::of(&t.accent(teal), Look::Material, Appearance::Light, None);
        assert!((lab(generated.primary).0 - 40.0).abs() < 1.0);
        assert_eq!(generated.on_primary, Color::WHITE);
        let dark = ColorScheme::of(&t.accent(teal), Look::Material, Appearance::Dark, None);
        assert!((lab(dark.primary).0 - 80.0).abs() < 1.0);
    }

    #[test]
    fn dynamic_palettes_win_only_when_asked_for() {
        let argb: Vec<u32> = (0..65)
            .map(|i| {
                let v = (255 - (i % 13) * 20) as u32;
                0xFF00_0000 | v << 16 | v << 8 | v
            })
            .collect();
        let palettes = Palettes::from_android(&argb).unwrap();
        assert!(Palettes::from_android(&argb[..64]).is_none());
        let on = Theme::platform().dynamic_color(true);
        let s = ColorScheme::of(&on, Look::Material, Appearance::Light, Some(&palettes));
        assert_eq!(
            s.primary,
            Color::rgb(95, 95, 95),
            "accent1 shade 600, tone 40"
        );
        let off = ColorScheme::of(
            &Theme::platform(),
            Look::Material,
            Appearance::Light,
            Some(&palettes),
        );
        assert_eq!(off, ColorScheme::MATERIAL_LIGHT);
    }

    #[test]
    fn colors_follow_the_system_and_the_app_theme() {
        crate::env::set_look(Look::Material);
        assert_eq!(colors().surface, ColorScheme::MATERIAL_LIGHT.surface);
        set_system_appearance(Appearance::Dark);
        assert_eq!(appearance(), Appearance::Dark);
        assert_eq!(colors().surface, ColorScheme::MATERIAL_DARK.surface);
        set_app_theme(Theme::platform().appearance(Appearance::Light));
        assert_eq!(colors().on_surface, ColorScheme::MATERIAL_LIGHT.on_surface);
        set_app_theme(Theme::cupertino());
        assert_eq!(crate::env::look(), Look::Cupertino);
        assert_eq!(colors().primary, hex(0x0A84FF), "dark again: the system's");
    }
}

#[cfg(test)]
mod app_tests {
    use std::rc::Rc;

    use super::*;
    use crate::app::App;
    use crate::prelude::*;
    use crate::text::FixedWidthText;
    use crate::DrawCmd;

    fn start(root: impl View) -> App {
        crate::env::set_look(Look::Material);
        let mut app = App::new(root, Rc::new(FixedWidthText));
        app.resize(Size::new(400.0, 800.0));
        app
    }

    fn drawn(app: &mut App) -> (Color, Vec<(String, Color)>) {
        let frame = app.frame();
        let mut clear = Color::TRANSPARENT;
        let mut texts = Vec::new();
        for cmd in frame.commands() {
            match cmd {
                DrawCmd::Clear(c) => clear = *c,
                DrawCmd::Text { text, style, .. } => texts.push((text.clone(), style.color)),
                _ => {}
            }
        }
        (clear, texts)
    }

    #[test]
    fn the_window_and_plain_text_follow_light_and_dark() {
        let mut app = start(vstack((
            text("plain"),
            text("red").color(Color::rgb(200, 0, 0)),
        )));
        let (clear, texts) = drawn(&mut app);
        assert_eq!(clear, ColorScheme::MATERIAL_LIGHT.surface);
        assert_eq!(texts[0].1, ColorScheme::MATERIAL_LIGHT.on_surface);
        app.set_appearance(Appearance::Dark);
        let (clear, texts) = drawn(&mut app);
        assert_eq!(clear, ColorScheme::MATERIAL_DARK.surface);
        assert_eq!(texts[0].1, ColorScheme::MATERIAL_DARK.on_surface);
        assert_eq!(texts[1].1, Color::rgb(200, 0, 0), "its own colour stays");
    }

    #[test]
    fn components_reading_colors_rebuild_when_the_system_switches() {
        let mut app = start(component(|| text("tinted").color(colors().primary)));
        assert_eq!(drawn(&mut app).1[0].1, ColorScheme::MATERIAL_LIGHT.primary);
        app.set_appearance(Appearance::Dark);
        assert_eq!(drawn(&mut app).1[0].1, ColorScheme::MATERIAL_DARK.primary);
    }

    #[test]
    fn a_subtree_can_take_another_theme() {
        let teal = Color::rgb(0x00, 0x6A, 0x60);
        let mut app = start(vstack((
            component(|| text("app").color(colors().primary)),
            component(|| text("teal").color(colors().primary))
                .theme(Theme::platform().accent(teal)),
        )));
        let texts = drawn(&mut app).1;
        assert_eq!(texts[0].1, ColorScheme::MATERIAL_LIGHT.primary);
        assert_ne!(texts[1].1, ColorScheme::MATERIAL_LIGHT.primary);
        let (_, a, b) = lab(texts[1].1);
        let (_, ta, tb) = lab(teal);
        assert!((b.atan2(a) - tb.atan2(ta)).abs() < 0.15, "the accent's hue");
    }

    /// Every rounded or plain box filled in `color`.
    fn fills(app: &mut App, color: Color) -> usize {
        app.frame()
            .commands()
            .iter()
            .filter(|cmd| match cmd {
                DrawCmd::FillRoundRect { color: c, .. } | DrawCmd::FillRect { color: c, .. } => {
                    *c == color
                }
                _ => false,
            })
            .count()
    }

    #[test]
    fn controls_switch_to_dark_colours() {
        let on = State::new(true);
        let mut app = start(vstack((toggle("Wi-Fi", on), button("Go", || {}))));
        assert_eq!(
            fills(&mut app, ColorScheme::MATERIAL_LIGHT.primary),
            2,
            "track, button"
        );
        app.set_appearance(Appearance::Dark);
        assert_eq!(
            fills(&mut app, ColorScheme::MATERIAL_DARK.primary),
            1,
            "the track"
        );
        assert_eq!(
            fills(&mut app, ColorScheme::MATERIAL_LIGHT.primary),
            1,
            "a button built once keeps its colour"
        );
    }

    #[test]
    fn a_navigation_page_turns_dark() {
        // The page is made once, before the host reports dark mode: it must
        // still take the dark surface when the system switches.
        let mut app = start(component(|| {
            navigation_stack(text("home")).destination(|_: u32| text("next").any())
        }));
        let light = ColorScheme::MATERIAL_LIGHT.surface;
        let dark = ColorScheme::MATERIAL_DARK.surface;
        assert!(fills(&mut app, light) > 0);
        app.set_appearance(Appearance::Dark);
        assert_eq!(fills(&mut app, light), 0, "no light page left");
        assert!(fills(&mut app, dark) > 0);
    }

    #[test]
    fn the_ios_tab_bar_turns_dark() {
        let mut app = start(tab_view((
            tab("One", Glyph::HOME, text("one")),
            tab("Two", Glyph::STAR, text("two")),
        )));
        crate::env::set_look(Look::Cupertino);
        let light = Color::rgb(0xF9, 0xF9, 0xF9);
        let dark = Color::rgb(0x16, 0x16, 0x16);
        assert!(fills(&mut app, light) > 0);
        app.set_appearance(Appearance::Dark);
        assert_eq!(fills(&mut app, light), 0);
        assert!(fills(&mut app, dark) > 0);
        crate::env::set_look(Look::Material);
    }

    #[test]
    fn the_app_theme_comes_from_the_builder() {
        let root = crate::view::app(|| component(|| text("x").color(colors().primary)))
            .theme(Theme::cupertino().appearance(Appearance::Dark));
        let mut app = start(crate::view::IntoRoot::into_root(root));
        crate::env::set_look(Look::Cupertino);
        assert_eq!(drawn(&mut app).1[0].1, ColorScheme::CUPERTINO_DARK.primary);
    }
}
