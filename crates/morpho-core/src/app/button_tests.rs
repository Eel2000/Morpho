//! Buttons: styles per look, sizes, disabled and destructive buttons, and
//! the iOS press highlight.

use std::cell::Cell;
use std::rc::Rc;

use crate::env::set_look;
use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

fn app(root: impl View) -> App {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app
}

/// The label's box and colour.
fn label(list: &DisplayList) -> (Rect, Color) {
    list.commands()
        .iter()
        .find_map(|cmd| match cmd {
            DrawCmd::Text { text, rect, style } if text == "Save" => Some((*rect, style.color)),
            _ => None,
        })
        .expect("the label is drawn")
}

fn fill(list: &DisplayList) -> Option<Color> {
    list.commands().iter().find_map(|cmd| match cmd {
        DrawCmd::FillRoundRect { color, .. } => Some(*color),
        _ => None,
    })
}

fn stroke(list: &DisplayList) -> Option<Color> {
    list.commands().iter().find_map(|cmd| match cmd {
        DrawCmd::StrokeRoundRect { color, .. } => Some(*color),
        _ => None,
    })
}

fn styled(style: ButtonStyle) -> impl View {
    vstack(button("Save", || {}).button_style(style))
}

#[test]
fn each_material_style_has_its_container_and_label() {
    set_look(Look::Material);
    let c = colors();
    let frame = |style| app(styled(style)).frame();

    let filled = frame(ButtonStyle::Filled);
    assert_eq!(fill(&filled), Some(c.primary));
    assert_eq!(label(&filled).1, c.on_primary);

    let tonal = frame(ButtonStyle::Tonal);
    assert_eq!(fill(&tonal), Some(c.secondary_container));
    assert_eq!(label(&tonal).1, c.on_secondary_container);

    let outlined = frame(ButtonStyle::Outlined);
    assert_eq!(fill(&outlined), None);
    assert_eq!(stroke(&outlined), Some(c.outline));
    assert_eq!(label(&outlined).1, c.primary);

    let text = frame(ButtonStyle::Text);
    assert_eq!((fill(&text), stroke(&text)), (None, None));
    assert_eq!(label(&text).1, c.primary);

    let plain = frame(ButtonStyle::Plain);
    assert_eq!(label(&plain).1, c.on_surface);
    assert_eq!(label(&plain).0.x, 0.0, "no padding");
    assert!(label(&text).0.x > 0.0, "a text button keeps some padding");
}

#[test]
fn cupertino_tonal_is_the_tint_at_low_opacity() {
    set_look(Look::Cupertino);
    let c = colors();
    let list = app(styled(ButtonStyle::Tonal)).frame();
    assert_eq!(fill(&list), Some(c.primary.with_alpha(38)));
    assert_eq!(label(&list).1, c.primary);
    set_look(Look::Material);
}

#[test]
fn sizes_change_the_padding_and_label() {
    set_look(Look::Material);
    let height = |size| {
        let list = app(vstack(button("Save", || {}).button_size(size))).frame();
        list.commands()
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::FillRoundRect { rect, .. } => Some(rect.height),
                _ => None,
            })
            .unwrap()
    };
    let (small, regular, large) = (
        height(ButtonSize::Small),
        height(ButtonSize::Regular),
        height(ButtonSize::Large),
    );
    assert!(
        small < regular && regular < large,
        "{small} {regular} {large}"
    );
}

#[test]
fn a_disabled_button_fades_and_ignores_taps() {
    set_look(Look::Material);
    let taps = Rc::new(Cell::new(0));
    let t = taps.clone();
    let mut app = app(vstack(
        button("Save", move || t.set(t.get() + 1)).disabled(true),
    ));
    let list = app.frame();
    let c = colors();
    assert_eq!(label(&list).1, c.on_surface.with_alpha(97));
    assert_eq!(fill(&list), Some(c.on_surface.with_alpha(31)));
    let (rect, _) = label(&list);
    app.pointer_down(rect.x + 1.0, rect.y + 1.0);
    app.pointer_up(rect.x + 1.0, rect.y + 1.0);
    app.frame();
    assert_eq!(taps.get(), 0);
}

#[test]
fn a_destructive_button_is_red() {
    set_look(Look::Material);
    let list = app(vstack(button("Save", || {}).role(Role::Destructive))).frame();
    assert_eq!(fill(&list), Some(colors().error));
    assert_eq!(label(&list).1, colors().on_error);
}

#[test]
fn a_pressed_borderless_button_dims_on_ios_instead_of_rippling() {
    set_look(Look::Cupertino);
    let now = Rc::new(Cell::new(0.0));
    let mut app = app(vstack(
        button("Save", || {}).button_style(ButtonStyle::Text),
    ));
    let n = now.clone();
    app.set_clock(move || n.get());
    let (rect, _) = label(&app.frame());
    let (x, y) = (rect.x + 1.0, rect.y + 1.0);
    app.pointer_down(x, y);
    now.set(0.1);
    let pressed = app.frame();
    let dim = pressed.commands().iter().find_map(|cmd| match cmd {
        DrawCmd::PushLayer { opacity, .. } => Some(*opacity),
        _ => None,
    });
    assert!(dim.is_some_and(|o| o < 0.5), "dimmed: {dim:?}");
    assert!(!pressed
        .commands()
        .iter()
        .any(|c| matches!(c, DrawCmd::FillCircle { .. })));
    app.pointer_up(x, y);
    now.set(2.0);
    app.frame();
    let after = app.frame();
    assert!(!after
        .commands()
        .iter()
        .any(|c| matches!(c, DrawCmd::PushLayer { .. })));
    set_look(Look::Material);
}

#[test]
fn a_pressed_filled_button_shrinks_on_ios_and_springs_back() {
    set_look(Look::Cupertino);
    let now = Rc::new(Cell::new(0.0));
    let mut app = app(vstack(button("Save", || {})));
    let n = now.clone();
    app.set_clock(move || n.get());
    let (rect, _) = label(&app.frame());
    let (x, y) = (rect.x + 1.0, rect.y + 1.0);
    let layer = |list: &DisplayList| {
        list.commands().iter().find_map(|cmd| match cmd {
            DrawCmd::PushLayer { opacity, scale, .. } => Some((*opacity, scale.0)),
            _ => None,
        })
    };
    app.pointer_down(x, y);
    now.set(0.2);
    let (opacity, scale) = layer(&app.frame()).expect("pressed");
    assert!((scale - 0.96).abs() < 0.01, "{scale}");
    assert!((opacity - 0.8).abs() < 0.01, "{opacity}");
    app.pointer_up(x, y);
    // Coming back it passes 1 a little: a bounce.
    let mut most = 0.0f32;
    for i in 1..40 {
        now.set(0.2 + i as f64 / 60.0);
        if let Some((_, s)) = layer(&app.frame()) {
            most = most.max(s);
        }
    }
    assert!(most > 1.0, "{most}");
    now.set(5.0);
    app.frame();
    assert_eq!(layer(&app.frame()), None, "settled");
    assert!(!app.needs_frame());
    set_look(Look::Material);
}

#[test]
fn a_label_colour_wins_over_the_style() {
    for look in [Look::Material, Look::Cupertino] {
        set_look(look);
        let ink = Color::rgb(0xE6, 0xE1, 0xE5);
        let on_ink = Color::rgb(0x14, 0x12, 0x18);
        let mut app = app(button("Save", || {}).background(ink).color(on_ink));
        let list = app.frame();
        assert_eq!(fill(&list), Some(ink), "{look:?}");
        assert_eq!(label(&list).1, on_ink, "{look:?}");
    }
    set_look(Look::Material);
}
