//! `.clickable(..)` on plain views: a settings list whose rows ripple like
//! Android's, a light card, a dark card with a white ripple, and a button
//! (which ripples on its own). Mobile only:
//! `cargo xtask android run --app clickable`, `cargo xtask ios run --app clickable`.

use morpho_core::prelude::*;

const ACCENT: Color = Color::rgb(0x51, 0x2B, 0xD4);
const MUTED: Color = Color::rgb(0x79, 0x74, 0x7E);
const CARD: Color = Color::rgb(0xF3, 0xF1, 0xF8);
const DARK: Color = Color::rgb(0x1D, 0x1B, 0x20);

const SETTINGS: [(&str, &str); 12] = [
    ("Wi-Fi", "Home network"),
    ("Bluetooth", "On"),
    ("Notifications", "All apps"),
    ("Display", "Dark theme off"),
    ("Sound", "Ring, 80%"),
    ("Battery", "92%"),
    ("Storage", "41 GB used"),
    ("Privacy", "Permissions, account activity"),
    ("Location", "On, 3 apps"),
    ("Security", "Screen lock, face unlock"),
    ("Accessibility", "Text size, display"),
    ("About phone", "Morpho sample"),
];

/// The app: a list of settings rows that say which one was tapped.
#[component]
pub fn clickable_app() -> impl View {
    let last = state(String::from("Nothing tapped yet"));
    let taps = state(0u32);
    let tapped = move |what: String| {
        last.set(what);
        taps.update(|n| *n += 1);
    };

    vstack((
        text("Clickable")
            .font_size(28.0)
            .bold()
            .padding_insets(Insets::new(20.0, 16.0, 20.0, 4.0)),
        text(rx!("{last} ({taps} taps)"))
            .color(MUTED)
            .padding_insets(Insets::new(20.0, 0.0, 20.0, 8.0)),
        scroll(
            vstack((
                hstack((
                    text("Light card")
                        .bold()
                        .padding(20.0)
                        .fill_max_width()
                        .background(CARD)
                        .corner_radius(16.0)
                        .clickable(move || tapped("Light card".into()))
                        .weight(1.0),
                    text("Dark card")
                        .bold()
                        .color(Color::WHITE)
                        .padding(20.0)
                        .fill_max_width()
                        .background(DARK)
                        .corner_radius(16.0)
                        .clickable(move || tapped("Dark card".into()))
                        .ripple_color(Color::WHITE)
                        .weight(1.0),
                ))
                .spacing(12.0)
                .padding_insets(Insets::symmetric(16.0, 8.0)),
                button("A button ripples too", move || tapped("Button".into()))
                    .background(ACCENT)
                    .fill_max_width()
                    .padding_insets(Insets::symmetric(16.0, 8.0)),
                vstack(for_each(
                    SETTINGS,
                    |(title, _)| *title,
                    move |(title, detail)| setting_row(title, detail, tapped),
                ))
                .padding_insets(Insets::symmetric(0.0, 8.0)),
            ))
            .fill_max_width(),
        )
        .weight(1.0),
    ))
    .fill_max_size()
}

/// One full-width settings row: the whole row ripples, edge to edge.
fn setting_row(
    title: &'static str,
    detail: &'static str,
    tapped: impl Fn(String) + 'static,
) -> impl View {
    vstack((
        text(title).font_size(17.0),
        text(detail).font_size(14.0).color(MUTED),
    ))
    .spacing(2.0)
    .padding_insets(Insets::symmetric(20.0, 14.0))
    .fill_max_width()
    .clickable(move || tapped(title.to_string()))
}

#[cfg(target_os = "android")]
morpho_android::main!(clickable_app);
#[cfg(target_os = "ios")]
morpho_ios::main!(clickable_app);
