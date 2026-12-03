use std::rc::Rc;

use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

fn counter() -> impl View {
    component(|| {
        let count = state(0);
        vstack((
            text(format!("Taps: {}", count.get())),
            button("Tap", move || count.update(|c| *c += 1)),
            (count.get() >= 3).then(|| text("Three!")),
        ))
        .spacing(10.0)
    })
}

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

fn tap(app: &mut App, rect: Rect) {
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
}

#[test]
fn tapping_the_button_updates_the_text() {
    let mut app = app(counter());
    let list = app.frame();
    let drawn = texts(&list);
    assert_eq!(drawn[0].0, "Taps: 0");
    assert_eq!(drawn[1].0, "Tap");
    assert!(!app.needs_frame());

    let button = drawn[1].1;
    tap(&mut app, button);
    assert!(app.needs_frame(), "setting state asks for a frame");
    assert_eq!(texts(&app.frame())[0].0, "Taps: 1");
}

#[test]
fn a_host_frame_hook_keeps_needs_frame_working() {
    let mut app = app(counter());
    let requests = Rc::new(std::cell::Cell::new(0));
    let r = requests.clone();
    app.on_frame_request(move || r.set(r.get() + 1));
    let button = texts(&app.frame())[1].1;

    tap(&mut app, button);
    assert_eq!(requests.get(), 1, "the host is asked for a frame");
    assert!(app.needs_frame(), "and the app still knows it must draw");
    assert_eq!(texts(&app.frame())[0].0, "Taps: 1");
}

#[test]
fn a_branch_appears_and_layout_follows() {
    let mut app = app(counter());
    let button = texts(&app.frame())[1].1;
    for _ in 0..3 {
        tap(&mut app, button);
    }
    let drawn = texts(&app.frame());
    assert_eq!(drawn.len(), 3);
    assert_eq!(drawn[0].0, "Taps: 3");
    assert_eq!(drawn[2].0, "Three!");
    // Placed below the button, after the stack's spacing.
    assert!(drawn[2].1.y >= drawn[1].1.y + drawn[1].1.height + 10.0);
}

#[test]
fn a_tap_needs_down_and_up_on_the_same_control() {
    let mut app = app(counter());
    let button = texts(&app.frame())[1].1;
    app.pointer_down(button.x + 1.0, button.y + 1.0);
    app.pointer_up(390.0, 790.0); // released elsewhere
    app.pointer_down(390.0, 790.0); // pressed elsewhere
    app.pointer_up(button.x + 1.0, button.y + 1.0);
    assert_eq!(texts(&app.frame())[0].0, "Taps: 0");
}

#[test]
fn background_wraps_the_padding_written_before_it() {
    let mut app = app(text("Hi")
        .padding(10.0)
        .background(Color::ORANGE)
        .padding(5.0)
        .corner_radius(4.0));
    let list = app.frame();
    let fill = list
        .commands()
        .iter()
        .find_map(|cmd| match cmd {
            DrawCmd::FillRoundRect { rect, radius, .. } => Some((*rect, *radius)),
            _ => None,
        })
        .expect("a rounded background");
    // "Hi" at 16px is 16 x 20; plus 10 on each side, inside the outer 5.
    assert_eq!(fill, (Rect::new(5.0, 5.0, 36.0, 40.0), 4.0));
    assert_eq!(texts(&list)[0].1, Rect::new(15.0, 15.0, 16.0, 20.0));
}

#[test]
fn nothing_changes_nothing_is_redrawn() {
    let mut app = app(counter());
    app.frame();
    assert!(!app.needs_frame());
    app.resize(Size::new(400.0, 800.0));
    assert!(!app.needs_frame(), "same size is not a change");
    app.resize(Size::new(300.0, 800.0));
    assert!(app.needs_frame());
}
