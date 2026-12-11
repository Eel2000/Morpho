use morpho_core::prelude::*;

/// A bar filled `percent` (0 to 100) of the way: the platform's own
/// progress bar, rounded and coloured for the look.
pub fn progress_bar(percent: f32) -> impl View {
    progress_value(percent.clamp(0.0, 100.0) / 100.0).fill_max_width()
}

#[preview(width = 300, height = 40)]
fn progress_bar_preview() -> impl View {
    progress_bar(30.0).padding(16.0)
}
