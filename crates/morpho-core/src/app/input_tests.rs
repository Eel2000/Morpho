//! Input: no fling after a pause, and views moved with `.offset(..)`.

use std::cell::Cell;
use std::rc::Rc;

use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

fn app(root: impl View) -> App {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app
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

fn find(drawn: &[(String, Rect)], label: &str) -> Rect {
    drawn
        .iter()
        .find(|(t, _)| t == label)
        .unwrap_or_else(|| panic!("{label} is drawn"))
        .1
}

fn tap(app: &mut App, rect: Rect) {
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
}

/// 20 rows 50 px tall under a 30 px title: the scroll can move 230 px.
fn scroller() -> impl View {
    component(|| {
        vstack((
            text("Title").height(30.0),
            scroll(vstack(for_each(
                0..20,
                |n| *n,
                |n| text(format!("row {n}")).height(50.0),
            )))
            .weight(1.0),
        ))
        .fill_max_size()
    })
}

fn y_of(app: &mut App, label: &str) -> f32 {
    find(&texts(&app.frame()), label).y
}

#[test]
fn a_drag_held_still_before_release_does_not_fling() {
    let mut app = app(scroller());
    let now = Rc::new(Cell::new(0.0));
    let n = now.clone();
    app.set_clock(move || n.get());
    app.pointer_down(200.0, 500.0);
    app.pointer_move(200.0, 490.0);
    now.set(0.01);
    app.pointer_move(200.0, 480.0); // fast, then the finger rests
    now.set(0.5);
    app.pointer_up(200.0, 480.0);
    let y = y_of(&mut app, "row 5");
    now.set(1.0);
    assert_eq!(y_of(&mut app, "row 5"), y, "no fling after the pause");
    assert!(!app.needs_frame());
}

#[test]
fn an_offset_button_is_tapped_where_it_is_drawn() {
    let taps = State::new(0);
    let mut app = app(button("ok", move || taps.update(|n| *n += 1)).offset(200.0, 0.0));
    let drawn = find(&texts(&app.frame()), "ok");
    assert!(drawn.x >= 200.0);
    tap(&mut app, drawn);
    assert_eq!(taps.get(), 1);
    // Where it would be without the offset is empty.
    tap(
        &mut app,
        Rect::new(drawn.x - 200.0, drawn.y, drawn.width, drawn.height),
    );
    assert_eq!(taps.get(), 1);
}
