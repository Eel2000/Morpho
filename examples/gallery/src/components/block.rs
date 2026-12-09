use morpho_core::prelude::*;
use morpho_core::view::Text;

/// A plain box filled with `color`; size it with `.height(..)`,
/// `.fill_max_width()` or a weight.
pub fn block(color: Color) -> impl View {
    zstack(Vec::<Text>::new()).background(color)
}
