//! Sheets, alerts, confirmation dialogs and `any()`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

fn texts(list: &DisplayList) -> Vec<(String, Rect)> {
    list.commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text { text, rect, .. } if !text.is_empty() => Some((text.clone(), *rect)),
            _ => None,
        })
        .collect()
}

fn find(list: &DisplayList, wanted: &str) -> Rect {
    texts(list)
        .into_iter()
        .find(|(t, _)| t == wanted)
        .unwrap_or_else(|| panic!("{wanted} is drawn"))
        .1
}

fn drawn(list: &DisplayList, wanted: &str) -> bool {
    texts(list).iter().any(|(t, _)| t == wanted)
}

fn tap(app: &mut App, rect: Rect) {
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
}

/// A root view, a `show` state handed to the test, and a clock moved far
/// enough each frame for transitions to end.
struct Fixture {
    app: App,
    show: State<bool>,
    log: Rc<RefCell<Vec<&'static str>>>,
    clock: Rc<Cell<f64>>,
}

impl Fixture {
    fn new<V: View>(
        look: Look,
        root: impl Fn(State<bool>, Rc<RefCell<Vec<&'static str>>>) -> V + 'static,
    ) -> Self {
        set_look(look);
        let slot = Rc::new(Cell::new(None));
        let log = Rc::new(RefCell::new(Vec::new()));
        let (s, l) = (slot.clone(), log.clone());
        let view = component(move || {
            let show = state(false);
            s.set(Some(show));
            root(show, l.clone())
        });
        let mut app = App::new(view, Rc::new(FixedWidthText));
        app.resize(Size::new(400.0, 800.0));
        let clock = Rc::new(Cell::new(0.0));
        let c = clock.clone();
        app.set_clock(move || c.get());
        app.frame();
        Fixture {
            app,
            show: slot.get().unwrap(),
            log,
            clock,
        }
    }

    /// A frame after every transition has ended.
    fn settle(&mut self) -> DisplayList {
        self.app.frame();
        self.clock.set(self.clock.get() + 1.0);
        self.app.frame()
    }
}

fn sheet_root(show: State<bool>, _: Rc<RefCell<Vec<&'static str>>>) -> impl View {
    vstack((text("Page"), spacer())).sheet(show, || text("In the sheet").padding(16.0))
}

#[test]
fn a_sheet_rises_to_the_bottom_and_closes_on_a_tap_above_it() {
    let mut f = Fixture::new(Look::Material, sheet_root);
    f.app.set_safe_area(Insets {
        bottom: 24.0,
        ..Insets::default()
    });
    assert!(!drawn(&f.settle(), "In the sheet"));
    f.show.set(true);
    let list = f.settle();
    let content = find(&list, "In the sheet");
    // Above the navigation bar: 16 of padding, then 24 of safe area.
    assert!(
        (content.y + content.height + 16.0 - 776.0).abs() < 0.5,
        "{content:?}"
    );
    // The sheet's colour reaches the window's bottom edge.
    let surface = list.commands().iter().any(|c| match c {
        DrawCmd::FillRect { rect, color } => {
            *color == Color::rgb(0xF7, 0xF2, 0xFA) && (rect.y + rect.height - 800.0).abs() < 0.5
        }
        _ => false,
    });
    assert!(surface, "the filler covers the navigation bar");

    // On the sheet: nothing happens.
    tap(&mut f.app, content);
    assert!(f.show.get());
    // Above it: closed.
    tap(&mut f.app, Rect::new(200.0, 100.0, 1.0, 1.0));
    assert!(!f.show.get());
    assert!(!drawn(&f.settle(), "In the sheet"));
}

#[test]
fn back_closes_a_sheet() {
    let mut f = Fixture::new(Look::Cupertino, sheet_root);
    f.show.set(true);
    f.settle();
    assert!(f.app.wants_back());
    assert!(f.app.back());
    assert!(!f.show.get());
    f.settle();
    assert!(!f.app.wants_back());
}

#[test]
fn a_sheet_slides_up_from_below_the_window() {
    let mut f = Fixture::new(Look::Material, sheet_root);
    f.show.set(true);
    let first = find(&f.app.frame(), "In the sheet");
    assert!(first.y >= 800.0, "starts below the window: {first:?}");
    f.clock.set(0.2);
    let mid = find(&f.app.frame(), "In the sheet");
    f.clock.set(1.0);
    let rest = find(&f.app.frame(), "In the sheet");
    assert!(
        rest.y < mid.y && mid.y < first.y,
        "{first:?} {mid:?} {rest:?}"
    );
}

fn alert_root(show: State<bool>, log: Rc<RefCell<Vec<&'static str>>>) -> impl View {
    let (l1, l2) = (log.clone(), log.clone());
    text("Page")
        .alert(
            show,
            "Delete this task?",
            [
                button("Cancel", move || l1.borrow_mut().push("cancel")).role(Role::Cancel),
                button("Delete", move || l2.borrow_mut().push("delete")).role(Role::Destructive),
            ],
        )
        .message("This cannot be undone.")
}

#[test]
fn a_material_alert_shows_its_title_message_and_cancel_before_the_action() {
    let mut f = Fixture::new(Look::Material, alert_root);
    f.show.set(true);
    let list = f.settle();
    let order: Vec<_> = texts(&list).into_iter().map(|(t, _)| t).collect();
    assert_eq!(
        order,
        [
            "Page",
            "Delete this task?",
            "This cannot be undone.",
            "Cancel",
            "Delete"
        ]
    );
    let (delete, cancel) = (find(&list, "Delete"), find(&list, "Cancel"));
    assert!((cancel.y - delete.y).abs() < 0.5, "one row");
    assert!(delete.x > cancel.x, "the confirming action at the end");
    let title = find(&list, "Delete this task?");
    assert!(
        title.x < delete.x,
        "the title starts at the dialog's left edge"
    );
}

#[test]
fn an_alert_button_closes_the_alert_and_runs() {
    let mut f = Fixture::new(Look::Material, alert_root);
    f.show.set(true);
    let delete = find(&f.settle(), "Delete");
    tap(&mut f.app, delete);
    assert!(!f.show.get());
    assert_eq!(*f.log.borrow(), ["delete"]);
    assert!(!drawn(&f.settle(), "Delete"));
}

#[test]
fn the_scrim_does_not_close_an_alert_but_back_cancels_it() {
    let mut f = Fixture::new(Look::Material, alert_root);
    f.show.set(true);
    f.settle();
    tap(&mut f.app, Rect::new(10.0, 10.0, 1.0, 1.0));
    assert!(f.show.get());
    assert!(f.log.borrow().is_empty());
    assert!(f.app.back());
    assert!(!f.show.get());
    assert_eq!(*f.log.borrow(), ["cancel"]);
}

#[test]
fn an_alert_without_cancel_takes_back_and_stays() {
    let mut f = Fixture::new(Look::Material, |show, log| {
        text("Page").alert(
            show,
            "Saved",
            [button("OK", move || log.borrow_mut().push("ok"))],
        )
    });
    f.show.set(true);
    f.settle();
    // Taken, so the system does not leave the app under it, but ignored.
    assert!(f.app.wants_back());
    assert!(f.app.back());
    assert!(f.show.get());
    assert!(f.log.borrow().is_empty());
}

#[test]
fn an_ios_alert_puts_two_buttons_side_by_side_with_cancel_on_the_left() {
    let mut f = Fixture::new(Look::Cupertino, alert_root);
    f.show.set(true);
    let list = f.settle();
    let (delete, cancel) = (find(&list, "Delete"), find(&list, "Cancel"));
    assert!((delete.y - cancel.y).abs() < 0.5, "one row");
    assert!(cancel.x < delete.x, "Cancel on the left");
    let title = find(&list, "Delete this task?");
    let centre = title.x + title.width / 2.0;
    assert!((centre - 200.0).abs() < 1.0, "centred: {title:?}");
}

#[test]
fn an_ios_alert_stacks_three_buttons_with_cancel_at_the_bottom() {
    let mut f = Fixture::new(Look::Cupertino, |show, _| {
        text("Page").alert(
            show,
            "Photo",
            [
                button("Cancel", || {}).role(Role::Cancel),
                button("Save", || {}),
                button("Share", || {}),
            ],
        )
    });
    f.show.set(true);
    let list = f.settle();
    let ys: Vec<f32> = ["Save", "Share", "Cancel"]
        .iter()
        .map(|t| find(&list, t).y)
        .collect();
    assert!(ys[0] < ys[1] && ys[1] < ys[2], "{ys:?}");
}

fn choice_root(show: State<bool>, log: Rc<RefCell<Vec<&'static str>>>) -> impl View {
    let (l1, l2) = (log.clone(), log.clone());
    text("Page").confirmation_dialog(
        show,
        "Share",
        [
            button("Copy link", move || l1.borrow_mut().push("copy")),
            button("Cancel", move || l2.borrow_mut().push("cancel")).role(Role::Cancel),
        ],
    )
}

#[test]
fn a_confirmation_dialog_is_a_sheet_closed_by_a_tap_outside() {
    for look in [Look::Material, Look::Cupertino] {
        let mut f = Fixture::new(look, choice_root);
        f.show.set(true);
        let list = f.settle();
        let copy = find(&list, "Copy link");
        assert!(copy.y > 400.0, "{look:?}: at the bottom, {copy:?}");
        tap(&mut f.app, Rect::new(200.0, 50.0, 1.0, 1.0));
        assert!(!f.show.get(), "{look:?}");
        assert_eq!(*f.log.borrow(), ["cancel"], "{look:?}: dismissing cancels");
    }
}

#[test]
fn a_confirmation_dialog_action_runs() {
    let mut f = Fixture::new(Look::Cupertino, choice_root);
    f.show.set(true);
    let list = f.settle();
    let (copy, cancel) = (find(&list, "Copy link"), find(&list, "Cancel"));
    assert!(cancel.y > copy.y + 57.0, "Cancel apart, below");
    tap(&mut f.app, copy);
    assert_eq!(*f.log.borrow(), ["copy"]);
    assert!(!f.show.get());
}

#[test]
fn any_switches_between_view_types() {
    let slot = Rc::new(Cell::new(None));
    let s = slot.clone();
    let built = Rc::new(Cell::new(0));
    let b = built.clone();
    let root = component(move || {
        let wide = state(false);
        s.set(Some(wide));
        let b = b.clone();
        let inner = component(move || {
            b.set(b.get() + 1);
            text("Inner")
        });
        if wide.get() {
            vstack((inner, text("Wide"))).any()
        } else {
            inner.padding(4.0).any()
        }
    });
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    let first = app.frame();
    assert!(drawn(&first, "Inner"));
    let builds = built.get();
    slot.get().unwrap().set(true);
    let list = app.frame();
    assert!(drawn(&list, "Wide"), "the other branch");
    assert!(built.get() > builds, "a fresh inner component");
}
