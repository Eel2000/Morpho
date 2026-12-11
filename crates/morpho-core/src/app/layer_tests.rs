//! Presented layers: order, input, scrims, back and transitions.

use std::cell::Cell;
use std::rc::Rc;

use crate::layer::{Appearance, Curve, LayerStyle, Timing};
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

/// A root view whose `show` state presents a layer, handed back to the
/// test, with a tap counter on each side.
struct Fixture {
    app: App,
    show: State<bool>,
    under: Rc<Cell<u32>>,
    over: Rc<Cell<u32>>,
    clock: Rc<Cell<f64>>,
}

fn fixture(style: LayerStyle) -> Fixture {
    let slot = Rc::new(Cell::new(None));
    let under = Rc::new(Cell::new(0));
    let over = Rc::new(Cell::new(0));
    let (s, u, o) = (slot.clone(), under.clone(), over.clone());
    let root = component(move || {
        let show = state(false);
        s.set(Some(show));
        let (u, o) = (u.clone(), o.clone());
        vstack((button("Under", move || u.set(u.get() + 1)), spacer())).present(
            show.get()
                .then(|| button("Over", move || o.set(o.get() + 1)).padding(20.0)),
            style,
            move || show.set(false),
        )
    });
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    let clock = Rc::new(Cell::new(0.0));
    let c = clock.clone();
    app.set_clock(move || c.get());
    app.frame();
    Fixture {
        app,
        show: slot.get().unwrap(),
        under,
        over,
        clock,
    }
}

fn text_rect(list: &DisplayList, wanted: &str) -> Option<Rect> {
    list.commands().iter().find_map(|cmd| match cmd {
        DrawCmd::Text { text, rect, .. } if text == wanted => Some(*rect),
        _ => None,
    })
}

fn tap(app: &mut App, rect: Rect) {
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
}

fn order(list: &DisplayList) -> Vec<String> {
    list.commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn scrim(list: &DisplayList) -> Option<u8> {
    list.commands().iter().find_map(|cmd| match cmd {
        DrawCmd::FillRect { rect, color } if rect.width == 400.0 && rect.height == 800.0 => {
            Some(color.a)
        }
        _ => None,
    })
}

/// A modal layer, centred, with a scrim, closed by the scrim and back.
fn dialog() -> LayerStyle {
    LayerStyle {
        alignment: Alignment::CENTER,
        scrim: Some(Color::rgba(0, 0, 0, 100)),
        dismiss_on_scrim_tap: true,
        dismiss_on_back: true,
        ..LayerStyle::default()
    }
}

#[test]
fn a_presented_layer_draws_above_the_root_view() {
    let mut f = fixture(dialog());
    assert_eq!(order(&f.app.frame()), ["Under"]);
    f.show.set(true);
    let list = f.app.frame();
    assert_eq!(order(&list), ["Under", "Over"]);
    let over = text_rect(&list, "Over").unwrap();
    assert!(
        (over.x + over.width / 2.0 - 200.0).abs() < 1.0,
        "centred: {over:?}"
    );
    assert_eq!(scrim(&list), Some(100), "the scrim is between them");
}

#[test]
fn a_modal_layer_takes_all_input() {
    let mut f = fixture(dialog());
    let under = text_rect(&f.app.frame(), "Under").unwrap();
    f.show.set(true);
    let over = text_rect(&f.app.frame(), "Over").unwrap();
    tap(&mut f.app, over);
    assert_eq!(f.over.get(), 1);
    // Under the scrim: the root view gets nothing, and the tap dismisses.
    tap(&mut f.app, under);
    assert_eq!(f.under.get(), 0);
    assert!(!f.show.get());
}

#[test]
fn a_tap_on_the_content_does_not_dismiss() {
    let mut f = fixture(dialog());
    f.show.set(true);
    let over = text_rect(&f.app.frame(), "Over").unwrap();
    // Inside the content's padding, off the button.
    f.app.pointer_down(over.x - 10.0, over.y - 10.0);
    f.app.pointer_up(over.x - 10.0, over.y - 10.0);
    assert!(f.show.get());
}

#[test]
fn without_dismiss_on_scrim_tap_the_scrim_only_blocks() {
    let mut f = fixture(LayerStyle {
        dismiss_on_scrim_tap: false,
        ..dialog()
    });
    let under = text_rect(&f.app.frame(), "Under").unwrap();
    f.show.set(true);
    f.app.frame();
    tap(&mut f.app, under);
    assert!(f.show.get());
    assert_eq!(f.under.get(), 0);
}

#[test]
fn a_non_modal_layer_lets_input_through_beside_its_content() {
    let mut f = fixture(LayerStyle {
        modal: false,
        ..dialog()
    });
    let under = text_rect(&f.app.frame(), "Under").unwrap();
    f.show.set(true);
    let over = text_rect(&f.app.frame(), "Over").unwrap();
    tap(&mut f.app, under);
    assert_eq!(f.under.get(), 1);
    f.app.frame();
    tap(&mut f.app, over);
    assert_eq!(f.over.get(), 1);
    assert!(f.show.get(), "only modal layers dismiss on the scrim");
}

#[test]
fn back_closes_the_top_layer_then_reports_nothing_left() {
    let mut f = fixture(dialog());
    assert!(!f.app.wants_back());
    assert!(!f.app.back());
    f.show.set(true);
    f.app.frame();
    assert!(f.app.wants_back());
    assert!(f.app.back());
    assert!(!f.show.get());
    let list = f.app.frame();
    assert_eq!(order(&list), ["Under"], "no exit transition: gone at once");
    assert!(!f.app.wants_back());
}

#[test]
fn a_modal_layer_that_ignores_back_takes_it_and_stays() {
    let mut f = fixture(LayerStyle {
        dismiss_on_back: false,
        ..dialog()
    });
    f.show.set(true);
    f.app.frame();
    // Taken, so the system does not leave the app under it, but ignored.
    assert!(f.app.wants_back());
    assert!(f.app.back());
    assert!(f.show.get());
}

/// Slides up from one content height below, over a fading scrim.
fn sheet() -> LayerStyle {
    LayerStyle {
        alignment: Alignment::BOTTOM_CENTER,
        hidden: Appearance {
            offset_fraction: (0.0, 1.0),
            ..Appearance::SHOWN
        },
        enter: Timing::new(0.3, Curve::Linear),
        exit: Timing::new(0.2, Curve::Linear),
        ..dialog()
    }
}

#[test]
fn the_enter_transition_slides_the_layer_in() {
    let mut f = fixture(sheet());
    f.show.set(true);
    let start = f.app.frame();
    let below = text_rect(&start, "Over").unwrap();
    assert_eq!(scrim(&start), None, "the scrim starts clear");
    assert!(f.app.needs_frame(), "a moving layer asks for frames");

    f.clock.set(0.15);
    let half = f.app.frame();
    let mid = text_rect(&half, "Over").unwrap();
    assert_eq!(scrim(&half), Some(50));

    f.clock.set(0.3);
    let end = f.app.frame();
    let rest = text_rect(&end, "Over").unwrap();
    assert_eq!(scrim(&end), Some(100));
    // Hidden, the content's top is at the window's bottom edge; half way,
    // it has come half the distance.
    let travel = below.y - rest.y;
    assert!(travel >= rest.height + 40.0, "{below:?} {rest:?}");
    assert!(below.y >= 800.0, "starts fully below the window: {below:?}");
    assert!((mid.y - rest.y - travel / 2.0).abs() < 1.0, "{mid:?}");
    assert!(rest.y + rest.height + 20.0 <= 800.0 + 0.5, "at the bottom");
    assert!(!f.app.needs_frame(), "still once it arrives");
}

#[test]
fn a_hidden_layer_plays_its_exit_without_taking_input() {
    let mut f = fixture(sheet());
    let under = text_rect(&f.app.frame(), "Under").unwrap();
    f.show.set(true);
    f.app.frame();
    f.clock.set(1.0);
    let over = text_rect(&f.app.frame(), "Over").unwrap();

    f.show.set(false);
    f.app.frame();
    f.clock.set(1.1);
    let list = f.app.frame();
    assert_eq!(order(&list), ["Under", "Over"], "still drawn, half way out");
    assert_eq!(scrim(&list), Some(50));
    tap(&mut f.app, over);
    assert_eq!(f.over.get(), 0, "torn down: its handlers are gone");
    tap(&mut f.app, under);
    assert_eq!(f.under.get(), 1, "and it no longer blocks the root view");

    f.clock.set(1.2);
    f.app.frame();
    assert_eq!(order(&f.app.frame()), ["Under"]);
}

#[test]
fn hiding_during_the_enter_transition_turns_it_around() {
    let mut f = fixture(sheet());
    f.show.set(true);
    f.app.frame();
    f.clock.set(0.1); // a third of the way in
    f.app.frame();
    f.show.set(false);
    assert_eq!(scrim(&f.app.frame()), Some(33));
    // Back from a third, over a third of the exit's 0.2 s.
    f.clock.set(0.1 + 0.2 / 3.0 / 2.0);
    assert_eq!(scrim(&f.app.frame()), Some(17));
    f.clock.set(0.2);
    f.app.frame();
    assert_eq!(order(&f.app.frame()), ["Under"]);
}

#[test]
fn showing_again_while_leaving_adds_a_fresh_layer() {
    let mut f = fixture(sheet());
    f.show.set(true);
    f.app.frame();
    f.clock.set(1.0);
    f.app.frame();
    f.show.set(false);
    f.app.frame();
    f.show.set(true);
    let list = f.app.frame();
    assert_eq!(order(&list), ["Under", "Over", "Over"]);
    f.clock.set(2.0);
    assert_eq!(order(&f.app.frame()), ["Under", "Over"]);
}

#[test]
fn fading_and_scaling_draw_the_layer_as_a_group() {
    let mut f = fixture(LayerStyle {
        hidden: Appearance {
            scale: 0.8,
            opacity: 0.0,
            ..Appearance::SHOWN
        },
        enter: Timing::new(0.2, Curve::Linear),
        ..dialog()
    });
    f.show.set(true);
    f.app.frame();
    f.clock.set(0.1);
    let list = f.app.frame();
    let over = text_rect(&list, "Over").unwrap();
    let cmds = list.commands();
    let push = cmds
        .iter()
        .position(|c| matches!(c, DrawCmd::PushLayer { .. }))
        .expect("a group around the layer");
    let DrawCmd::PushLayer {
        opacity,
        scale,
        pivot,
        ..
    } = cmds[push]
    else {
        unreachable!()
    };
    assert!((opacity - 0.5).abs() < 1e-4);
    assert!((scale.0 - 0.9).abs() < 1e-4 && scale.0 == scale.1);
    // Around the content's centre: the button's, as the padding is even.
    assert!((pivot.0 - (over.x + over.width / 2.0)).abs() < 1.0);
    assert!(matches!(cmds.last(), Some(DrawCmd::PopLayer)));
    // Done: no group at all.
    f.clock.set(0.2);
    let done = f.app.frame();
    assert!(!done
        .commands()
        .iter()
        .any(|c| matches!(c, DrawCmd::PushLayer { .. })));
}

#[test]
fn tearing_the_presenter_down_removes_its_layer_at_once() {
    let slot = Rc::new(Cell::new(None));
    let s = slot.clone();
    let root = component(move || {
        let keep = state(true);
        s.set(Some(keep));
        vstack((
            text("Base"),
            keep.get()
                .then(|| text("Presenter").present(Some(text("Layer")), sheet(), || {})),
        ))
    });
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app.set_clock(|| 0.0);
    assert_eq!(order(&app.frame()), ["Base", "Presenter", "Layer"]);
    slot.get().unwrap().set(false);
    assert_eq!(order(&app.frame()), ["Base"]);
}

#[test]
fn layers_lay_out_inside_the_safe_area_unless_they_opt_out() {
    let mut f = fixture(LayerStyle {
        alignment: Alignment::TOP_START,
        ..dialog()
    });
    f.app.set_safe_area(Insets {
        top: 30.0,
        ..Insets::default()
    });
    f.show.set(true);
    let inside = text_rect(&f.app.frame(), "Over").unwrap();

    let mut g = fixture(LayerStyle {
        alignment: Alignment::TOP_START,
        ignores_safe_area: true,
        ..dialog()
    });
    g.app.set_safe_area(Insets {
        top: 30.0,
        ..Insets::default()
    });
    g.show.set(true);
    let under_bars = text_rect(&g.app.frame(), "Over").unwrap();
    assert!(
        (inside.y - under_bars.y - 30.0).abs() < 0.5,
        "{inside:?} {under_bars:?}"
    );
}

#[test]
fn a_scroll_in_a_layer_takes_the_drag() {
    let slot = Rc::new(Cell::new(None));
    let s = slot.clone();
    let rows = |prefix: &'static str| {
        scroll(vstack(
            (0..40)
                .map(|i| text(format!("{prefix}{i}")).padding(10.0))
                .collect::<Vec<_>>(),
        ))
    };
    let root = component(move || {
        let show = state(false);
        s.set(Some(show));
        rows("base").present(show.get().then(|| rows("top")), dialog(), move || {
            show.set(false)
        })
    });
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app.set_clock(|| 0.0);
    app.frame();
    slot.get().unwrap().set(true);
    let list = app.frame();
    let base0 = text_rect(&list, "base0").unwrap();
    let top0 = text_rect(&list, "top0").unwrap();
    app.pointer_down(200.0, 400.0);
    app.pointer_move(200.0, 300.0);
    app.pointer_move(200.0, 200.0);
    app.pointer_cancel();
    let list = app.frame();
    assert_eq!(
        text_rect(&list, "base0"),
        Some(base0),
        "the base did not move"
    );
    assert!(text_rect(&list, "top0").is_none_or(|r| r.y < top0.y - 100.0));
}

#[test]
fn an_interrupted_transition_has_no_jump() {
    use crate::layer::Transition;
    let mut t = Transition::new(0.0, 1.0, 0.0, Timing::new(1.0, Curve::STANDARD));
    let at = t.value(0.4);
    t.retarget(0.4, 0.0, Timing::new(1.0, Curve::STANDARD));
    assert!((t.value(0.4) - at).abs() < 1e-6);
    assert!(t.done(0.4 + at as f64));
    assert_eq!(t.value(5.0), 0.0);
}

#[test]
fn curves_start_and_end_in_place() {
    for curve in [
        Curve::Linear,
        Curve::STANDARD,
        Curve::EMPHASIZED_DECELERATE,
        Curve::EMPHASIZED_ACCELERATE,
        Curve::IOS_EASE_OUT,
    ] {
        assert!(curve.apply(0.0).abs() < 1e-3, "{curve:?}");
        assert!((curve.apply(1.0) - 1.0).abs() < 1e-3, "{curve:?}");
        assert!(curve.apply(0.5) > 0.0 && curve.apply(0.5) < 1.0);
    }
    // Decelerating curves are past half way at half time; accelerating
    // ones are not.
    assert!(Curve::EMPHASIZED_DECELERATE.apply(0.5) > 0.5);
    assert!(Curve::EMPHASIZED_ACCELERATE.apply(0.5) < 0.5);
}
