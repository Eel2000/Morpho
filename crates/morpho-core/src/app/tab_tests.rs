//! `tab_view`: switching tabs, screens kept across switches, back, badges
//! and both bars.

use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::view::TabView;
use crate::{DisplayList, DrawCmd, Rect};

fn app(root: impl View) -> App {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app
}

fn texts(list: &DisplayList) -> Vec<(String, Rect, Color)> {
    list.commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text { text, rect, style } if !text.is_empty() => {
                Some((text.clone(), *rect, style.color))
            }
            _ => None,
        })
        .collect()
}

fn find(list: &DisplayList, wanted: &str) -> (Rect, Color) {
    texts(list)
        .into_iter()
        .find(|(t, ..)| t == wanted)
        .map(|(_, r, c)| (r, c))
        .unwrap_or_else(|| panic!("{wanted} is drawn"))
}

fn drawn(list: &DisplayList, wanted: &str) -> bool {
    texts(list).iter().any(|(t, ..)| t == wanted)
}

fn tap(app: &mut App, rect: Rect) {
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
}

/// A screen with a counter of its own.
fn counter(name: &'static str) -> impl View {
    component(move || {
        let taps = state(0u32);
        vstack((
            text(format!("{name} {}", taps.get())),
            button(format!("Tap {name}"), move || taps.update(|n| *n += 1)),
        ))
    })
}

fn two_tabs() -> TabView {
    tab_view((
        tab("First", Glyph::HOME, counter("one")),
        tab("Second", Glyph::SEARCH, counter("two")),
    ))
}

#[test]
fn tapping_a_tab_shows_its_screen_and_keeps_the_other() {
    set_look(Look::Material);
    let mut app = app(two_tabs());
    let frame = app.frame();
    assert!(drawn(&frame, "one 0"));
    assert!(!drawn(&frame, "two 0"), "the second screen is hidden");
    tap(&mut app, find(&frame, "Tap one").0);
    let frame = app.frame();
    assert!(drawn(&frame, "one 1"));
    tap(&mut app, find(&frame, "Second").0);
    let frame = app.frame();
    assert!(drawn(&frame, "two 0"));
    assert!(!drawn(&frame, "one 1"));
    tap(&mut app, find(&frame, "First").0);
    assert!(drawn(&app.frame(), "one 1"), "its state was kept");
}

#[test]
fn the_bar_sits_at_the_bottom_and_marks_the_selected_tab() {
    set_look(Look::Material);
    let mut app = app(two_tabs());
    let frame = app.frame();
    let (first, picked) = find(&frame, "First");
    let (second, other) = find(&frame, "Second");
    assert!(first.y > 800.0 - 80.0 && first.y + first.height <= 800.0);
    assert_eq!(first.y, second.y);
    assert!(
        first.x < 200.0 && second.x > 200.0,
        "each in half the width"
    );
    assert_ne!(picked, other);
    // The pill behind the selected icon.
    let pill = frame.commands().iter().any(|cmd| {
        matches!(cmd, DrawCmd::FillRoundRect { rect, .. }
            if rect.width == 64.0 && rect.height == 32.0)
    });
    assert!(pill);
}

#[test]
fn the_selection_switches_tabs_from_code() {
    set_look(Look::Cupertino);
    let current = State::new(0usize);
    let mut app = app(two_tabs().selection(current));
    app.frame();
    current.set(1);
    let frame = app.frame();
    assert!(drawn(&frame, "two 0"));
    let blue = Color::rgb(0x00, 0x7A, 0xFF);
    assert_eq!(find(&frame, "Second").1, blue);
    assert_ne!(find(&frame, "First").1, blue);
    tap(&mut app, find(&frame, "First").0);
    assert_eq!(current.get(), 0);
    // Past the end: the last tab.
    current.set(9);
    assert!(drawn(&app.frame(), "two 0"));
    set_look(Look::Material);
}

#[derive(Clone, Debug, PartialEq)]
enum Route {
    Detail,
}

#[test]
fn back_pops_only_the_shown_tabs_stack() {
    set_look(Look::Material);
    let path = State::new(vec![Route::Detail]);
    let current = State::new(0usize);
    let mut app = app(tab_view((
        tab(
            "Stack",
            Glyph::LIST,
            navigation_stack(text("Root"))
                .destination(|_: Route| text("Pushed").any())
                .path(path),
        ),
        tab("Plain", Glyph::STAR, text("Plain screen")),
    ))
    .selection(current));
    assert!(drawn(&app.frame(), "Pushed"));
    current.set(1);
    app.frame();
    assert!(!app.back(), "nothing to pop on the shown tab");
    assert_eq!(path.get().len(), 1);
    current.set(0);
    let frame = app.frame();
    assert!(drawn(&frame, "Pushed"), "the stack kept its screen");
    assert!(app.back());
    app.frame();
    assert!(path.get().is_empty());
}

#[test]
fn badges_count_and_follow_their_state() {
    set_look(Look::Material);
    let unread = State::new(3u32);
    let mut app = app(tab_view((
        tab("Inbox", Glyph::LIST, text("mail")).badge(rx!(unread.get())),
        tab("New", Glyph::STAR, text("new")).badge(|| true),
    )));
    assert!(drawn(&app.frame(), "3"));
    unread.set(0);
    let frame = app.frame();
    assert!(!drawn(&frame, "3"));
    assert!(!drawn(&frame, "0"), "no badge at zero");
    unread.set(150);
    assert!(drawn(&app.frame(), "99+"));
    // The dot: a 6 × 6 box.
    let dot = app.frame().commands().iter().any(|cmd| {
        matches!(cmd, DrawCmd::FillRoundRect { rect, .. }
            if rect.width == 6.0 && rect.height == 6.0)
    });
    assert!(dot);
}
