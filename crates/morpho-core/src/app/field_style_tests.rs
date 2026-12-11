//! Text field styles: the floating label, filled fields, supporting and
//! error text, and iOS.

use std::cell::Cell;
use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::view::TextField;
use crate::{DisplayList, DrawCmd, Rect};

fn setup(field: TextField) -> (App, Rc<Cell<f64>>) {
    let mut app = App::new(vstack((field,)).padding(20.0), Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    let now = Rc::new(Cell::new(0.0));
    let n = now.clone();
    app.set_clock(move || n.get());
    (app, now)
}

/// The rect, size and colour of the text `wanted`.
fn drawn(list: &DisplayList, wanted: &str) -> Option<(Rect, f32, Color)> {
    list.commands().iter().find_map(|c| match c {
        DrawCmd::Text { text, rect, style } if text == wanted => {
            Some((*rect, style.size, style.color))
        }
        _ => None,
    })
}

fn outline(list: &DisplayList) -> Option<(Rect, Color)> {
    list.commands().iter().find_map(|c| match c {
        DrawCmd::StrokeRoundRect { rect, color, .. } => Some((*rect, *color)),
        _ => None,
    })
}

#[test]
fn a_material_label_rests_in_the_field_then_floats_onto_its_edge() {
    set_look(Look::Material);
    let email = State::new(String::new());
    let (mut app, now) = setup(
        text_field(email)
            .label("Email")
            .placeholder("you@example.com"),
    );
    let list = app.frame();
    let (frame, _) = outline(&list).expect("outlined");
    let (rest, size, _) = drawn(&list, "Email").expect("the label");
    assert_eq!(size, 16.0, "full size while resting");
    assert!(rest.y > frame.y, "inside the box");
    assert!(
        drawn(&list, "you@example.com").is_none(),
        "no placeholder yet"
    );

    app.pointer_down(frame.x + 30.0, frame.y + 20.0);
    app.pointer_up(frame.x + 30.0, frame.y + 20.0);
    app.frame(); // it starts rising
    now.set(0.05);
    let (mid, mid_size, _) = drawn(&app.frame(), "Email").unwrap();
    assert!(
        mid.y < rest.y && mid_size < 16.0 && mid_size > 12.0,
        "on its way"
    );
    now.set(1.0);
    let list = app.frame();
    let (up, small, color) = drawn(&list, "Email").unwrap();
    assert_eq!(small, 12.0);
    assert!(up.y < frame.y, "on the outline: {} vs {}", up.y, frame.y);
    assert_eq!(color, colors().primary, "the accent while focused");
    assert!(
        drawn(&list, "you@example.com").is_some(),
        "the placeholder shows"
    );
}

#[test]
fn an_error_turns_the_field_red_and_replaces_the_supporting_text() {
    set_look(Look::Material);
    let email = State::new(String::from("nope"));
    let (mut app, _) = setup(
        text_field(email)
            .supporting_text("We never share it")
            .error(Some("Not an email".to_string())),
    );
    let list = app.frame();
    let (frame, color) = outline(&list).unwrap();
    assert_eq!(color, colors().error);
    let (below, _, color) = drawn(&list, "Not an email").expect("the error");
    assert_eq!(color, colors().error);
    assert!(below.y >= frame.y + frame.height, "under the box");
    assert!(drawn(&list, "We never share it").is_none());

    let (mut app, _) = setup(text_field(email).supporting_text("We never share it"));
    let list = app.frame();
    assert_eq!(outline(&list).unwrap().1, colors().outline);
    assert!(drawn(&list, "We never share it").is_some());
}

#[test]
fn a_filled_field_has_a_container_and_a_line() {
    set_look(Look::Material);
    let name = State::new(String::from("Ada"));
    let (mut app, _) = setup(
        text_field(name)
            .label("Name")
            .text_field_style(TextFieldStyle::Filled),
    );
    let list = app.frame();
    assert!(outline(&list).is_none(), "no outline");
    let container = list
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCmd::FillRoundRect { rect, color, .. }
                if *color == colors().surface_container_highest =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .expect("the container");
    let line = list
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCmd::FillRect { rect, color } if *color == colors().on_surface_variant => {
                Some(*rect)
            }
            _ => None,
        })
        .expect("the line");
    assert_eq!(line.y + line.height, container.y + container.height);
    let (label, size, _) = drawn(&list, "Name").unwrap();
    assert_eq!(size, 12.0, "filled: the label is up");
    assert!(label.y > container.y && label.y < container.y + 12.0);
}

#[test]
fn on_ios_the_label_is_the_placeholder() {
    set_look(Look::Cupertino);
    let city = State::new(String::new());
    let (mut app, _) = setup(text_field(city).label("City"));
    let (_, size, color) = drawn(&app.frame(), "City").expect("shown");
    assert_eq!(size, 16.0);
    assert_eq!(color, colors().outline, "in the placeholder colour");
    let (mut app, _) = setup(text_field(city).text_field_style(TextFieldStyle::Filled));
    assert!(app
        .frame()
        .commands()
        .iter()
        .any(|c| matches!(c, DrawCmd::FillRoundRect { color, .. } if *color == colors().fill)));
    set_look(Look::Material);
}

#[test]
fn typed_text_takes_the_theme_s_colour_light_or_dark() {
    set_look(Look::Material);
    let name = State::new(String::from("Ada"));
    let (mut app, _) = setup(text_field(name));
    let (_, _, light) = drawn(&app.frame(), "Ada").expect("the text");
    assert_eq!(light, ColorScheme::MATERIAL_LIGHT.on_surface);
    app.set_appearance(Appearance::Dark);
    let (_, _, dark) = drawn(&app.frame(), "Ada").expect("the text");
    assert_eq!(
        dark,
        ColorScheme::MATERIAL_DARK.on_surface,
        "not near black"
    );

    let red = Color::rgb(200, 0, 0);
    let (mut app, _) = setup(text_field(State::new(String::from("Bo"))).color(red));
    app.set_appearance(Appearance::Dark);
    let (_, _, own) = drawn(&app.frame(), "Bo").expect("the text");
    assert_eq!(own, red, "its own colour stays");
}
