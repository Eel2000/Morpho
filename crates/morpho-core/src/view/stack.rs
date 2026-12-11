//! `vstack`, `hstack` and `zstack`.

use super::seq::{build_children, rebuild_children};
use super::{Cx, View, ViewSeq};
use crate::layout::{Align, Alignment, Arrangement};
use crate::tree::{Kind, NodeId, StackProps};

macro_rules! linear_stack {
    ($name:ident, $func:ident, $kind:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug)]
        pub struct $name<S> {
            children: S,
            props: StackProps,
        }

        #[doc = $doc]
        pub fn $func<S: ViewSeq>(children: S) -> $name<S> {
            $name {
                children,
                props: StackProps::default(),
            }
        }

        impl<S> $name<S> {
            /// Gap between children.
            pub fn spacing(mut self, spacing: f32) -> Self {
                self.props.spacing = spacing;
                self
            }

            /// How children share the main axis.
            pub fn arrangement(mut self, arrangement: Arrangement) -> Self {
                self.props.arrangement = arrangement;
                self
            }

            /// Default alignment of children on the cross axis.
            pub fn alignment(mut self, align: Align) -> Self {
                self.props.cross = align;
                self
            }
        }

        impl<S: ViewSeq> View for $name<S> {
            type State = (NodeId, S::State);

            fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
                let id = cx.tree.insert(Kind::$kind(self.props));
                let children = build_children(&self.children, id, cx);
                (id, (id, children))
            }

            fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
                if self.props != prev.props {
                    cx.tree.set_kind(state.0, Kind::$kind(self.props));
                }
                rebuild_children(&self.children, &prev.children, &mut state.1, state.0, cx);
            }

            fn teardown(&self, state: Self::State, cx: &mut Cx) {
                self.children.teardown(state.1, cx);
            }

            fn node(state: &Self::State) -> NodeId {
                state.0
            }
        }
    };
}

linear_stack!(VStack, vstack, VStack, "Children one above the other.");
linear_stack!(HStack, hstack, HStack, "Children side by side.");

/// Children on top of each other, the last one in front.
#[derive(Debug)]
pub struct ZStack<S> {
    children: S,
    alignment: Alignment,
}

/// Children on top of each other, the last one in front.
pub fn zstack<S: ViewSeq>(children: S) -> ZStack<S> {
    ZStack {
        children,
        alignment: Alignment::TOP_START,
    }
}

impl<S> ZStack<S> {
    /// Default alignment of the children.
    pub fn alignment(mut self, alignment: Alignment) -> Self {
        self.alignment = alignment;
        self
    }
}

impl<S: ViewSeq> View for ZStack<S> {
    type State = (NodeId, S::State);

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let id = cx.tree.insert(Kind::ZStack {
            alignment: self.alignment,
        });
        let children = build_children(&self.children, id, cx);
        (id, (id, children))
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        if self.alignment != prev.alignment {
            cx.tree.set_kind(
                state.0,
                Kind::ZStack {
                    alignment: self.alignment,
                },
            );
        }
        rebuild_children(&self.children, &prev.children, &mut state.1, state.0, cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.children.teardown(state.1, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        state.0
    }
}
