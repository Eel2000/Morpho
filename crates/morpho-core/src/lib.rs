//! Morpho core: platform-neutral types, the reactive runtime, views, the
//! control tree, layout and the display list.
//!
//! This crate must compile without Skia and without any platform crate.

// `#[component]` and `#[preview]` expand to `::morpho_core::..` paths;
// this makes them resolve inside this crate's own tests.
#[cfg(test)]
extern crate self as morpho_core;

pub mod accessibility;
pub mod animation;
pub mod app;
pub mod demo;
mod display_list;
pub mod edit;
pub mod env;
pub mod font;
mod frame;
mod geometry;
pub mod image;
pub mod layer;
pub mod layout;
pub mod paths;
/// `#[preview]`'s registry and devices: on the desktop only.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod preview;
pub mod runtime;
pub mod text;
pub mod theme;
pub mod tree;
pub mod view;

pub use display_list::{DisplayList, DrawCmd};
pub use frame::FrameScheduler;
pub use geometry::{Color, Rect, Size};
/// Shows a component on its own in the VS Code preview (docs/preview.md).
pub use morpho_macros::preview;

#[doc(hidden)]
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use inventory as __inventory;

/// Everything an app needs: `use morpho_core::prelude::*;`
pub mod prelude {
    pub use crate::accessibility::AccessibilityRole;
    pub use crate::animation::{
        animate, animation_controller, frame_time, reduce_motion, Animatable, Animation,
        AnimationController, Edge, MotionScheme, MotionSpeed, Repeat, Transition,
    };
    pub use crate::app::App;
    pub use crate::edit::{Capitalization, Keyboard, Submit};
    pub use crate::env::{look, safe_area, Look};
    pub use crate::font::{Font, FontFamily, FontWeight};
    pub use crate::image::ImageData;
    pub use crate::layer::Curve;
    pub use crate::layout::{Align, Alignment, Arrangement, Constraints, Insets};
    pub use crate::runtime::{
        compute, derived, key, remember, sleep, spawn, state, Derived, State, StateSender, Task,
    };
    pub use crate::rx;
    pub use crate::text::{TextAlign, TextStyle};
    pub use crate::theme::{appearance, colors, Appearance, ColorScheme, Theme};
    pub use crate::tree::{Axis, Flow, LayoutChildren, LayoutPolicy};
    pub use crate::view::{
        app, button, component, flow, for_each, hstack, icon, image, label, layout, lazy_hstack,
        lazy_vgrid, lazy_vstack, list, menu, navigation_stack, picker, progress, progress_value,
        radio_group, scroll, secure_field, slider, spacer, tab, tab_view, text, text_field, toggle,
        try_use_ctx, use_ctx, use_navigator, vstack, zstack, ButtonSize, ButtonStyle, Columns,
        Detent, Glyph, Icon, Image, ImageLoader, Navigator, Overscroll, PickerStyle, PressEffect,
        Role, ScrollPhase, Shadow, TaskExt, TextFieldStyle, ToggleStyle, View, ViewExt,
        VisualEffect,
    };
    pub use crate::{Color, Size};
    pub use morpho_macros::preview;
}
