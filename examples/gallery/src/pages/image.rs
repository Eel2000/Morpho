use morpho_core::prelude::*;

use crate::components::screen;
use crate::routes::Page;

/// The bundled logo at three sizes.
#[component]
pub fn image() -> impl View {
    let logo = remember(|| {
        ImageData::png(include_bytes!("../../assets/logo.png")).expect("the bundled logo is a PNG")
    });
    screen(
        Page::Image,
        hstack((
            morpho_core::view::image(logo.clone()).size(72.0, 72.0),
            morpho_core::view::image(logo.clone()).size(48.0, 48.0),
            morpho_core::view::image(logo).size(32.0, 32.0),
        ))
        .spacing(16.0)
        .alignment(Align::Center),
    )
}
