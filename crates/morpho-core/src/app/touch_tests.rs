//! `.on_touch(..)`: what a view that follows the finger is told; and
//! `.popover(..)`: where its panel goes and what closes it.

use std::cell::RefCell;
use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

type Log = Rc<RefCell<Vec<TouchEvent>>>;

fn app(root: impl View) -> App {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.set_reduce_motion(true);
    app.resize(Size::new(400.0, 800.0));
    app.frame();
    app
}

fn pad(log: &Log) -> impl View {
    let log = log.clone();
    text("pad")
        .size(100.0, 100.0)
        .on_touch(move |touch| log.borrow_mut().push(touch))
}

fn phases(log: &Log) -> Vec<TouchPhase> {
    log.borrow().iter().map(|touch| touch.phase).collect()
}

#[test]
fn a_touch_belongs_to_the_view_until_it_lifts() {
    let log = Log::default();
    let offset = State::new(0.0f32);
    let taps = State::new(0);
    let mut app = app(scroll(vstack((
        text("above").height(50.0),
        pad(&log).clickable(move || taps.update(|n| *n += 1)),
        text("below").height(2000.0),
    )))
    .scroll_offset(offset));
    app.pointer_down(30.0, 80.0);
    app.pointer_move(32.0, 81.0);
    app.pointer_move(30.0, 20.0);
    app.pointer_up(30.0, 10.0);
    app.frame();
    assert_eq!(
        phases(&log),
        [
            TouchPhase::Down,
            TouchPhase::Move,
            TouchPhase::Move,
            TouchPhase::Up
        ]
    );
    let events = log.borrow();
    assert_eq!(events[0].position, (30.0, 30.0), "from the view's corner");
    assert_eq!(events[0].size, Size::new(100.0, 100.0));
    assert!(!events[1].dragged && events[2].dragged);
    assert_eq!(events[3].position, (30.0, -40.0), "outside it by then");
    assert_eq!(events[3].start, (30.0, 30.0));
    assert_eq!(offset.get(), 0.0, "nothing scrolled");
    assert_eq!(taps.get(), 0, "and nothing was tapped");
}

#[test]
fn a_touch_beside_the_view_is_not_its() {
    let log = Log::default();
    let mut app = app(vstack((pad(&log), text("below").size(100.0, 100.0))));
    app.pointer_down(30.0, 150.0);
    app.pointer_move(30.0, 50.0);
    app.pointer_up(30.0, 50.0);
    assert!(log.borrow().is_empty());
}

#[test]
fn padding_written_after_it_is_outside_the_view() {
    let log = Log::default();
    let mut app = app(pad(&log).padding(20.0));
    app.pointer_down(10.0, 10.0);
    app.pointer_up(10.0, 10.0);
    assert!(log.borrow().is_empty(), "on the padding");
    app.pointer_down(50.0, 60.0);
    app.pointer_up(50.0, 60.0);
    let events = log.borrow();
    assert_eq!(events[0].position, (30.0, 40.0));
    assert_eq!(events[0].size, Size::new(100.0, 100.0));
}

#[test]
fn a_cancelled_touch_says_so() {
    let log = Log::default();
    let mut app = app(pad(&log));
    app.pointer_down(10.0, 10.0);
    app.pointer_cancel();
    app.pointer_up(10.0, 10.0);
    assert_eq!(phases(&log), [TouchPhase::Down, TouchPhase::Cancel]);
}

#[test]
fn a_view_that_goes_away_mid_touch_hears_no_more() {
    let log = Log::default();
    let shown = State::new(true);
    let inner = log.clone();
    let mut app = app(component(move || {
        vstack((shown.get().then(|| pad(&inner)), text("rest")))
    }));
    app.pointer_down(10.0, 10.0);
    shown.set(false);
    app.frame();
    app.pointer_move(20.0, 20.0);
    app.pointer_up(20.0, 20.0);
    assert_eq!(phases(&log), [TouchPhase::Down]);
}

// --- Popovers -----------------------------------------------------------------

fn find(list: &DisplayList, wanted: &str) -> Option<Rect> {
    list.commands().iter().find_map(|cmd| match cmd {
        DrawCmd::Text { text, rect, .. } if text == wanted => Some(*rect),
        _ => None,
    })
}

/// A button `above` px down the page with a panel 100 × 200.
fn with_popover(look: Look, above: f32) -> (App, State<bool>, State<u32>) {
    set_look(look);
    let (open, under) = (State::new(false), State::new(0));
    let app = app(component(move || {
        vstack((
            text("top")
                .height(above)
                .clickable(move || under.update(|n| *n += 1)),
            text("button")
                .clickable(move || open.set(true))
                .popover(open, || text("panel").size(100.0, 200.0)),
        ))
    }));
    (app, open, under)
}

fn settle(app: &mut App) -> DisplayList {
    for _ in 0..50 {
        app.frame();
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
    app.frame()
}

#[test]
fn a_popover_opens_below_its_view_or_above() {
    for (above, below) in [(100.0, true), (700.0, false)] {
        let (mut app, open, _) = with_popover(Look::Cupertino, above);
        assert!(find(&app.frame(), "panel").is_none());
        open.set(true);
        let frame = settle(&mut app);
        let (button, panel) = (
            find(&frame, "button").unwrap(),
            find(&frame, "panel").expect("open"),
        );
        if below {
            assert!(panel.y >= button.y + button.height);
        } else {
            assert!(panel.y + 200.0 <= button.y, "{panel:?} over {button:?}");
        }
    }
    set_look(Look::Material);
}

#[test]
fn a_tap_outside_a_popover_or_back_closes_it() {
    let (mut app, open, under) = with_popover(Look::Material, 100.0);
    open.set(true);
    let frame = settle(&mut app);
    let panel = find(&frame, "panel").unwrap();
    app.pointer_down(panel.x + 5.0, panel.y + 5.0);
    app.pointer_up(panel.x + 5.0, panel.y + 5.0);
    assert!(open.get(), "a tap inside is the panel's");
    app.frame();
    app.pointer_down(5.0, 5.0);
    app.pointer_up(5.0, 5.0);
    assert!(!open.get());
    assert_eq!(under.get(), 0, "what is below was not tapped");
    settle(&mut app);
    open.set(true);
    settle(&mut app);
    assert!(app.back() && !open.get());
}

#[test]
fn a_view_that_changes_kind_keeps_its_touches() {
    let log = Log::default();
    let events = log.clone();
    let other = State::new(false);
    let mut app = app(component(move || {
        if other.get() {
            zstack(text("b")).size(100.0, 100.0).any()
        } else {
            text("a").size(100.0, 100.0).any()
        }
    })
    .on_touch(move |event| events.borrow_mut().push(event))
    .padding(20.0));
    for on in [true, false] {
        app.pointer_down(50.0, 60.0);
        // The view changes under the finger.
        other.set(on);
        app.frame();
        app.pointer_move(60.0, 60.0);
        app.pointer_up(60.0, 60.0);
        app.frame();
        let phases: Vec<TouchPhase> = log.borrow().iter().map(|e| e.phase).collect();
        assert_eq!(
            phases,
            [TouchPhase::Down, TouchPhase::Move, TouchPhase::Up],
            "to {on}"
        );
        assert_eq!(log.borrow()[2].position, (40.0, 40.0), "to {on}");
        log.borrow_mut().clear();
    }
}
