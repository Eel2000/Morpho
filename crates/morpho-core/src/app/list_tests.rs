//! `list`: lazy rows, swipe actions, separators and pull to refresh.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

fn find(list: &DisplayList, wanted: &str) -> Option<Rect> {
    list.commands().iter().find_map(|cmd| match cmd {
        DrawCmd::Text { text, rect, .. } if text == wanted => Some(*rect),
        _ => None,
    })
}

fn shown(list: &DisplayList, wanted: &str) -> bool {
    find(list, wanted).is_some()
}

type Log = Rc<RefCell<Vec<String>>>;

/// A future that completes once `open` is called.
#[derive(Clone, Default)]
struct Gate(Rc<RefCell<(bool, Option<Waker>)>>);

impl Gate {
    fn open(&self) {
        let mut g = self.0.borrow_mut();
        g.0 = true;
        if let Some(w) = g.1.take() {
            w.wake();
        }
    }

    fn wait(&self) -> impl Future<Output = ()> {
        let gate = self.clone();
        std::future::poll_fn(move |cx: &mut Context<'_>| {
            let mut g = gate.0.borrow_mut();
            if g.0 {
                Poll::Ready(())
            } else {
                g.1 = Some(cx.waker().clone());
                Poll::Pending
            }
        })
    }
}

struct Fixture {
    app: App,
    clock: Rc<Cell<f64>>,
    log: Log,
}

/// How a test list is set up.
#[derive(Clone, Copy)]
struct Setup {
    rows: usize,
    /// The first action is destructive (a full swipe runs it).
    destructive: bool,
    refresh: bool,
    separators: Option<bool>,
}

const SETUP: Setup = Setup {
    rows: 30,
    destructive: true,
    refresh: false,
    separators: None,
};

impl Fixture {
    fn new(look: Look, setup: Setup, gate: Gate) -> Self {
        set_look(look);
        let log: Log = Rc::default();
        let l = log.clone();
        let view = component(move || {
            let (l1, l2, l3) = (l.clone(), l.clone(), l.clone());
            let gate = gate.clone();
            let mut view = list(
                0..setup.rows,
                |i| *i,
                move |i| {
                    let l = l1.clone();
                    text(format!("Row {i}"))
                        .padding(16.0)
                        .fill_max_width()
                        .clickable(move || l.borrow_mut().push(format!("tap {i}")))
                },
            )
            .swipe_actions(move |i| {
                let i = *i;
                let (a, b) = (l2.clone(), l2.clone());
                let delete = button("Delete", move || a.borrow_mut().push(format!("delete {i}")));
                let delete = if setup.destructive {
                    delete.role(Role::Destructive)
                } else {
                    delete
                };
                [
                    delete,
                    button("Flag", move || b.borrow_mut().push(format!("flag {i}"))),
                ]
            });
            if let Some(on) = setup.separators {
                view = view.separators(on);
            }
            if setup.refresh {
                view = view.refreshable(move || {
                    let (l, gate) = (l3.clone(), gate.clone());
                    async move {
                        l.borrow_mut().push("refresh".into());
                        gate.wait().await;
                        l.borrow_mut().push("refreshed".into());
                    }
                });
            }
            view
        });
        let mut app = App::new(view, Rc::new(FixedWidthText));
        app.resize(Size::new(400.0, 800.0));
        let clock = Rc::new(Cell::new(0.0));
        let c = clock.clone();
        app.set_clock(move || c.get());
        app.frame();
        Fixture { app, clock, log }
    }

    fn settle(&mut self) -> DisplayList {
        self.app.frame();
        self.clock.set(self.clock.get() + 1.0);
        self.app.frame()
    }

    /// Drags from `from` by (dx, dy) over half a second in ten steps, then
    /// lifts. Returns the frame drawn just before the release.
    fn drag(&mut self, from: (f32, f32), by: (f32, f32)) -> DisplayList {
        let (x, y) = from;
        self.app.pointer_down(x, y);
        for i in 1..=10 {
            self.clock.set(self.clock.get() + 0.05);
            let t = i as f32 / 10.0;
            self.app.pointer_move(x + by.0 * t, y + by.1 * t);
        }
        // Held still, so the release is slow.
        self.clock.set(self.clock.get() + 0.2);
        self.app.pointer_move(x + by.0, y + by.1);
        let held = self.app.frame();
        self.app.pointer_up(x + by.0, y + by.1);
        held
    }

    fn tap(&mut self, x: f32, y: f32) {
        self.app.pointer_down(x, y);
        self.app.pointer_up(x, y);
        self.app.frame();
    }

    fn row_y(&mut self, i: usize) -> f32 {
        let frame = self.app.frame();
        let r = find(&frame, &format!("Row {i}")).expect("the row is drawn");
        r.y + r.height / 2.0
    }

    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

#[test]
fn a_list_builds_only_the_rows_near_the_screen() {
    let mut f = Fixture::new(
        Look::Material,
        Setup {
            rows: 1000,
            ..SETUP
        },
        Gate::default(),
    );
    let frame = f.app.frame();
    assert!(shown(&frame, "Row 0"));
    assert!(!shown(&frame, "Row 999"));
    // Actions stay hidden under their rows.
    assert!(!shown(&frame, "Delete"));
}

#[test]
fn a_drag_to_the_left_opens_a_row_and_a_tap_on_an_action_runs_it() {
    let mut f = Fixture::new(Look::Material, SETUP, Gate::default());
    let y = f.row_y(0);
    let x0 = find(&f.app.frame(), "Row 0").unwrap().x;
    f.drag((300.0, y), (-120.0, 0.0));
    let open = f.settle();
    let delete = find(&open, "Delete").expect("the actions show");
    assert!(shown(&open, "Flag"));
    // The row moved left by the actions' width; Delete is at the trailing
    // end, Flag before it.
    let moved = find(&open, "Row 0").unwrap().x;
    assert!(moved < x0 - 50.0, "{moved} vs {x0}");
    assert!(delete.x > find(&open, "Flag").unwrap().x);
    // No tap on the row.
    assert!(f.log().is_empty(), "{:?}", f.log());

    f.tap(delete.x + 4.0, delete.y + 4.0);
    assert_eq!(f.log(), ["delete 0"]);
    let closed = f.settle();
    assert!(!shown(&closed, "Delete"));
    assert_eq!(find(&closed, "Row 0").unwrap().x, x0);
}

#[test]
fn a_short_drag_closes_again() {
    let mut f = Fixture::new(Look::Material, SETUP, Gate::default());
    let y = f.row_y(0);
    f.drag((300.0, y), (-30.0, 0.0));
    assert!(!shown(&f.settle(), "Delete"));
}

#[test]
fn a_vertical_drag_scrolls_and_does_not_swipe() {
    let mut f = Fixture::new(Look::Material, SETUP, Gate::default());
    let y = f.row_y(5);
    let held = f.drag((300.0, y), (-20.0, -200.0));
    assert!(!shown(&held, "Delete"));
    let after = f.settle();
    assert!(find(&after, "Row 5").unwrap().y < y - 150.0);
    assert!(f.log().is_empty());
}

#[test]
fn a_touch_elsewhere_closes_the_open_row_and_taps_nothing() {
    let mut f = Fixture::new(Look::Material, SETUP, Gate::default());
    let y0 = f.row_y(0);
    let y3 = f.row_y(3);
    f.drag((300.0, y0), (-120.0, 0.0));
    assert!(shown(&f.settle(), "Delete"));
    f.tap(100.0, y3);
    assert!(f.log().is_empty(), "{:?}", f.log());
    assert!(!shown(&f.settle(), "Delete"));
    // The next tap is a tap.
    f.tap(100.0, y3);
    assert_eq!(f.log(), ["tap 3"]);
}

#[test]
fn opening_a_row_closes_the_one_that_was_open() {
    let mut f = Fixture::new(Look::Material, SETUP, Gate::default());
    let (y0, y2) = (f.row_y(0), f.row_y(2));
    f.drag((300.0, y0), (-120.0, 0.0));
    f.settle();
    f.drag((300.0, y2), (-120.0, 0.0));
    let frame = f.settle();
    let deletes = frame
        .commands()
        .iter()
        .filter(|c| matches!(c, DrawCmd::Text { text, .. } if text == "Delete"))
        .count();
    assert_eq!(deletes, 1);
    let delete = find(&frame, "Delete").unwrap();
    assert!((delete.y + delete.height / 2.0 - y2).abs() < 10.0);
}

#[test]
fn a_full_swipe_runs_a_destructive_first_action() {
    let mut f = Fixture::new(Look::Cupertino, SETUP, Gate::default());
    let y = f.row_y(1);
    f.drag((390.0, y), (-330.0, 0.0));
    assert_eq!(f.log(), ["delete 1"]);
    // The action did not remove the row: it comes back.
    let frame = f.settle();
    f.settle();
    assert!(
        !shown(&f.app.frame(), "Delete"),
        "{:?}",
        find(&frame, "Delete")
    );
}

#[test]
fn without_a_destructive_first_action_a_long_drag_only_opens() {
    let mut f = Fixture::new(
        Look::Material,
        Setup {
            destructive: false,
            ..SETUP
        },
        Gate::default(),
    );
    let y = f.row_y(1);
    f.drag((390.0, y), (-330.0, 0.0));
    assert!(f.log().is_empty());
    assert!(shown(&f.settle(), "Delete"));
}

fn spinner_drawn(frame: &DisplayList) -> bool {
    frame
        .commands()
        .iter()
        .any(|c| matches!(c, DrawCmd::StrokePath { .. }))
}

#[test]
fn pulling_down_past_the_threshold_refreshes_until_the_future_completes() {
    let gate = Gate::default();
    let setup = Setup {
        refresh: true,
        ..SETUP
    };
    let mut f = Fixture::new(Look::Material, setup, gate.clone());
    assert!(!spinner_drawn(&f.app.frame()));
    let held = f.drag((200.0, 100.0), (0.0, 300.0));
    assert!(spinner_drawn(&held), "the indicator shows while pulled");
    let refreshing = f.settle();
    assert_eq!(f.log(), ["refresh"]);
    assert!(
        spinner_drawn(&refreshing),
        "it stays while the refresh runs"
    );
    // Material: the rows stay where they were.
    let y0 = find(&refreshing, "Row 0").unwrap().y;
    assert!(y0 < 30.0, "{y0}");

    gate.open();
    f.app.frame();
    assert_eq!(f.log(), ["refresh", "refreshed"]);
    assert!(!spinner_drawn(&f.settle()));
}

#[test]
fn a_short_pull_goes_back_without_refreshing() {
    let setup = Setup {
        refresh: true,
        ..SETUP
    };
    let mut f = Fixture::new(Look::Material, setup, Gate::default());
    f.drag((200.0, 100.0), (0.0, 60.0));
    assert!(!spinner_drawn(&f.settle()));
    assert!(f.log().is_empty());
}

#[test]
fn on_cupertino_the_pull_moves_the_rows_down() {
    let gate = Gate::default();
    let setup = Setup {
        refresh: true,
        ..SETUP
    };
    let mut f = Fixture::new(Look::Cupertino, setup, gate.clone());
    let before = f.row_y(0);
    f.drag((200.0, 100.0), (0.0, 300.0));
    let refreshing = f.settle();
    let during = find(&refreshing, "Row 0").unwrap();
    assert!(during.y + during.height / 2.0 > before + 40.0);
    gate.open();
    f.app.frame();
    f.settle();
    assert!((f.row_y(0) - before).abs() < 0.5);
}

#[test]
fn a_pull_works_when_the_rows_fit() {
    let setup = Setup {
        rows: 3,
        refresh: true,
        ..SETUP
    };
    let mut f = Fixture::new(Look::Material, setup, Gate::default());
    f.drag((200.0, 100.0), (0.0, 300.0));
    // The refresh's future first runs in the next frame.
    f.app.frame();
    assert_eq!(f.log(), ["refresh"]);
}

fn hairlines(frame: &DisplayList) -> usize {
    frame
        .commands()
        .iter()
        .filter(|c| {
            // iOS's separator, or Material's divider (outline variant).
            matches!(c, DrawCmd::FillRect { color, rect }
                if (*color == Color::rgb(0xC6, 0xC6, 0xC8) || *color == Color::rgb(0xCA, 0xC4, 0xD0))
                    && rect.height <= 1.0)
        })
        .count()
}

#[test]
fn cupertino_lists_have_separators_between_rows_and_material_ones_none() {
    // One app at a time: apps on one thread share its runtime, and a look
    // change reaches every component that reads the colours.
    let three = Setup { rows: 3, ..SETUP };
    let mut f = Fixture::new(Look::Cupertino, three, Gate::default());
    assert_eq!(hairlines(&f.app.frame()), 2);
    drop(f);
    let mut f = Fixture::new(Look::Material, three, Gate::default());
    assert_eq!(hairlines(&f.app.frame()), 0);
    drop(f);
    let mut f = Fixture::new(
        Look::Material,
        Setup {
            separators: Some(true),
            ..three
        },
        Gate::default(),
    );
    assert_eq!(hairlines(&f.app.frame()), 2);
}
