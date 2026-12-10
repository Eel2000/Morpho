//! `picker`: the menu style (a button and a menu of the options) and the
//! segmented style, in both looks.

use std::cell::Cell;
use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sort {
    New,
    Old,
    Top,
}

const OPTIONS: [(&str, Sort); 3] = [
    ("Newest", Sort::New),
    ("Oldest", Sort::Old),
    ("Popular", Sort::Top),
];

fn app(look: Look, style: PickerStyle) -> (App, State<Sort>, Rc<Cell<f64>>) {
    set_look(look);
    let sort = State::new(Sort::New);
    let mut app = App::new(
        vstack((picker(sort, OPTIONS).picker_style(style), text("Below"))),
        Rc::new(FixedWidthText),
    );
    app.resize(Size::new(400.0, 800.0));
    let clock = Rc::new(Cell::new(0.0));
    let c = clock.clone();
    app.set_clock(move || c.get());
    app.frame();
    (app, sort, clock)
}

fn settle(app: &mut App, clock: &Cell<f64>) -> DisplayList {
    // A frame starts the transitions, the next ones run after they end.
    app.frame();
    clock.set(clock.get() + 1.0);
    app.frame();
    app.frame()
}

fn tap(app: &mut App, rect: Rect) {
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
}

fn all(list: &DisplayList, wanted: &str) -> Vec<(Rect, Color)> {
    list.commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text { text, rect, style } if text == wanted => Some((*rect, style.color)),
            _ => None,
        })
        .collect()
}

fn find(list: &DisplayList, wanted: &str) -> (Rect, Color) {
    all(list, wanted)
        .first()
        .copied()
        .unwrap_or_else(|| panic!("{wanted} is drawn"))
}

fn strokes(list: &DisplayList) -> usize {
    list.commands()
        .iter()
        .filter(|cmd| matches!(cmd, DrawCmd::StrokePath { .. }))
        .count()
}

fn fills(list: &DisplayList, color: Color) -> Vec<Rect> {
    list.commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::FillRoundRect { rect, color: c, .. } if *c == color => Some(*rect),
            DrawCmd::FillRect { rect, color: c } if *c == color => Some(*rect),
            _ => None,
        })
        .collect()
}

#[test]
fn a_menu_picker_opens_its_options_and_sets_one() {
    let (mut app, sort, clock) = app(Look::Material, PickerStyle::Menu);
    let frame = app.frame();
    assert!(all(&frame, "Oldest").is_empty(), "closed: only the value");
    assert_eq!(strokes(&frame), 1, "the down arrow");
    tap(&mut app, find(&frame, "Newest").0);
    let frame = settle(&mut app, &clock);
    assert_eq!(all(&frame, "Newest").len(), 2, "the button and its row");
    // The arrow, and a check on the current value's row.
    assert_eq!(strokes(&frame), 2);
    tap(&mut app, find(&frame, "Oldest").0);
    assert_eq!(sort.get(), Sort::Old);
    let frame = settle(&mut app, &clock);
    assert_eq!(all(&frame, "Oldest").len(), 1, "closed, showing the value");
    assert!(all(&frame, "Newest").is_empty());
}

#[test]
fn an_ios_menu_picker_is_blue_text() {
    let (mut app, _, _) = app(Look::Cupertino, PickerStyle::Menu);
    let frame = app.frame();
    assert_eq!(find(&frame, "Newest").1, Color::rgb(0x00, 0x7A, 0xFF));
    set_look(Look::Material);
}

#[test]
fn segments_share_the_width_and_mark_the_chosen_one() {
    let (mut app, sort, _) = app(Look::Material, PickerStyle::Segmented);
    let frame = app.frame();
    let (newest, oldest, popular) = (
        find(&frame, "Newest").0,
        find(&frame, "Oldest").0,
        find(&frame, "Popular").0,
    );
    assert!(newest.x < 400.0 / 3.0 && oldest.x > 400.0 / 3.0 && popular.x > 800.0 / 3.0);
    let chosen = Color::rgb(0xE8, 0xDE, 0xF8);
    let filled = fills(&frame, chosen);
    assert_eq!(filled.len(), 1);
    assert!(filled[0].x < 10.0, "the first segment");
    tap(&mut app, oldest);
    assert_eq!(sort.get(), Sort::Old);
    let filled = fills(&app.frame(), chosen);
    assert_eq!(filled.len(), 1);
    assert!(filled[0].x > 100.0, "the second segment");
}

#[test]
fn ios_segments_raise_the_chosen_one_on_a_grey_track() {
    let (mut app, sort, clock) = app(Look::Cupertino, PickerStyle::Segmented);
    let frame = app.frame();
    let track = fills(&frame, Color::rgb(0xEE, 0xEE, 0xEF));
    assert_eq!(track.len(), 1);
    assert_eq!(track[0].height, 32.0);
    let pill = fills(&frame, Color::WHITE);
    assert_eq!(pill.len(), 1);
    assert_eq!(pill[0].height, 28.0);
    let start = pill[0].x;
    tap(&mut app, find(&frame, "Popular").0);
    assert_eq!(sort.get(), Sort::Top);
    // The pill slides there on a spring rather than jumping.
    assert_eq!(
        fills(&app.frame(), Color::WHITE)[0].x,
        start,
        "still at the start"
    );
    clock.set(clock.get() + 0.1);
    let midway = fills(&app.frame(), Color::WHITE)[0].x;
    assert!(
        midway > start + 10.0 && midway < 250.0,
        "on its way: {midway}"
    );
    clock.set(clock.get() + 2.0);
    app.frame();
    let end = fills(&app.frame(), Color::WHITE)[0].x;
    assert!(end > 250.0, "under the third segment: {end}");
    set_look(Look::Material);
}
