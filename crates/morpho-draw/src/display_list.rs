use crate::image::ImageData;
use crate::text::TextStyle;
use crate::{Color, Rect};

/// One drawing command, in logical pixels. Backends replay these in order,
/// scaled to device pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawCmd {
    /// Fills the whole frame with this colour.
    Clear(Color),
    /// Fills `rect` with `color`.
    FillRect {
        /// The area to fill.
        rect: Rect,
        /// Its colour.
        color: Color,
    },
    /// Fills `rect` with its corners rounded by `radius`.
    FillRoundRect {
        /// The area to fill.
        rect: Rect,
        /// The corner radius.
        radius: f32,
        /// Its colour.
        color: Color,
    },
    /// A soft shadow of the rounded `rect`: grown by `spread`, moved by
    /// `offset`, blurred over `blur` (CSS `box-shadow`). Drawn before the
    /// shape it falls from.
    Shadow {
        /// The shape that casts the shadow.
        rect: Rect,
        /// Its corner radius.
        radius: f32,
        /// How far the shadow moves, right and down.
        offset: (f32, f32),
        /// How far the shadow's edge blurs.
        blur: f32,
        /// How much the shadow grows on every side before blurring.
        spread: f32,
        /// The shadow's colour, its alpha included.
        color: Color,
    },
    /// An outline whose stroke lies fully inside `rect`.
    StrokeRoundRect {
        /// The outline's outer edge.
        rect: Rect,
        /// Its corner radius.
        radius: f32,
        /// The stroke's width.
        width: f32,
        /// Its colour.
        color: Color,
    },
    /// Text laid out to `rect.width`, its top-left corner at `rect`'s origin.
    Text {
        /// The text.
        text: String,
        /// Where it goes; its width is the wrapping width.
        rect: Rect,
        /// Its font, size, colour and alignment.
        style: TextStyle,
    },
    /// An image scaled into `rect` (already fitted to its aspect ratio).
    Image {
        /// The image.
        image: ImageData,
        /// Where it is drawn.
        rect: Rect,
    },
    /// Open polylines stroked `width` wide: line icons such as the
    /// navigation bar's back arrow. `round`: round caps and joins, else
    /// square ends and mitred corners.
    StrokePath {
        /// The polylines, each a list of points.
        paths: Vec<Vec<(f32, f32)>>,
        /// The stroke's width.
        width: f32,
        /// Its colour.
        color: Color,
        /// Round caps and joins, else square ends and mitred corners.
        round: bool,
    },
    /// SVG path data (an icon's outline), filled: its point (px, py) is
    /// drawn at (x + px × scale, y + py × scale).
    FillPath {
        /// The path data, as in an SVG `d` attribute.
        svg: std::rc::Rc<str>,
        /// Where the path's origin goes, horizontally.
        x: f32,
        /// Where the path's origin goes, vertically.
        y: f32,
        /// How many logical pixels one path unit is.
        scale: f32,
        /// The fill colour.
        color: Color,
    },
    /// A filled circle centred on (`x`, `y`): the press ripple.
    FillCircle {
        /// The centre, horizontally.
        x: f32,
        /// The centre, vertically.
        y: f32,
        /// The radius.
        radius: f32,
        /// Its colour.
        color: Color,
    },
    /// Commands up to the matching [`DrawCmd::PopClip`] draw only inside
    /// `rect` with its corners rounded by `radius` (and inside any clip
    /// already pushed).
    PushClip {
        /// The clip's area.
        rect: Rect,
        /// Its corner radius.
        radius: f32,
    },
    /// Ends the clip of the matching [`DrawCmd::PushClip`].
    PopClip,
    /// Commands up to the matching [`DrawCmd::PopLayer`] are drawn as one
    /// group, scaled by `scale` (horizontally, vertically) and turned
    /// `rotation` degrees clockwise around `pivot`, moved by `offset`, then
    /// blended at `opacity` (0 to 1): a presented layer during its
    /// transition, a view with `.opacity/.scale/.rotation`, one coming in or
    /// going out, or a scroll's content stretched past its edge (Material's
    /// overscroll, scaled along one axis only).
    PushLayer {
        /// The group's opacity, from 0 (invisible) to 1.
        opacity: f32,
        /// Its scale, horizontally and vertically.
        scale: (f32, f32),
        /// Its rotation, in degrees clockwise.
        rotation: f32,
        /// How far it moves, right and down.
        offset: (f32, f32),
        /// The point it scales and turns around.
        pivot: (f32, f32),
    },
    /// Ends the group of the matching [`DrawCmd::PushLayer`].
    PopLayer,
    /// The text magnifier: a copy of what is already drawn inside `source`,
    /// scaled up to fill `dest`, clipped to `dest` with corners rounded by
    /// `radius`, over a soft shadow. Backends copy before drawing anything
    /// of it, so commands after it are not in the copy.
    Magnifier {
        /// The area to copy.
        source: Rect,
        /// Where the copy is drawn, larger.
        dest: Rect,
        /// The corner radius of `dest`.
        radius: f32,
    },
}

/// An immutable-by-convention list of drawing commands for one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayList {
    cmds: Vec<DrawCmd>,
}

impl DisplayList {
    /// An empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a command at the end.
    pub fn push(&mut self, cmd: DrawCmd) -> &mut Self {
        self.cmds.push(cmd);
        self
    }

    /// The commands, in drawing order.
    pub fn commands(&self) -> &[DrawCmd] {
        &self.cmds
    }

    /// Whether the list has no commands.
    pub fn is_empty(&self) -> bool {
        self.cmds.is_empty()
    }

    /// Moves every edge to the nearest device pixel (`scale` device pixels
    /// per logical pixel), so fills, borders and clips are crisp and
    /// neighbours neither overlap nor leave a hairline gap. Text keeps its
    /// width (a narrower box could wrap a line); only its origin moves.
    pub fn snap_to_pixels(&mut self, scale: f32) {
        if !(scale > 0.0 && scale.is_finite()) {
            return;
        }
        for cmd in &mut self.cmds {
            match cmd {
                DrawCmd::FillRect { rect, .. }
                | DrawCmd::FillRoundRect { rect, .. }
                | DrawCmd::StrokeRoundRect { rect, .. }
                | DrawCmd::Shadow { rect, .. }
                | DrawCmd::Image { rect, .. }
                | DrawCmd::PushClip { rect, .. } => *rect = rect.snapped(scale),
                // Only where the loupe sits: its content is a scaled copy.
                DrawCmd::Magnifier { dest, .. } => *dest = dest.snapped(scale),
                DrawCmd::Text { rect, .. } => {
                    let s = rect.snapped(scale);
                    (rect.x, rect.y) = (s.x, s.y);
                }
                // A ripple is round and moving: nothing to line up.
                DrawCmd::Clear(_) | DrawCmd::FillCircle { .. } | DrawCmd::PopClip => {}
                // Antialiased lines: snapping would bend the strokes.
                DrawCmd::StrokePath { .. } | DrawCmd::FillPath { .. } => {}
                // A moving group: its contents are snapped already.
                DrawCmd::PushLayer { .. } | DrawCmd::PopLayer => {}
            }
        }
    }
}
