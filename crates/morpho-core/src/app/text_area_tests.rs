//! A multiline field with `max_lines`: it grows, then scrolls its text.

use std::rc::Rc;

use crate::edit::{CharIdx, Command, Selection};
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

/// Ten lines of text in a field that grows from 2 to `max` lines (16 px
/// text: 20 px lines), at the top of a page.
fn setup(max: Option<usize>) -> (App, State<String>) {
    let body = State::new(
        (0..10)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let field = text_field(body).multiline(2);
    let field = match max {
        Some(max) => field.max_lines(max),
        None => field,
    };
    let mut app = App::new(vstack((field, text("Below"))), Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    (app, body)
}

/// The field's outline, and the top of its text.
fn field(list: &DisplayList) -> (Rect, f32) {
    let outline = list
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCmd::StrokeRoundRect { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("the field");
    let top = list
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCmd::Text { text, rect, .. } if text.starts_with("line 0") => Some(rect.y),
            _ => None,
        })
        .expect("its text");
    (outline, top)
}

#[test]
fn a_text_area_stops_growing_at_its_max_lines() {
    let (mut app, _) = setup(None);
    let (grown, _) = field(&app.frame());
    assert_eq!(grown.height, 200.0 + 28.0, "all ten lines");
    let (mut app, _) = setup(Some(4));
    let (capped, top) = field(&app.frame());
    assert_eq!(capped.height, 80.0 + 28.0, "four lines, then it stops");
    assert_eq!(top, capped.y + 14.0, "showing the start");
}

#[test]
fn a_full_text_area_scrolls_its_text_under_the_wheel() {
    let (mut app, _) = setup(Some(4));
    let (frame, top) = field(&app.frame());
    let (x, y) = (frame.x + 20.0, frame.y + 40.0);
    app.wheel(x, y, (0.0, 0.0), (0.0, -30.0));
    let (after, moved) = field(&app.frame());
    assert_eq!(after, frame, "the field stays put");
    assert_eq!(moved, top - 30.0, "its text scrolled");
    // Past the end it stops: 200 of text in 80 scrolls 120 at most.
    app.wheel(x, y, (0.0, 0.0), (0.0, -1000.0));
    assert_eq!(field(&app.frame()).1, top - 120.0);
}

#[test]
fn typing_at_the_end_scrolls_the_caret_into_the_text_area() {
    let (mut app, text) = setup(Some(4));
    let (frame, top) = field(&app.frame());
    app.pointer_down(frame.x + 20.0, frame.y + 20.0);
    app.pointer_up(frame.x + 20.0, frame.y + 20.0);
    app.frame();
    let session = app.ime_session().expect("focused");
    let end = text.get().chars().count();
    app.ime_command(
        session,
        Command::SetSelection(Selection::caret(CharIdx(end))),
    );
    app.ime_command(session, Command::commit("!"));
    assert!(text.get().ends_with("line 9!"));
    let (after, shown) = field(&app.frame());
    assert_eq!(after.height, frame.height, "still four lines tall");
    assert_eq!(shown, top - 120.0, "scrolled to the last line");
}
