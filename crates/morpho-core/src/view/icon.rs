//! Line icons drawn as stroked polylines: the navigation bar's back arrow
//! and chevron, checkmarks, and a few tab icons. A `Glyph` can be given to
//! controls that take one (`tab`); drawing one alone waits for the public
//! icon API (M4).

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

    /// Material Symbols' `home`, outlined, on a 24 × 24 grid.
    pub const HOME: Glyph = Glyph {
        paths: &[
            &[(3.50, 11.0), (12.0, 4.0), (20.50, 11.0)],
            &[(5.50, 9.50), (5.50, 20.0), (18.50, 20.0), (18.50, 9.50)],
            &[(10.0, 20.0), (10.0, 14.0), (14.0, 14.0), (14.0, 20.0)],
        ],
        view: (24.0, 24.0),
        width: 2.0,
        round: true,
        color: Color::BLACK,
    };

    /// A magnifying glass (`search`), on a 24 × 24 grid.
    pub const SEARCH: Glyph = Glyph {
        paths: &[
            &[
                (17.0, 10.50),
                (16.68, 12.51),
                (15.76, 14.32),
                (14.32, 15.76),
                (12.51, 16.68),
                (10.50, 17.0),
                (8.49, 16.68),
                (6.68, 15.76),
                (5.24, 14.32),
                (4.32, 12.51),
                (4.0, 10.50),
                (4.32, 8.49),
                (5.24, 6.68),
                (6.68, 5.24),
                (8.49, 4.32),
                (10.50, 4.0),
                (12.51, 4.32),
                (14.32, 5.24),
                (15.76, 6.68),
                (16.68, 8.49),
                (17.0, 10.50),
            ],
            &[(15.20, 15.20), (20.50, 20.50)],
        ],
        view: (24.0, 24.0),
        width: 2.0,
        round: true,
        color: Color::BLACK,
    };

    /// A head and shoulders (`person`), on a 24 × 24 grid.
    pub const PERSON: Glyph = Glyph {
        paths: &[
            &[
                (15.80, 7.50),
                (15.61, 8.67),
                (15.07, 9.73),
                (14.23, 10.57),
                (13.17, 11.11),
                (12.0, 11.30),
                (10.83, 11.11),
                (9.77, 10.57),
                (8.93, 9.73),
                (8.39, 8.67),
                (8.20, 7.50),
                (8.39, 6.33),
                (8.93, 5.27),
                (9.77, 4.43),
                (10.83, 3.89),
                (12.0, 3.70),
                (13.17, 3.89),
                (14.23, 4.43),
                (15.07, 5.27),
                (15.61, 6.33),
                (15.80, 7.50),
            ],
            &[
                (4.50, 21.0),
                (4.64, 19.54),
                (5.07, 18.13),
                (5.76, 16.83),
                (6.70, 15.70),
                (7.83, 14.76),
                (9.13, 14.07),
                (10.54, 13.64),
                (12.0, 13.50),
                (13.46, 13.64),
                (14.87, 14.07),
                (16.17, 14.76),
                (17.30, 15.70),
                (18.24, 16.83),
                (18.93, 18.13),
                (19.36, 19.54),
                (19.50, 21.0),
            ],
        ],
        view: (24.0, 24.0),
        width: 2.0,
        round: true,
        color: Color::BLACK,
    };

    /// Three bulleted lines (`list`), on a 24 × 24 grid.
    pub const LIST: Glyph = Glyph {
        paths: &[
            &[(9.0, 6.50), (20.50, 6.50)],
            &[(9.0, 12.0), (20.50, 12.0)],
            &[(9.0, 17.50), (20.50, 17.50)],
            &[(4.0, 6.50), (5.0, 6.50)],
            &[(4.0, 12.0), (5.0, 12.0)],
            &[(4.0, 17.50), (5.0, 17.50)],
        ],
        view: (24.0, 24.0),
        width: 2.0,
        round: true,
        color: Color::BLACK,
    };

    /// A five-pointed star (`star`), on a 24 × 24 grid.
    pub const STAR: Glyph = Glyph {
        paths: &[&[
            (12.0, 3.30),
            (14.47, 9.40),
            (21.04, 9.86),
            (15.99, 14.10),
            (17.58, 20.49),
            (12.0, 17.0),
            (6.42, 20.49),
            (8.01, 14.10),
            (2.96, 9.86),
            (9.53, 9.40),
            (12.0, 3.30),
        ]],
        view: (24.0, 24.0),
        width: 2.0,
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
