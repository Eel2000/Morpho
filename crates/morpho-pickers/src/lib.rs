//! Date and time pickers for Morpho, drawn in the platform's look
//! (docs/controls.md §4).
//!
//! ```ignore
//! let birthday = state(None::<Date>);
//! let reminder = state(Time::new(9, 30).unwrap());
//!
//! date_picker("Birthday", birthday).range(..=Date::today())
//! time_picker("Reminder", reminder).minute_interval(5)
//! ```
//!
//! - **Material:** an outlined field that opens a dialog with a calendar, or
//!   a clock dial; both can be typed instead. OK sets the value.
//! - **Cupertino:** a grey button that opens a calendar, or columns of hours
//!   and minutes, in a popover. A tap sets the value at once.
//!
//! The names, the first day of the week, the order of a date and the clock
//! (12 or 24 hours) are the user's ([`morpho_core::env::locale`]).
//!
//! This crate is built on `morpho-core`'s public API alone: a control of an
//! app's own can use the same pieces (`.popover(..)`, `.on_touch(..)`,
//! `.present(..)`).

mod calendar;
mod columns;
mod date;
mod date_picker;
mod dial;
mod format;
mod parts;
mod time;
mod time_picker;

#[cfg(test)]
mod tests;

pub use date::{Date, ParseError};
pub use date_picker::{date_picker, DatePicker, DatePickerStyle};
pub use parts::Selection;
pub use time::Time;
pub use time_picker::{time_picker, TimePicker};
