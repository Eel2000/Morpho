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
    // The state change, and the button's ripple.
    assert!(requests.get() >= 1, "the host is asked for a frame");
    assert!(app.needs_frame(), "and the app still knows it must draw");
    assert_eq!(texts(&app.frame())[0].0, "Taps: 1");
}

#[test]
fn a_second_tap_before_the_next_frame_is_ignored() {
    let mut app = app(counter());
    let button = texts(&app.frame())[1].1;
    // Two taps before a frame shows the first: the second would act on a
    // screen that is out of date (a row that already pushed a screen).
    tap(&mut app, button);
    tap(&mut app, button);
    assert_eq!(texts(&app.frame())[0].0, "Taps: 1");
    // After the frame, taps count again.
    tap(&mut app, button);
    assert_eq!(texts(&app.frame())[0].0, "Taps: 2");
}

#[test]
fn a_branch_appears_and_layout_follows() {
    let mut app = app(counter());
    let button = texts(&app.frame())[1].1;
    for _ in 0..3 {
        tap(&mut app, button);
        app.frame();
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
fn a_shadow_is_drawn_under_the_box_rounded_and_moved_down() {
    let shade = Color::rgba(0, 0, 0, 40);
    let mut app = app(spacer()
        .size(20.0, 20.0)
        .background(Color::WHITE)
        .shadow(4.0, 2.0, shade)
        .corner_radius(10.0)
        .padding(10.0));
    let list = app.frame();
    let fills: Vec<(Rect, f32, Color)> = list
        .commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::FillRoundRect {
                rect,
                radius,
                color,
            } => Some((*rect, *radius, *color)),
            _ => None,
        })
        .collect();
    let (box_rect, box_radius, box_color) = *fills.last().expect("the background");
    assert_eq!(
        (box_rect, box_radius, box_color),
        (Rect::new(10.0, 10.0, 20.0, 20.0), 10.0, Color::WHITE)
    );
    let rings = &fills[..fills.len() - 1];
    assert_eq!(rings.len(), 4, "one ring per point of blur");
    // Widest first, each spreading past the box and moved 2 down.
    assert_eq!(rings[0].0, Rect::new(6.0, 8.0, 28.0, 28.0));
    assert_eq!(rings[0].1, 14.0);
    assert_eq!(rings[3].0, Rect::new(9.0, 11.0, 22.0, 22.0));
    assert!(rings.iter().all(|(_, _, c)| c.a == 10 && c.r == 0));
}

#[test]
fn a_line_limit_caps_the_lines_text_takes() {
    let mut app = app(vstack((
        text("one\ntwo\nthree").line_limit(1),
        text("one\ntwo\nthree"),
    )));
    let shown = texts(&app.frame());
    assert_eq!(shown[0].1.height, 20.0);
    assert_eq!(shown[1].1.height, 60.0);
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

// `#[component]`: parameters are props, and equal props skip the body.

thread_local! {
    static RUNS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn runs() -> u32 {
    RUNS.with(|r| r.get())
}

fn count_run() {
    RUNS.with(|r| r.set(r.get() + 1));
}

#[component]
fn label(value: i32) -> impl View {
    count_run();
    text(format!("value {value}"))
}

/// A parent that rebuilds the child with `a` while `b` changes only itself.
fn parent() -> impl View {
    component(|| {
        let a = state(0);
        let b = state(0);
        vstack((
            text(format!("b {}", b.get())),
            label(a.get()),
            button("a", move || a.update(|v| *v += 1)),
            button("b", move || b.update(|v| *v += 1)),
        ))
    })
}

#[test]
fn equal_props_skip_the_body() {
    let mut app = app(parent());
    let drawn = texts(&app.frame());
    assert_eq!(drawn[1].0, "value 0");
    let (tap_a, tap_b) = (drawn[2].1, drawn[3].1);
    assert_eq!(runs(), 1);

    tap(&mut app, tap_b);
    let drawn = texts(&app.frame());
    assert_eq!(drawn[0].0, "b 1", "the parent ran");
    assert_eq!(runs(), 1, "the child's props did not change");

    tap(&mut app, tap_a);
    let drawn = texts(&app.frame());
    assert_eq!(drawn[1].0, "value 1");
    assert_eq!(runs(), 2, "a new prop runs the body");
}

/// Not `PartialEq`: cannot be compared, so the body runs every time.
#[derive(Clone)]
struct Opaque(i32);

#[component]
fn opaque(value: Opaque) -> impl View {
    count_run();
    text(format!("opaque {}", value.0))
}

#[test]
fn props_without_partial_eq_always_run() {
    let mut app = app(component(|| {
        let b = state(0);
        vstack((
            opaque(Opaque(7)),
            button("b", move || b.update(|v| *v += 1)),
            text(format!("b {}", b.get())),
        ))
    }));
    let drawn = texts(&app.frame());
    assert_eq!(drawn[0].0, "opaque 7");
    tap(&mut app, drawn[1].1);
    app.frame();
    assert_eq!(runs(), 2);
}

#[component]
fn go(on_go: impl Fn(i32)) -> impl View {
    count_run();
    button("go", move || on_go(1))
}

#[test]
fn a_skipped_component_calls_the_latest_callback() {
    let mut app = app(component(|| {
        let total = state(0);
        let step = state(1);
        let by = step.get();
        vstack((
            text(format!("total {}", total.get())),
            go(move |n| total.update(|t| *t += n * by)),
            button("step", move || step.set(10)),
        ))
    }));
    let drawn = texts(&app.frame());
    let (go_button, step_button) = (drawn[1].1, drawn[2].1);

    tap(&mut app, go_button);
    assert_eq!(texts(&app.frame())[0].0, "total 1");

    tap(&mut app, step_button);
    app.frame();
    assert_eq!(runs(), 1, "a new closure is not a change");

    tap(&mut app, go_button);
    assert_eq!(
        texts(&app.frame())[0].0,
        "total 11",
        "but it is the one called"
    );
}

// Safe area: the root sits inside it unless it opts out.

#[test]
fn the_root_is_laid_out_inside_the_safe_area() {
    let mut app = app(text("Hi"));
    app.set_safe_area(Insets::new(0.0, 24.0, 0.0, 48.0));
    assert_eq!(texts(&app.frame())[0].1, Rect::new(0.0, 24.0, 16.0, 20.0));
}

#[test]
fn ignores_safe_area_draws_under_the_bars() {
    let mut app = app(text("Hi").ignores_safe_area());
    app.set_safe_area(Insets::new(0.0, 24.0, 0.0, 48.0));
    assert_eq!(texts(&app.frame())[0].1, Rect::new(0.0, 0.0, 16.0, 20.0));
}

#[test]
fn components_read_the_safe_area() {
    let mut app = app(component(|| text(format!("top {}", safe_area().top))));
    assert_eq!(texts(&app.frame())[0].0, "top 0");
    app.set_safe_area(Insets::new(0.0, 24.0, 0.0, 0.0));
    assert!(app.needs_frame());
    assert_eq!(texts(&app.frame())[0].0, "top 24");
}

#[test]
fn not_partial_eq_props_are_reported() {
    let mut app = app(component(|| {
        let b = state(0);
        vstack((
            opaque(Opaque(1)),
            button("b", move || b.update(|v| *v += 1)),
            text(format!("b {}", b.get())),
        ))
    }));
    let button = texts(&app.frame())[1].1;
    tap(&mut app, button);
    app.frame();
    let reported = crate::view::not_skippable();
    assert_eq!(reported.len(), 1, "{reported:?}");
    assert!(reported[0].ends_with("::opaque: `value`"), "{reported:?}");
}

thread_local! {
    static COMPARISONS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Counts value comparisons, to see whether a pointer check came first.
struct Counted(i32);

impl PartialEq for Counted {
    fn eq(&self, other: &Self) -> bool {
        COMPARISONS.with(|c| c.set(c.get() + 1));
        self.0 == other.0
    }
}

#[component]
fn shared(value: Rc<Counted>) -> impl View {
    count_run();
    text(format!("shared {}", value.0))
}

#[test]
fn rc_props_compare_by_pointer_first() {
    let same = Rc::new(Counted(1));
    let mut app = app(component(move || {
        let b = state(0);
        let fresh = b.get() >= 2;
        vstack((
            shared(if fresh {
                Rc::new(Counted(1))
            } else {
                same.clone()
            }),
            button("b", move || b.update(|v| *v += 1)),
            text(format!("b {}", b.get())),
        ))
    }));
    let button = texts(&app.frame())[1].1;

    tap(&mut app, button);
    app.frame();
    assert_eq!(runs(), 1, "same Rc: skipped");
    assert_eq!(COMPARISONS.with(|c| c.get()), 0, "without comparing values");

    tap(&mut app, button);
    app.frame();
    assert_eq!(runs(), 1, "a new Rc with an equal value: still skipped");
    assert_eq!(
        COMPARISONS.with(|c| c.get()),
        1,
        "after one value comparison"
    );
}

#[component]
fn shown<T: std::fmt::Display + Clone + PartialEq + 'static>(value: T, items: Vec<T>) -> impl View {
    count_run();
    text(format!("{value} of {}", items.len()))
}

#[component]
fn empty_of<T: 'static>() -> impl View {
    text(
        std::any::type_name::<T>()
            .rsplit("::")
            .next()
            .unwrap_or("")
            .to_string(),
    )
}

#[test]
fn generic_components_skip_too() {
    let mut app = app(component(|| {
        let b = state(0);
        vstack((
            shown("x".to_string(), vec!["a".to_string()]),
            button("b", move || b.update(|v| *v += 1)),
            text(format!("b {}", b.get())),
            empty_of::<Counted>(),
        ))
    }));
    let drawn = texts(&app.frame());
    assert_eq!(drawn[0].0, "x of 1");
    assert_eq!(drawn[3].0, "Counted");
    tap(&mut app, drawn[1].1);
    app.frame();
    assert_eq!(runs(), 1);
}

// Deferred reads: `text(rx!(..))` updates the text without the component.

#[test]
fn rx_text_updates_without_rerunning_the_component() {
    let mut app = app(component(|| {
        count_run();
        let count = state(0);
        vstack((
            text(rx!("Taps: {count}")),
            button("Tap", move || count.update(|c| *c += 1)),
            text(count),
        ))
    }));
    let drawn = texts(&app.frame());
    assert_eq!(drawn[0].0, "Taps: 0");
    assert_eq!(drawn[2].0, "0");

    tap(&mut app, drawn[1].1);
    assert!(app.needs_frame());
    let drawn = texts(&app.frame());
    assert_eq!(drawn[0].0, "Taps: 1");
    assert_eq!(drawn[2].0, "1");
    assert_eq!(runs(), 1, "only the two texts re-read the state");
}

#[test]
fn a_removed_component_frees_its_state() {
    let made: Rc<std::cell::Cell<Option<State<i32>>>> = Rc::new(std::cell::Cell::new(None));
    let m = made.clone();
    let mut app = app(component(move || {
        let show = state(true);
        let m = m.clone();
        vstack((
            show.get().then(move || {
                component(move || {
                    let inner = state(7);
                    m.set(Some(inner));
                    text(inner)
                })
            }),
            button("hide", move || show.set(false)),
        ))
    }));
    let drawn = texts(&app.frame());
    assert_eq!(drawn[0].0, "7");
    let inner = made.get().unwrap();
    assert!(inner.is_alive());

    tap(&mut app, drawn[1].1);
    let drawn = texts(&app.frame());
    assert_eq!(drawn.len(), 1, "the child is gone");
    assert!(!inner.is_alive(), "and its state with it");
}

// Keyed rows: `for_each(items, key, row)`.

/// A row with its own tap count, to see whether state follows the key.
fn tally(name: &'static str) -> impl View {
    count_run();
    let taps = state(0);
    button(format!("{name} {}", taps.get()), move || {
        taps.update(|t| *t += 1)
    })
}

/// A header, the rows, and buttons that reverse, drop the first item or
/// rename "b".
fn rows(items: Vec<&'static str>) -> impl View {
    component(move || {
        let items = state(items.clone());
        vstack((
            text("Rows"),
            for_each(items.get(), |s| s.to_string(), tally),
            button("reverse", move || items.update(|v| v.reverse())),
            button("drop", move || {
                items.update(|v| {
                    v.remove(0);
                })
            }),
            button("rename", move || {
                items.update(|v| v.iter_mut().filter(|s| **s == "b").for_each(|s| *s = "B"))
            }),
        ))
        .spacing(4.0)
    })
}

fn find(drawn: &[(String, Rect)], label: &str) -> Rect {
    drawn
        .iter()
        .find(|(t, _)| t == label)
        .unwrap_or_else(|| panic!("{label} is drawn"))
        .1
}

fn labels(app: &mut App) -> Vec<String> {
    texts(&app.frame()).into_iter().map(|(t, _)| t).collect()
}

#[test]
fn for_each_draws_one_row_per_item_between_its_siblings() {
    let mut app = app(rows(vec!["a", "b", "c"]));
    let drawn = texts(&app.frame());
    let order: Vec<_> = drawn.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(
        order,
        ["Rows", "a 0", "b 0", "c 0", "reverse", "drop", "rename"]
    );
    // Rows are children of the stack, so its spacing applies between them.
    let (a, b) = (find(&drawn, "a 0"), find(&drawn, "b 0"));
    let (reverse, drop) = (find(&drawn, "reverse"), find(&drawn, "drop"));
    assert_eq!(b.y - a.y, drop.y - reverse.y);
}

#[test]
fn rows_keep_their_state_when_items_move() {
    let mut app = app(rows(vec!["a", "b", "c"]));
    let drawn = texts(&app.frame());
    tap(&mut app, find(&drawn, "b 0"));
    app.frame();
    tap(&mut app, find(&drawn, "a 0"));
    let drawn = texts(&app.frame());
    tap(&mut app, find(&drawn, "b 1"));
    let drawn = texts(&app.frame());
    assert_eq!(&labels_of(&drawn)[1..4], ["a 1", "b 2", "c 0"]);

    let runs_before = runs();
    tap(&mut app, find(&drawn, "reverse"));
    let after = labels(&mut app);
    assert_eq!(
        &after[1..4],
        ["c 0", "b 2", "a 1"],
        "the counts moved with their rows"
    );
    assert_eq!(
        runs(),
        runs_before,
        "moved rows with equal items are skipped"
    );
}

fn labels_of(drawn: &[(String, Rect)]) -> Vec<String> {
    drawn.iter().map(|(t, _)| t.clone()).collect()
}

#[test]
fn a_changed_item_reruns_only_its_row() {
    let mut app = app(rows(vec!["a", "b", "c"]));
    let drawn = texts(&app.frame());
    let before = runs();
    tap(&mut app, find(&drawn, "rename"));
    let after = labels(&mut app);
    // "b" became "B": a new key, so a new row with fresh state.
    assert_eq!(&after[1..4], ["a 0", "B 0", "c 0"]);
    assert_eq!(runs() - before, 1, "only the new row ran");
}

#[test]
fn a_dropped_row_frees_its_state() {
    let made: Rc<std::cell::RefCell<Vec<State<i32>>>> = Rc::default();
    let m = made.clone();
    let mut app = app(component(move || {
        let items = state(vec![1, 2]);
        let m = m.clone();
        vstack((
            for_each(
                items.get(),
                |n| *n,
                move |n| {
                    let s = state(n * 10);
                    m.borrow_mut().push(s);
                    text(s)
                },
            ),
            button("drop", move || {
                items.update(|v| {
                    v.remove(0);
                })
            }),
        ))
    }));
    let drawn = texts(&app.frame());
    assert_eq!(labels_of(&drawn), ["10", "20", "drop"]);
    let first = made.borrow()[0];
    tap(&mut app, find(&drawn, "drop"));
    assert_eq!(labels(&mut app), ["20", "drop"]);
    assert!(!first.is_alive(), "the dropped row's state is freed");
    assert!(made.borrow()[1].is_alive());
}

#[test]
#[should_panic(expected = "same key")]
fn duplicate_keys_panic_in_debug() {
    let _ = for_each(vec![1, 1], |n| *n, |n| text(format!("{n}")));
}

// Scrolling: `scroll(content)`, drags, flings and the wheel.

/// 20 tappable rows 50 px tall in a 400 x 800 window: 1000 px of content
/// under a 30 px title, so the scroll viewport is 770 px and can move 230.
fn scroller(tapped: Rc<std::cell::Cell<Option<i32>>>) -> impl View {
    component(move || {
        let tapped = tapped.clone();
        vstack((
            text("Title").height(30.0),
            scroll(vstack(for_each(
                0..20,
                |n| *n,
                move |n| {
                    let tapped = tapped.clone();
                    button(format!("row {n}"), move || tapped.set(Some(n))).height(50.0)
                },
            )))
            .weight(1.0),
        ))
        .fill_max_size()
    })
}

fn clock(app: &mut App) -> Rc<std::cell::Cell<f64>> {
    let now = Rc::new(std::cell::Cell::new(0.0));
    let n = now.clone();
    app.set_clock(move || n.get());
    now
}

fn y_of(app: &mut App, label: &str) -> f32 {
    find(&texts(&app.frame()), label).y
}

#[test]
fn scroll_content_is_clipped_and_offscreen_rows_are_skipped() {
    let mut app = app(scroller(Rc::default()));
    let list = app.frame();
    let cmds = list.commands();
    let clip = cmds
        .iter()
        .find_map(|c| match c {
            DrawCmd::PushClip { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("the viewport clips");
    assert_eq!(clip, Rect::new(0.0, 30.0, 400.0, 770.0));
    assert!(matches!(cmds.last(), Some(DrawCmd::PopClip)));
    let drawn = texts(&list);
    assert!(
        drawn.iter().any(|(t, _)| t == "row 15"),
        "row 15 is visible"
    );
    assert!(
        !drawn.iter().any(|(t, _)| t == "row 16"),
        "row 16 starts below the viewport"
    );
}

#[test]
fn a_drag_scrolls_and_cancels_the_tap() {
    let tapped = Rc::new(std::cell::Cell::new(None));
    let mut app = app(scroller(tapped.clone()));
    clock(&mut app); // a still clock: no fling
    let before = y_of(&mut app, "row 5");

    app.pointer_down(200.0, 400.0);
    app.pointer_move(200.0, 395.0); // inside the slop: nothing yet
    assert_eq!(y_of(&mut app, "row 5"), before);
    app.pointer_move(200.0, 380.0); // past it: the drag starts here
    app.pointer_move(200.0, 280.0);
    assert!(app.needs_frame(), "scrolling asks for a frame");
    app.pointer_up(200.0, 280.0);

    assert_eq!(y_of(&mut app, "row 5"), before - 100.0);
    assert_eq!(tapped.get(), None, "a drag is not a tap");
}

#[test]
fn a_small_wobble_is_still_a_tap() {
    let tapped = Rc::new(std::cell::Cell::new(None));
    let mut app = app(scroller(tapped.clone()));
    let row = find(&texts(&app.frame()), "row 2");
    let (x, y) = (row.x + row.width / 2.0, row.y + row.height / 2.0);
    app.pointer_down(x, y);
    app.pointer_move(x + 3.0, y + 4.0);
    app.pointer_up(x + 3.0, y + 4.0);
    assert_eq!(tapped.get(), Some(2));
}

#[test]
fn scrolling_stops_at_both_ends() {
    let mut app = app(scroller(Rc::default()));
    clock(&mut app);
    let top = y_of(&mut app, "row 0");
    app.pointer_down(200.0, 400.0);
    app.pointer_move(200.0, 420.0);
    app.pointer_move(200.0, 700.0); // pulling down at the top: nothing moves
    app.pointer_up(200.0, 700.0);
    assert_eq!(y_of(&mut app, "row 0"), top);

    app.pointer_down(200.0, 700.0);
    app.pointer_move(200.0, 680.0);
    app.pointer_move(200.0, 0.0); // far more than the 230 px available
    app.pointer_up(200.0, 0.0);
    let bottom = find(&texts(&app.frame()), "row 19");
    // The last row's button ends at the bottom of the window.
    assert_eq!(bottom.y + bottom.height / 2.0, 800.0 - 25.0);
}

#[test]
fn a_fast_release_flings_and_slows_down() {
    let mut app = app(scroller(Rc::default()));
    let now = clock(&mut app);
    let start = y_of(&mut app, "row 5");

    app.pointer_down(200.0, 500.0);
    app.pointer_move(200.0, 490.0);
    now.set(0.01);
    app.pointer_move(200.0, 480.0); // 10 px in 10 ms: 1000 px/s upwards
    app.pointer_up(200.0, 480.0);
    let after_drag = y_of(&mut app, "row 5");
    assert_eq!(after_drag, start - 10.0);
    assert!(app.needs_frame(), "a fling keeps frames coming");

    now.set(0.11);
    let y1 = y_of(&mut app, "row 5");
    now.set(0.21);
    let y2 = y_of(&mut app, "row 5");
    assert!(y1 < after_drag && y2 < y1, "it keeps moving");
    assert!(after_drag - y1 > y1 - y2, "and slows down");

    // It runs out at about 1000 * 0.325 = 325 px, beyond the 220 left: it
    // stops at the end and asks for no more frames.
    now.set(2.0);
    app.frame();
    assert!(!app.needs_frame());
    let bottom = find(&texts(&app.frame()), "row 19");
    assert_eq!(bottom.y + bottom.height / 2.0, 800.0 - 25.0);
}

#[test]
fn touching_a_fling_stops_it_without_a_tap() {
    let tapped = Rc::new(std::cell::Cell::new(None));
    let mut app = app(scroller(tapped.clone()));
    let now = clock(&mut app);
    app.frame();
    app.pointer_down(200.0, 500.0);
    app.pointer_move(200.0, 490.0);
    now.set(0.01);
    app.pointer_move(200.0, 470.0);
    app.pointer_up(200.0, 470.0);
    now.set(0.05);
    app.frame();

    app.pointer_down(200.0, 400.0);
    app.pointer_up(200.0, 400.0);
    assert_eq!(tapped.get(), None);
    let y = y_of(&mut app, "row 5");
    now.set(1.0);
    assert_eq!(y_of(&mut app, "row 5"), y, "the fling stopped");
}

#[test]
fn the_wheel_scrolls_what_is_under_the_cursor() {
    let mut app = app(scroller(Rc::default()));
    let start = y_of(&mut app, "row 5");
    app.wheel(200.0, 400.0, (0.0, -2.0), (0.0, 0.0)); // two notches down
    assert_eq!(y_of(&mut app, "row 5"), start - 80.0);
    app.wheel(200.0, 400.0, (0.0, 0.0), (0.0, 30.0)); // touchpad, up
    assert_eq!(y_of(&mut app, "row 5"), start - 50.0);
    app.wheel(200.0, 10.0, (0.0, -2.0), (0.0, 0.0)); // over the title
    assert_eq!(y_of(&mut app, "row 5"), start - 50.0);
}

#[test]
fn a_sideways_drag_goes_to_a_horizontal_scroll_inside() {
    let mut app = app(component(|| {
        scroll(vstack((
            scroll(hstack(for_each(
                0..10,
                |n| *n,
                |n| text(format!("card {n}")).width(150.0).height(100.0),
            )))
            .axis(Axis::Horizontal)
            .fill_max_width(),
            vstack(for_each(
                0..20,
                |n| *n,
                |n| text(format!("line {n}")).height(60.0),
            )),
        )))
        .fill_max_size()
    }));
    clock(&mut app);
    let (card, line) = (y_of(&mut app, "card 1"), y_of(&mut app, "line 0"));
    let card_x = find(&texts(&app.frame()), "card 1").x;

    // Sideways on the cards: the row moves, the page does not.
    app.pointer_down(300.0, 50.0);
    app.pointer_move(280.0, 50.0);
    app.pointer_move(200.0, 52.0);
    app.pointer_up(200.0, 52.0);
    let drawn = texts(&app.frame());
    assert_eq!(find(&drawn, "card 1").x, card_x - 80.0);
    assert_eq!(find(&drawn, "line 0").y, line);

    // Up on the cards: the page moves, cards with it.
    app.pointer_down(300.0, 80.0);
    app.pointer_move(300.0, 60.0);
    app.pointer_move(300.0, 20.0);
    app.pointer_up(300.0, 20.0);
    let drawn = texts(&app.frame());
    assert_eq!(find(&drawn, "card 1").y, card - 40.0);
}

// Lazy stacks: only the rows near what shows are built.

/// `n` rows in a lazy vstack filling the 400 x 800 window; row `i` is
/// `height(i)` tall and counts its body runs.
fn lazy_list(n: usize, height: fn(usize) -> f32) -> impl View {
    component(move || {
        scroll(lazy_vstack(
            0..n,
            |i| *i,
            move |i| {
                count_run();
                text(format!("row {i}")).height(height(i))
            },
        ))
        .fill_max_size()
    })
}

fn drawn_rows(app: &mut App) -> Vec<String> {
    labels(app)
        .into_iter()
        .filter(|t| t.starts_with("row "))
        .collect()
}

/// Wheels down until the list stops moving.
fn wheel_to_end(app: &mut App) {
    let mut last = Vec::new();
    for _ in 0..200 {
        app.wheel(200.0, 400.0, (0.0, -25.0), (0.0, 0.0));
        let now = drawn_rows(app);
        if now == last {
            return;
        }
        last = now;
    }
    panic!("the list never reached its end");
}

#[test]
fn a_lazy_stack_builds_only_rows_near_the_viewport() {
    let before = runs();
    let mut app = app(lazy_list(1000, |_| 50.0));
    let rows = drawn_rows(&mut app);
    assert_eq!(rows.first().map(String::as_str), Some("row 0"));
    assert_eq!(rows.len(), 16, "800 px of 50 px rows are drawn");
    // Built: the viewport plus half of it beyond each end (nothing above 0).
    assert_eq!(runs() - before, 24);
}

#[test]
fn scrolling_a_lazy_stack_builds_new_rows_and_drops_old_ones() {
    let mut app = app(lazy_list(1000, |_| 50.0));
    app.frame();
    app.wheel(200.0, 400.0, (0.0, -50.0), (0.0, 0.0)); // 2000 px
    let rows = drawn_rows(&mut app);
    assert_eq!(rows.first().map(String::as_str), Some("row 40"));
    assert_eq!(rows.len(), 16);
    let before = runs();
    app.wheel(200.0, 400.0, (0.0, -50.0), (0.0, 0.0));
    drawn_rows(&mut app);
    // Built now: 3600 to 5200 px, rows 72 to 103, all new.
    assert_eq!(runs() - before, 32);
}

#[test]
fn a_lazy_stack_with_uneven_rows_scrolls_to_its_last_row() {
    let mut app = app(lazy_list(300, |i| 20.0 + (i % 5) as f32 * 15.0));
    wheel_to_end(&mut app);
    let drawn = texts(&app.frame());
    let last = find(&drawn, "row 299");
    assert_eq!(
        last.y + last.height,
        800.0,
        "the last row ends at the bottom"
    );
}

#[test]
fn a_lazy_hstack_builds_the_cards_that_show() {
    let before = runs();
    let mut app = app(component(|| {
        scroll(lazy_hstack(
            0..500,
            |i| *i,
            |i| {
                count_run();
                text(format!("card {i}")).width(100.0).height(80.0)
            },
        ))
        .axis(Axis::Horizontal)
        .fill_max_size()
    }));
    let drawn = labels(&mut app);
    assert_eq!(drawn.len(), 4, "400 px of 100 px cards");
    assert_eq!(runs() - before, 6);
}

#[test]
fn lazy_rows_keep_their_state_when_items_are_inserted_above() {
    let mut app = app(component(move || {
        let items = state(vec![1, 2, 3]);
        vstack((
            button("insert", move || items.update(|v| v.insert(0, 0))),
            scroll(lazy_vstack(items.get(), |n| *n, tally_n)).fill_max_size(),
        ))
    }));
    let drawn = texts(&app.frame());
    tap(&mut app, find(&drawn, "2: 0"));
    let drawn = texts(&app.frame());
    let two = find(&drawn, "2: 1").y;
    tap(&mut app, find(&drawn, "insert"));
    let drawn = texts(&app.frame());
    assert_eq!(labels_of(&drawn)[1..], ["0: 0", "1: 0", "2: 1", "3: 0"]);
    assert!(
        find(&drawn, "2: 1").y > two,
        "row 2 moved down with its count"
    );
}

fn tally_n(n: i32) -> impl View {
    let taps = state(0);
    button(format!("{n}: {}", taps.get()), move || {
        taps.update(|t| *t += 1)
    })
}

#[test]
fn a_lazy_stack_outside_a_scroll_builds_what_fits_the_window() {
    let before = runs();
    let mut app = app(component(|| {
        lazy_vstack(
            0..1000,
            |i| *i,
            |i| {
                count_run();
                text(format!("row {i}")).height(100.0)
            },
        )
    }));
    assert_eq!(drawn_rows(&mut app).len(), 8);
    assert_eq!(runs() - before, 8, "nothing scrolls, so no margin is built");
}

// Async: tasks on the UI executor, `.task`, `StateSender`, `compute`.

use std::cell::RefCell as Cell2;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

/// A future the test resolves by hand, on the UI thread.
#[derive(Clone, Default)]
struct Signal(Rc<Cell2<(bool, Option<Waker>)>>);

impl Signal {
    fn fire(&self) {
        let waker = {
            let mut s = self.0.borrow_mut();
            s.0 = true;
            s.1.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }
}

impl Future for Signal {
    type Output = ();
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut s = self.0.borrow_mut();
        if s.0 {
            s.0 = false;
            Poll::Ready(())
        } else {
            s.1 = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

/// Counts drops, to see a cancelled future go.
struct Guard(Rc<std::cell::Cell<u32>>);
impl Drop for Guard {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn a_spawned_task_sets_state_when_woken() {
    let signal = Signal::default();
    let s = signal.clone();
    let mut app = app(component(move || {
        let status = state("waiting".to_string());
        let s = s.clone();
        remember(move || {
            spawn(async move {
                s.await;
                status.set("done".into());
            })
        });
        text(status)
    }));
    assert_eq!(labels(&mut app), ["waiting"]);
    assert!(!app.needs_frame(), "a pending task asks for nothing");
    signal.fire();
    assert!(app.needs_frame(), "waking a task asks for a frame");
    assert_eq!(labels(&mut app), ["done"]);
}

#[test]
fn a_task_view_runs_while_shown_and_is_cancelled_when_removed() {
    let signal = Signal::default();
    let dropped = Rc::new(std::cell::Cell::new(0));
    let (s, d) = (signal.clone(), dropped.clone());
    let mut app = app(component(move || {
        let ticks = state(0);
        let show = state(true);
        let (s, d) = (s.clone(), d.clone());
        vstack((
            show.get().then(move || {
                text(ticks).task(async move {
                    let _guard = Guard(d);
                    loop {
                        s.clone().await;
                        ticks.update(|t| *t += 1);
                    }
                })
            }),
            button("hide", move || show.set(false)),
        ))
    }));
    assert_eq!(labels(&mut app)[0], "0");
    signal.fire();
    assert_eq!(labels(&mut app)[0], "1");
    signal.fire();
    assert_eq!(labels(&mut app)[0], "2");
    assert_eq!(dropped.get(), 0);

    let now = clock(&mut app);
    let drawn = texts(&app.frame());
    tap(&mut app, find(&drawn, "hide"));
    assert_eq!(labels(&mut app), ["hide"]);
    assert_eq!(dropped.get(), 1, "the task's future was dropped");
    now.set(1.0); // the button's ripple has faded
    app.frame();
    signal.fire();
    assert!(!app.needs_frame(), "a cancelled task is not woken");
}

#[test]
fn a_task_spawned_by_a_component_is_cancelled_with_it() {
    let dropped = Rc::new(std::cell::Cell::new(0));
    let d = dropped.clone();
    let mut app = app(component(move || {
        let show = state(true);
        let d = d.clone();
        vstack((
            show.get().then(move || {
                component(move || {
                    let d = d.clone();
                    remember(move || {
                        spawn(async move {
                            let _guard = Guard(d);
                            std::future::pending::<()>().await;
                        })
                    });
                    text("child")
                })
            }),
            button("hide", move || show.set(false)),
        ))
    }));
    let drawn = texts(&app.frame());
    assert_eq!(dropped.get(), 0);
    tap(&mut app, find(&drawn, "hide"));
    app.frame();
    assert_eq!(dropped.get(), 1);
}

#[test]
fn a_state_sender_sets_from_another_thread_latest_value_wins() {
    let woke = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let w = woke.clone();
    crate::runtime::set_wake_hook(move || {
        w.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    let sender: Rc<Cell2<Option<StateSender<u32>>>> = Rc::default();
    let out = sender.clone();
    let mut app = app(component(move || {
        let progress = state(0u32);
        out.borrow_mut().get_or_insert_with(|| progress.sender());
        text(progress)
    }));
    assert_eq!(labels(&mut app), ["0"]);
    let tx = sender.borrow().clone().unwrap();
    let runs_before = runs();
    std::thread::spawn(move || {
        for p in 1..=100 {
            tx.set(p);
        }
    })
    .join()
    .unwrap();
    assert!(
        woke.load(std::sync::atomic::Ordering::SeqCst) > 0,
        "the host was woken"
    );
    assert!(app.needs_frame());
    assert_eq!(labels(&mut app), ["100"]);
    assert_eq!(runs(), runs_before);
    crate::runtime::set_wake_hook(|| {});
}

#[test]
fn values_sent_to_a_freed_state_are_dropped() {
    let sender: Rc<Cell2<Option<StateSender<u32>>>> = Rc::default();
    let out = sender.clone();
    let mut app = app(component(move || {
        let show = state(true);
        let out = out.clone();
        vstack((
            show.get().then(move || {
                component(move || {
                    let v = state(1u32);
                    out.borrow_mut().get_or_insert_with(|| v.sender());
                    text(v)
                })
            }),
            button("hide", move || show.set(false)),
        ))
    }));
    let drawn = texts(&app.frame());
    tap(&mut app, find(&drawn, "hide"));
    app.frame();
    let tx = sender.borrow().clone().unwrap();
    std::thread::spawn(move || tx.update(|v| *v += 1))
        .join()
        .unwrap();
    assert_eq!(labels(&mut app), ["hide"], "no panic, nothing shown");
}

#[test]
fn compute_runs_off_the_ui_thread_and_resolves_on_it() {
    let ui = std::thread::current().id();
    // The worker waits for `go`, so the first frame cannot already see its
    // result (frames retry woken tasks a few times).
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let wait = Rc::new(std::cell::Cell::new(Some(wait)));
    let mut app = app(component(move || {
        let answer = state("…".to_string());
        let wait = wait.clone();
        remember(move || {
            let wait = wait.take().expect("spawned once");
            spawn(async move {
                let (value, thread) = compute(move || {
                    wait.recv().expect("released");
                    (6 * 7, std::thread::current().id())
                })
                .await;
                assert_ne!(thread, ui, "computed elsewhere");
                assert_eq!(std::thread::current().id(), ui, "resumed on the UI thread");
                answer.set(value.to_string());
            })
        });
        text(answer)
    }));
    assert_eq!(labels(&mut app), ["…"]);
    go.send(()).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !app.needs_frame() {
        assert!(
            std::time::Instant::now() < deadline,
            "compute never woke the task"
        );
        std::thread::yield_now();
    }
    assert_eq!(labels(&mut app), ["42"]);
}

// `key(id, || ..)`: remembered values that follow an item.

/// Keyed tally buttons built with `key` from a plain `Vec`, plus buttons
/// that reverse the items and drop the first one. Records each row's state.
type Made = Rc<std::cell::RefCell<Vec<(&'static str, State<i32>)>>>;

fn keyed_rows(made: Made) -> impl View {
    component(move || {
        let items = state(vec!["a", "b", "c"]);
        let made = made.clone();
        vstack((
            items
                .get()
                .into_iter()
                .map(|name| {
                    let made = made.clone();
                    key(name, move || {
                        let taps = remember(|| {
                            let s = State::new(0);
                            made.borrow_mut().push((name, s));
                            s
                        });
                        button(format!("{name} {}", taps.get()), move || {
                            taps.update(|t| *t += 1)
                        })
                    })
                })
                .collect::<Vec<_>>(),
            button("reverse", move || items.update(|v| v.reverse())),
            button("drop", move || {
                items.update(|v| {
                    v.remove(0);
                })
            }),
        ))
    })
}

#[test]
fn keyed_state_follows_its_item_and_is_freed_with_it() {
    let made = Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut app = app(keyed_rows(made.clone()));
    let drawn = texts(&app.frame());
    tap(&mut app, find(&drawn, "b 0"));
    let drawn = texts(&app.frame());
    assert_eq!(&labels_of(&drawn)[..3], ["a 0", "b 1", "c 0"]);

    tap(&mut app, find(&drawn, "reverse"));
    let drawn = texts(&app.frame());
    assert_eq!(
        &labels_of(&drawn)[..3],
        ["c 0", "b 1", "a 0"],
        "the count moved with b"
    );
    assert_eq!(made.borrow().len(), 3, "no state was made again");

    tap(&mut app, find(&drawn, "drop"));
    assert_eq!(&labels(&mut app)[..2], ["b 1", "a 0"]);
    let c = made.borrow().iter().find(|(n, _)| *n == "c").unwrap().1;
    assert!(!c.is_alive(), "the dropped key's state is freed");
    assert!(made
        .borrow()
        .iter()
        .filter(|(n, _)| *n != "c")
        .all(|(_, s)| s.is_alive()));
}

#[test]
#[should_panic(expected = "same key")]
fn a_key_used_twice_in_one_run_panics_in_debug() {
    let mut app = app(component(|| {
        vstack(vec![key(1, || text("a")), key(1, || text("b"))])
    }));
    app.frame();
}

#[test]
fn a_dropped_key_cancels_its_tasks() {
    let dropped = Rc::new(std::cell::Cell::new(0));
    let d = dropped.clone();
    let mut app = app(component(move || {
        let shown = state(true);
        let d = d.clone();
        vstack((
            shown
                .get()
                .then(|| {
                    key("job", move || {
                        remember(move || {
                            spawn(async move {
                                let _guard = Guard(d);
                                std::future::pending::<()>().await;
                            })
                        });
                    })
                })
                .map(|_| text("job"))
                .into_iter()
                .collect::<Vec<_>>(),
            button("stop", move || shown.set(false)),
        ))
    }));
    let drawn = texts(&app.frame());
    assert_eq!(dropped.get(), 0);
    tap(&mut app, find(&drawn, "stop"));
    app.frame();
    assert_eq!(dropped.get(), 1, "the key was not used, so its task went");
}

#[test]
fn a_vec_of_views_is_matched_by_position() {
    let mut app = app(component(|| {
        let items = state(vec![1, 2]);
        vstack((
            items
                .get()
                .iter()
                .map(|n| text(format!("item {n}")))
                .collect::<Vec<_>>(),
            button("add", move || items.update(|v| v.push(v.len() as i32 + 1))),
            button("pop", move || {
                items.update(|v| {
                    v.pop();
                })
            }),
        ))
        .spacing(4.0)
    }));
    let drawn = texts(&app.frame());
    assert_eq!(labels_of(&drawn), ["item 1", "item 2", "add", "pop"]);
    tap(&mut app, find(&drawn, "add"));
    let drawn = texts(&app.frame());
    assert_eq!(
        labels_of(&drawn),
        ["item 1", "item 2", "item 3", "add", "pop"]
    );
    // The new row sits under the others, with the stack's spacing.
    let (a, b, c) = (
        find(&drawn, "item 1"),
        find(&drawn, "item 2"),
        find(&drawn, "item 3"),
    );
    assert_eq!(c.y - b.y, b.y - a.y);
    tap(&mut app, find(&drawn, "pop"));
    let drawn = texts(&app.frame());
    tap(&mut app, find(&drawn, "pop"));
    assert_eq!(labels(&mut app), ["item 1", "add", "pop"]);
}

#[test]
fn task_id_restarts_when_the_id_changes() {
    let started = Rc::new(std::cell::Cell::new(0));
    let dropped = Rc::new(std::cell::Cell::new(0));
    let (s, d) = (started.clone(), dropped.clone());
    let mut app = app(component(move || {
        let id = state(1);
        let other = state(0);
        let (s, d) = (s.clone(), d.clone());
        vstack((
            text(format!("{} {}", id.get(), other.get())).task_id(id.get(), async move {
                s.set(s.get() + 1);
                let _guard = Guard(d);
                std::future::pending::<()>().await;
            }),
            button("next", move || id.update(|i| *i += 1)),
            button("other", move || other.update(|o| *o += 1)),
        ))
    }));
    let drawn = texts(&app.frame());
    assert_eq!((started.get(), dropped.get()), (1, 0));

    tap(&mut app, find(&drawn, "other"));
    let drawn = texts(&app.frame());
    assert_eq!(drawn[0].0, "1 1");
    assert_eq!((started.get(), dropped.get()), (1, 0), "same id: kept");

    tap(&mut app, find(&drawn, "next"));
    let drawn = texts(&app.frame());
    assert_eq!(drawn[0].0, "2 1");
    assert_eq!((started.get(), dropped.get()), (2, 1), "new id: restarted");
}

// `layout(children, policy)`, `flow` and pixel snapping.

#[test]
fn flow_wraps_views_and_follows_new_children() {
    let mut app = app(component(|| {
        let tags = state(vec!["alpha", "beta", "gamma"]);
        vstack((
            flow(
                tags.get()
                    .into_iter()
                    .map(|t| key(t, move || text(t).padding(4.0)))
                    .collect::<Vec<_>>(),
            )
            .spacing(6.0)
            .line_spacing(6.0)
            .width(120.0),
            button("more", move || tags.update(|v| v.push("delta"))),
        ))
    }));
    let drawn = texts(&app.frame());
    let (a, b, g) = (
        find(&drawn, "alpha"),
        find(&drawn, "beta"),
        find(&drawn, "gamma"),
    );
    assert_eq!(a.y, b.y, "alpha and beta share a line");
    assert!(g.y > a.y, "gamma wraps");
    assert_eq!(g.x, a.x);
    tap(&mut app, find(&drawn, "more"));
    let drawn = texts(&app.frame());
    let (g2, d) = (find(&drawn, "gamma"), find(&drawn, "delta"));
    assert_eq!(d.y, g2.y, "delta joins gamma's line");
    assert!(d.x > g2.x);
}

#[test]
fn edges_are_snapped_to_device_pixels() {
    let mut app = app(component(|| {
        vstack((
            vstack(spacer()).size(50.3, 10.3),
            vstack(spacer()).size(50.3, 10.3).background(Color::BLACK),
        ))
    }));
    app.set_scale(2.625); // a common Android density
    let list = app.frame();
    let rect = list
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCmd::FillRect { rect, color } if *color == Color::BLACK => Some(*rect),
            _ => None,
        })
        .expect("the black spacer is drawn");
    for edge in [rect.y, rect.y + rect.height, rect.x, rect.x + rect.width] {
        let device = edge * 2.625;
        assert!(
            (device - device.round()).abs() < 1e-3,
            "{edge} is on a pixel"
        );
    }
    assert!((rect.y - 10.3).abs() <= 0.5 / 2.625 + 1e-4);
}

#[test]
fn snapping_keeps_text_width() {
    let mut list = DisplayList::new();
    list.push(DrawCmd::Text {
        text: "a".into(),
        rect: Rect::new(1.3, 2.2, 50.3, 10.0),
        style: Default::default(),
    });
    list.snap_to_pixels(2.0);
    let DrawCmd::Text { rect, .. } = &list.commands()[0] else {
        unreachable!()
    };
    assert_eq!(*rect, Rect::new(1.5, 2.0, 50.3, 10.0));
}

// `.clickable(..)` and the press ripple.

fn circles(list: &DisplayList) -> Vec<(f32, f32, f32, Color)> {
    list.commands()
        .iter()
        .filter_map(|cmd| match *cmd {
            DrawCmd::FillCircle {
                x,
                y,
                radius,
                color,
            } => Some((x, y, radius, color)),
            _ => None,
        })
        .collect()
}

fn round_clips(list: &DisplayList) -> Vec<(Rect, f32)> {
    list.commands()
        .iter()
        .filter_map(|cmd| match *cmd {
            DrawCmd::PushClip { rect, radius } => Some((rect, radius)),
            _ => None,
        })
        .collect()
}

/// A 200 x 100 card at (0, 0) with a corner radius of 12 that counts taps,
/// then 20 px of padding outside the ripple.
fn card(taps: Rc<std::cell::Cell<u32>>) -> impl View {
    text("Card")
        .size(200.0, 100.0)
        .corner_radius(12.0)
        .clickable(move || taps.set(taps.get() + 1))
        .padding(20.0)
}

#[test]
fn a_clickable_view_runs_its_action() {
    let taps = Rc::new(std::cell::Cell::new(0));
    let mut app = app(card(taps.clone()));
    app.frame();
    tap(&mut app, Rect::new(20.0, 20.0, 200.0, 100.0));
    assert_eq!(taps.get(), 1);
    // The padding written after `.clickable` is not part of it.
    app.pointer_down(5.0, 5.0);
    app.pointer_up(5.0, 5.0);
    assert_eq!(taps.get(), 1);
}

#[test]
fn a_press_ripples_from_the_finger_and_grows_to_cover_the_view() {
    let mut app = app(card(Rc::default()));
    let now = clock(&mut app);
    app.frame();
    app.pointer_down(40.0, 30.0);
    assert!(app.needs_frame(), "the press asks for a frame at once");

    assert!(circles(&app.frame()).is_empty(), "it fades in from nothing");

    now.set(0.0225);
    let list = app.frame();
    assert_eq!(
        round_clips(&list),
        [(Rect::new(20.0, 20.0, 200.0, 100.0), 12.0)]
    );
    let (x, y, r, color) = circles(&list)[0];
    // A tenth of the way from the finger (40, 30) to the middle (120, 70).
    assert!(
        (x - 48.0).abs() < 0.01 && (y - 34.0).abs() < 0.01,
        "({x}, {y})"
    );
    assert!(r > 60.0 && r < 75.0, "from 30% of the longer side: {r}");
    assert!(color.a > 0 && color.a < 26, "fading in: {}", color.a);

    now.set(0.3);
    let (x, y, r, color) = circles(&app.frame())[0];
    assert_eq!((x, y), (120.0, 70.0), "grown, it sits in the middle");
    let end = 200f32.hypot(100.0) / 2.0 + 10.0;
    assert!((r - end).abs() < 0.01, "covering the corners: {r}");
    assert_eq!(
        (color.a, color.r),
        (26, Color::TEXT.r),
        "10% of the text colour"
    );
    assert!(app.needs_frame(), "held, the ripple stays");

    app.pointer_up(40.0, 30.0);
    now.set(0.375);
    assert!(circles(&app.frame())[0].3.a > 0, "fading out");
    now.set(0.46);
    assert!(circles(&app.frame()).is_empty(), "gone");
    assert!(!app.needs_frame(), "and the frames stop");
}

#[test]
fn a_quick_tap_still_shows_the_whole_ripple() {
    let mut app = app(card(Rc::default()));
    let now = clock(&mut app);
    app.frame();
    app.pointer_down(40.0, 30.0);
    now.set(0.05);
    app.pointer_up(40.0, 30.0);
    now.set(0.2);
    let (_, _, _, color) = circles(&app.frame())[0];
    assert_eq!(color.a, 26, "it grows fully before fading");
    now.set(0.225 + 0.15 + 0.01);
    assert!(circles(&app.frame()).is_empty());
}

#[test]
fn ripple_color_and_buttons() {
    let mut app = app(vstack((
        text("Dark card")
            .size(200.0, 50.0)
            .background(Color::BLACK)
            .clickable(|| {})
            .ripple_color(Color::WHITE),
        button("Go", || {}),
    )));
    let now = clock(&mut app);
    let drawn = texts(&app.frame());
    let go = find(&drawn, "Go");

    app.pointer_down(10.0, 10.0);
    now.set(0.1);
    assert_eq!(circles(&app.frame())[0].3, Color::rgba(255, 255, 255, 26));
    app.pointer_up(10.0, 10.0);
    now.set(1.0);
    app.frame();

    // A button ripples in its label colour, clipped to its pill.
    app.pointer_down(go.x + 1.0, go.y + 1.0);
    now.set(1.1);
    let list = app.frame();
    assert_eq!(circles(&list)[0].3, Color::rgba(255, 255, 255, 26));
    assert_eq!(round_clips(&list)[0].1, 20.0);
}

#[test]
fn in_a_scroll_the_ripple_waits_for_the_tap_timeout() {
    let tapped = Rc::new(std::cell::Cell::new(None));
    let mut app = app(scroller(tapped.clone()));
    let now = clock(&mut app);
    app.frame();

    // Held still: nothing for 100 ms, then the ripple.
    app.pointer_down(20.0, 105.0);
    now.set(0.05);
    assert!(circles(&app.frame()).is_empty(), "not yet");
    assert!(app.needs_frame(), "but frames keep coming to show it");
    now.set(0.11);
    app.frame(); // the press shows: its ripple starts fading in
    now.set(0.15);
    assert_eq!(circles(&app.frame()).len(), 1);
    app.pointer_up(20.0, 105.0);
    assert_eq!(tapped.get(), Some(1));
    now.set(1.0);
    app.frame();

    // A drag that starts within 100 ms never shows a ripple.
    app.pointer_down(20.0, 405.0);
    now.set(1.03);
    app.pointer_move(20.0, 380.0);
    app.pointer_move(20.0, 300.0);
    now.set(1.2);
    assert!(circles(&app.frame()).is_empty(), "a drag is not a press");
    app.pointer_up(20.0, 300.0);
    now.set(2.0);
    app.frame();

    // A quick tap inside the scroll still ripples.
    // Back at the top: the fling from the drag above is stopped by a
    // first touch, so wait for it to end.
    now.set(5.0);
    app.frame();
    let row = find(&texts(&app.frame()), "row 7");
    app.pointer_down(row.x + 1.0, row.y + 1.0);
    now.set(5.03);
    app.pointer_up(row.x + 1.0, row.y + 1.0);
    assert_eq!(tapped.get(), Some(7));
    now.set(5.1);
    assert_eq!(circles(&app.frame()).len(), 1, "shown at the release");
}

#[test]
fn a_cancelled_press_fades_without_tapping() {
    let taps = Rc::new(std::cell::Cell::new(0));
    let mut app = app(card(taps.clone()));
    let now = clock(&mut app);
    app.frame();
    app.pointer_down(40.0, 30.0);
    now.set(0.1);
    app.pointer_cancel();
    now.set(0.4);
    assert!(circles(&app.frame()).is_empty());
    assert_eq!(taps.get(), 0);
}

#[test]
fn a_clickable_keeps_its_ripple_and_action_across_rebuilds() {
    let taps = Rc::new(std::cell::Cell::new(0));
    let t = taps.clone();
    let mut app = app(component(move || {
        let n = state(0);
        let t = t.clone();
        text(format!("n = {}", n.get()))
            .size(200.0, 100.0)
            .background(if n.get() % 2 == 0 {
                Color::WHITE
            } else {
                Color::BLACK
            })
            .clickable(move || {
                t.set(t.get() + 1);
                n.update(|n| *n += 1);
            })
            .padding(10.0)
    }));
    let now = clock(&mut app);
    for i in 0..3 {
        app.frame();
        tap(&mut app, Rect::new(10.0, 10.0, 200.0, 100.0));
        now.set(f64::from(i) + 0.1);
        let list = app.frame();
        assert_eq!(circles(&list).len(), 1, "pass {i}");
        assert_eq!(round_clips(&list)[0].0, Rect::new(10.0, 10.0, 200.0, 100.0));
        now.set(f64::from(i) + 1.0);
    }
    assert_eq!(taps.get(), 3);
}

#[test]
fn fast_out_slow_in_eases() {
    use super::fast_out_slow_in as ease;
    assert!(ease(0.0).abs() < 1e-4);
    assert!((ease(1.0) - 1.0).abs() < 1e-4);
    assert!((ease(0.5) - 0.7742).abs() < 0.01, "{}", ease(0.5));
}

// Modifiers written around a component belong to whoever wrote them.

fn x_of(app: &mut App, label: &str) -> f32 {
    find(&texts(&app.frame()), label).x
}

#[test]
fn modifiers_around_a_component_survive_its_updates() {
    let (inner, parent) = (State::new(5.0), State::new(10.0));
    let mut app = app(component(move || {
        let outer = parent.get();
        component(move || text("x").padding(inner.get())).padding(outer)
    }));
    assert_eq!(x_of(&mut app, "x"), 15.0);
    for i in 1..4 {
        let i = i as f32;
        inner.set(5.0 + i); // the component alone
        assert_eq!(x_of(&mut app, "x"), 14.0 + 2.0 * i);
        parent.set(10.0 + i); // then the view around it
        assert_eq!(x_of(&mut app, "x"), 15.0 + 2.0 * i);
    }
}

#[test]
fn modifiers_and_taps_follow_a_component_that_changes_branch() {
    let (show, other) = (State::new(false), State::new(0));
    let taps = Rc::new(std::cell::Cell::new(0));
    let t = taps.clone();
    let mut app = app(component(move || {
        other.get();
        let t = t.clone();
        // The row is skipped when only `other` changes.
        vstack(for_each(
            vec![1],
            |i| *i,
            move |_| {
                let t = t.clone();
                component(move || show.get().then(|| text("x").padding(1.0)))
                    .padding(2.0)
                    .clickable(move || t.set(t.get() + 1))
                    .padding(4.0)
            },
        ))
    }));
    app.frame();
    for i in 1..4 {
        show.set(true); // the component alone
        let drawn = texts(&app.frame());
        assert_eq!(find(&drawn, "x").x, 7.0);
        tap(&mut app, find(&drawn, "x"));
        assert_eq!(taps.get(), i);
        other.update(|n| *n += 1); // the stack reads its rows' nodes again
        assert_eq!(x_of(&mut app, "x"), 7.0);
        show.set(false);
        assert!(labels(&mut app).is_empty());
    }
    assert_eq!(app.cx.segment_taps.len(), 1, "no handler is left behind");
}

#[test]
fn nested_branches_keep_every_layer() {
    let (a, b) = (State::new(false), State::new(false));
    let mut app = app(component(move || {
        a.get()
            .then(|| component(move || b.get().then(|| text("x").padding(1.0))).padding(2.0))
    })
    .padding(4.0));
    for (show_a, show_b) in [
        (true, true),
        (true, false),
        (false, false),
        (true, true),
        (false, true),
        (true, true),
    ] {
        a.set(show_a);
        b.set(show_b);
        let x = texts(&app.frame()).first().map(|(_, r)| r.x);
        assert_eq!(x, (show_a && show_b).then_some(7.0));
    }
}

#[test]
fn a_clickable_around_a_button_keeps_its_own_action() {
    let color = State::new(Color::PRIMARY);
    let (own, outer) = (State::new(0), State::new(0));
    let mut app = app(component(move || {
        button("ok", move || own.update(|n| *n += 1)).background(color.get())
    })
    .clickable(move || outer.update(|n| *n += 1)));
    let drawn = texts(&app.frame());
    tap(&mut app, find(&drawn, "ok"));
    color.set(Color::BLACK); // the button alone rebuilds
    let drawn = texts(&app.frame());
    tap(&mut app, find(&drawn, "ok"));
    assert_eq!((own.get(), outer.get()), (0, 2));
}

// Lifetimes: tasks and the app or screen that started them.

#[test]
fn dropping_the_app_cancels_its_tasks() {
    let signal = Signal::default();
    let dropped = Rc::new(std::cell::Cell::new(0));
    let (s, d) = (signal.clone(), dropped.clone());
    let mut first = app(component(move || {
        let ticks = state(0);
        let (s, d) = (s.clone(), d.clone());
        text(ticks).task(async move {
            let _guard = Guard(d);
            s.await;
            ticks.update(|t| *t += 1);
        })
    }));
    first.frame();
    drop(first);
    assert_eq!(dropped.get(), 1, "the future went with the app");

    // The activity opens again in the same process.
    signal.fire();
    let mut second = app(text("second"));
    assert_eq!(labels(&mut second), ["second"]);
}

#[test]
fn a_tap_task_may_finish_after_its_screen_is_gone() {
    let signal = Signal::default();
    let finished = Rc::new(std::cell::Cell::new(false));
    let (s, f) = (signal.clone(), finished.clone());
    let show = State::new(true);
    let mut app = app(component(move || {
        let (s, f) = (s.clone(), f.clone());
        show.get().then(move || {
            component(move || {
                let saved = state(false);
                let (s, f) = (s.clone(), f.clone());
                button("save", move || {
                    let (s, f) = (s.clone(), f.clone());
                    spawn(async move {
                        s.await;
                        saved.set(true);
                        f.set(saved.try_get().is_none());
                    });
                })
            })
        })
    }));
    let drawn = texts(&app.frame());
    tap(&mut app, find(&drawn, "save"));
    app.frame();
    show.set(false);
    app.frame();
    signal.fire();
    app.frame();
    assert!(finished.get(), "the save ran to its end");
}

// --- Text fields ---

mod fields {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::{app, tap, texts};
    use crate::edit::{CharIdx, Command, Direction, ImeRequest, MoveUnit, Selection};
    use crate::prelude::*;
    use crate::{DrawCmd, Rect};

    thread_local! {
        static TITLE: Cell<Option<State<String>>> = const { Cell::new(None) };
        static NOTES: Cell<Option<State<String>>> = const { Cell::new(None) };
        static SUBMITTED: Cell<u32> = const { Cell::new(0) };
    }

    fn form() -> impl View {
        component(|| {
            let title = state(String::from("Milk"));
            let notes = state(String::new());
            TITLE.set(Some(title));
            NOTES.set(Some(notes));
            vstack((
                text_field(title)
                    .placeholder("Title")
                    .submit_label(Submit::Next),
                text_field(notes)
                    .placeholder("Notes")
                    .submit_label(Submit::Send)
                    .on_submit(|| SUBMITTED.set(SUBMITTED.get() + 1)),
                text(rx!("Title: {title}")),
            ))
            .spacing(8.0)
        })
    }

    fn title() -> State<String> {
        TITLE.get().unwrap()
    }

    fn notes() -> State<String> {
        NOTES.get().unwrap()
    }

    /// Field frames: the outlines drawn for them, top first.
    fn field_frames(app: &mut App) -> Vec<Rect> {
        app.frame()
            .commands()
            .iter()
            .filter_map(|c| match c {
                DrawCmd::StrokeRoundRect { rect, .. } => Some(*rect),
                _ => None,
            })
            .collect()
    }

    fn session(app: &mut App) -> u64 {
        let requests = app.take_ime_requests();
        match requests.iter().rev().find_map(|r| match r {
            ImeRequest::Show { session, .. } => Some(*session),
            _ => None,
        }) {
            Some(s) => s,
            None => panic!("no Show in {requests:?}"),
        }
    }

    #[test]
    fn a_tap_focuses_the_field_and_opens_the_keyboard() {
        let mut app = app(form());
        let frames = field_frames(&mut app);
        assert!(app.take_ime_requests().is_empty());
        assert_eq!(app.ime_session(), None);

        // Tap at the end of the text: the caret goes there.
        tap(&mut app, frames[0]);
        let requests = app.take_ime_requests();
        assert!(
            matches!(requests[0], ImeRequest::Show { config, .. } if config.submit == Submit::Next),
            "{requests:?}"
        );
        let snap = app.ime_snapshot().unwrap();
        assert_eq!(snap.text, "Milk");
        assert_eq!(snap.selection, (4, 4));
        // Focused, the outline is thicker and a caret is drawn.
        let list = app.frame();
        assert!(list
            .commands()
            .iter()
            .any(|c| matches!(c, DrawCmd::StrokeRoundRect { width, .. } if *width == 2.0)));
    }

    #[test]
    fn keyboard_typing_updates_the_bound_state_and_what_reads_it() {
        let mut app = app(form());
        let frames = field_frames(&mut app);
        tap(&mut app, frames[0]);
        let s = session(&mut app);
        assert!(app.ime_command(s, Command::compose(" an")));
        assert_eq!(
            title().get(),
            "Milk an",
            "the binding includes composing text"
        );
        assert!(app.ime_command(s, Command::commit(" and eggs")));
        assert_eq!(title().get(), "Milk and eggs");
        let drawn = texts(&app.frame());
        assert!(
            drawn.iter().any(|(t, _)| t == "Title: Milk and eggs"),
            "{drawn:?}"
        );
        // The keyboard's own edits are echoed as selection updates only.
        let requests = app.take_ime_requests();
        assert!(
            requests
                .iter()
                .all(|r| matches!(r, ImeRequest::Update { keyboard: true, .. })),
            "{requests:?}"
        );
    }

    #[test]
    fn setting_the_state_from_code_replaces_the_text_and_restarts_the_keyboard() {
        let mut app = app(form());
        let frames = field_frames(&mut app);
        tap(&mut app, frames[0]);
        let s = session(&mut app);
        app.ime_command(s, Command::compose("x"));
        app.take_ime_requests();
        title().set(String::new());
        app.frame();
        let snap = app.ime_snapshot().unwrap();
        assert_eq!(snap.text, "");
        assert_eq!(snap.composing, None);
        assert!(app
            .take_ime_requests()
            .contains(&ImeRequest::Restart { session: s }));
        // The field's own write does not come back as an app change.
        app.ime_command(s, Command::commit("Bread"));
        app.frame();
        assert!(!app
            .take_ime_requests()
            .iter()
            .any(|r| matches!(r, ImeRequest::Restart { .. })));
        assert_eq!(app.ime_snapshot().unwrap().text, "Bread");
    }

    #[test]
    fn next_moves_focus_and_old_sessions_are_ignored() {
        let mut app = app(form());
        let frames = field_frames(&mut app);
        tap(&mut app, frames[0]);
        let first = session(&mut app);
        app.ime_action(first);
        let second = session(&mut app);
        assert_ne!(first, second);
        assert!(
            app.ime_snapshot().unwrap().text.is_empty(),
            "the notes field"
        );
        // A late call meant for the title field changes nothing.
        assert!(!app.ime_command(first, Command::commit("late")));
        assert_eq!(title().get(), "Milk");
        // Send runs the handler and keeps the keyboard.
        let before = SUBMITTED.get();
        app.ime_command(second, Command::commit("hi"));
        app.ime_action(second);
        assert_eq!(SUBMITTED.get(), before + 1);
        assert_eq!(app.ime_session(), Some(second));
        assert_eq!(notes().get(), "hi");
    }

    #[test]
    fn enter_in_a_single_line_field_submits() {
        let mut app = app(form());
        let frames = field_frames(&mut app);
        tap(&mut app, frames[1]);
        let s = session(&mut app);
        let before = SUBMITTED.get();
        app.ime_command(s, Command::InsertNewline);
        assert_eq!(SUBMITTED.get(), before + 1);
        assert_eq!(notes().get(), "", "no newline went in");
    }

    #[test]
    fn a_tap_elsewhere_ends_focus_and_hides_the_keyboard() {
        let mut app = app(form());
        let frames = field_frames(&mut app);
        tap(&mut app, frames[0]);
        session(&mut app);
        tap(&mut app, Rect::new(0.0, 700.0, 10.0, 10.0));
        assert_eq!(app.take_ime_requests(), vec![ImeRequest::Hide]);
        assert_eq!(app.ime_session(), None);
    }

    #[test]
    fn a_drag_over_nothing_that_cannot_scroll_keeps_focus() {
        let mut app = app(form());
        let frames = field_frames(&mut app);
        tap(&mut app, frames[0]);
        let s = session(&mut app);
        app.take_ime_requests();
        app.pointer_down(5.0, 700.0);
        app.pointer_move(5.0, 600.0);
        app.pointer_up(5.0, 500.0);
        assert_eq!(app.ime_session(), Some(s), "still focused");
        assert!(!app.take_ime_requests().contains(&ImeRequest::Hide));
        // A small wobble is still a tap.
        app.pointer_down(5.0, 700.0);
        app.pointer_move(6.0, 701.0);
        app.pointer_up(6.0, 701.0);
        assert_eq!(app.ime_session(), None);
    }

    #[test]
    fn a_tap_in_the_text_places_the_caret() {
        let mut app = app(form());
        let frames = field_frames(&mut app);
        // Padding 16, 8 px per char (16 px font): x = 16 + 2 chars.
        let (x, y) = (
            frames[0].x + 16.0 + 16.0,
            frames[0].y + frames[0].height / 2.0,
        );
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        let s = session(&mut app);
        assert_eq!(app.ime_snapshot().unwrap().selection, (2, 2));
        app.ime_command(
            s,
            Command::SetSelection(Selection::new(
                crate::edit::CharIdx(0),
                crate::edit::CharIdx(4),
            )),
        );
        assert_eq!(app.ime_snapshot().unwrap().selection, (0, 4));
    }

    /// Taps once at (x, y), logical pixels.
    fn tap_at(app: &mut App, x: f32, y: f32) {
        app.pointer_down(x, y);
        app.pointer_up(x, y);
    }

    fn caret_drawn(list: &crate::DisplayList) -> bool {
        // The caret is the only 2-wide fill in the form.
        list.commands()
            .iter()
            .any(|c| matches!(c, DrawCmd::FillRect { rect, .. } if rect.width == 2.0))
    }

    #[test]
    fn a_double_tap_selects_the_word_under_it() {
        let mut app = app(form());
        let now = super::clock(&mut app);
        let frames = field_frames(&mut app);
        title().set("Milk and eggs".into());
        tap(&mut app, frames[0]);
        let s = session(&mut app);
        app.frame();
        // Inside "and" (chars 5..8).
        let r = app.ime_caret_at(s, 6).unwrap();
        let (x, y) = (r.x + 2.0, r.y + r.height / 2.0);
        now.set(1.0);
        tap_at(&mut app, x, y);
        assert_eq!(app.ime_snapshot().unwrap().selection, (6, 6));
        now.set(1.2);
        tap_at(&mut app, x, y);
        assert_eq!(app.ime_snapshot().unwrap().selection, (5, 8));
        // Too slow for a double tap: the caret moves.
        now.set(2.0);
        tap_at(&mut app, x, y);
        now.set(2.5);
        tap_at(&mut app, x, y);
        assert_eq!(app.ime_snapshot().unwrap().selection, (6, 6));
    }

    #[test]
    fn ios_taps_put_the_caret_at_a_word_edge() {
        let mut app = app(form());
        app.set_text_gestures(crate::app::TextGestures::Ios);
        let now = super::clock(&mut app);
        let frames = field_frames(&mut app);
        title().set("Milk and eggs".into());
        tap(&mut app, frames[0]);
        let s = session(&mut app);
        app.frame();
        let at = |app: &App, pos: usize| {
            let r = app.ime_caret_at(s, pos).unwrap();
            (r.x + 1.0, r.y + r.height / 2.0)
        };
        // "and" is chars 5..8: near its start, then near its end.
        let (x, y) = at(&app, 6);
        now.set(1.0);
        tap_at(&mut app, x, y);
        assert_eq!(app.ime_snapshot().unwrap().selection, (5, 5));
        let (x, y) = at(&app, 7);
        now.set(2.0);
        tap_at(&mut app, x, y);
        assert_eq!(app.ime_snapshot().unwrap().selection, (8, 8));
        // A double tap still selects the word.
        now.set(2.2);
        tap_at(&mut app, x, y);
        assert_eq!(app.ime_snapshot().unwrap().selection, (5, 8));
    }

    /// The app with "Milk and eggs" in the focused title field and its
    /// clock at 1 s.
    fn selecting(gestures: crate::app::TextGestures) -> (App, Rc<Cell<f64>>) {
        let mut app = app(form());
        app.set_text_gestures(gestures);
        let now = super::clock(&mut app);
        let frames = field_frames(&mut app);
        title().set("Milk and eggs".into());
        tap(&mut app, frames[0]);
        app.frame();
        now.set(1.0);
        (app, now)
    }

    /// The window point just right of caret position `pos`, mid-line.
    fn at(app: &App, pos: usize) -> (f32, f32) {
        let r = app.ime_caret_at(app.ime_session().unwrap(), pos).unwrap();
        (r.x + 1.0, r.y + r.height / 2.0)
    }

    fn selection(app: &App) -> (usize, usize) {
        app.ime_snapshot().unwrap().selection
    }

    /// Circles of `radius` in the frame: handle drops or knobs.
    fn circles(list: &crate::DisplayList, radius: f32) -> usize {
        list.commands()
            .iter()
            .filter(|c| matches!(c, DrawCmd::FillCircle { radius: r, .. } if *r == radius))
            .count()
    }

    #[test]
    fn a_long_press_selects_the_word_and_shows_handles() {
        let (mut app, now) = selecting(crate::app::TextGestures::Android);
        let (x, y) = at(&app, 6);
        app.pointer_down(x, y);
        app.frame();
        let wait = app.wake_in().unwrap();
        assert!(
            wait > 0.0 && wait <= 0.5,
            "wakes for the long press: {wait}"
        );
        now.set(1.3);
        app.frame();
        assert_eq!(selection(&app), (13, 13), "not yet");
        now.set(1.5);
        assert!(app.needs_frame());
        let list = app.frame();
        assert_eq!(selection(&app), (5, 8));
        assert_eq!(circles(&list, 11.0), 2, "a handle at each end");
        // Over the space after "and", the selection stops at the word's end.
        let (gap, _) = at(&app, 8);
        let (gap_end, _) = at(&app, 9);
        app.pointer_move(gap + (gap_end - gap) * 0.3, y);
        assert_eq!(selection(&app), (5, 8), "a gap is not a word");
        // Dragging on grows the selection word by word.
        let (x2, y2) = at(&app, 10);
        app.pointer_move(x2, y2);
        assert_eq!(selection(&app), (5, 13));
        let (x0, y0) = at(&app, 1);
        app.pointer_move(x0, y0);
        assert_eq!(selection(&app), (8, 0));
        // Lifting is not a tap: the selection stays.
        app.pointer_up(x0, y0);
        assert_eq!(selection(&app), (8, 0));
        // A tap closes it, and the handles go.
        now.set(3.0);
        tap_at(&mut app, x, y);
        assert_eq!(selection(&app), (6, 6));
        assert_eq!(circles(&app.frame(), 11.0), 0);
    }

    #[test]
    fn moving_before_the_long_press_cancels_it() {
        let (mut app, now) = selecting(crate::app::TextGestures::Android);
        let before = selection(&app);
        let (x, y) = at(&app, 6);
        app.pointer_down(x, y);
        now.set(1.1);
        app.pointer_move(x + 30.0, y);
        now.set(1.6);
        app.frame();
        assert_eq!(selection(&app), before);
    }

    #[test]
    fn dragging_a_handle_moves_that_end() {
        let (mut app, now) = selecting(crate::app::TextGestures::Android);
        let (x, y) = at(&app, 6);
        tap_at(&mut app, x, y);
        now.set(1.1);
        tap_at(&mut app, x, y);
        assert_eq!(selection(&app), (5, 8));
        let list = app.frame();
        assert_eq!(circles(&list, 11.0), 2);
        // Grab the end handle: below the text, right of the end.
        let (ex, ey) = at(&app, 8);
        let h = {
            let s = app.ime_session().unwrap();
            app.ime_caret_at(s, 8).unwrap().height
        };
        let grab = (ex + 11.0, ey + h / 2.0 + 11.0);
        app.pointer_down(grab.0, grab.1);
        let (tx, _) = at(&app, 11);
        app.pointer_move(grab.0 + (tx - ex), grab.1);
        assert_eq!(selection(&app), (5, 11));
        // Dragging it onto the other end does not close the selection.
        let (sx, _) = at(&app, 5);
        app.pointer_move(grab.0 + (sx - ex), grab.1);
        assert_eq!(selection(&app), (5, 11));
        app.pointer_up(grab.0, grab.1);
        assert_eq!(selection(&app), (5, 11));
    }

    #[test]
    fn on_ios_a_long_press_moves_the_caret() {
        let (mut app, now) = selecting(crate::app::TextGestures::Ios);
        let (x, y) = at(&app, 6);
        app.pointer_down(x, y);
        now.set(1.5);
        let list = app.frame();
        // Exactly under the finger, not at the word's edge.
        assert_eq!(selection(&app), (6, 6));
        assert_eq!(circles(&list, 5.0), 0);
        let (x2, y2) = at(&app, 10);
        app.pointer_move(x2, y2);
        assert_eq!(selection(&app), (10, 10));
        app.pointer_up(x2, y2);
        assert_eq!(selection(&app), (10, 10));
        // A double tap selects with bar handles.
        now.set(3.0);
        tap_at(&mut app, x, y);
        now.set(3.1);
        tap_at(&mut app, x, y);
        assert_eq!(selection(&app), (5, 8));
        assert_eq!(circles(&app.frame(), 5.0), 2);
    }

    /// The edit menu's items in the frame, with where they are.
    fn menu(list: &crate::DisplayList) -> Vec<(String, Rect)> {
        texts(list)
            .into_iter()
            .filter(|(t, _)| ["Cut", "Copy", "Paste", "Select all"].contains(&t.as_str()))
            .collect()
    }

    fn menu_labels(list: &crate::DisplayList) -> Vec<String> {
        menu(list).into_iter().map(|(t, _)| t).collect()
    }

    /// Taps the drawn menu item `label`.
    fn tap_item(app: &mut App, label: &str) {
        let (_, r) = menu(&app.frame())
            .into_iter()
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("no {label} in the menu"));
        tap_at(app, r.x + 1.0, r.y + r.height / 2.0);
    }

    /// Holds the finger on caret position `pos` past the long press, then
    /// lifts it.
    fn long_press(app: &mut App, now: &Cell<f64>, pos: usize) {
        let (x, y) = at(app, pos);
        app.pointer_down(x, y);
        app.frame();
        now.set(now.get() + 0.6);
        app.frame();
        app.pointer_up(x, y);
    }

    #[test]
    fn the_menu_opens_after_a_long_press_and_copies() {
        let (mut app, now) = selecting(crate::app::TextGestures::Android);
        assert!(menu(&app.frame()).is_empty(), "no menu after a plain tap");
        long_press(&mut app, &now, 6);
        assert_eq!(selection(&app), (5, 8));
        assert_eq!(
            menu_labels(&app.frame()),
            ["Cut", "Copy", "Paste", "Select all"]
        );
        app.take_ime_requests();
        now.set(now.get() + 1.0);
        tap_item(&mut app, "Copy");
        let requests = app.take_ime_requests();
        assert!(
            requests.contains(&ImeRequest::SetClipboard("and".into())),
            "{requests:?}"
        );
        assert_eq!(title().get(), "Milk and eggs", "copy keeps the text");
        assert_eq!(selection(&app), (5, 8), "and the selection");
        assert!(menu(&app.frame()).is_empty(), "the menu closes");
    }

    #[test]
    fn cut_removes_the_selection_and_select_all_keeps_the_menu() {
        let (mut app, now) = selecting(crate::app::TextGestures::Android);
        long_press(&mut app, &now, 6);
        now.set(now.get() + 1.0);
        tap_item(&mut app, "Select all");
        assert_eq!(selection(&app), (0, 13));
        assert_eq!(menu_labels(&app.frame()), ["Cut", "Copy", "Paste"]);
        app.take_ime_requests();
        now.set(now.get() + 1.0);
        tap_item(&mut app, "Cut");
        let requests = app.take_ime_requests();
        assert!(requests.contains(&ImeRequest::SetClipboard("Milk and eggs".into())));
        assert!(
            requests
                .iter()
                .any(|r| matches!(r, ImeRequest::Restart { .. })),
            "the keyboard restarts: {requests:?}"
        );
        assert_eq!(title().get(), "");
        assert!(menu(&app.frame()).is_empty());
    }

    #[test]
    fn tapping_the_caret_toggles_the_menu_and_paste_asks_the_host() {
        let (mut app, now) = selecting(crate::app::TextGestures::Android);
        let (x, y) = at(&app, 13);
        // The caret is at the end already: tapping it opens the menu.
        tap_at(&mut app, x, y);
        assert_eq!(menu_labels(&app.frame()), ["Paste", "Select all"]);
        // Tapping it again closes it.
        now.set(now.get() + 1.0);
        tap_at(&mut app, x, y);
        assert!(menu(&app.frame()).is_empty());
        now.set(now.get() + 1.0);
        tap_at(&mut app, x, y);
        now.set(now.get() + 1.0);
        app.take_ime_requests();
        tap_item(&mut app, "Paste");
        let session = app.ime_session().unwrap();
        let requests = app.take_ime_requests();
        assert!(
            requests.contains(&ImeRequest::Paste { session }),
            "{requests:?}"
        );
        assert!(app.ime_paste(session, " too".into()));
        assert_eq!(title().get(), "Milk and eggs too");
        assert_eq!(selection(&app), (17, 17));
        // A tap elsewhere in the text only moves the caret.
        now.set(now.get() + 1.0);
        let (x, y) = at(&app, 2);
        tap_at(&mut app, x, y);
        assert!(menu(&app.frame()).is_empty());
    }

    #[test]
    fn typing_closes_the_menu_and_an_empty_clipboard_drops_paste() {
        let (mut app, now) = selecting(crate::app::TextGestures::Android);
        app.set_clipboard_has_text(false);
        long_press(&mut app, &now, 6);
        assert_eq!(menu_labels(&app.frame()), ["Cut", "Copy", "Select all"]);
        let session = app.ime_session().unwrap();
        // Marking the word for suggestions leaves it open.
        app.ime_command(
            session,
            Command::SetComposingRegion(crate::edit::CharIdx(5)..crate::edit::CharIdx(8)),
        );
        assert!(!menu(&app.frame()).is_empty());
        app.ime_command(session, Command::commit("or"));
        assert_eq!(title().get(), "Milk or eggs");
        assert!(menu(&app.frame()).is_empty());
    }

    thread_local! {
        static LINES: Cell<Option<State<String>>> = const { Cell::new(None) };
    }

    /// A multiline field holding three lines of 6, 2 and 6 characters,
    /// focused with the caret at `pos`.
    fn lines_at(pos: usize) -> App {
        let mut app = app(component(|| {
            let text = state(String::from("abcdef\nab\nabcdef"));
            LINES.set(Some(text));
            vstack((text_field(text).multiline(5),))
        }));
        app.frame();
        let frames = field_frames(&mut app);
        tap(&mut app, frames[0]);
        app.frame();
        let session = app.ime_session().unwrap();
        app.ime_command(
            session,
            Command::SetSelection(Selection::caret(CharIdx(pos))),
        );
        app.frame();
        app
    }

    fn press(app: &mut App, unit: MoveUnit, direction: Direction, extend: bool) -> (usize, usize) {
        let session = app.ime_session().unwrap();
        app.ime_command(
            session,
            Command::Move {
                unit,
                direction,
                extend,
            },
        );
        app.frame();
        selection(app)
    }

    #[test]
    fn up_and_down_keep_the_caret_x_across_a_short_line() {
        let mut app = lines_at(5);
        use Direction::*;
        // Down to the end of "ab", then on to the same x on the third line.
        assert_eq!(press(&mut app, MoveUnit::Row, Forward, false), (9, 9));
        assert_eq!(press(&mut app, MoveUnit::Row, Forward, false), (15, 15));
        // From the last line, down goes to the end.
        assert_eq!(press(&mut app, MoveUnit::Row, Forward, false), (16, 16));
        assert_eq!(press(&mut app, MoveUnit::Row, Backward, false), (9, 9));
        // A new run starts from where the caret is.
        assert_eq!(press(&mut app, MoveUnit::Grapheme, Backward, false), (8, 8));
        assert_eq!(press(&mut app, MoveUnit::Row, Backward, false), (1, 1));
        // From the first line, up goes to the start.
        assert_eq!(press(&mut app, MoveUnit::Row, Backward, false), (0, 0));
        let session = app.ime_session().unwrap();
        assert_eq!(app.ime_position_by_rows(session, 5, 2), Some(15));
        assert_eq!(app.ime_position_by_rows(session, 15, -1), Some(9));
    }

    #[test]
    fn home_and_end_go_to_the_laid_out_line_and_shift_extends() {
        let mut app = lines_at(12);
        use Direction::*;
        assert_eq!(press(&mut app, MoveUnit::Line, Backward, false), (10, 10));
        assert_eq!(press(&mut app, MoveUnit::Line, Forward, false), (16, 16));
        assert_eq!(press(&mut app, MoveUnit::Row, Backward, true), (16, 9));
        assert_eq!(press(&mut app, MoveUnit::Line, Backward, true), (16, 7));
        // Without shift, a selection moves from its side towards the move.
        assert_eq!(press(&mut app, MoveUnit::Row, Backward, false), (0, 0));
    }

    #[test]
    fn the_menu_comes_back_after_a_scroll() {
        let mut app = app(component(|| {
            let title = state(String::from("Milk and eggs"));
            TITLE.set(Some(title));
            scroll(vstack((text_field(title), text("filler").height(2000.0)))).fill_max_size()
        }));
        let now = super::clock(&mut app);
        app.frame();
        let frames = field_frames(&mut app);
        tap(&mut app, frames[0]);
        app.frame();
        now.set(1.0);
        long_press(&mut app, &now, 6);
        assert!(!menu(&app.frame()).is_empty());
        // A drag on the page scrolls it; the menu hides meanwhile.
        now.set(3.0);
        app.pointer_down(200.0, 400.0);
        app.pointer_move(200.0, 380.0);
        app.pointer_move(200.0, 360.0);
        assert!(menu(&app.frame()).is_empty(), "hidden while scrolling");
        app.pointer_up(200.0, 360.0);
        let list = app.frame();
        let items = menu(&list);
        assert!(!items.is_empty(), "back after the scroll");
        assert_eq!(selection(&app), (5, 8));
    }

    #[test]
    fn ios_asks_the_host_for_the_system_menu() {
        let (mut app, now) = selecting(crate::app::TextGestures::Ios);
        app.take_ime_requests();
        let (x, y) = at(&app, 6);
        tap_at(&mut app, x, y);
        now.set(now.get() + 0.1);
        tap_at(&mut app, x, y);
        assert_eq!(selection(&app), (5, 8));
        let session = app.ime_session().unwrap();
        let shows: Vec<_> = app
            .take_ime_requests()
            .into_iter()
            .filter_map(|r| match r {
                ImeRequest::ShowMenu {
                    session: s,
                    rect,
                    actions,
                } => Some((s, rect, actions)),
                _ => None,
            })
            .collect();
        assert_eq!(shows.len(), 1, "{shows:?}");
        let (s, rect, actions) = &shows[0];
        assert_eq!(*s, session);
        use crate::edit::EditAction::*;
        assert_eq!(actions, &[Cut, Copy, Paste, SelectAll]);
        let start = app.ime_caret_at(session, 5).unwrap();
        let end = app.ime_caret_at(session, 8).unwrap();
        assert_eq!((rect.x, rect.x + rect.width), (start.x, end.x));
        assert!(menu(&app.frame()).is_empty(), "Morpho draws no menu on iOS");
        assert!(app.take_ime_requests().is_empty(), "asked once");
        // A tap elsewhere hides it.
        now.set(now.get() + 1.0);
        let (x, y) = at(&app, 11);
        tap_at(&mut app, x, y);
        assert!(app.take_ime_requests().contains(&ImeRequest::HideMenu));
    }

    #[test]
    fn the_caret_blinks_and_stays_on_while_typing() {
        let mut app = app(form());
        let now = super::clock(&mut app);
        let frames = field_frames(&mut app);
        tap(&mut app, frames[0]);
        let s = session(&mut app);
        assert!(caret_drawn(&app.frame()));
        assert_eq!(app.wake_in(), Some(0.5));
        assert!(!app.needs_frame());
        now.set(0.5);
        assert!(app.needs_frame(), "due to blink");
        assert!(!caret_drawn(&app.frame()));
        assert_eq!(app.wake_in(), Some(0.5));
        now.set(1.0);
        assert!(caret_drawn(&app.frame()));
        // Typing in the off phase shows it at once and restarts the blink.
        now.set(1.6);
        assert!(!caret_drawn(&app.frame()));
        app.ime_command(s, Command::commit("s"));
        assert!(caret_drawn(&app.frame()));
        assert!((app.wake_in().unwrap() - 0.5).abs() < 1e-9);
        // No focus, no blink.
        app.blur();
        app.frame();
        assert_eq!(app.wake_in(), None);
    }

    #[test]
    fn no_blink_timer_while_text_is_selected() {
        let mut app = app(form());
        let frames = field_frames(&mut app);
        tap(&mut app, frames[0]);
        let s = session(&mut app);
        app.ime_command(s, Command::SelectAll);
        app.frame();
        assert_eq!(app.wake_in(), None);
    }

    fn tall_form() -> impl View {
        component(|| {
            let value = state(String::new());
            TITLE.set(Some(value));
            scroll(vstack((
                text("Top").height(700.0),
                text_field(value).placeholder("Low down"),
            )))
        })
    }

    #[test]
    fn the_focused_field_scrolls_above_the_keyboard() {
        let mut app = app(tall_form());
        let frames = field_frames(&mut app);
        let field = frames[0];
        assert!(field.y > 650.0);
        tap(&mut app, field);
        app.set_keyboard_inset(300.0);
        app.frame();
        let caret = app.ime_snapshot().unwrap().caret;
        assert!(
            caret.y + caret.height <= 800.0 - 300.0,
            "caret {caret:?} clear of the keyboard"
        );
    }

    #[test]
    fn a_removed_field_loses_focus() {
        thread_local! {
            static SHOW: Cell<Option<State<bool>>> = const { Cell::new(None) };
        }
        let root = component(|| {
            let show = state(true);
            let value = state(String::new());
            SHOW.set(Some(show));
            vstack(((show.get()).then(|| text_field(value)),))
        });
        let mut app = app(root);
        let frames = field_frames(&mut app);
        tap(&mut app, frames[0]);
        session(&mut app);
        SHOW.get().unwrap().set(false);
        app.frame();
        assert_eq!(app.take_ime_requests(), vec![ImeRequest::Hide]);
        assert_eq!(app.ime_session(), None);
    }

    #[test]
    fn secure_fields_draw_bullets() {
        let root = component(|| {
            let value = state(String::from("pw"));
            secure_field(value)
        });
        let mut app = app(root);
        let drawn = texts(&app.frame());
        assert_eq!(drawn[0].0, "\u{2022}\u{2022}");
        let _ = Rc::new(0);
    }

    /// The magnifier in the frame: what it copies and where it draws it.
    fn loupe(list: &crate::DisplayList) -> Option<(Rect, Rect)> {
        list.commands().iter().find_map(|c| match c {
            DrawCmd::Magnifier { source, dest, .. } => Some((*source, *dest)),
            _ => None,
        })
    }

    #[test]
    fn dragging_a_handle_shows_the_magnifier_over_the_row() {
        let (mut app, now) = selecting(crate::app::TextGestures::Android);
        let (x, y) = at(&app, 6);
        tap_at(&mut app, x, y);
        now.set(1.1);
        tap_at(&mut app, x, y);
        assert_eq!(loupe(&app.frame()), None, "not for a double tap");
        let (ex, ey) = at(&app, 8);
        let h = {
            let s = app.ime_session().unwrap();
            app.ime_caret_at(s, 8).unwrap().height
        };
        let grab = (ex + 11.0, ey + h / 2.0 + 11.0);
        app.pointer_down(grab.0, grab.1);
        assert!(app.needs_frame(), "the grab draws the magnifier");
        let (source, dest) = loupe(&app.frame()).expect("shown from the grab");
        // Centred on the handle's point, on the row's middle, 1.25x.
        assert!((source.x + source.width / 2.0 - (ex - 1.0)).abs() < 0.5);
        assert!((source.y + source.height / 2.0 - ey).abs() < 0.5);
        assert!((dest.width / source.width - 1.25).abs() < 1e-3);
        let row = (ey - h / 2.0, ey + h / 2.0);
        assert!(
            dest.y + dest.height <= row.0 + 0.5 || dest.y >= row.1 - 0.5,
            "{dest:?} clear of the row {row:?}"
        );
        // It follows the finger along the row.
        app.pointer_move(grab.0 + 20.0, grab.1 + 3.0);
        let (moved, _) = loupe(&app.frame()).unwrap();
        assert!((moved.x - source.x - 20.0).abs() < 0.5);
        assert_eq!(moved.y, source.y, "on the same row");
        app.pointer_up(grab.0 + 20.0, grab.1);
        assert_eq!(loupe(&app.frame()), None, "gone on lift");
    }

    #[test]
    fn an_android_long_press_shows_no_magnifier() {
        let (mut app, now) = selecting(crate::app::TextGestures::Android);
        let (x, y) = at(&app, 6);
        app.pointer_down(x, y);
        now.set(1.5);
        assert_eq!(loupe(&app.frame()), None);
        let (x2, y2) = at(&app, 10);
        app.pointer_move(x2, y2);
        assert_eq!(loupe(&app.frame()), None);
    }

    #[test]
    fn on_ios_the_magnifier_follows_a_long_press() {
        let (mut app, now) = selecting(crate::app::TextGestures::Ios);
        let (x, y) = at(&app, 6);
        app.pointer_down(x, y);
        assert_eq!(loupe(&app.frame()), None, "not before the long press");
        now.set(1.5);
        let (source, dest) = loupe(&app.frame()).expect("shown when it fires");
        assert!((source.x + source.width / 2.0 - x).abs() < 0.5);
        assert!((dest.width / source.width - 1.5).abs() < 1e-3);
        // Still: the frame keeps it; moving keeps it on the finger.
        let (x2, y2) = at(&app, 10);
        app.pointer_move(x2, y2);
        let (moved, _) = loupe(&app.frame()).unwrap();
        assert!((moved.x + moved.width / 2.0 - x2).abs() < 0.5);
        app.pointer_up(x2, y2);
        assert_eq!(loupe(&app.frame()), None);
    }

    #[test]
    fn the_magnifier_stays_over_the_field_text() {
        let (mut app, now) = selecting(crate::app::TextGestures::Ios);
        let (x, y) = at(&app, 6);
        app.pointer_down(x, y);
        now.set(1.5);
        app.frame();
        // Far right of the field, and past the window's edge.
        app.pointer_move(10_000.0, y);
        let (source, dest) = loupe(&app.frame()).unwrap();
        let field = field_frames(&mut app)[0];
        let center = source.x + source.width / 2.0;
        assert!(center <= field.x + field.width, "{center} within {field:?}");
        assert!(
            dest.x + dest.width <= app.size.width + 0.01,
            "inside the window"
        );
        assert!(dest.y >= 0.0);
    }

    #[test]
    fn the_magnifier_goes_above_the_row_when_there_is_room() {
        let (mut app, now) = selecting(crate::app::TextGestures::Android);
        // Before the menu and handles add outlines of their own.
        let frames = field_frames(&mut app);
        let (x, y) = at(&app, 6);
        tap_at(&mut app, x, y);
        now.set(1.1);
        tap_at(&mut app, x, y);
        app.frame();
        let (ex, ey) = at(&app, 8);
        let h = {
            let s = app.ime_session().unwrap();
            app.ime_caret_at(s, 8).unwrap().height
        };
        app.pointer_down(ex + 11.0, ey + h / 2.0 + 11.0);
        let (_, dest) = loupe(&app.frame()).unwrap();
        // Near the top: no room, so it is below the row.
        assert!(dest.y >= ey + h / 2.0 - 0.5, "{dest:?}");
        // The second field is lower down: there is room above its row.
        app.pointer_up(ex + 11.0, ey + h / 2.0 + 11.0);
        notes().set("Bread and jam".into());
        now.set(2.0);
        tap(&mut app, frames[1]);
        app.frame();
        let (x, y) = at(&app, 7);
        now.set(3.0);
        tap_at(&mut app, x, y);
        now.set(3.1);
        tap_at(&mut app, x, y);
        assert_eq!(selection(&app), (6, 9));
        app.frame();
        let (ex, ey) = at(&app, 9);
        app.pointer_down(ex + 11.0, ey + h / 2.0 + 11.0);
        let (_, dest) = loupe(&app.frame()).unwrap();
        assert!(dest.y + dest.height <= ey - h / 2.0 + 0.5, "{dest:?} above");
    }
}

// A row removed by its parent never runs again.

#[test]
fn a_removed_row_does_not_run_again() {
    let items = State::new(vec![(1, "a"), (2, "b")]);
    let mut app = app(component(move || {
        let ids: Vec<i32> = items.with(|v| v.iter().map(|i| i.0).collect());
        vstack(for_each(
            ids,
            |i| *i,
            move |id| {
                let label = items.with(|v| v.iter().find(|i| i.0 == id).expect("the row's item").1);
                text(label)
            },
        ))
    }));
    assert_eq!(labels(&mut app), ["a", "b"]);
    items.update(|v| {
        v.remove(1);
        v[0].1 = "A";
    });
    assert_eq!(labels(&mut app), ["A"]);
}

#[test]
fn a_removed_rows_derived_does_not_run_again() {
    let items = State::new(vec![(1, 5), (2, 6)]);
    let mut app = app(component(move || {
        let ids: Vec<i32> = items.with(|v| v.iter().map(|i| i.0).collect());
        vstack(for_each(
            ids,
            |i| *i,
            move |id| {
                let value = derived(move || {
                    items.with(|v| v.iter().find(|i| i.0 == id).expect("the row's item").1)
                });
                text(format!("{}", value.get()))
            },
        ))
    }));
    assert_eq!(labels(&mut app), ["5", "6"]);
    items.update(|v| {
        v.remove(1);
        v[0].1 = 7;
    });
    assert_eq!(labels(&mut app), ["7"]);
}
