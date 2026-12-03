//! Morpho core: platform-neutral types, the display list and the frame scheduler.
//!
//! This crate must compile without Skia and without any platform crate.

pub mod demo;
mod display_list;
mod frame;
mod geometry;
pub mod runtime;

pub use display_list::{DisplayList, DrawCmd};
pub use frame::FrameScheduler;
pub use geometry::{Color, Rect, Size};
