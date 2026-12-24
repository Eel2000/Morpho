//! Editable text (text-ime.md): the [`Editor`] model, its [`Command`]s, and
//! text positions in explicit units. Platform keyboards talk to it through
//! the host bridges; the `text_field` view draws it.
//!
//! The model has no window, fonts or views, so real keyboards' sessions are
//! replayed against it in plain unit tests.

mod editor;
mod input;
mod units;

#[cfg(test)]
mod tests;

pub use editor::{
    Applied, ChangeOrigin, Command, Direction, Editor, FieldConfig, ImeUpdate, MoveUnit, TextFilter,
};
pub use input::{
    Capitalization, EditAction, ImeRequest, ImeSnapshot, InputConfig, Keyboard, Submit,
};
pub use units::{Affinity, ByteIdx, CharIdx, Selection, Utf16Idx};
