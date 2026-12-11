//! The gallery's screens, one file each: the home screen and a screen per
//! section. Each is a `#[component]` named after its file.

mod background;
mod buttons;
mod chips;
mod controls;
mod device;
mod fields;
mod grid;
mod home;
mod http;
mod image;
mod lists;
mod motion;
mod moving;
mod navigation;
mod presented;
mod services;
mod sqlite;
mod stacks;
mod strip;
mod tabs;
mod tasks;
mod text;

pub use background::background;
pub use buttons::buttons;
pub use chips::chips;
pub use controls::controls;
pub use device::device;
pub use fields::fields;
pub use grid::grid;
pub use home::home;
pub use http::http;
pub use image::image;
pub use lists::lists;
pub use motion::motion;
pub use moving::moving;
pub use navigation::navigation;
pub use presented::presented;
pub use services::services;
pub use sqlite::sqlite;
pub use stacks::stacks;
pub use strip::strip;
pub use tabs::tabs;
pub use tasks::tasks;
pub use text::text;
