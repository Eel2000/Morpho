//! Views: cheap, typed descriptions of UI that build and update the retained
//! control tree (docs/architecture.md §5).
//!
//! A component body returns a view value. The first time, the value is
//! *built* into tree nodes. When the body runs again, the new value is
//! *rebuilt* against the previous one: both have the same concrete type, so
//! each property is compared and only changes reach the tree.

mod accessible;
mod any;
mod clickable;
mod component;
mod controls;
mod ctx;
mod dialog;
mod for_each;
mod grid;
mod icon;
mod keyed;
mod label;
mod layout;
mod lazy;
mod leaf;
mod list;
mod menu;
mod modified;
mod navigation;
mod option;
mod picker;
mod popover;
mod present;
mod press;
mod provide;
mod reactive;
mod scroll;
mod seq;
mod shadow;
mod sheet;
mod stack;
pub(crate) mod symbols;
mod tabs;
mod task;
mod text_field;
mod touch;
mod transitioned;
mod url_image;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub use accessible::Accessible;
pub use any::{AnyView, AnyViewState};
pub use clickable::{Clickable, ClickableState};
#[doc(hidden)]
pub use component::private as __private;
pub use component::{component, component_with, not_skippable, Component, Handler, Props};
pub use controls::{
    progress, progress_value, radio_group, slider, toggle, IntoFraction, Progress, ProgressValue,
    RadioGroup, Slider, Toggle, ToggleStyle,
};
pub(crate) use controls::{slider_thumb, SliderCtl, SpinnerCtl};
pub use dialog::Dialog;
pub use for_each::{for_each, ForEach, Row};
pub use grid::{lazy_vgrid, Columns, LazyGrid};
pub(crate) use icon::{glyph_icon, tinted};
pub use icon::{icon, Glyph, IconView};
pub use keyed::{key, Keyed};
pub use label::{label, Label};
pub use layout::{flow, layout, CustomLayout};
pub(crate) use lazy::LazyHost;
pub use lazy::{lazy_hstack, lazy_vstack, LazyStack};
pub use leaf::{
    button, image, spacer, text, Button, ButtonSize, ButtonStyle, Image, ImageSource, Role, Spacer,
    Text,
};
pub use list::{list, List, Refreshable, RefreshableState, Spinner};
pub(crate) use list::{spinner_size, RefreshCtl, SwipeCtl};
pub use menu::{menu, Menu, MenuItems, MenuTrigger};
pub use modified::{Modified, ViewExt};
pub use morpho_macros::component;
pub use navigation::{
    navigation_stack, use_navigator, BarPref, NavigationRoot, NavigationStack,
    NavigationStackState, Navigator,
};
pub(crate) use navigation::{NavHost, EDGE_SWIPE_WIDTH};
pub use option::OptionState;
pub use picker::{picker, Picker, PickerStyle};
pub(crate) use popover::PopupCtl;
pub use popover::{Popover, PopoverState};
pub use present::{Present, PresentState};
pub use press::PressEffect;
pub(crate) use press::RippleKind;
pub use provide::{app, try_use_ctx, use_ctx, AppBuilder, IntoRoot, Provide};
pub use reactive::{IntoReactive, Reactive};
pub use scroll::{scroll, Overscroll, Scroll, ScrollEffect, ScrollPhase, VisualEffect};
pub use seq::ViewSeq;
pub use shadow::Shadow;
pub(crate) use sheet::SheetCtl;
pub use sheet::{Detent, SheetFrame, SheetFrameState};
pub use stack::{hstack, vstack, zstack, HStack, VStack, ZStack};
pub use symbols::Icon;
pub use tabs::{tab, tab_view, Badge, Tab, TabSeq, TabView};
pub use task::{TaskExt, WithTask, WithTaskId};
pub(crate) use text_field::Field;
pub use text_field::{
    secure_field, text_field, FieldPaint, TextField, TextFieldState, TextFieldStyle,
};
pub(crate) use touch::TouchCtl;
pub use touch::{OnTouch, OnTouchState, TouchEvent, TouchPhase};
pub use transitioned::Transitioned;
pub use url_image::{ImageLoadError, ImageLoader};

pub(crate) use component::apply_pending;

use crate::text::TextSystem;
use crate::tree::{NodeId, SegmentId, Tree};

/// A shared, replaceable tap callback. Views keep one per node so a rebuild can
/// swap in the latest closure without touching the tree.
pub(crate) type TapHandler = Rc<RefCell<Box<dyn FnMut()>>>;

/// Everything views need while building, rebuilding and tearing down: the
/// tree, the text system for measuring, and registered tap handlers.
pub struct Cx {
    pub(crate) tree: Tree,
    pub(crate) text: Rc<dyn TextSystem>,
    /// Handlers of views that are tappable themselves (buttons).
    pub(crate) taps: HashMap<NodeId, TapHandler>,
    /// Handlers of `.clickable(..)` layers, which follow their segment.
    pub(crate) segment_taps: HashMap<SegmentId, TapHandler>,
    /// Lazy stacks, which build rows after layout. Dead ones are dropped.
    pub(crate) lazies: Vec<std::rc::Weak<dyn LazyHost>>,
    /// Editable fields by node, for focus and the keyboard.
    pub(crate) fields: HashMap<NodeId, Rc<Field>>,
    /// Presented layers, bottom to top (`crate::layer`).
    pub(crate) layers: Vec<crate::layer::LayerEntry>,
    pub(crate) next_layer: u64,
    /// What views above the one being built provide (`ctx.rs`).
    pub(crate) ctx: ctx::Ctx,
    /// Navigation stacks, for transitions and back. Dead ones are dropped.
    pub(crate) navs: Vec<std::rc::Weak<dyn NavHost>>,
    /// Sheets the finger can move. Dead ones are dropped.
    pub(crate) sheets: Vec<std::rc::Weak<SheetCtl>>,
    /// List rows with swipe actions. Dead ones are dropped.
    pub(crate) swipes: Vec<std::rc::Weak<SwipeCtl>>,
    /// Scrolls that refresh when pulled. Dead ones are dropped.
    pub(crate) refreshers: Vec<std::rc::Weak<RefreshCtl>>,
    /// Spinners from `progress()`, turned each frame.
    pub(crate) spinners: Vec<std::rc::Weak<SpinnerCtl>>,
    /// Sliders the finger can move. Dead ones are dropped.
    pub(crate) sliders: Vec<std::rc::Weak<SliderCtl>>,
    /// Views that take the finger (`.on_touch(..)`). Dead ones are dropped.
    pub(crate) touches: Vec<std::rc::Weak<TouchCtl>>,
    /// Open menus and pickers, placed next to their button after layout.
    pub(crate) popups: Vec<std::rc::Weak<PopupCtl>>,
}

impl std::fmt::Debug for Cx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cx")
            .field("tree", &self.tree)
            .finish_non_exhaustive()
    }
}

impl Cx {
    /// A context measuring text with `text`.
    pub fn new(text: Rc<dyn TextSystem>) -> Self {
        Self {
            tree: Tree::new(),
            text,
            taps: HashMap::new(),
            segment_taps: HashMap::new(),
            lazies: Vec::new(),
            fields: HashMap::new(),
            layers: Vec::new(),
            next_layer: 0,
            ctx: ctx::Ctx::default(),
            navs: Vec::new(),
            sheets: Vec::new(),
            swipes: Vec::new(),
            refreshers: Vec::new(),
            spinners: Vec::new(),
            sliders: Vec::new(),
            touches: Vec::new(),
            popups: Vec::new(),
        }
    }

    /// What a tap on this node runs: its outermost `.clickable(..)`, else its
    /// own handler.
    pub(crate) fn tap_handler(&self, node: NodeId) -> Option<&TapHandler> {
        self.tree
            .segments(node)
            .rev()
            .find_map(|s| self.segment_taps.get(&s))
            .or_else(|| self.taps.get(&node))
    }

    /// The control tree being built.
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// The control tree, to change.
    pub fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
    }
}

/// A description of UI that can build and update tree nodes.
///
/// Contract:
/// - `build` creates detached nodes and returns the root one.
/// - `rebuild` is called with the previous value of the same type. It updates
///   what changed. It may replace the view's root node (a branch changed), in
///   which case it puts the new node in the old one's place with
///   [`Tree::replace_inside`], which keeps the modifiers written around the
///   view; `node` then returns the new id. This can happen without the
///   views around it rebuilding, so a wrapper never stores the id: it asks
///   the inner view's `node`.
/// - `teardown` releases what the view registered (handlers, scopes). Tree
///   nodes are removed by whoever removes the subtree.
#[must_use = "a view shows nothing until it is placed in a parent or returned"]
pub trait View: 'static {
    /// Per-instance data kept between passes.
    type State: 'static;

    /// Builds the view's nodes for the first time; returns its root node and its state.
    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State);
    /// Updates the nodes built from `prev` to show `self` instead.
    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx);
    /// Releases what the view registered (handlers, scopes).
    fn teardown(&self, state: Self::State, cx: &mut Cx);
    /// The view's current root node.
    fn node(state: &Self::State) -> NodeId;
    /// How the view comes in and goes out when an optional view around it
    /// changes, if it has a [`ViewExt::transition`].
    fn view_transition(&self) -> Option<crate::animation::Transition> {
        None
    }
}
