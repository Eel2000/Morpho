//! What Morpho draws with: the display list, and the values in it (colours,
//! rectangles, text styles, images, font families).
//!
//! This is the seam between the framework and its renderer
//! (docs/architecture.md §2). `morpho-core` fills a [`DisplayList`] each
//! frame and measures text through [`text::TextSystem`]; a renderer such as
//! `morpho-skia` depends on this crate alone and implements both sides.

mod display_list;
pub mod font;
mod geometry;
pub mod image;
pub mod text;

pub use display_list::{DisplayList, DrawCmd};
pub use geometry::{Color, Rect, Size};
