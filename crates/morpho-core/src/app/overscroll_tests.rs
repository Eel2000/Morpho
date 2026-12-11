//! Overscroll (polish.md §15): Material's stretch and Cupertino's bounce,
//! with the test clock.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::tree::NodeId;
use crate::view::Overscroll;
use crate::{DisplayList, DrawCmd, Rect};

type Taps = Rc<RefCell<Vec<usize>>>;

struct Fixture {
    app: App,
    clock: Rc<Cell<f64>>,
    taps: Taps,
}

/// `n` rows 50 high, each tappable.
fn rows(n: usize, taps: Taps) -> impl View {
    vstack(for_each(
        0..n,
        |i| *i,
        move |i| {
            let t = taps.clone();
            text(format!("Row {i}"))
                .height(50.0)
                .fill_max_width()
                .clickable(move || t.borrow_mut().push(i))
        },
    ))
}

impl Fixture {
    /// A 400x800 window filled by a vertical scroll of `n` rows.
    fn new(look: Look, n: usize, mode: Overscroll) -> Self {
        let taps: Taps = Rc::default();
        let t = taps.clone();
        Self::with(look, taps, move || {
            scroll(rows(n, t.clone())).overscroll(mode).fill_max_size()
        })
    }

    fn with<V: View>(look: Look, taps: Taps, body: impl Fn() -> V + 'static) -> Self {
        set_look(look);
        let mut app = App::new(component(body), Rc::new(FixedWidthText));
        app.resize(Size::new(400.0, 800.0));
        let clock = Rc::new(Cell::new(0.0));
        let c = clock.clone();
        app.set_clock(move || c.get());
        app.frame();
        Fixture { app, clock, taps }
    }

    fn tick(&mut self, seconds: f64) -> DisplayList {
        self.clock.set(self.clock.get() + seconds);
        self.app.frame()
    }

    /// Puts a finger down at `from`, moves it just past the touch slop so
    /// the drag starts there, then by `by` more in ten steps of 20 ms. The
    /// finger stays down; returns the frame drawn then.
    fn pull(&mut self, from: (f32, f32), by: (f32, f32)) -> DisplayList {
        let (x, y) = from;
        let slop: f32 = 10.0;
        let (sx, sy) = if by.1.abs() >= by.0.abs() {
            (0.0, slop.copysign(by.1))
        } else {
            (slop.copysign(by.0), 0.0)
        };
        self.app.pointer_down(x, y);
        self.app.pointer_move(x + sx, y + sy);
        for i in 1..=10 {
            self.clock.set(self.clock.get() + 0.02);
            let t = i as f32 / 10.0;
            self.app.pointer_move(x + sx + by.0 * t, y + sy + by.1 * t);
        }
        self.app.frame()
    }

    /// Lifts the finger where it is, right after it moved.
    fn lift(&mut self) {
        let Some(p) = &self.app.pointer else {
            return;
        };
        let (x, y) = p.last;
        self.app.pointer_up(x, y);
    }

    /// The scroll under (x, y), innermost first.
    fn scroll_at(&self, x: f32, y: f32) -> NodeId {
        self.app.scrolls_at(x, y)[0]
    }

    fn row(&mut self, i: usize) -> Rect {
        find(&self.app.frame(), &format!("Row {i}")).expect("the row is drawn")
    }
}

fn find(list: &DisplayList, wanted: &str) -> Option<Rect> {
    list.commands().iter().find_map(|cmd| match cmd {
        DrawCmd::Text { text, rect, .. } if text == wanted => Some(*rect),
        _ => None,
    })
}

/// The first layer scaled along one axis: its scale and pivot.
fn stretch(list: &DisplayList) -> Option<((f32, f32), (f32, f32))> {
    list.commands().iter().find_map(|cmd| match cmd {
        DrawCmd::PushLayer { scale, pivot, .. } if scale.0 != scale.1 => Some((*scale, *pivot)),
        _ => None,
    })
}

/// What the rubber band shows for a pull, in a viewport `d` long.
fn rubber_band(pull: f32, d: f32) -> f32 {
    d * (1.0 - 1.0 / (pull * 0.55 / d + 1.0))
}

#[test]
fn cupertino_bounces_past_the_top_on_a_rubber_band() {
    let mut f = Fixture::new(Look::Cupertino, 30, Overscroll::Automatic);
    let top = f.row(0).y;
    let scroll = f.scroll_at(200.0, 400.0);

    let frame = f.pull((200.0, 100.0), (0.0, 200.0));
    let moved = find(&frame, "Row 0").unwrap().y - top;
    assert!((moved - rubber_band(200.0, 800.0)).abs() < 0.5, "{moved}");
    assert!(moved < 200.0, "less than the finger");
    assert_eq!(f.app.cx.tree.scroll_offset(scroll), 0.0, "the offset stays");
    assert!((f.app.cx.tree.overscroll(scroll) + moved).abs() < 0.5);

    // Far more: never past the visible length.
    f.app.pointer_move(200.0, 5000.0);
    let far = f.row(0).y - top;
    assert!(far > moved && far < 800.0, "{far}");

    // Back to where the drag started: exactly at the edge, then it scrolls.
    f.app.pointer_move(200.0, 110.0);
    assert!((f.row(0).y - top).abs() < 0.01);
    assert_eq!(f.app.cx.tree.scroll_offset(scroll), 0.0);
    f.app.pointer_move(200.0, 60.0);
    assert!((f.app.cx.tree.scroll_offset(scroll) - 50.0).abs() < 0.01);
    f.lift();
}

#[test]
fn a_released_bounce_springs_back_without_a_fling() {
    let mut f = Fixture::new(Look::Cupertino, 30, Overscroll::Automatic);
    let top = f.row(0).y;
    let scroll = f.scroll_at(200.0, 400.0);
    // A quick pull, released while moving: no fling into the content.
    f.pull((200.0, 100.0), (0.0, 200.0));
    f.lift();
    assert!(f.app.needs_frame());
    let early = f.tick(0.1);
    let y = find(&early, "Row 0").unwrap().y - top;
    assert!(y > 0.0 && y < rubber_band(200.0, 800.0), "on its way: {y}");
    f.tick(0.5);
    assert!((f.row(0).y - top).abs() < 0.5, "back within 0.6 s");
    assert_eq!(f.app.cx.tree.scroll_offset(scroll), 0.0, "and no fling");
    f.app.frame();
    assert!(!f.app.needs_frame(), "then it rests");
    assert_eq!(f.app.cx.tree.overscroll(scroll), 0.0);
}

#[test]
fn material_stretches_from_the_pulled_edge_and_moves_nothing() {
    let mut f = Fixture::new(Look::Material, 30, Overscroll::Automatic);
    let top = f.row(0);
    let frame = f.pull((200.0, 100.0), (0.0, 200.0));
    assert_eq!(find(&frame, "Row 0").unwrap(), top, "the rows stay put");
    let (scale, pivot) = stretch(&frame).expect("a stretch");
    assert_eq!(scale.0, 1.0, "along the axis only");
    assert!(scale.1 > 1.0 && scale.1 < 1.1, "{scale:?}");
    assert_eq!(pivot.1, 0.0, "pivoted on the top edge");
    f.lift();
    f.tick(1.0);
    assert!(stretch(&f.app.frame()).is_none(), "it relaxes");

    // At the end: pivoted on the bottom edge.
    f.app.cx.tree.scroll_by(f.scroll_at(200.0, 400.0), 1000.0);
    let frame = f.pull((200.0, 700.0), (0.0, -200.0));
    let (_, pivot) = stretch(&frame).expect("a stretch");
    assert_eq!(pivot.1, 800.0);
    f.lift();
}

#[test]
fn a_fling_into_the_end_overscrolls_and_comes_back() {
    for look in [Look::Cupertino, Look::Material] {
        let mut f = Fixture::new(look, 30, Overscroll::Automatic);
        let scroll = f.scroll_at(200.0, 400.0);
        // 500 px in 50 ms, released at speed: 200 px from the end.
        f.app.pointer_down(200.0, 700.0);
        for i in 1..=10 {
            f.clock.set(f.clock.get() + 0.005);
            f.app.pointer_move(200.0, 700.0 - 50.0 * i as f32);
        }
        f.app.pointer_up(200.0, 200.0);
        let mut most: f32 = 0.0;
        for _ in 0..120 {
            f.tick(1.0 / 60.0);
            most = most.max(f.app.cx.tree.overscroll(scroll));
        }
        assert!(most > 1.0, "{look:?}: past the end by {most}");
        assert_eq!(f.app.cx.tree.scroll_offset(scroll), 700.0);
        assert_eq!(f.app.cx.tree.overscroll(scroll), 0.0, "{look:?}: back");
        assert!(!f.app.needs_frame());
        drop(f);
    }
}

#[test]
fn content_that_fits_overscrolls_by_look_and_mode() {
    // (look, mode, rows, overscrolls when pulled down)
    let cases = [
        (Look::Cupertino, Overscroll::Automatic, 3, true),
        (Look::Material, Overscroll::Automatic, 3, false),
        (Look::Material, Overscroll::Automatic, 30, true),
        (Look::Material, Overscroll::Always, 3, true),
        (Look::Cupertino, Overscroll::WhenScrollable, 3, false),
        (Look::Cupertino, Overscroll::WhenScrollable, 30, true),
        (Look::Cupertino, Overscroll::Never, 30, false),
        (Look::Material, Overscroll::Never, 30, false),
    ];
    for (look, mode, n, expected) in cases {
        let mut f = Fixture::new(look, n, mode);
        let scroll = f.scroll_at(200.0, 100.0);
        f.pull((200.0, 50.0), (0.0, 200.0));
        let pulled = f.app.cx.tree.overscroll(scroll) != 0.0;
        assert_eq!(pulled, expected, "{look:?} {mode:?} {n} rows");
        f.lift();
        drop(f);
    }
}

#[test]
fn a_touch_catches_a_spring_and_taps_nothing() {
    let mut f = Fixture::new(Look::Cupertino, 30, Overscroll::Automatic);
    let scroll = f.scroll_at(200.0, 400.0);
    f.pull((200.0, 100.0), (0.0, 200.0));
    f.lift();
    f.tick(0.05);
    let caught = f.app.cx.tree.overscroll(scroll);
    assert!(caught < -1.0, "{caught}");
    // A tap on row 3 while it springs back.
    let row = f.row(3);
    f.app.pointer_down(200.0, row.y + 25.0);
    f.tick(0.1);
    let held = f.app.cx.tree.overscroll(scroll);
    assert!(
        (held - caught).abs() < 0.01,
        "held where caught: {held} {caught}"
    );
    f.app.pointer_up(200.0, row.y + 25.0);
    f.tick(1.0);
    assert!(f.taps.borrow().is_empty(), "{:?}", f.taps.borrow());
    assert_eq!(f.app.cx.tree.overscroll(scroll), 0.0, "then it goes back");
}

#[test]
fn a_strip_at_its_end_bounces_itself() {
    let taps: Taps = Rc::default();
    let t = taps.clone();
    let mut f = Fixture::with(Look::Cupertino, taps, move || {
        scroll(vstack((
            scroll(hstack(for_each(
                0..10,
                |i| *i,
                |i| text(format!("Card {i}")).width(100.0).height(50.0),
            )))
            .axis(Axis::Horizontal),
            rows(30, t.clone()),
        )))
        .fill_max_size()
    });
    let strip = f.scroll_at(200.0, 25.0);
    let page = f.scroll_at(200.0, 400.0);
    assert_ne!(strip, page);
    f.pull((200.0, 25.0), (150.0, 0.0));
    assert!(f.app.cx.tree.overscroll(strip) < -1.0, "the strip bounces");
    assert_eq!(f.app.cx.tree.overscroll(page), 0.0);
    f.lift();
}

#[test]
fn the_offset_state_stays_in_range_and_setting_it_drops_the_bounce() {
    let offset = State::new(0.0f32);
    let seen = Rc::new(Cell::new(0.0f32));
    let s = seen.clone();
    let taps: Taps = Rc::default();
    let mut f = Fixture::with(Look::Cupertino, taps, move || {
        let s = s.clone();
        scroll(vstack((
            text("Header").height(50.0).scroll_effect(move |phase| {
                s.set(phase.overscroll);
                VisualEffect::IDENTITY
            }),
            rows(30, Rc::default()),
        )))
        .scroll_offset(offset)
        .fill_max_size()
    });
    let scroll = f.scroll_at(200.0, 400.0);
    f.pull((200.0, 100.0), (0.0, 200.0));
    f.app.frame();
    assert_eq!(offset.get(), 0.0, "never below 0");
    assert!(
        seen.get() < -1.0,
        "the phase sees the bounce: {}",
        seen.get()
    );

    offset.set(300.0);
    f.app.frame();
    assert_eq!(f.app.cx.tree.overscroll(scroll), 0.0, "dropped");
    assert_eq!(f.app.cx.tree.scroll_offset(scroll), 300.0);
    // Held still, then lifted: no fling.
    f.clock.set(f.clock.get() + 0.2);
    f.lift();
    f.tick(1.0);
    assert_eq!(f.app.cx.tree.scroll_offset(scroll), 300.0);
}

#[test]
fn cupertino_refresh_measures_its_threshold_on_the_bounce() {
    for (by, refreshes) in [(100.0, false), (200.0, true)] {
        let started = Rc::new(Cell::new(false));
        let s = started.clone();
        let taps: Taps = Rc::default();
        let mut f = Fixture::with(Look::Cupertino, taps, move || {
            let s = s.clone();
            list(0..30, |i| *i, |i| text(format!("Row {i}")).height(50.0)).refreshable(move || {
                let s = s.clone();
                async move {
                    s.set(true);
                    std::future::pending::<()>().await
                }
            })
        });
        let top = f.row(0).y;
        f.pull((200.0, 100.0), (0.0, by));
        // Held still, then lifted.
        f.clock.set(f.clock.get() + 0.2);
        f.lift();
        f.tick(1.0);
        f.tick(0.1);
        assert_eq!(started.get(), refreshes, "pulled {by}");
        let rest = f.row(0).y - top;
        let expected = if refreshes { 56.0 } else { 0.0 };
        assert!(
            (rest - expected).abs() < 0.5,
            "pulled {by}: rests at {rest}"
        );
        drop(f);
    }
}
