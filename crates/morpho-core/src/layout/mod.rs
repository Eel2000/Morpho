//! Layout vocabulary: constraints, alignment, arrangement and layout modifiers.
//!
//! Morpho uses Jetpack Compose's model: constraints go down, sizes come up,
//! and each child is measured once per pass (see `docs/architecture.md` §7).

mod constraints;
pub(crate) mod modifier;

pub use constraints::Constraints;
pub use modifier::{Align, Alignment, Arrangement, Insets, Modifier};
