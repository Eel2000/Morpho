//! `label`: an icon before its title, in each look.

use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

fn app(root: impl View) -> App {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app
}

/// The title's box, size and colour.
fn title(list: &DisplayList) -> (Rect, f32, Color) {
    list.commands()
        .iter()
        .find_map(|cmd| match cmd {
            DrawCmd::Text { text, rect, style } if text == "Settings" => {
                Some((*rect, style.size, style.color))
            }
            _ => None,
        })
        .expect("the title is drawn")
}

/// The box around the icon's strokes, and their colour.
fn icon_box(list: &DisplayList) -> (Rect, Color) {
    list.commands()
        .iter()
        .find_map(|cmd| match cmd {
            DrawCmd::StrokePath { paths, color, .. } => {
                let points = paths.iter().flatten();
                let (mut x0, mut y0) = (f32::MAX, f32::MAX);
                let (mut x1, mut y1) = (f32::MIN, f32::MIN);
                for &(x, y) in points {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                }
                Some((Rect::new(x0, y0, x1 - x0, y1 - y0), *color))
            }
            _ => None,
        })
        .expect("the icon is drawn")
}

#[test]
fn a_label_puts_its_icon_before_its_title() {
    for (look, size, icon) in [(Look::Material, 16.0, 24.0), (Look::Cupertino, 17.0, 22.0)] {
        set_look(look);
        let mut app = app(vstack(label("Settings", Glyph::SETTINGS)));
        let frame = app.frame();
        let (text, text_size, text_color) = title(&frame);
        let (strokes, icon_color) = icon_box(&frame);
        assert_eq!(text_size, size, "{look:?}");
        assert_eq!(text_color, icon_color, "{look:?}: one colour");
        // The gear's strokes fill most of its box, which ends 8 before the
        // title.
        assert!(
            strokes.x >= 0.0 && strokes.x + strokes.width <= icon,
            "{look:?}"
        );
        assert_eq!(text.x, icon + 8.0, "{look:?}");
        // Centred on each other.
        let (a, b) = (strokes.y + strokes.height / 2.0, text.y + text.height / 2.0);
        assert!((a - b).abs() <= 1.0, "{look:?}: {a} and {b}");
    }
    set_look(Look::Material);
}

#[test]
fn a_label_colours_its_icon_and_title() {
    set_look(Look::Material);
    let red = Color::rgb(0xB3, 0x26, 0x1E);
    let mut app = app(vstack(label("Settings", Glyph::SETTINGS).color(red)));
    let frame = app.frame();
    assert_eq!(title(&frame).2, red);
    assert_eq!(icon_box(&frame).1, red);
}
