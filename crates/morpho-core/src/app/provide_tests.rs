//! `provide` and `use_ctx` (docs/app-basics.md §7), and `paths` (§8).

use std::rc::Rc;

use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::view::IntoRoot;
use crate::DrawCmd;

#[derive(Clone)]
struct Name(&'static str);

fn start(root: impl View) -> App {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app
}

fn texts(app: &mut App) -> Vec<String> {
    app.frame()
        .commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn tap(app: &mut App, label: &str) {
    let list = app.frame();
    let rect = list
        .commands()
        .iter()
        .find_map(|cmd| match cmd {
            DrawCmd::Text { text, rect, .. } if text == label => Some(*rect),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{label} is not drawn"));
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
}

/// Shows the provided `Name`, or "none".
fn shows_name(tag: &'static str) -> impl View {
    component(move || {
        let name = try_use_ctx::<Name>().map_or("none", |n| n.0);
        text(format!("{tag}: {name}"))
    })
}

#[test]
fn the_app_provides_a_value_to_every_screen() {
    let root = app(|| vstack((shows_name("a"), shows_name("b")))).provide(Name("app"));
    let mut ui = start(root.into_root());
    assert_eq!(texts(&mut ui), ["a: app", "b: app"]);
}

#[test]
fn a_bare_root_still_starts_an_app() {
    let root = || shows_name("a");
    let mut ui = start(root.into_root());
    assert_eq!(texts(&mut ui), ["a: none"]);
}

#[test]
fn a_view_provides_to_its_subtree_only_hiding_the_outer_value() {
    let root = app(|| {
        vstack((
            shows_name("outer"),
            vstack((shows_name("inner"),)).provide(Name("fake")),
            shows_name("after"),
        ))
    })
    .provide(Name("real"));
    let mut ui = start(root.into_root());
    assert_eq!(
        texts(&mut ui),
        ["outer: real", "inner: fake", "after: real"]
    );
}

#[test]
fn a_component_that_recomposes_on_its_own_still_sees_the_value() {
    let counter = component(|| {
        let taps = state(0);
        let name = use_ctx::<Name>();
        vstack((
            text(format!("{} {}", name.0, taps.get())),
            button("Tap", move || taps.update(|t| *t += 1)),
        ))
    });
    let mut ui = start(vstack((counter,)).provide(Name("db")));
    assert_eq!(texts(&mut ui)[0], "db 0");
    tap(&mut ui, "Tap");
    assert_eq!(texts(&mut ui)[0], "db 1");
}

#[test]
fn values_of_different_types_live_side_by_side() {
    let both = component(|| {
        let name = use_ctx::<Name>();
        let n = use_ctx::<u32>();
        text(format!("{} {n}", name.0))
    });
    let root = app(move || both).provide(Name("x")).provide(7u32);
    let mut ui = start(root.into_root());
    assert_eq!(texts(&mut ui), ["x 7"]);
}

#[test]
#[should_panic(expected = "Name")]
fn use_ctx_without_a_provider_names_the_missing_type() {
    let mut ui = start(component(|| text(use_ctx::<Name>().0)));
    ui.frame();
}

#[test]
fn the_folders_exist_and_differ() {
    let (data, cache, temp) = (
        crate::paths::data_dir(),
        crate::paths::cache_dir(),
        crate::paths::temp_dir(),
    );
    assert!(data.is_dir() && cache.is_dir() && temp.is_dir());
    assert_ne!(data, cache);
    assert_ne!(cache, temp);
    let file = data.join("provide_tests.txt");
    std::fs::write(&file, "kept").unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "kept");
    let _ = std::fs::remove_file(file);
}

#[test]
fn desktop_folders_carry_the_app_name() {
    let dirs = crate::paths::desktop("notes");
    for dir in [&dirs.data, &dirs.cache, &dirs.temp] {
        assert!(
            dir.components().any(|c| c.as_os_str() == "notes"),
            "{}",
            dir.display()
        );
    }
}
