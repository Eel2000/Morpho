use morpho_core::prelude::*;

use crate::components::screen;
use crate::routes::Page;
use crate::theme::{accent, muted};

/// Text fields: a name that greets back, a password, a decimal keyboard and
/// a multiline note.
#[component]
pub fn fields() -> impl View {
    let name = state(String::new());
    let password = state(String::new());
    let amount = state(String::new());
    let notes = state(String::new());
    let email = state(String::new());
    let city = state(String::new());
    // An address without an @ is flagged once something is typed.
    let email_error = email
        .with(|e| (!e.is_empty() && !e.contains('@')).then(|| "Not an email address".to_string()));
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
            // A floating label, help under the field, and an error.
            text_field(email)
                .label("Email")
                .placeholder("you@example.com")
                .keyboard(Keyboard::Email)
                .supporting_text("We never share it")
                .error(email_error)
                .fill_max_width(),
            text_field(city)
                .label("City")
                .text_field_style(TextFieldStyle::Filled)
                .fill_max_width(),
            text_field(name)
                .placeholder("Your name")
                .capitalization(Capitalization::Words)
                .submit_label(Submit::Next)
                .fill_max_width(),
            text(greeting).font_size(14.0).color(accent()),
            secure_field(password)
                .placeholder("Password")
                .submit_label(Submit::Next)
                .fill_max_width(),
            (!strength.is_empty()).then(|| text(strength).font_size(14.0).color(muted())),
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
