//! Font weights and the families bundled with the app.
//!
//! This keeps each family's name and bytes; the text system (Skia) loads
//! them, in front of the system's fonts, so a character a bundled font lacks
//! (an emoji, another script) still shows in a system font.

use std::cell::{Cell, RefCell};

/// A font weight, from 100 (thin) to 900 (black).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FontWeight(pub u16);

impl FontWeight {
    /// 100.
    pub const THIN: FontWeight = FontWeight(100);
    /// 200.
    pub const EXTRA_LIGHT: FontWeight = FontWeight(200);
    /// 300.
    pub const LIGHT: FontWeight = FontWeight(300);
    /// 400, the usual weight of text.
    pub const REGULAR: FontWeight = FontWeight(400);
    /// 500.
    pub const MEDIUM: FontWeight = FontWeight(500);
    /// 600.
    pub const SEMIBOLD: FontWeight = FontWeight(600);
    /// 700, bold.
    pub const BOLD: FontWeight = FontWeight(700);
    /// 800.
    pub const EXTRA_BOLD: FontWeight = FontWeight(800);
    /// 900.
    pub const BLACK: FontWeight = FontWeight(900);
}

/// One file of a family: its weight (0 for a variable font, which covers
/// them all), whether it is italic, and its bytes (TTF or OTF).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontFace {
    /// The face's weight (100 to 900).
    pub weight: u16,
    /// Whether it is the italic face.
    pub italic: bool,
    /// The font file's bytes (TrueType or OpenType).
    pub data: &'static [u8],
}

/// A font family bundled with the app: register it with
/// `app(root).font(..)`, use it with `.font_family("Name")` on a text or
/// `Theme::font_family("Name")` for the whole app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFamily {
    name: String,
    faces: Vec<FontFace>,
}

impl FontFamily {
    /// An empty family called `name`; add its faces with [`regular`](Self::regular) and the others.
    pub fn new(name: impl Into<String>) -> Self {
        FontFamily {
            name: name.into(),
            faces: Vec::new(),
        }
    }

    /// A file of weight `weight`, italic or not.
    pub fn face(mut self, weight: FontWeight, italic: bool, data: &'static [u8]) -> Self {
        self.faces.push(FontFace {
            weight: weight.0,
            italic,
            data,
        });
        self
    }

    /// Adds the regular face (weight 400).
    pub fn regular(self, data: &'static [u8]) -> Self {
        self.face(FontWeight::REGULAR, false, data)
    }

    /// Adds the bold face (weight 700).
    pub fn bold(self, data: &'static [u8]) -> Self {
        self.face(FontWeight::BOLD, false, data)
    }

    /// Adds the italic face (weight 400).
    pub fn italic(self, data: &'static [u8]) -> Self {
        self.face(FontWeight::REGULAR, true, data)
    }

    /// Adds the bold italic face (weight 700).
    pub fn bold_italic(self, data: &'static [u8]) -> Self {
        self.face(FontWeight::BOLD, true, data)
    }

    /// A variable font: one file for every weight.
    pub fn variable(mut self, data: &'static [u8]) -> Self {
        self.faces.push(FontFace {
            weight: 0,
            italic: false,
            data,
        });
        self
    }

    /// The family's name, as text styles refer to it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its faces.
    pub fn faces(&self) -> &[FontFace] {
        &self.faces
    }
}

/// A family by number, as text styles carry it (they are `Copy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FontFamilyId(pub u16);

#[allow(clippy::missing_const_for_thread_local)]
mod tls {
    use super::{Cell, FontFamily, FontFamilyId, RefCell};
    thread_local! {
        pub(super) static FAMILIES: RefCell<Vec<FontFamily>> = const { RefCell::new(Vec::new()) };
        pub(super) static GENERATION: Cell<u64> = const { Cell::new(0) };
        pub(super) static DEFAULT: Cell<Option<FontFamilyId>> = const { Cell::new(None) };
    }
}

/// The number of the family named `name`; a family not registered yet is
/// reserved, so a theme may name it before the app registers it.
pub fn family_id(name: &str) -> FontFamilyId {
    tls::FAMILIES.with_borrow_mut(|families| {
        let index = families
            .iter()
            .position(|f| f.name == name)
            .unwrap_or_else(|| {
                families.push(FontFamily::new(name));
                families.len() - 1
            });
        FontFamilyId(index as u16)
    })
}

/// Registers `family` (adding its files to a family of that name already
/// registered or reserved).
pub fn register_family(family: FontFamily) -> FontFamilyId {
    let id = family_id(&family.name);
    tls::FAMILIES.with_borrow_mut(|families| {
        families[id.0 as usize].faces.extend(family.faces);
    });
    tls::GENERATION.set(tls::GENERATION.get() + 1);
    id
}

/// Every registered family, for the text system to load.
pub fn families() -> Vec<FontFamily> {
    tls::FAMILIES.with_borrow(|f| f.clone())
}

/// The name of family `id`.
pub fn family_name(id: FontFamilyId) -> Option<String> {
    tls::FAMILIES.with_borrow(|f| f.get(id.0 as usize).map(|f| f.name.clone()))
}

/// Grows each time a family is registered: the text system reloads.
pub fn fonts_generation() -> u64 {
    tls::GENERATION.get()
}

/// The family text uses when it names none (the theme's), or the system's.
pub fn default_family() -> Option<FontFamilyId> {
    tls::DEFAULT.get()
}

/// Sets the family text uses when it names none: the theme does.
pub fn set_default_family(id: Option<FontFamilyId>) {
    if tls::DEFAULT.get() != id {
        tls::DEFAULT.set(id);
        tls::GENERATION.set(tls::GENERATION.get() + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_are_numbered_by_name_and_may_be_named_before_registered() {
        let early = family_id("Inter");
        let gen = fonts_generation();
        static REGULAR: [u8; 4] = [0, 1, 0, 0];
        let id = register_family(FontFamily::new("Inter").regular(&REGULAR));
        assert_eq!(early, id);
        assert!(fonts_generation() > gen);
        assert_eq!(family_name(id).as_deref(), Some("Inter"));
        assert_eq!(families()[id.0 as usize].faces().len(), 1);
        assert_ne!(family_id("Lora"), id);
    }
}
