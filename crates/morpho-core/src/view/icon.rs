//! Line icons drawn as stroked polylines: the navigation bar's back arrow
//! and chevron. Internal until icons get a public API (M4).

use super::{Cx, View};
use crate::layout::Constraints;
use crate::tree::{Content, Kind, NodeId};
use crate::{Color, Size};

/// A line icon: open polylines in a `view` box, stroked `width` wide (in
/// the box's units), drawn as large as fits in the node and centred.
/// Internal for now: only the navigation bar draws them.
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub(crate) paths: &'static [&'static [(f32, f32)]],
    pub(crate) view: (f32, f32),
    pub(crate) width: f32,
    /// Round caps and joins (iOS); else square ends and mitred corners.
    pub(crate) round: bool,
    pub(crate) color: Color,
}

impl Glyph {
    /// Material Symbols' `arrow_back`, on a 24 × 24 grid.
    pub const ARROW_BACK: Glyph = Glyph {
        paths: &[
            &[(20.0, 12.0), (5.0, 12.0)],
            &[(12.0, 5.0), (5.0, 12.0), (12.0, 19.0)],
        ],
        view: (24.0, 24.0),
        width: 2.0,
        round: false,
        color: Color::BLACK,
    };

    /// The iOS back chevron (SF Symbols' `chevron.backward` at the bar's
    /// semibold 17 pt), on a 12 × 21 grid.
    pub const CHEVRON_BACK: Glyph = Glyph {
        paths: &[&[(10.0, 2.0), (2.0, 10.5), (10.0, 19.0)]],
        view: (12.0, 21.0),
        width: 3.0,
        round: true,
        color: Color::BLACK,
    };

    /// Material Symbols' `check`, on a 24 × 24 grid: checkboxes and the
    /// chosen row of an iOS radio group.
    pub const CHECK: Glyph = Glyph {
        paths: &[&[(5.0, 12.5), (9.5, 17.0), (19.0, 7.5)]],
        view: (24.0, 24.0),
        width: 2.5,
        round: true,
        color: Color::BLACK,
    };

    pub const fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
}

/// A [`Glyph`] `size` logical pixels across, `size` × its height / width
/// tall.
pub(crate) struct Icon {
    glyph: Glyph,
    width: f32,
}

pub(crate) fn icon(glyph: Glyph, width: f32) -> Icon {
    Icon { glyph, width }
}

fn icon_kind(glyph: &Glyph, width: f32) -> Kind {
    let size = Size::new(width, width * glyph.view.1 / glyph.view.0);
    Kind::Leaf(Box::new(move |c: Constraints| c.constrain(size)))
}

impl View for Icon {
    type State = NodeId;

    fn build(&self, cx: &mut Cx) -> (NodeId, NodeId) {
        let id = cx.tree.insert(icon_kind(&self.glyph, self.width));
        cx.tree
            .set_content(id, Some(Content::Icon(self.glyph.clone())));
        (id, id)
    }

    fn rebuild(&self, prev: &Self, id: &mut NodeId, cx: &mut Cx) {
        if self.glyph != prev.glyph || self.width != prev.width {
            cx.tree.set_kind(*id, icon_kind(&self.glyph, self.width));
            cx.tree
                .set_content(*id, Some(Content::Icon(self.glyph.clone())));
        }
    }

    fn teardown(&self, _id: NodeId, _cx: &mut Cx) {}

    fn node(id: &NodeId) -> NodeId {
        *id
    }
}
