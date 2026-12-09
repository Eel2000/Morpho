//! `navigation_stack`: pushing and popping screens, their bars, back, the
//! transitions and the iOS edge swipe.

use std::cell::Cell;
use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

/// What is drawn, by text; a line icon (the back arrow or chevron) is
/// named `BACK`, with the box around its strokes.
fn texts(list: &DisplayList) -> Vec<(String, Rect)> {
    list.commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text { text, rect, .. } if !text.is_empty() => Some((text.clone(), *rect)),
            DrawCmd::StrokePath { paths, .. } => {
                let points = paths.iter().flatten();
                let (mut x0, mut y0) = (f32::MAX, f32::MAX);
                let (mut x1, mut y1) = (f32::MIN, f32::MIN);
                for &(x, y) in points {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                }
                Some((BACK.to_string(), Rect::new(x0, y0, x1 - x0, y1 - y0)))
            }
            _ => None,
        })
        .collect()
}

const BACK: &str = "BACK";

fn find(list: &DisplayList, wanted: &str) -> Rect {
    texts(list)
        .into_iter()
        .find(|(t, _)| t == wanted)
        .unwrap_or_else(|| panic!("{wanted} is drawn in {:?}", names(list)))
        .1
}

fn names(list: &DisplayList) -> Vec<String> {
    texts(list).into_iter().map(|(t, _)| t).collect()
}

fn drawn(list: &DisplayList, wanted: &str) -> bool {
    texts(list).iter().any(|(t, _)| t == wanted)
}

fn tap(app: &mut App, rect: Rect) {
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
}

#[derive(Clone, Debug, PartialEq)]
enum Route {
    Detail(u32),
    Settings,
}

/// The root screen: a title, a counter of its own and a button that pushes.
fn home() -> impl View {
    component(|| {
        let nav = use_navigator::<Route>();
        let taps = state(0u32);
        vstack((
            text(format!("Home {}", taps.get())),
            button("Tap home", move || taps.update(|n| *n += 1)),
            button("Open 7", move || nav.push(Route::Detail(7))),
        ))
        .navigation_title("Inbox")
    })
}

/// A pushed screen: a counter, a button that pushes Settings, one that
/// pops, and a toolbar action.
fn detail(id: u32, saved: Rc<Cell<u32>>) -> impl View {
    component(move || {
        let nav = use_navigator::<Route>();
        let count = state(0u32);
        let saved = saved.clone();
        vstack((
            text(format!("Detail {id}")),
            text(format!("count {}", count.get())),
            button("More", move || count.update(|n| *n += 1)),
            button("Settings", move || nav.push(Route::Settings)),
            button("Close", move || {
                nav.pop();
            }),
        ))
        .navigation_title(format!("Item {id}"))
        .toolbar([button("Save", move || saved.set(saved.get() + 1))])
    })
}

struct Fixture {
    app: App,
    path: State<Vec<Route>>,
    saved: Rc<Cell<u32>>,
    clock: Rc<Cell<f64>>,
}

impl Fixture {
    fn new(look: Look) -> Self {
        set_look(look);
        let slot = Rc::new(Cell::new(None));
        let saved = Rc::new(Cell::new(0));
        let (s, sv) = (slot.clone(), saved.clone());
        let view = component(move || {
            let path = state(Vec::<Route>::new());
            s.set(Some(path));
            let sv = sv.clone();
            navigation_stack(home())
                .destination(move |route: Route| match route {
                    Route::Detail(id) => detail(id, sv.clone()).any(),
                    Route::Settings => text("Settings page").navigation_title("Settings").any(),
                })
                .path(path)
        });
        let mut app = App::new(view, Rc::new(FixedWidthText));
        app.resize(Size::new(400.0, 800.0));
        let clock = Rc::new(Cell::new(0.0));
        let c = clock.clone();
        app.set_clock(move || c.get());
        app.frame();
        Fixture {
            app,
            path: slot.get().unwrap(),
            saved,
            clock,
        }
    }

    /// A frame after every transition has ended.
    fn settle(&mut self) -> DisplayList {
        self.app.frame();
        self.clock.set(self.clock.get() + 1.0);
        self.app.frame()
    }

    /// The first frame of a change (it starts the transition), then one
    /// `t` seconds in.
    fn at(&mut self, t: f64) -> DisplayList {
        self.app.frame();
        self.clock.set(self.clock.get() + t);
        self.app.frame()
    }

    fn tap(&mut self, label: &str) {
        let list = self.settle();
        tap(&mut self.app, find(&list, label));
    }
}

#[test]
fn the_root_screen_has_its_title_and_no_back_button() {
    let mut f = Fixture::new(Look::Material);
    let list = f.settle();
    assert!(drawn(&list, "Inbox"), "{:?}", names(&list));
    assert!(drawn(&list, "Home 0"));
    assert!(!drawn(&list, BACK));
    // The title is under the bar's top, the screen under the bar.
    assert!(find(&list, "Home 0").y >= 64.0);
    assert!(!f.app.wants_back());
}

#[test]
fn pushing_shows_the_screen_under_a_bar_with_a_back_arrow() {
    let mut f = Fixture::new(Look::Material);
    f.tap("Open 7");
    let list = f.settle();
    assert_eq!(f.path.get(), vec![Route::Detail(7)]);
    assert!(drawn(&list, "Item 7"));
    assert!(drawn(&list, "Detail 7"));
    assert!(drawn(&list, BACK));
    assert!(drawn(&list, "Save"));
    // The root screen is covered: hidden, not torn down.
    assert!(!drawn(&list, "Home 0"));
    assert!(!drawn(&list, "Inbox"));
    assert!(f.app.wants_back());
}

#[test]
fn a_quick_double_tap_on_a_row_pushes_one_screen() {
    let mut f = Fixture::new(Look::Material);
    let open = find(&f.settle(), "Open 7");
    // Both taps land before a frame starts the push (a slow frame).
    tap(&mut f.app, open);
    tap(&mut f.app, open);
    f.settle();
    assert_eq!(f.path.get(), vec![Route::Detail(7)]);
    // One back is home again.
    assert!(f.app.back());
    f.settle();
    assert!(f.path.get().is_empty());
    assert!(!f.app.wants_back());
}

#[test]
fn the_back_arrow_pops_and_covered_screens_keep_their_state() {
    let mut f = Fixture::new(Look::Material);
    f.tap("Tap home");
    f.tap("Tap home");
    f.tap("Open 7");
    f.tap("More");
    assert!(drawn(&f.settle(), "count 1"));
    // Settings over it, then back: the detail screen is as it was.
    f.tap("Settings");
    let list = f.settle();
    assert!(drawn(&list, "Settings page"));
    assert!(!drawn(&list, "count 1"));
    f.tap(BACK);
    assert!(drawn(&f.settle(), "count 1"));
    f.tap(BACK);
    let list = f.settle();
    assert!(drawn(&list, "Home 2"), "{:?}", names(&list));
    assert!(f.path.get().is_empty());
}

#[test]
fn a_popped_screen_is_torn_down() {
    let mut f = Fixture::new(Look::Material);
    f.tap("Open 7");
    f.tap("More");
    f.tap("Close");
    f.settle();
    f.tap("Open 7");
    let list = f.settle();
    assert!(drawn(&list, "count 0"), "a new screen: {:?}", names(&list));
}

#[test]
fn back_pops_one_screen_then_leaves_it_to_the_system() {
    let mut f = Fixture::new(Look::Material);
    f.path.set(vec![Route::Detail(1), Route::Detail(2)]);
    let list = f.settle();
    assert!(drawn(&list, "Detail 2"));
    assert!(f.app.back());
    assert!(drawn(&f.settle(), "Detail 1"));
    assert!(f.app.back());
    assert!(drawn(&f.settle(), "Home 0"));
    assert!(!f.app.back(), "nothing left to pop");
    assert!(!f.app.wants_back());
}

#[test]
fn back_closes_a_sheet_before_popping_the_stack_under_it() {
    set_look(Look::Material);
    let show = Rc::new(Cell::new(None));
    let s = show.clone();
    let view = component(move || {
        let open = state(false);
        s.set(Some(open));
        navigation_stack(home())
            .destination(|route: Route| text(format!("{route:?}")).any())
            .sheet(open, || text("Sheet"))
    });
    let mut app = App::new(view, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app.frame();
    let list = app.frame();
    tap(&mut app, find(&list, "Open 7"));
    app.frame();
    let open = show.get().unwrap();
    open.set(true);
    app.frame();
    assert!(app.back());
    assert!(!open.get(), "the sheet closed first");
    app.frame();
    assert!(app.back(), "then the stack pops");
}

#[test]
fn the_toolbar_runs_its_actions() {
    let mut f = Fixture::new(Look::Material);
    f.tap("Open 7");
    f.tap("Save");
    assert_eq!(f.saved.get(), 1);
}

#[test]
fn a_material_push_slides_in_from_the_end_fading_and_takes_no_taps() {
    let mut f = Fixture::new(Look::Material);
    let settled_x = {
        f.tap("Open 7");
        let x = find(&f.settle(), "Detail 7").x;
        f.app.back();
        f.settle();
        x
    };
    f.tap("Open 7");
    let list = f.at(0.15);
    let mid = find(&list, "Detail 7");
    assert!(mid.x > settled_x && mid.x < settled_x + 30.0, "{mid:?}");
    let faded = list
        .commands()
        .iter()
        .any(|c| matches!(c, DrawCmd::PushLayer { opacity, .. } if *opacity < 1.0));
    assert!(faded);
    // Mid-transition, taps do nothing.
    tap(&mut f.app, find(&list, "More"));
    let list = f.settle();
    assert!(drawn(&list, "count 0"));
    assert_eq!(find(&list, "Detail 7").x, settled_x);
}

#[test]
fn ios_pushes_from_the_right_edge_with_the_previous_title_on_back() {
    let mut f = Fixture::new(Look::Cupertino);
    f.tap("Open 7");
    let list = f.at(0.1);
    let mid = find(&list, "Detail 7");
    assert!(mid.x > 100.0, "still coming in from the right: {mid:?}");
    let list = f.settle();
    assert!(find(&list, "Detail 7").x < 50.0);
    // The chevron, then the previous screen's title.
    let (chevron, label) = (find(&list, BACK), find(&list, "Inbox"));
    assert!(
        chevron.x < 20.0 && chevron.x + chevron.width < label.x,
        "{chevron:?} {label:?}"
    );
    assert!((chevron.y + chevron.height / 2.0 - (label.y + label.height / 2.0)).abs() < 2.0);
    // The title is centred.
    let title = find(&list, "Item 7");
    assert!(title.width > 100.0, "spans the bar to centre its text");
}

#[test]
fn an_edge_swipe_past_half_pops_and_a_short_one_slides_back() {
    let mut f = Fixture::new(Look::Cupertino);
    f.tap("Open 7");
    let settled = find(&f.settle(), "Detail 7").x;

    // A short swipe: the screen follows the finger, then slides back.
    f.app.pointer_down(5.0, 400.0);
    f.app.pointer_move(40.0, 400.0);
    f.app.pointer_move(105.0, 400.0);
    let list = f.app.frame();
    let dragged = find(&list, "Detail 7").x;
    assert!(
        (dragged - settled - 100.0).abs() < 1.0,
        "{dragged} vs {settled}"
    );
    assert!(drawn(&list, "Home 0"), "the screen below shows");
    f.app.pointer_up(105.0, 400.0);
    let list = f.settle();
    assert_eq!(f.path.get().len(), 1);
    assert_eq!(find(&list, "Detail 7").x, settled);

    // Past half: it pops, carrying on from where the finger left it.
    f.app.pointer_down(5.0, 400.0);
    f.app.pointer_move(40.0, 400.0);
    f.app.pointer_move(255.0, 400.0);
    f.app.frame();
    f.app.pointer_up(255.0, 400.0);
    let list = f.app.frame();
    assert!(f.path.get().is_empty());
    let leaving = find(&list, "Detail 7").x;
    assert!(leaving >= settled + 249.0, "no jump back: {leaving}");
    let list = f.settle();
    assert!(!drawn(&list, "Detail 7"));
    assert!(drawn(&list, "Home 0"));
}

#[test]
fn the_edge_swipe_is_ios_only_and_starts_at_the_edge() {
    let mut f = Fixture::new(Look::Material);
    f.tap("Open 7");
    f.settle();
    f.app.pointer_down(5.0, 400.0);
    f.app.pointer_move(250.0, 400.0);
    f.app.pointer_up(250.0, 400.0);
    f.settle();
    assert_eq!(f.path.get().len(), 1, "Material: no edge swipe");
    // One app per thread at a time: they share the runtime.
    drop(f);

    let mut f = Fixture::new(Look::Cupertino);
    f.tap("Open 7");
    f.settle();
    f.app.pointer_down(60.0, 400.0);
    f.app.pointer_move(300.0, 400.0);
    f.app.pointer_up(300.0, 400.0);
    f.settle();
    assert_eq!(f.path.get().len(), 1, "not from the edge");
}

#[test]
fn a_reactive_title_updates_the_bar() {
    set_look(Look::Material);
    let slot = Rc::new(Cell::new(None));
    let s = slot.clone();
    let view = component(move || {
        let n = state(1u32);
        s.set(Some(n));
        navigation_stack(component(move || {
            text("Root").navigation_title(format!("Page {}", n.get()))
        }))
        .destination(|_: Route| text("x").any())
    });
    let mut app = App::new(view, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app.frame();
    assert!(drawn(&app.frame(), "Page 1"));
    slot.get().unwrap().set(2);
    app.frame();
    let list = app.frame();
    assert!(drawn(&list, "Page 2"), "{:?}", names(&list));
}

#[test]
#[should_panic(expected = "no navigation_stack")]
fn use_navigator_outside_a_stack_panics() {
    let view = component(|| {
        let _ = use_navigator::<Route>();
        text("x")
    });
    let _app = App::new(view, Rc::new(FixedWidthText));
}

#[test]
fn a_lazy_row_finds_the_navigator() {
    set_look(Look::Material);
    let view = component(|| {
        navigation_stack(scroll(lazy_vstack(
            vec![1u32, 2, 3],
            |n| *n,
            |n| {
                component(move || {
                    let nav = use_navigator::<Route>();
                    button(format!("Row {n}"), move || nav.push(Route::Detail(n)))
                })
            },
        )))
        .destination(|route: Route| text(format!("{route:?}")).any())
    });
    let mut app = App::new(view, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    let clock = Rc::new(Cell::new(0.0));
    let c = clock.clone();
    app.set_clock(move || c.get());
    app.frame();
    let list = app.frame();
    tap(&mut app, find(&list, "Row 2"));
    app.frame();
    clock.set(1.0);
    let list = app.frame();
    assert!(drawn(&list, "Detail(2)"), "{:?}", names(&list));
}
