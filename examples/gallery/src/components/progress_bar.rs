use morpho_core::prelude::*;

use super::block;
use crate::theme::{accent, accent_light};

/// A thin bar filled `percent` (0 to 100) of the way.
pub fn progress_bar(percent: f32) -> impl View {
    let done = percent.clamp(0.0, 100.0);
    hstack((
        // A weight of 0 would take no share at all, so the ends keep a sliver.
        block(accent()).height(8.0).weight(done.max(0.01)),
        block(accent_light())
            .height(8.0)
            .weight((100.0 - done).max(0.01)),
    ))
    .corner_radius(4.0)
    .fill_max_width()
}
