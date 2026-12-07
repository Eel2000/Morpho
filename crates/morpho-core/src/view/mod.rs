//! Views: cheap, typed descriptions of UI that build and update the retained
//! control tree (docs/architecture.md §5).
//!
//! A component body returns a view value. The first time, the value is
//! *built* into tree nodes. When the body runs again, the new value is
//! *rebuilt* against the previous one: both have the same concrete type, so
//! each property is compared and only changes reach the tree.

mod clickable;
mod component;
mod for_each;
mod keyed;
mod layout;
mod lazy;
mod leaf;
mod modified;
mod option;
mod reactive;
mod scroll;
mod seq;
mod stack;
mod task;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub use clickable::{Clickable, ClickableState};
#[doc(hidden)]
pub use component::private as __private;
pub use component::{component, component_with, not_skippable, Component, Handler, Props};
pub use for_each::{for_each, ForEach, Row};
pub use keyed::Keyed;
pub use layout::{flow, layout, CustomLayout};
pub(crate) use lazy::LazyHost;
pub use lazy::{lazy_hstack, lazy_vstack, LazyStack};
pub use leaf::{button, image, spacer, text, Button, Image, Spacer, Text};
pub use modified::{Modified, ViewExt};
pub use morpho_macros::component;
pub use option::OptionState;
pub use reactive::{IntoReactive, Reactive};
pub use scroll::{scroll, Scroll};
pub use seq::ViewSeq;
pub use stack::{hstack, vstack, zstack, HStack, VStack, ZStack};
pub use task::{TaskExt, WithTask, WithTaskId};

pub(crate) use component::apply_pending;

use crate::text::TextSystem;
use crate::tree::{NodeId, Tree};

/// A shared, replaceable tap callback. Views keep one per node so a rebuild can
/// swap in the latest closure without touching the tree.
pub(crate) type TapHandler = Rc<RefCell<Box<dyn FnMut()>>>;

/// Everything views need while building, rebuilding and tearing down: the
/// tree, the text system for measuring, and registered tap handlers.
pub struct Cx {
    pub(crate) tree: Tree,
    pub(crate) text: Rc<dyn TextSystem>,
    pub(crate) taps: HashMap<NodeId, TapHandler>,
    /// Lazy stacks, which build rows after layout. Dead ones are dropped.
    pub(crate) lazies: Vec<std::rc::Weak<dyn LazyHost>>,
}

impl Cx {
    pub fn new(text: Rc<dyn TextSystem>) -> Self {
        Self {
            tree: Tree::new(),
            text,
            taps: HashMap::new(),
            lazies: Vec::new(),
        }
    }

    pub fn tree(&self) -> &Tree {
        &self.tree
    }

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
///   [`Tree::replace`]; `node` then returns the new id.
/// - `teardown` releases what the view registered (handlers, scopes). Tree
///   nodes are removed by whoever removes the subtree.
pub trait View: 'static {
    /// Per-instance data kept between passes.
    type State: 'static;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State);
    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx);
    fn teardown(&self, state: Self::State, cx: &mut Cx);
    /// The view's current root node.
    fn node(state: &Self::State) -> NodeId;
}
