use morpho_core::prelude::*;

use crate::components::screen;
use crate::routes::Page;
use crate::theme::{ACCENT, MUTED};

/// Text fields: a name that greets back, a password, a decimal keyboard and
/// a multiline note.
#[component]
pub fn fields() -> impl View {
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

    screen(
        Page::Fields,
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
                .placeholder("Notes: grows from three to six lines, then scrolls")
                .multiline(3)
                .max_lines(6)
                .fill_max_width(),
        ))
        .spacing(8.0),
    )
}
