use morpho_core::prelude::*;

use crate::components::screen;
use crate::routes::Page;
use crate::theme::muted;

/// A photo from the web, fetched once and then kept in memory.
const PHOTO: &str = "https://picsum.photos/id/1015/800/450";

/// The bundled logo at three sizes, and a JPEG from a URL.
#[component]
pub fn image() -> impl View {
    let logo = remember(|| {
        ImageData::png(include_bytes!("../../assets/logo.png")).expect("the bundled logo is a PNG")
    });
    screen(
        Page::Image,
        vstack((
            hstack((
                morpho_core::view::image(logo.clone()).size(72.0, 72.0),
                morpho_core::view::image(logo.clone()).size(48.0, 48.0),
                morpho_core::view::image(logo).size(32.0, 32.0),
            ))
            .spacing(16.0)
            .alignment(Align::Center),
            text("From a URL").font_size(17.0).bold(),
            morpho_core::view::image(Image::url(PHOTO))
                .height(180.0)
                .fill_max_width(),
            text(PHOTO).font_size(12.0).color(muted()),
        ))
        .spacing(12.0),
    )
}
