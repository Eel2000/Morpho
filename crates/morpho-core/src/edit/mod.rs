//! Editable text (text-ime.md): the [`Editor`] model, its [`Command`]s, and
//! text positions in explicit units. Platform keyboards talk to it through
//! the host bridges; the `text_field` view draws it.

mod editor;
mod units;

#[cfg(test)]
mod tests;

pub use editor::{
    Applied, ChangeOrigin, Command, Direction, Editor, FieldConfig, ImeUpdate, MoveUnit, TextFilter,
};
pub use units::{Affinity, ByteIdx, CharIdx, Selection, Utf16Idx};
