//! Dragging sheets: detents, drag to dismiss, scrolls inside a sheet,
//! `sheet_item` and `full_screen_cover`.

use std::cell::Cell;
use std::rc::Rc;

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

fn top_of(list: &DisplayList, wanted: &str) -> f32 {
    find(list, wanted)
        .unwrap_or_else(|| panic!("{wanted} is drawn"))
        .y
}

/// The strongest scrim drawn over the whole window, 0 when there is none.
fn scrim_alpha(list: &DisplayList) -> u8 {
    list.commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::FillRect { rect, color }
                if rect.width >= 400.0 && rect.height >= 800.0 && color.a < 255 =>
            {
                Some(color.a)
            }
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

/// An app on a 400 × 800 window, its `show` state, and a test clock.
struct Fixture {
    app: App,
    show: State<bool>,
    clock: Rc<Cell<f64>>,
}

impl Fixture {
    fn new<V: View>(look: Look, root: impl Fn(State<bool>) -> V + 'static) -> Self {
        set_look(look);
        let slot = Rc::new(Cell::new(None));
        let s = slot.clone();
        let view = component(move || {
            let show = state(false);
            s.set(Some(show));
            root(show)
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
            clock,
        }
    }

    /// Opens the sheet and lets it arrive.
    fn open(&mut self) -> DisplayList {
        self.show.set(true);
        self.settle()
    }

    /// A frame after every transition has ended.
    fn settle(&mut self) -> DisplayList {
        self.app.frame();
        self.clock.set(self.clock.get() + 1.0);
        self.app.frame()
    }

    /// Drags from `from` down by `dy` (negative: up) over `seconds`, in
    /// ten steps, and lifts the finger. Returns the frame drawn just
    /// before the release.
    fn drag(&mut self, from: (f32, f32), dy: f32, seconds: f64) -> DisplayList {
        let (x, y) = from;
        self.app.pointer_down(x, y);
        for i in 1..=10 {
            self.clock.set(self.clock.get() + seconds / 10.0);
            self.app.pointer_move(x, y + dy * i as f32 / 10.0);
        }
        let held = self.app.frame();
        self.app.pointer_up(x, y + dy);
        held
    }
}

fn detent_root(show: State<bool>) -> impl View {
    vstack((text("Page"), spacer()))
        .sheet(show, || text("Top").padding(16.0))
        .detents([Detent::Medium, Detent::Large])
}

#[test]
fn a_sheet_with_detents_opens_at_the_lowest_and_drags_up_to_the_next() {
    let mut f = Fixture::new(Look::Material, detent_root);
    let medium = top_of(&f.open(), "Top");
    // Half the window: its top edge is at 400, then the handle (48) and
    // the padding.
    assert!((medium - 464.0).abs() < 0.5, "{medium}");

    // Slowly up by 300: past halfway to Large, so it settles there.
    let held = f.drag((200.0, medium), -300.0, 1.0);
    let during = top_of(&held, "Top");
    assert!(
        (medium - during - 300.0).abs() < 1.0,
        "follows the finger: {during}"
    );
    let large = top_of(&f.settle(), "Top");
    assert!((medium - large - 400.0).abs() < 0.5, "at Large: {large}");
    assert!(f.show.get());
}

#[test]
fn a_short_slow_drag_settles_back_at_the_detent() {
    let mut f = Fixture::new(Look::Material, detent_root);
    let medium = top_of(&f.open(), "Top");
    f.drag((200.0, medium), -100.0, 1.0);
    assert!((top_of(&f.settle(), "Top") - medium).abs() < 0.5);
    f.drag((200.0, medium), 100.0, 1.0);
    assert!((top_of(&f.settle(), "Top") - medium).abs() < 0.5);
    assert!(f.show.get());
}

#[test]
fn a_flick_goes_one_detent_and_a_flick_down_from_the_lowest_closes() {
    let mut f = Fixture::new(Look::Material, detent_root);
    let medium = top_of(&f.open(), "Top");
    // A short fast flick up: Large.
    f.drag((200.0, medium), -60.0, 0.05);
    let large = top_of(&f.settle(), "Top");
    assert!((medium - large - 400.0).abs() < 0.5, "{large}");
    // A short fast flick down from Large: Medium, still open.
    f.drag((200.0, large), 60.0, 0.05);
    assert!((top_of(&f.settle(), "Top") - medium).abs() < 0.5);
    assert!(f.show.get());
    // Again from Medium: closed.
    f.drag((200.0, medium), 60.0, 0.05);
    assert!(!f.show.get());
    assert!(find(&f.settle(), "Top").is_none());
}

#[test]
fn dragging_a_sheet_down_fades_the_scrim_and_far_enough_closes_it() {
    let mut f = Fixture::new(Look::Material, |show| {
        vstack((text("Page"), spacer())).sheet(show, || {
            vstack((text("Fits"), text("its content")))
                .padding(16.0)
                .height(200.0)
        })
    });
    let list = f.open();
    let full = scrim_alpha(&list);
    let top = top_of(&list, "Fits");
    assert!(full > 0);

    // Down by a third of its height, slowly: the scrim fades with it, and
    // the sheet comes back.
    let held = f.drag((200.0, top), 80.0, 1.0);
    assert!((top_of(&held, "Fits") - top - 80.0).abs() < 1.0);
    let faded = scrim_alpha(&held);
    assert!(faded < full && faded > 0, "{faded} of {full}");
    assert!(f.show.get());
    assert!((top_of(&f.settle(), "Fits") - top).abs() < 0.5);

    // Down by more than half, slowly: closed.
    f.drag((200.0, top), 160.0, 1.0);
    assert!(!f.show.get());
    assert!(find(&f.settle(), "Fits").is_none());
}

#[test]
fn without_interactive_dismiss_nothing_the_user_does_closes_it() {
    let mut f = Fixture::new(Look::Material, |show| {
        vstack((text("Page"), spacer()))
            .sheet(show, || text("Stays").padding(16.0))
            .interactive_dismiss(false)
    });
    let top = top_of(&f.open(), "Stays");
    // A long fast drag down only stretches it a little.
    let held = f.drag((200.0, top), 300.0, 0.1);
    let moved = top_of(&held, "Stays") - top;
    assert!(moved > 0.0 && moved < 100.0, "{moved}");
    assert!(f.show.get());
    assert!((top_of(&f.settle(), "Stays") - top).abs() < 0.5);
    // A tap above it, and back.
    f.app.pointer_down(200.0, 100.0);
    f.app.pointer_up(200.0, 100.0);
    // Back is taken (it must not leave the app) but does nothing.
    assert!(f.app.wants_back());
    assert!(f.app.back());
    assert!(f.show.get());
    // The app closes it.
    f.show.set(false);
    assert!(find(&f.settle(), "Stays").is_none());
}

#[test]
fn a_scroll_in_a_sheet_scrolls_until_it_is_at_its_top() {
    let mut f = Fixture::new(Look::Material, |show| {
        vstack((text("Page"), spacer()))
            .sheet(show, || {
                scroll(vstack(
                    (0..40)
                        .map(|i| text(format!("Row {i}")).padding(8.0))
                        .collect::<Vec<_>>(),
                ))
                .fill_max_size()
            })
            .detents([Detent::Large])
    });
    let row = top_of(&f.open(), "Row 10");
    // Up: the sheet is at its highest detent, so the list scrolls.
    f.drag((200.0, 400.0), -200.0, 1.0);
    let scrolled = top_of(&f.settle(), "Row 10");
    assert!(scrolled < row - 150.0, "{scrolled}");
    // Down while the list is not at its top: it scrolls back.
    f.drag((200.0, 400.0), 100.0, 1.0);
    let back = top_of(&f.settle(), "Row 10");
    assert!(back > scrolled + 50.0 && back < row, "{back}");
    assert!(f.show.get());
    // Scrolled to its top, a drag down moves the sheet and closes it.
    f.drag((200.0, 400.0), 400.0, 1.0);
    f.settle();
    f.drag((200.0, 400.0), 500.0, 1.0);
    assert!(!f.show.get());
}

#[test]
fn a_drag_that_starts_on_a_button_in_the_sheet_does_not_tap_it() {
    let taps = Rc::new(Cell::new(0));
    let t = taps.clone();
    let mut f = Fixture::new(Look::Material, move |show| {
        let t = t.clone();
        vstack((text("Page"), spacer()))
            .sheet(show, move || button("Press", move || t.set(t.get() + 1)))
            .detents([Detent::Medium])
    });
    let press = find(&f.open(), "Press").unwrap();
    f.drag((press.x + 2.0, press.y + 2.0), 60.0, 1.0);
    f.settle();
    assert_eq!(taps.get(), 0);
    assert!(f.show.get());
}

#[test]
fn sheet_item_shows_the_item_and_closing_clears_it() {
    set_look(Look::Cupertino);
    let slot = Rc::new(Cell::new(None));
    let s = slot.clone();
    let view = component(move || {
        let item = state(None::<u32>);
        s.set(Some(item));
        vstack((text("Page"), spacer()))
            .sheet_item(item, |n| text(format!("Item {n}")).padding(16.0))
    });
    let mut app = App::new(view, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    let clock = Rc::new(Cell::new(0.0));
    let c = clock.clone();
    app.set_clock(move || c.get());
    let item = slot.get().unwrap();
    let settle = |app: &mut App| {
        app.frame();
        clock.set(clock.get() + 1.0);
        app.frame()
    };
    assert!(find(&settle(&mut app), "Item 7").is_none());
    item.set(Some(7));
    assert!(find(&settle(&mut app), "Item 7").is_some());
    item.set(Some(8));
    assert!(find(&settle(&mut app), "Item 8").is_some());
    // A tap above it closes it.
    app.pointer_down(200.0, 100.0);
    app.pointer_up(200.0, 100.0);
    assert_eq!(item.get(), None);
    assert!(find(&settle(&mut app), "Item 8").is_none());
}

#[test]
fn a_full_screen_cover_fills_the_window_and_back_closes_it() {
    let mut f = Fixture::new(Look::Material, |show| {
        vstack((text("Page"), spacer())).full_screen_cover(show, || text("Covered"))
    });
    f.app.set_safe_area(Insets {
        top: 30.0,
        ..Insets::default()
    });
    let list = f.open();
    let covered = top_of(&list, "Covered");
    assert!(
        (covered - 30.0).abs() < 0.5,
        "inside the safe area: {covered}"
    );
    assert_eq!(scrim_alpha(&list), 0, "no scrim");
    // The page under it takes no taps; the cover reaches the top edge.
    let surface = list.commands().iter().any(|c| match c {
        DrawCmd::FillRect { rect, color } => {
            *color == crate::theme::colors().surface && rect.y <= 0.5
        }
        _ => false,
    });
    assert!(surface, "the surface reaches under the status bar");
    // Taps on it do not close it; back does.
    f.app.pointer_down(200.0, 400.0);
    f.app.pointer_up(200.0, 400.0);
    assert!(f.show.get());
    assert!(f.app.back());
    assert!(!f.show.get());
    assert!(find(&f.settle(), "Covered").is_none());
}
