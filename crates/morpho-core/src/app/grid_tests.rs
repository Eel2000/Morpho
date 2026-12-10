//! `lazy_vgrid`: fixed and adaptive columns, and rows built lazily.

use std::rc::Rc;

use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

fn app(root: impl View) -> App {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app
}

fn cell(n: u32) -> impl View {
    text(format!("Cell {n}")).height(100.0)
}

fn texts(list: &DisplayList) -> Vec<(String, Rect)> {
    list.commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text { text, rect, .. } => Some((text.clone(), *rect)),
            _ => None,
        })
        .collect()
}

fn find(list: &DisplayList, wanted: &str) -> Rect {
    texts(list)
        .into_iter()
        .find(|(t, _)| t == wanted)
        .unwrap_or_else(|| panic!("{wanted} is drawn"))
        .1
}

#[test]
fn fixed_columns_share_the_width() {
    let mut app = app(scroll(
        lazy_vgrid(0..30u32, |n| *n, cell)
            .columns(Columns::Fixed(3))
            .spacing(10.0),
    ));
    let frame = app.frame();
    let (c0, c1, c2, c3) = (
        find(&frame, "Cell 0"),
        find(&frame, "Cell 1"),
        find(&frame, "Cell 2"),
        find(&frame, "Cell 3"),
    );
    let width = (400.0 - 20.0) / 3.0;
    assert_eq!(c0.x, 0.0);
    assert!((c1.x - (width + 10.0)).abs() < 0.5, "{c1:?}");
    assert!((c2.x - 2.0 * (width + 10.0)).abs() < 0.5, "{c2:?}");
    assert_eq!(c1.y, c0.y);
    assert_eq!(c3.x, 0.0, "a new row");
    assert!((c3.y - (c0.y + 110.0)).abs() < 0.5);
}

#[test]
fn only_rows_near_the_screen_are_built() {
    let mut app = app(scroll(
        lazy_vgrid(0..3000u32, |n| *n, cell).columns(Columns::Fixed(3)),
    ));
    let frame = app.frame();
    let drawn = texts(&frame).len();
    assert!(drawn >= 24, "the screen is filled: {drawn}");
    assert!(drawn < 120, "not every row: {drawn}");
    assert!(texts(&frame).iter().all(|(t, _)| t != "Cell 2999"));
}

#[test]
fn adaptive_columns_follow_the_width() {
    let mut app = app(scroll(
        lazy_vgrid(0..60u32, |n| *n, cell)
            .columns(Columns::Adaptive(120.0))
            .spacing(8.0),
    ));
    app.frame();
    let frame = app.frame();
    // (400 + 8) / (120 + 8): three columns.
    let (c2, c3) = (find(&frame, "Cell 2"), find(&frame, "Cell 3"));
    assert!(c2.x > 250.0 && c3.x == 0.0, "{c2:?} {c3:?}");
    app.resize(Size::new(800.0, 800.0));
    app.frame();
    let frame = app.frame();
    // (800 + 8) / 128: six.
    let (c5, c6) = (find(&frame, "Cell 5"), find(&frame, "Cell 6"));
    assert!(c5.x > 600.0 && c6.x == 0.0, "{c5:?} {c6:?}");
}
