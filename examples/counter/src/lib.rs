//! The Morpho sample app, laid out like the default .NET MAUI app page: a
//! title bar, a picture, a headline, a subheadline and a full-width button
//! that counts clicks. Same layout, Morpho's own logo and words.

use morpho_core::prelude::*;

/// The accent of the MAUI template's buttons.
const ACCENT: Color = Color::rgb(0x51, 0x2B, 0xD4);

/// What the button says after `count` clicks, as in the MAUI template.
pub fn click_label(count: u32) -> String {
    match count {
        0 => "Click me".to_string(),
        1 => "Clicked 1 time".to_string(),
        n => format!("Clicked {n} times"),
    }
}

#[component]
pub fn counter() -> impl View {
    let count = state(0u32);
    let logo = remember(|| {
        ImageData::png(include_bytes!("../assets/logo.png")).expect("the bundled logo is a PNG")
    });

    vstack((
        title_bar("Home".to_string()),
        // Like the template's ScrollView: the page scrolls when it does not
        // fit (landscape, small windows).
        scroll(
            vstack((
                image(logo).height(185.0),
                text("Hello, World!")
                    .font_size(32.0)
                    .bold()
                    .text_align(TextAlign::Center),
                text("Welcome to \nMorpho")
                    .font_size(24.0)
                    .text_align(TextAlign::Center),
                button(click_label(count.get()), move || {
                    count.update(|c| {
                        *c += 1;
                        // Plain `log`: Logcat on Android, the unified log on
                        // iOS; `cargo xtask <platform> run` shows both.
                        log::info!("count = {c}");
                    })
                })
                .background(ACCENT)
                .corner_radius(8.0)
                .fill_max_width(),
            ))
            .spacing(25.0)
            .alignment(Align::Center)
            .padding_insets(Insets::new(30.0, 8.0, 30.0, 30.0))
            .fill_max_width(),
        ),
    ))
    .fill_max_size()
}

/// The page title, like the Shell title bar.
#[component]
fn title_bar(title: String) -> impl View {
    text(title)
        .font_size(20.0)
        .bold()
        .padding_insets(Insets::symmetric(16.0, 14.0))
        .fill_max_width()
}

// The Android and iOS entry points. Desktop uses src/main.rs.
#[cfg(target_os = "android")]
morpho_android::main!(counter);
#[cfg(target_os = "ios")]
morpho_ios::main!(counter);

#[cfg(test)]
mod tests {
    use super::click_label;

    #[test]
    fn the_label_counts_like_the_template() {
        assert_eq!(click_label(0), "Click me");
        assert_eq!(click_label(1), "Clicked 1 time");
        assert_eq!(click_label(5), "Clicked 5 times");
    }
}
