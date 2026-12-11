//! Press effects: where they draw, and each kind.

use std::cell::Cell;
use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::view::Text;
use crate::{DisplayList, DrawCmd, Rect};

fn setup(root: impl View) -> (App, Rc<Cell<f64>>) {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    let now = Rc::new(Cell::new(0.0));
    let n = now.clone();
    app.set_clock(move || n.get());
    app.frame();
    (app, now)
}

/// A 300 x 48 row: a label, then a 40 x 40 round "icon".
fn row(effect: Option<PressEffect>, mark_icon: bool) -> impl View {
    let icon = zstack(Vec::<Text>::new())
        .size(40.0, 40.0)
        .corner_radius(20.0);
    let icon = if mark_icon { icon.press_target() } else { icon };
    let row = hstack((text("Label").weight(1.0), icon))
        .alignment(Align::Center)
        .size(300.0, 48.0)
        .clickable(|| {});
    vstack((match effect {
        Some(e) => row.press_effect(e),
        None => row,
    },))
}

fn press(app: &mut App, now: &Cell<f64>) -> DisplayList {
    app.pointer_down(20.0, 24.0);
    now.set(0.2);
    app.frame()
}

fn clips(list: &DisplayList) -> Vec<Rect> {
    list.commands()
        .iter()
        .filter_map(|c| match c {
            DrawCmd::PushClip { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect()
}

fn circles(list: &DisplayList) -> Vec<(f32, f32, f32)> {
    list.commands()
        .iter()
        .filter_map(|c| match c {
            DrawCmd::FillCircle { x, y, radius, .. } => Some((*x, *y, *radius)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_marked_part_takes_the_ripple_instead_of_the_whole_view() {
    set_look(Look::Material);
    let (mut app, now) = setup(row(None, true));
    let list = press(&mut app, &now);
    assert_eq!(circles(&list).len(), 1);
    let clip = clips(&list)[0];
    assert_eq!(
        (clip.x, clip.width, clip.height),
        (260.0, 40.0, 40.0),
        "the icon only"
    );

    let (mut app, now) = setup(row(None, false));
    let list = press(&mut app, &now);
    assert_eq!(clips(&list)[0].width, 300.0, "unmarked: the whole row");
}

#[test]
fn an_unbounded_ripple_is_round_from_the_centre_and_unclipped() {
    set_look(Look::Material);
    let (mut app, now) = setup(row(Some(PressEffect::unbounded_ripple()), true));
    let list = press(&mut app, &now);
    assert!(clips(&list).is_empty());
    let (x, y, r) = circles(&list)[0];
    assert_eq!((x, y), (280.0, 24.0), "the icon's centre");
    assert!(r > 20.0 && r <= 30.0, "{r}");
}

#[test]
fn a_highlight_fills_behind_the_content_while_pressed() {
    set_look(Look::Material);
    let red = Color::rgb(255, 0, 0);
    let (mut app, now) = setup(row(Some(PressEffect::highlight(red)), false));
    let list = press(&mut app, &now);
    let cmds = list.commands();
    let fill = cmds
        .iter()
        .position(|c| matches!(c, DrawCmd::FillRoundRect { color, .. } if *color == red))
        .expect("the highlight");
    let label = cmds
        .iter()
        .position(|c| matches!(c, DrawCmd::Text { .. }))
        .unwrap();
    assert!(fill < label, "behind the label");
    assert!(circles(&list).is_empty(), "no ripple asked for");
    app.pointer_up(20.0, 24.0);
    now.set(2.0);
    app.frame();
    assert!(!app
        .frame()
        .commands()
        .iter()
        .any(|c| matches!(c, DrawCmd::FillRoundRect { color, .. } if *color == red)));
}

#[test]
fn a_scale_and_a_dim_combine() {
    set_look(Look::Material);
    let effect = PressEffect::scale(0.9).and(PressEffect::dim(0.5));
    let (mut app, now) = setup(row(Some(effect), false));
    let list = press(&mut app, &now);
    let (opacity, scale) = list
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCmd::PushLayer { opacity, scale, .. } => Some((*opacity, scale.0)),
            _ => None,
        })
        .expect("a layer");
    assert!((opacity - 0.5).abs() < 0.01 && (scale - 0.9).abs() < 0.01);
}

#[test]
fn ios_dims_by_default() {
    set_look(Look::Cupertino);
    let (mut app, now) = setup(row(None, false));
    let list = press(&mut app, &now);
    assert!(circles(&list).is_empty());
    assert!(list
        .commands()
        .iter()
        .any(|c| matches!(c, DrawCmd::PushLayer { opacity, .. } if *opacity < 0.5)));
    set_look(Look::Material);
}
