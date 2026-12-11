//! `toggle`, `radio_group`, `progress` and `progress_value`.

use std::cell::Cell;
use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

/// An app whose clock moves half a second each time it is read, so an
/// animation started in one frame has finished by the next.
fn app(root: impl View) -> App {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    let now = Cell::new(0.0);
    app.set_clock(move || {
        now.set(now.get() + 0.5);
        now.get()
    });
    app
}

fn find(list: &DisplayList, wanted: &str) -> Rect {
    list.commands()
        .iter()
        .find_map(|cmd| match cmd {
            DrawCmd::Text { text, rect, .. } if text == wanted => Some(*rect),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{wanted} is drawn"))
}

fn tap(app: &mut App, rect: Rect) {
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
}

/// Rounded boxes filled in `color`.
fn filled(list: &DisplayList, color: Color) -> Vec<Rect> {
    list.commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::FillRoundRect { rect, color: c, .. } if *c == color => Some(*rect),
            _ => None,
        })
        .collect()
}

fn icons(list: &DisplayList) -> usize {
    list.commands()
        .iter()
        .filter(|cmd| matches!(cmd, DrawCmd::StrokePath { .. }))
        .count()
}

const M3_PRIMARY: Color = Color::rgb(0x67, 0x50, 0xA4);
const IOS_GREEN: Color = Color::rgb(0x34, 0xC7, 0x59);

#[test]
fn a_toggle_flips_its_state_from_anywhere_on_its_row() {
    set_look(Look::Material);
    let dark = State::new(false);
    let mut app = app(vstack((toggle("Dark mode", dark), text("below"))));
    let frame = app.frame();
    let label = find(&frame, "Dark mode");
    assert!(
        filled(&frame, M3_PRIMARY).is_empty(),
        "off: no filled track"
    );
    tap(&mut app, label);
    assert!(dark.get());
    let moving = app.frame();
    assert!(
        filled(&moving, M3_PRIMARY).is_empty(),
        "the track starts filling from off"
    );
    let on = app.frame();
    let track = filled(&on, M3_PRIMARY);
    assert_eq!(track.len(), 1);
    assert_eq!((track[0].width, track[0].height), (52.0, 32.0));
    assert!(track[0].x > 300.0, "the switch sits at the row's end");
    // The row is no taller than the switch and its padding.
    assert!(find(&on, "below").y <= 32.0 + 16.0 + 1.0);
    tap(&mut app, track[0]);
    assert!(!dark.get());
}

#[test]
fn an_ios_switch_is_green_when_on() {
    set_look(Look::Cupertino);
    let on = State::new(true);
    let mut app = app(toggle("Wi-Fi", on));
    let frame = app.frame();
    let track = filled(&frame, IOS_GREEN);
    assert_eq!(track.len(), 1);
    assert_eq!((track[0].width, track[0].height), (51.0, 31.0));
    set_look(Look::Material);
}

#[test]
fn a_checkbox_shows_a_check_when_ticked() {
    for look in [Look::Material, Look::Cupertino] {
        set_look(look);
        let done = State::new(false);
        let mut app = app(toggle("Accept terms", done).toggle_style(ToggleStyle::Checkbox));
        let frame = app.frame();
        assert_eq!(icons(&frame), 0, "{look:?}: no check when off");
        tap(&mut app, find(&frame, "Accept terms"));
        assert!(done.get());
        app.frame(); // the mark starts growing in
        assert_eq!(icons(&app.frame()), 1, "{look:?}: a check when on");
    }
    set_look(Look::Material);
}

#[test]
fn a_toggle_follows_its_state_without_its_screen_running_again() {
    set_look(Look::Material);
    let on = State::new(false);
    let runs = Rc::new(Cell::new(0));
    let r = runs.clone();
    let mut app = app(component(move || {
        r.set(r.get() + 1);
        toggle("Sync", on)
    }));
    app.frame();
    on.set(true);
    app.frame(); // it starts moving
    assert_eq!(filled(&app.frame(), M3_PRIMARY).len(), 1);
    assert_eq!(runs.get(), 1, "only the toggle ran again");
}

#[test]
fn a_radio_group_sets_the_chosen_value() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Size3 {
        S,
        M,
        L,
    }
    for look in [Look::Material, Look::Cupertino] {
        set_look(look);
        let size = State::new(Size3::M);
        let mut app = app(radio_group(
            size,
            [
                ("Small", Size3::S),
                ("Medium", Size3::M),
                ("Large", Size3::L),
            ],
        ));
        let frame = app.frame();
        let (small, large) = (find(&frame, "Small"), find(&frame, "Large"));
        assert!(small.y < large.y);
        tap(&mut app, large);
        assert_eq!(size.get(), Size3::L, "{look:?}");
        let frame = app.frame();
        match look {
            // One dot, in the chosen row.
            Look::Material => {
                let dots = filled(&frame, M3_PRIMARY);
                assert_eq!(dots.len(), 1);
                let large = find(&frame, "Large");
                assert!(dots[0].y >= large.y - 10.0 && dots[0].y <= large.y + large.height);
            }
            // One checkmark.
            Look::Cupertino => assert_eq!(icons(&frame), 1),
        }
    }
    set_look(Look::Material);
}

#[test]
fn a_spinner_turns_while_shown() {
    set_look(Look::Material);
    let now = Rc::new(Cell::new(0.0));
    let shown = State::new(true);
    let mut app = app(component(move || shown.get().then(progress)));
    let n = now.clone();
    app.set_clock(move || n.get());
    let arc = |frame: &DisplayList| {
        frame.commands().iter().find_map(|cmd| match cmd {
            DrawCmd::StrokePath { paths, .. } => Some(paths[0][0]),
            _ => None,
        })
    };
    let first = arc(&app.frame()).expect("an arc");
    assert!(app.needs_frame(), "it asks for the next frame");
    now.set(0.25);
    let later = arc(&app.frame()).expect("an arc");
    assert_ne!(first, later, "it turned");
    // No disc behind it, unlike pull to refresh.
    assert!(!app
        .frame()
        .commands()
        .iter()
        .any(|c| matches!(c, DrawCmd::FillCircle { .. })));
    shown.set(false);
    app.frame();
    app.frame();
    assert!(!app.needs_frame(), "gone: no more frames");
}

#[test]
fn a_progress_bar_fills_its_fraction() {
    set_look(Look::Material);
    let done = State::new(0.25f32);
    let mut app = app(vstack(progress_value(done)).padding(20.0));
    let fill = |app: &mut App| filled(&app.frame(), M3_PRIMARY)[0].width;
    assert_eq!(fill(&mut app), 90.0);
    done.set(1.5);
    assert_eq!(fill(&mut app), 360.0, "clamped to the whole bar");
    let total = State::new(4.0f32);
    let mut app2 = app_with_closure(total);
    assert_eq!(filled(&app2.frame(), M3_PRIMARY)[0].width, 400.0 / 4.0);
}

fn app_with_closure(total: State<f32>) -> App {
    app(progress_value(move || 1.0 / total.get()))
}
