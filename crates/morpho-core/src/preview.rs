//! `#[preview]`: functions that show a component on its own, in the VS Code
//! preview panel or a test (docs/preview.md).
//!
//! ```ignore
//! #[preview]
//! #[preview(name = "Dark, large text", dark, font_scale = 1.5)]
//! #[preview(device = "iphone-15", look = "cupertino")]
//! fn todo_row_preview() -> impl View {
//!     todo_row(Todo::sample())
//! }
//! ```
//!
//! Each attribute is one preview of the same component (`todo_row`: the
//! function's name without `_preview`, or `component = ".."`). A preview
//! returns a view; one whose component reads services or needs a theme
//! returns `app(..).provide(..).theme(..).into_root()`.
//!
//! Previews exist on the desktop only: on Android and iOS the attribute
//! leaves the function as it is and registers nothing.

use std::rc::Rc;

use crate::app::App;
use crate::env::Look;
use crate::text::TextSystem;

/// One preview, registered by `#[preview]`.
#[derive(Debug)]
pub struct Preview {
    /// The component it shows: the panel groups previews by it.
    pub component: &'static str,
    /// Its name in the panel (the function's name by default).
    pub name: &'static str,
    /// The function, and where it is.
    pub function: &'static str,
    /// The function's module path.
    pub module: &'static str,
    /// The source file.
    pub file: &'static str,
    /// The line of the function's name.
    pub line: u32,
    /// A device from [`DEVICES`], or `None` for the panel's choice.
    pub device: Option<&'static str>,
    /// A size in logical pixels instead of a device's.
    pub size: Option<(f32, f32)>,
    /// Dark (`Some(true)`), light, or the panel's choice.
    pub dark: Option<bool>,
    /// The look (Material or Cupertino), or the device's.
    pub look: Option<Look>,
    /// The text size factor, or the panel's.
    pub font_scale: Option<f32>,
    /// Builds the app that shows it.
    pub build: fn(Rc<dyn TextSystem>) -> App,
}

inventory::collect!(Preview);

/// Every preview linked into this program, by file and line.
pub fn all() -> Vec<&'static Preview> {
    let mut all: Vec<&'static Preview> = inventory::iter::<Preview>.into_iter().collect();
    all.sort_by(|a, b| (a.file, a.line, a.name).cmp(&(b.file, b.line, b.name)));
    all
}

/// A phone or tablet a preview can be shown on: its name, size in logical
/// pixels, and the look of its platform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Device {
    /// Its stable name, as in `#[preview(device = "..")]`.
    pub id: &'static str,
    /// Its name for people.
    pub name: &'static str,
    /// Its width, in logical pixels.
    pub width: f32,
    /// Its height, in logical pixels.
    pub height: f32,
    /// The look of its platform.
    pub look: Look,
}

/// The devices previews can use, `pixel-8` first (the default).
pub const DEVICES: &[Device] = &[
    Device {
        id: "pixel-8",
        name: "Pixel 8",
        width: 412.0,
        height: 915.0,
        look: Look::Material,
    },
    Device {
        id: "galaxy-a15",
        name: "Galaxy A15",
        width: 384.0,
        height: 854.0,
        look: Look::Material,
    },
    Device {
        id: "pixel-tablet",
        name: "Pixel Tablet",
        width: 1280.0,
        height: 800.0,
        look: Look::Material,
    },
    Device {
        id: "iphone-se",
        name: "iPhone SE",
        width: 375.0,
        height: 667.0,
        look: Look::Cupertino,
    },
    Device {
        id: "iphone-15",
        name: "iPhone 15",
        width: 393.0,
        height: 852.0,
        look: Look::Cupertino,
    },
    Device {
        id: "iphone-15-pro-max",
        name: "iPhone 15 Pro Max",
        width: 430.0,
        height: 932.0,
        look: Look::Cupertino,
    },
    Device {
        id: "ipad-air",
        name: "iPad Air",
        width: 820.0,
        height: 1180.0,
        look: Look::Cupertino,
    },
];

/// Device `id`, if Morpho knows it.
pub fn device(id: &str) -> Option<&'static Device> {
    DEVICES.iter().find(|d| d.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use crate::text::FixedWidthText;
    use crate::view::IntoRoot;

    #[crate::preview]
    #[crate::preview(name = "Dark and large", dark, font_scale = 1.5, device = "iphone-15")]
    fn greeting_preview() -> impl View {
        text("Hello")
    }

    #[crate::preview(component = "greeting", look = "cupertino", width = 200, height = 120)]
    fn greeting_in_an_app() -> impl View {
        app(|| text("Hi")).into_root()
    }

    fn mine() -> Vec<&'static Preview> {
        all()
            .into_iter()
            .filter(|p| p.component == "greeting")
            .collect()
    }

    #[test]
    fn each_attribute_registers_one_preview_of_the_component() {
        let previews = mine();
        assert_eq!(previews.len(), 3, "{previews:#?}");
        let plain = previews
            .iter()
            .find(|p| p.name == "greeting_preview")
            .unwrap();
        assert_eq!(
            (plain.dark, plain.device, plain.font_scale),
            (None, None, None)
        );
        assert!(plain.file.ends_with("preview.rs"));
        assert_eq!(plain.function, "greeting_preview");
        let dark = previews
            .iter()
            .find(|p| p.name == "Dark and large")
            .unwrap();
        assert_eq!(dark.dark, Some(true));
        assert_eq!(dark.font_scale, Some(1.5));
        assert_eq!(dark.device, Some("iphone-15"));
        let sized = previews
            .iter()
            .find(|p| p.function == "greeting_in_an_app")
            .unwrap();
        assert_eq!(sized.size, Some((200.0, 120.0)));
        assert_eq!(sized.look, Some(Look::Cupertino));
    }

    #[test]
    fn a_preview_builds_an_app_that_draws() {
        let p = mine().into_iter().next().unwrap();
        let mut app = (p.build)(Rc::new(FixedWidthText));
        app.resize(Size::new(200.0, 100.0));
        assert!(!app.frame().commands().is_empty());
        // The function itself still works as written.
        let _ = greeting_preview();
    }

    #[test]
    fn devices_are_known() {
        assert_eq!(device("iphone-15").unwrap().look, Look::Cupertino);
        assert_eq!(DEVICES[0].id, "pixel-8");
        assert!(device("nokia-3310").is_none());
    }
}
