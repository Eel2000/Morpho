use morpho_core::prelude::*;

/// A section's heading inside a screen.
pub fn heading(label: &str) -> impl View {
    text(label).font_size(17.0).bold()
}
