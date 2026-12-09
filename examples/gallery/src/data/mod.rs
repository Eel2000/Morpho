//! The gallery's services: values the app provides with
//! `app(root).provide(..)` and screens read with `use_ctx` (docs/app-basics.md §7).

pub mod items;
mod notes;

pub use notes::Notes;
