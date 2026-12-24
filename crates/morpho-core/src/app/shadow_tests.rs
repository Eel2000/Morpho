//! Elevation and shadows: Material's levels, modifiers, buttons.

use std::cell::Cell;
use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd};

fn setup(root: impl View) -> (App, Rc<Cell<f64>>) {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    let now = Rc::new(Cell::new(0.0));
    let n = now.clone();
    app.set_clock(move || n.get());
    (app, now)
}

/// The shadows drawn, as (offset y, blur, spread, alpha), and whether all
/// of them come before the first filled shape.
fn shadows(list: &DisplayList) -> (Vec<(f32, f32, f32, u8)>, bool) {
    let cmds = list.commands();
    let found: Vec<_> = cmds
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match c {
            DrawCmd::Shadow {
                offset,
                blur,
                spread,
                color,
                ..
            } => Some((i, (offset.1, *blur, *spread, color.a))),
            _ => None,
        })
        .collect();
    let fill = cmds
        .iter()
        .position(|c| matches!(c, DrawCmd::FillRoundRect { .. }))
        .unwrap_or(usize::MAX);
    let under = found.iter().all(|(i, _)| *i < fill);
    (found.into_iter().map(|(_, s)| s).collect(), under)
}

#[test]
fn material_levels_have_a_key_and_an_ambient_shadow() {
    let [key, ambient] = Shadow::material(3.0);
    assert_eq!(
        (key.offset.1, key.blur, key.spread, key.color.a),
        (1.0, 2.0, 0.0, 77)
    );
    assert_eq!(
        (
            ambient.offset.1,
            ambient.blur,
            ambient.spread,
            ambient.color.a
        ),
        (2.0, 6.0, 2.0, 38)
    );
    // Between levels the shadows blend; at 0 they are gone.
    assert_eq!(Shadow::material(4.5)[1].blur, 7.0);
    assert_eq!(Shadow::material(0.0)[0].color.a, 0);
    assert_eq!(Shadow::material(40.0), Shadow::material(12.0));
}

#[test]
fn elevation_and_shadow_modifiers_draw_under_the_background() {
    set_look(Look::Material);
    let card = text("Card")
        .padding(16.0)
        .background(Color::WHITE)
        .corner_radius(12.0)
        .elevation(3.0);
    let (mut app, _) = setup(vstack(card).padding(20.0));
    let (found, under) = shadows(&app.frame());
    assert_eq!(found, vec![(1.0, 2.0, 0.0, 77), (2.0, 6.0, 2.0, 38)]);
    assert!(under, "shadows first, then the card");

    let soft = text("Card").background(Color::WHITE).shadow(
        Shadow::new(Color::rgba(0, 0, 0, 50))
            .offset(0.0, 4.0)
            .blur(12.0),
    );
    let (mut app, _) = setup(vstack(soft));
    assert_eq!(shadows(&app.frame()).0, vec![(4.0, 12.0, 0.0, 50)]);
}

#[test]
fn an_elevated_button_is_raised_and_a_filled_one_rises_when_pressed() {
    set_look(Look::Material);
    let (mut app, _) = setup(vstack(
        button("Save", || {}).button_style(ButtonStyle::Elevated),
    ));
    let (found, under) = shadows(&app.frame());
    assert_eq!(found.len(), 2, "level 1");
    assert!(under);

    let (mut app, now) = setup(vstack(button("Save", || {})));
    let list = app.frame();
    assert!(shadows(&list).0.is_empty(), "flat at rest (Material 3)");
    app.pointer_down(10.0, 10.0);
    now.set(0.2);
    let (found, under) = shadows(&app.frame());
    assert_eq!(found.len(), 2, "lifted while pressed");
    assert!(under);
    app.pointer_up(10.0, 10.0);
    now.set(3.0);
    app.frame();
    assert!(shadows(&app.frame()).0.is_empty(), "back down");
}

#[test]
fn ios_filled_buttons_have_a_soft_shadow_and_overrides_win() {
    set_look(Look::Cupertino);
    let (mut app, _) = setup(vstack(button("Save", || {})));
    assert_eq!(shadows(&app.frame()).0, vec![(2.0, 8.0, 0.0, 31)]);
    let (mut app, _) = setup(vstack(button("Save", || {}).elevation(6.0)));
    assert_eq!(
        shadows(&app.frame()).0.len(),
        2,
        "Material levels on request"
    );
    let (mut app, _) = setup(vstack(button("Save", || {}).disabled(true)));
    assert!(shadows(&app.frame()).0.is_empty(), "disabled: flat");
    set_look(Look::Material);
}

#[test]
fn a_border_without_width_draws_nothing() {
    let strokes = |width: f32| {
        let mut app = App::new(
            text("a").border(width, Color::BLACK),
            Rc::new(FixedWidthText),
        );
        app.resize(Size::new(400.0, 800.0));
        app.frame()
            .commands()
            .iter()
            .filter(|c| matches!(c, DrawCmd::StrokeRoundRect { .. }))
            .count()
    };
    // Skia would draw a hairline.
    assert_eq!((strokes(0.0), strokes(1.0)), (0, 1));
}
