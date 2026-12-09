//! The Morpho gallery: every control Morpho has today, one section each, on
//! one scrolling page. Text, buttons and `.clickable`, text fields, stacks,
//! `flow` chips, an image, async work, a sideways lazy strip of 1,000 tiles,
//! and the presented layers: a sheet, an alert and a confirmation dialog.
//!
//! `cargo xtask android run --app gallery`, `cargo xtask ios run --app gallery`,
//! or `cargo run -p gallery` for the desktop preview.

use std::time::Duration;

use morpho_core::prelude::*;

const ACCENT: Color = Color::rgb(0x51, 0x2B, 0xD4);
const ACCENT_LIGHT: Color = Color::rgb(0xEE, 0xE8, 0xFB);
const CARD: Color = Color::rgb(0xF6, 0xF5, 0xF8);
const MUTED: Color = Color::rgb(0x79, 0x74, 0x7E);
const INK: Color = Color::rgb(0x1C, 0x1B, 0x1F);
const DANGER: Color = Color::rgb(0xC6, 0x28, 0x28);
const DANGER_LIGHT: Color = Color::rgb(0xFB, 0xE9, 0xE9);

/// Tile colours for the lazy strip, used in turn.
const TILES: [Color; 6] = [
    Color::rgb(0x51, 0x2B, 0xD4),
    Color::rgb(0x0B, 0x57, 0xD0),
    Color::rgb(0x00, 0x7A, 0x6E),
    Color::rgb(0x1B, 0x7F, 0x3A),
    Color::rgb(0x9A, 0x5B, 0x00),
    Color::rgb(0xB3, 0x26, 0x1E),
];

/// Topics for the chips; each can be picked or not.
const TOPICS: [&str; 9] = [
    "Rust",
    "Android",
    "iOS",
    "Layout",
    "Animation",
    "Text",
    "Accessibility",
    "Networking",
    "Storage",
];

#[component]
pub fn gallery_app() -> impl View {
    let sheet_open = state(false);
    let alert_open = state(false);
    let dialog_open = state(false);
    let outcome = state(String::from("Nothing presented yet"));
    let report = move |what: &'static str| move || outcome.set(what.to_string());

    vstack((
        header(),
        scroll(
            vstack((
                text_section(),
                buttons_section(),
                fields_section(),
                layout_section(),
                chips_section(),
                image_section(),
                async_section(),
                strip_section(),
                presented_section(sheet_open, alert_open, dialog_open, outcome),
            ))
            .spacing(12.0)
            .padding_insets(Insets::new(16.0, 4.0, 16.0, 24.0))
            .fill_max_width(),
        )
        .weight(1.0),
    ))
    .fill_max_size()
    .sheet(sheet_open, move || {
        sheet_body(sheet_open, outcome).padding_insets(Insets::new(20.0, 0.0, 20.0, 16.0))
    })
    .alert(
        alert_open,
        "Delete this photo?",
        [
            button("Cancel", report("Alert: cancelled")).role(Role::Cancel),
            button("Delete", report("Alert: deleted")).role(Role::Destructive),
        ],
    )
    .message("It will be removed from all your devices.")
    .confirmation_dialog(
        dialog_open,
        "Share the gallery",
        [
            button("Copy link", report("Dialog: link copied")),
            button("Send by email", report("Dialog: email chosen")),
            button("Cancel", report("Dialog: cancelled")).role(Role::Cancel),
        ],
    )
}

/// The page title, and which look the dialogs use on this platform.
fn header() -> impl View {
    let look = match look() {
        Look::Material => "Material",
        Look::Cupertino => "Cupertino",
    };
    vstack((
        text("Gallery").font_size(28.0).bold(),
        text(format!("Every Morpho control, {look} look"))
            .font_size(14.0)
            .color(MUTED),
    ))
    .spacing(2.0)
    .padding_insets(Insets::new(20.0, 16.0, 20.0, 8.0))
    .fill_max_width()
}

/// One section: a title, a line on what it shows, and the controls, on a
/// rounded card.
fn section(title: &'static str, note: &'static str, body: impl View) -> impl View {
    vstack((
        text(title).font_size(18.0).bold(),
        text(note).font_size(14.0).color(MUTED),
        body,
    ))
    .spacing(8.0)
    .padding(16.0)
    .fill_max_width()
    .background(CARD)
    .corner_radius(16.0)
}

/// A plain coloured box.
fn block(color: Color) -> impl View {
    zstack(Vec::<morpho_core::view::Text>::new()).background(color)
}

#[component]
fn text_section() -> impl View {
    section(
        "Text",
        "Sizes, weight, colour and alignment",
        vstack((
            text("Display").font_size(32.0).bold(),
            text("Title").font_size(22.0),
            text(
                "Body text wraps onto as many lines as it needs, breaking between \
                 words, and keeps its line height.",
            )
            .font_size(17.0),
            text("Caption in a muted colour")
                .font_size(13.0)
                .color(MUTED),
            text("Centred")
                .text_align(TextAlign::Center)
                .fill_max_width(),
            text("Right aligned")
                .text_align(TextAlign::End)
                .fill_max_width(),
            text("Accent and bold").color(ACCENT).bold(),
        ))
        .spacing(6.0),
    )
}

#[component]
fn buttons_section() -> impl View {
    let taps = state(0u32);
    let tap = move || taps.update(|n| *n += 1);
    section(
        "Buttons",
        "Buttons ripple, and so does any view with .clickable",
        vstack((
            hstack((
                button("Filled", tap)
                    .background(ACCENT)
                    .corner_radius(8.0)
                    .weight(1.0),
                button("Tonal", tap)
                    .background(ACCENT_LIGHT)
                    .color(ACCENT)
                    .corner_radius(8.0)
                    .weight(1.0),
                button("Delete", tap)
                    .background(DANGER_LIGHT)
                    .color(DANGER)
                    .corner_radius(8.0)
                    .weight(1.0),
            ))
            .spacing(8.0),
            button("A pill across the width", tap)
                .background(INK)
                .corner_radius(24.0)
                .fill_max_width(),
            hstack((
                vstack((
                    text("A clickable row").font_size(17.0),
                    text("The whole row ripples").font_size(13.0).color(MUTED),
                ))
                .spacing(2.0)
                .weight(1.0),
                text("›").font_size(24.0).color(MUTED),
            ))
            .alignment(Align::Center)
            .padding_insets(Insets::symmetric(14.0, 10.0))
            .fill_max_width()
            .background(Color::WHITE)
            .corner_radius(10.0)
            .clickable(tap),
            text(rx!("{taps} taps so far")).font_size(14.0).color(MUTED),
        ))
        .spacing(8.0),
    )
}

#[component]
fn fields_section() -> impl View {
    let name = state(String::new());
    let password = state(String::new());
    let amount = state(String::new());
    let notes = state(String::new());
    let greeting = name.with(|n| match n.trim() {
        "" => "Type a name to be greeted".to_string(),
        n => format!("Hello, {n}!"),
    });
    let strength = password.with(|p| match p.chars().count() {
        0 => String::new(),
        n if n < 8 => format!("{n} characters: too short"),
        n => format!("{n} characters"),
    });

    section(
        "Text fields",
        "The platform keyboard, with composition, selection and the magnifier",
        vstack((
            text_field(name)
                .placeholder("Your name")
                .capitalization(Capitalization::Words)
                .submit_label(Submit::Next)
                .fill_max_width(),
            text(greeting).font_size(14.0).color(ACCENT),
            secure_field(password)
                .placeholder("Password")
                .submit_label(Submit::Next)
                .fill_max_width(),
            (!strength.is_empty()).then(|| text(strength).font_size(14.0).color(MUTED)),
            text_field(amount)
                .placeholder("Amount (a decimal keyboard)")
                .keyboard(Keyboard::Decimal)
                .submit_label(Submit::Next)
                .fill_max_width(),
            text_field(notes)
                .placeholder("Notes: three lines, then it scrolls")
                .multiline(3)
                .fill_max_width(),
        ))
        .spacing(8.0),
    )
}

#[component]
fn layout_section() -> impl View {
    let label = |s: &'static str| text(s).font_size(13.0).bold().color(Color::WHITE);
    section(
        "Stacks",
        "Weights share a row; a zstack layers views and aligns them",
        vstack((
            hstack((
                label("1")
                    .padding(12.0)
                    .background(TILES[0])
                    .corner_radius(6.0)
                    .weight(1.0),
                label("2")
                    .padding(12.0)
                    .background(TILES[1])
                    .corner_radius(6.0)
                    .weight(2.0),
                label("1")
                    .padding(12.0)
                    .background(TILES[2])
                    .corner_radius(6.0)
                    .weight(1.0),
            ))
            .spacing(4.0),
            hstack((
                label("Start")
                    .padding(10.0)
                    .background(TILES[3])
                    .corner_radius(6.0),
                label("Middle")
                    .padding(10.0)
                    .background(TILES[4])
                    .corner_radius(6.0),
                label("End")
                    .padding(10.0)
                    .background(TILES[5])
                    .corner_radius(6.0),
            ))
            .arrangement(Arrangement::SpaceBetween)
            .fill_max_width(),
            zstack((
                block(ACCENT_LIGHT).height(96.0).fill_max_width(),
                text("Centre").bold().color(ACCENT),
                label("Top start")
                    .padding(8.0)
                    .background(ACCENT)
                    .corner_radius(6.0)
                    .align(Alignment::TOP_START),
                label("Bottom end")
                    .padding(8.0)
                    .background(DANGER)
                    .corner_radius(6.0)
                    .align(Alignment::BOTTOM_END),
            ))
            .alignment(Alignment::CENTER)
            .corner_radius(12.0)
            .fill_max_width(),
        ))
        .spacing(10.0),
    )
}

#[component]
fn chips_section() -> impl View {
    // Bit i set: topic i is picked.
    let picked = state(0b1_0000_0001u32);
    let count = picked.get().count_ones();
    section(
        "Chips in a flow",
        "flow wraps its children onto new lines; tap a chip to pick it",
        vstack((
            flow(
                TOPICS
                    .iter()
                    .enumerate()
                    .map(|(i, &topic)| {
                        chip(topic, picked.get() & (1 << i) != 0, move || {
                            picked.update(|m| *m ^= 1 << i)
                        })
                    })
                    .collect::<Vec<_>>(),
            )
            .spacing(8.0)
            .line_spacing(8.0),
            text(match count {
                0 => "Nothing picked".to_string(),
                1 => "1 topic picked".to_string(),
                n => format!("{n} topics picked"),
            })
            .font_size(14.0)
            .color(MUTED),
        ))
        .spacing(10.0),
    )
}

/// A chip: filled when picked.
fn chip(label: &'static str, on: bool, on_tap: impl Fn() + 'static) -> impl View {
    let (fill, ink) = if on {
        (ACCENT, Color::WHITE)
    } else {
        (Color::WHITE, ACCENT)
    };
    button(label, on_tap)
        .background(fill)
        .color(ink)
        .corner_radius(16.0)
}

#[component]
fn image_section() -> impl View {
    let logo = remember(|| {
        ImageData::png(include_bytes!("../../counter/assets/logo.png"))
            .expect("the bundled logo is a PNG")
    });
    section(
        "Image",
        "A PNG bundled with the app, fitted and centred",
        hstack((
            image(logo.clone()).size(72.0, 72.0),
            image(logo.clone()).size(48.0, 48.0),
            image(logo).size(32.0, 32.0),
        ))
        .spacing(16.0)
        .alignment(Align::Center),
    )
}

#[component]
fn async_section() -> impl View {
    let seconds = state(0u32);
    let progress = state(0u32);
    let running = state(false);
    let start = move || {
        if running.get() {
            return;
        }
        running.set(true);
        progress.set(0);
        let (tx, done) = (progress.sender(), running.sender());
        std::thread::spawn(move || {
            for p in 1..=100 {
                std::thread::sleep(Duration::from_millis(25));
                tx.set(p);
            }
            done.set(false);
        });
    };
    let p = progress.get() as f32;
    let label = if running.get() {
        "Working…"
    } else {
        "Run a job on a thread"
    };

    section(
        "Async",
        "A .task that ticks, and a thread that reports progress",
        vstack((
            text(rx!("This section has been open for {seconds} s"))
                .font_size(15.0)
                .task(async move {
                    loop {
                        sleep(Duration::from_secs(1)).await;
                        seconds.update(|s| *s += 1);
                    }
                }),
            hstack((
                block(ACCENT).height(8.0).weight(p.max(0.01)),
                block(ACCENT_LIGHT)
                    .height(8.0)
                    .weight((100.0 - p).max(0.01)),
            ))
            .corner_radius(4.0)
            .fill_max_width(),
            text(rx!("{progress} %")).font_size(14.0).color(MUTED),
            button(label, start)
                .background(ACCENT)
                .corner_radius(8.0)
                .fill_max_width(),
        ))
        .spacing(8.0),
    )
}

#[component]
fn strip_section() -> impl View {
    section(
        "A lazy strip",
        "1,000 tiles side by side; only those near the screen are built",
        scroll(
            lazy_hstack(1..=1000u32, |n| *n, tile)
                .spacing(8.0)
                .padding_insets(Insets::symmetric(0.0, 2.0)),
        )
        .axis(Axis::Horizontal)
        .fill_max_width(),
    )
}

fn tile(n: u32) -> impl View {
    text(format!("{n}"))
        .bold()
        .color(Color::WHITE)
        .text_align(TextAlign::Center)
        .padding_insets(Insets::symmetric(0.0, 22.0))
        .width(64.0)
        .background(TILES[(n as usize - 1) % TILES.len()])
        .corner_radius(12.0)
}

#[component]
fn presented_section(
    sheet_open: State<bool>,
    alert_open: State<bool>,
    dialog_open: State<bool>,
    outcome: State<String>,
) -> impl View {
    section(
        "Sheets and dialogs",
        "Presented over the page; back or a tap outside closes them",
        vstack((
            button("Open a sheet", move || sheet_open.set(true))
                .background(ACCENT)
                .corner_radius(8.0)
                .fill_max_width(),
            hstack((
                button("Alert", move || alert_open.set(true))
                    .background(ACCENT_LIGHT)
                    .color(ACCENT)
                    .corner_radius(8.0)
                    .weight(1.0),
                button("Confirmation", move || dialog_open.set(true))
                    .background(ACCENT_LIGHT)
                    .color(ACCENT)
                    .corner_radius(8.0)
                    .weight(1.0),
            ))
            .spacing(8.0),
            text(outcome).font_size(14.0).color(MUTED),
        ))
        .spacing(8.0),
    )
}

/// What the sheet shows: a little form whose "Done" reports back.
#[component]
fn sheet_body(open: State<bool>, outcome: State<String>) -> impl View {
    let rating = state(3u32);
    let stars = (1..=5u32)
        .map(|n| {
            let on = n <= rating.get();
            button(if on { "★" } else { "☆" }, move || rating.set(n))
                .background(if on { ACCENT } else { ACCENT_LIGHT })
                .color(if on { Color::WHITE } else { ACCENT })
                .corner_radius(8.0)
                .weight(1.0)
        })
        .collect::<Vec<_>>();
    vstack((
        text("A sheet").font_size(20.0).bold(),
        text(
            "It sizes itself to its content, slides up over a scrim and rises above \
             the keyboard. Drag-to-dismiss and detents come later.",
        )
        .font_size(15.0)
        .color(MUTED),
        text("Rate the gallery").font_size(14.0).color(MUTED),
        hstack(stars).spacing(6.0),
        hstack((
            button("Close", move || open.set(false))
                .background(ACCENT_LIGHT)
                .color(ACCENT)
                .corner_radius(8.0),
            spacer(),
            button("Done", move || {
                outcome.set(format!("Sheet: rated {} of 5", rating.get()));
                open.set(false);
            })
            .background(ACCENT)
            .corner_radius(8.0),
        ))
        .alignment(Align::Center),
    ))
    .spacing(10.0)
    .fill_max_width()
}

// The Android and iOS entry points. Desktop uses src/main.rs.
#[cfg(target_os = "android")]
morpho_android::main!(gallery_app);
#[cfg(target_os = "ios")]
morpho_ios::main!(gallery_app);
