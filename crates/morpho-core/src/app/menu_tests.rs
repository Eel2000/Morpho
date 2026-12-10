//! `menu`: opening next to its button, running an item, closing by a tap
//! outside or back, and the iOS look.

use std::cell::Cell;
use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

struct Fixture {
    app: App,
    clock: Rc<Cell<f64>>,
    edits: Rc<Cell<u32>>,
    deletes: Rc<Cell<u32>>,
    below: Rc<Cell<u32>>,
}

impl Fixture {
    fn new(look: Look) -> Self {
        set_look(look);
        let (edits, deletes, below) = (
            Rc::new(Cell::new(0)),
            Rc::new(Cell::new(0)),
            Rc::new(Cell::new(0)),
        );
        let (e, d, b) = (edits.clone(), deletes.clone(), below.clone());
        let root = vstack((
            hstack((
                text("Title"),
                spacer(),
                menu(
                    Glyph::MORE,
                    [
                        button("Edit", move || e.set(e.get() + 1)),
                        button("Delete", move || d.set(d.get() + 1)).role(Role::Destructive),
                    ],
                ),
            ))
            .fill_max_width(),
            button("Below", move || b.set(b.get() + 1)),
        ));
        let mut app = App::new(root, Rc::new(FixedWidthText));
        app.resize(Size::new(400.0, 800.0));
        let clock = Rc::new(Cell::new(0.0));
        let c = clock.clone();
        app.set_clock(move || c.get());
        app.frame();
        Fixture {
            app,
            clock,
            edits,
            deletes,
            below,
        }
    }

    /// Lets every transition finish.
    fn settle(&mut self) -> DisplayList {
        // A frame starts the transitions, the next ones run after they end.
        self.app.frame();
        self.clock.set(self.clock.get() + 1.0);
        self.app.frame();
        self.app.frame()
    }

    fn tap(&mut self, rect: Rect) {
        let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        self.app.pointer_down(x, y);
        self.app.pointer_up(x, y);
    }

    /// Taps the "more" icon, the only line icon before the menu opens.
    fn open(&mut self) -> DisplayList {
        let frame = self.app.frame();
        let icon = icon_box(&frame).expect("the menu's button is drawn");
        self.tap(icon);
        self.settle()
    }
}

fn icon_box(list: &DisplayList) -> Option<Rect> {
    list.commands().iter().find_map(|cmd| match cmd {
        DrawCmd::StrokePath { paths, .. } => {
            let points = paths.iter().flatten();
            let (mut x0, mut y0) = (f32::MAX, f32::MAX);
            let (mut x1, mut y1) = (f32::MIN, f32::MIN);
            for &(x, y) in points {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
            Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
        }
        _ => None,
    })
}

fn text_of(list: &DisplayList, wanted: &str) -> Option<(Rect, Color)> {
    list.commands().iter().find_map(|cmd| match cmd {
        DrawCmd::Text { text, rect, style } if text == wanted => Some((*rect, style.color)),
        _ => None,
    })
}

fn find(list: &DisplayList, wanted: &str) -> Rect {
    text_of(list, wanted)
        .unwrap_or_else(|| panic!("{wanted} is drawn"))
        .0
}

#[test]
fn a_menu_opens_below_its_button_inside_the_window() {
    let mut f = Fixture::new(Look::Material);
    assert!(text_of(&f.app.frame(), "Edit").is_none(), "closed at first");
    let frame = f.open();
    let (edit, delete) = (find(&frame, "Edit"), find(&frame, "Delete"));
    assert!(edit.y >= 48.0, "below the 48 dp button");
    assert!(delete.y > edit.y);
    // 112 dp wide: from the button's start it would leave the window, so
    // it ends with the button, 8 from the edge.
    assert!(
        edit.x >= 400.0 - 8.0 - 112.0 && edit.x < 400.0 - 112.0 + 20.0,
        "{edit:?}"
    );
    let red = text_of(&frame, "Delete").unwrap().1;
    assert_eq!(red, Color::rgb(0xB3, 0x26, 0x1E), "destructive");
}

#[test]
fn an_item_runs_and_closes_the_menu() {
    let mut f = Fixture::new(Look::Material);
    let frame = f.open();
    f.tap(find(&frame, "Edit"));
    assert_eq!(f.edits.get(), 1);
    assert_eq!(f.deletes.get(), 0);
    let frame = f.settle();
    assert!(text_of(&frame, "Edit").is_none(), "closed");
    // It opens again.
    let frame = f.open();
    f.tap(find(&frame, "Delete"));
    assert_eq!(f.deletes.get(), 1);
}

#[test]
fn a_tap_outside_closes_it_and_reaches_nothing() {
    let mut f = Fixture::new(Look::Material);
    let frame = f.open();
    f.tap(find(&frame, "Below"));
    assert_eq!(f.below.get(), 0, "the tap only closed the menu");
    let frame = f.settle();
    assert!(text_of(&frame, "Edit").is_none());
    f.tap(find(&frame, "Below"));
    assert_eq!(f.below.get(), 1, "closed: taps reach the page again");
}

#[test]
fn back_closes_it() {
    let mut f = Fixture::new(Look::Material);
    f.open();
    assert!(f.app.wants_back());
    assert!(f.app.back());
    let frame = f.settle();
    assert!(text_of(&frame, "Edit").is_none());
    assert_eq!(f.edits.get() + f.deletes.get(), 0);
    assert!(!f.app.wants_back());
}

#[test]
fn an_ios_menu_is_250_wide_on_the_buttons_side() {
    let mut f = Fixture::new(Look::Cupertino);
    let frame = f.open();
    let list = frame
        .commands()
        .iter()
        .find_map(|cmd| match cmd {
            DrawCmd::FillRoundRect { rect, color, .. }
                if *color == Color::rgb(0xF2, 0xF2, 0xF2) =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .expect("the list is drawn");
    // 250 wide, ending 8 from the right edge; titles 16 in.
    assert_eq!(list.width, 250.0);
    assert_eq!(list.x + list.width, 400.0 - 8.0);
    assert_eq!(find(&frame, "Edit").x, list.x + 16.0);
    let red = text_of(&frame, "Delete").unwrap().1;
    assert_eq!(red, Color::rgb(0xFF, 0x3B, 0x30));
    set_look(Look::Material);
}
