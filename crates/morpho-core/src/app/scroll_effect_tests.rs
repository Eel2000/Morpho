//! Scroll-driven drawing: `.parallax(..)`, `.scroll_effect(..)` and
//! `scroll(..).scroll_offset(state)`.

use std::rc::Rc;

use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd};

fn app(root: impl View) -> App {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app
}

/// The layer pushed right before the text `wanted`: its opacity and offset.
fn layer_before(list: &DisplayList, wanted: &str) -> Option<(f32, (f32, f32))> {
    let cmds = list.commands();
    let at = cmds
        .iter()
        .position(|c| matches!(c, DrawCmd::Text { text, .. } if text == wanted))?;
    // The nearest layer command before it, if it opens a layer.
    match cmds[..at]
        .iter()
        .rev()
        .find(|c| matches!(c, DrawCmd::PushLayer { .. } | DrawCmd::PopLayer))?
    {
        DrawCmd::PushLayer {
            opacity, offset, ..
        } => Some((*opacity, *offset)),
        _ => None,
    }
}

fn rows(height: f32) -> impl View {
    vstack(for_each(
        0..30,
        |i| *i,
        move |i| text(format!("Row {i}")).height(height),
    ))
}

#[test]
fn the_offset_state_scrolls_and_parallax_moves_at_its_speed() {
    let offset = State::new(0.0f32);
    let mut app = app(scroll(vstack((
        text("Header").height(200.0).parallax(0.5),
        rows(50.0),
    )))
    .scroll_offset(offset));
    let first = app.frame();
    assert_eq!(
        layer_before(&first, "Header"),
        None,
        "not scrolled: drawn as is"
    );
    offset.set(100.0);
    let list = app.frame();
    assert_eq!(
        layer_before(&list, "Header").map(|l| l.1),
        Some((0.0, 50.0)),
        "half the scroll given back"
    );
    // Asking past the end scrolls to the end, and the state says so.
    offset.set(1.0e6);
    app.frame();
    assert!(offset.get() < 1.0e6 && offset.get() > 100.0);
}

#[test]
fn the_offset_state_follows_the_user() {
    let offset = State::new(0.0f32);
    let mut app = app(scroll(rows(50.0)).scroll_offset(offset));
    app.frame();
    app.wheel(200.0, 400.0, (0.0, 0.0), (0.0, -120.0));
    app.frame();
    assert!(offset.get() > 0.0, "{}", offset.get());
}

#[test]
fn a_scroll_effect_fades_a_row_cut_by_the_edge() {
    let mut app = app(scroll(vstack(for_each(
        0..5,
        |i| *i,
        |i| {
            text(format!("Row {i}"))
                .height(300.0)
                .scroll_effect(|p| VisualEffect::IDENTITY.opacity(1.0 - p.progress().abs()))
        },
    ))));
    let list = app.frame();
    assert_eq!(layer_before(&list, "Row 0"), None, "wholly visible");
    // Row 2 spans 600 to 900 in an 800 px window: a third is cut off.
    let (opacity, _) = layer_before(&list, "Row 2").expect("faded");
    assert!((opacity - 2.0 / 3.0).abs() < 1e-3, "{opacity}");
}

#[test]
fn phases_measure_the_view_against_the_visible_area() {
    let phase = |position| ScrollPhase {
        axis: Axis::Vertical,
        scroll: 0.0,
        overscroll: 0.0,
        position,
        size: 100.0,
        viewport: 800.0,
    };
    assert_eq!(phase(0.0).progress(), 0.0);
    assert_eq!(phase(-50.0).progress(), -0.5);
    assert_eq!(phase(-500.0).progress(), -1.0);
    assert_eq!(phase(750.0).progress(), 0.5);
    assert_eq!(phase(350.0).center(), 0.0);
    assert_eq!(phase(-50.0).center(), -1.0);
}

#[test]
fn motion_tokens_follow_the_scheme_and_the_look() {
    use crate::animation::{set_motion_scheme, MotionScheme, MotionSpeed};
    use crate::env::set_look;
    set_look(Look::Material);
    assert_eq!(
        Animation::spatial(MotionSpeed::Default),
        Animation::spring().stiffness(380.0).damping(0.8)
    );
    set_motion_scheme(MotionScheme::Standard);
    assert_eq!(
        Animation::spatial(MotionSpeed::Fast),
        Animation::spring().stiffness(1400.0).damping(0.9)
    );
    set_motion_scheme(MotionScheme::Expressive);
    assert_eq!(
        Animation::effects(MotionSpeed::Slow),
        Animation::spring().stiffness(800.0).damping(1.0)
    );
    set_look(Look::Cupertino);
    assert_eq!(
        Animation::spatial(MotionSpeed::Default),
        Animation::effects(MotionSpeed::Default)
    );
    set_look(Look::Material);
}
