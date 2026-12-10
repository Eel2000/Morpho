//! `slider`: drawing its value, taps and drags, and scrolls.

use std::cell::Cell;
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

/// Rounded boxes filled in `color`, `width` wide (any width if 0).
fn boxes(list: &DisplayList, color: Color, width: f32) -> Vec<Rect> {
    list.commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::FillRoundRect { rect, color: c, .. }
                if *c == color && (width == 0.0 || rect.width == width) =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .collect()
}

const M3_PRIMARY: Color = Color::rgb(0x67, 0x50, 0xA4);

/// The Material thumb: 20 wide, its centre at 10 + fraction × 380 in a
/// 400-wide slider.
fn thumb(app: &mut App) -> Rect {
    let frame = app.frame();
    let found = boxes(&frame, M3_PRIMARY, 20.0)
        .into_iter()
        .find(|r| r.height == 20.0);
    found.expect("the thumb is drawn")
}

#[test]
fn a_slider_draws_its_value() {
    set_look(Look::Material);
    let volume = State::new(0.25f32);
    let mut app = app(vstack(slider(volume, 0.0..=1.0)));
    let t = thumb(&mut app);
    // Centre at 10 + 0.25 × 380.
    assert_eq!((t.x, t.y), (95.0, 14.0));
    let filled: Vec<Rect> = boxes(&app.frame(), M3_PRIMARY, 0.0)
        .into_iter()
        .filter(|r| r.height == 4.0)
        .collect();
    assert_eq!(filled.len(), 1);
    assert_eq!(filled[0].width, 105.0, "filled up to the thumb's centre");
    volume.set(1.0);
    assert_eq!(thumb(&mut app).x, 380.0, "at the end, still inside");
    volume.set(7.0);
    assert_eq!(thumb(&mut app).x, 380.0, "out of range: clamped");
}

#[test]
fn a_tap_moves_the_thumb_there_and_snaps() {
    set_look(Look::Material);
    let size = State::new(0.0f32);
    let mut app = app(vstack(slider(size, 0.0..=100.0).step(1.0)));
    app.frame();
    app.pointer_down(300.0, 24.0);
    app.pointer_up(300.0, 24.0);
    // (300 - 10) / 380 of 100, rounded.
    assert_eq!(size.get(), 76.0);
    // 0.76 × 380, give or take the pixel grid.
    assert!((thumb(&mut app).x - 0.76 * 380.0).abs() <= 0.5);
}

#[test]
fn a_drag_keeps_the_thumb_under_the_finger() {
    set_look(Look::Material);
    let value = State::new(0.0f32);
    let taps = Rc::new(Cell::new(0));
    let t = taps.clone();
    let edits = Rc::new(std::cell::RefCell::new(Vec::new()));
    let e = edits.clone();
    let mut app = app(vstack(
        vstack(slider(value, 0.0..=1.0).on_editing_changed(move |on| e.borrow_mut().push(on)))
            .clickable(move || t.set(t.get() + 1)),
    ));
    app.frame();
    app.pointer_down(10.0, 24.0);
    app.pointer_move(30.0, 26.0);
    app.pointer_move(200.0, 30.0);
    assert_eq!(value.get(), 0.5);
    assert_eq!(*edits.borrow(), [true], "editing from the slop on");
    app.pointer_move(500.0, 30.0);
    assert_eq!(value.get(), 1.0, "past the end: the end");
    app.pointer_move(200.0, 90.0);
    assert_eq!(value.get(), 0.5, "the finger may leave the slider");
    app.pointer_up(200.0, 90.0);
    assert_eq!(value.get(), 0.5);
    assert_eq!(thumb(&mut app).x, 190.0);
    assert_eq!(taps.get(), 0, "what holds the slider is not tapped");
    assert_eq!(*edits.borrow(), [true, false]);
}

#[test]
fn a_vertical_drag_scrolls_instead() {
    set_look(Look::Material);
    let value = State::new(0.5f32);
    let mut app = app(scroll(vstack((
        zstack(spacer().size(10.0, 200.0)),
        slider(value, 0.0..=1.0),
        zstack(spacer().size(10.0, 2000.0)),
    ))));
    let before = thumb(&mut app).y;
    app.pointer_down(300.0, 224.0);
    app.pointer_move(303.0, 204.0);
    app.pointer_move(305.0, 194.0);
    assert_eq!(value.get(), 0.5, "the value did not change");
    assert!(thumb(&mut app).y < before, "the page scrolled");
    app.pointer_up(305.0, 194.0);
    assert_eq!(value.get(), 0.5);
}

#[test]
fn an_ios_slider_moves_by_the_drag_and_ignores_taps() {
    set_look(Look::Cupertino);
    let value = State::new(0.5f32);
    let mut app = app(vstack(slider(value, 0.0..=1.0)));
    let frame = app.frame();
    let white: Vec<Rect> = boxes(&frame, Color::WHITE, 28.0);
    assert_eq!(white.len(), 1, "a white thumb");
    // Centre at 14 + 0.5 × 372.
    assert_eq!(white[0].x, 186.0);
    app.pointer_down(50.0, 22.0);
    app.pointer_up(50.0, 22.0);
    assert_eq!(value.get(), 0.5, "a tap does nothing");
    app.pointer_down(50.0, 22.0);
    app.pointer_move(60.0, 22.0);
    app.pointer_move(143.0, 22.0);
    app.pointer_up(143.0, 22.0);
    // 93 points of a 372-point travel.
    assert_eq!(value.get(), 0.75);
    set_look(Look::Material);
}
