use crate::image::ImageData;
use crate::text::TextStyle;
use crate::{Color, Rect};

/// One drawing command, in logical pixels. Backends replay these in order,
/// scaled to device pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawCmd {
    Clear(Color),
    FillRect {
        rect: Rect,
        color: Color,
    },
    FillRoundRect {
        rect: Rect,
        radius: f32,
        color: Color,
    },
    /// A soft shadow of the rounded `rect`: grown by `spread`, moved by
    /// `offset`, blurred over `blur` (CSS `box-shadow`). Drawn before the
    /// shape it falls from.
    Shadow {
        rect: Rect,
        radius: f32,
        offset: (f32, f32),
        blur: f32,
        spread: f32,
        color: Color,
    },
    /// An outline whose stroke lies fully inside `rect`.
    StrokeRoundRect {
        rect: Rect,
        radius: f32,
        width: f32,
        color: Color,
    },
    /// Text laid out to `rect.width`, its top-left corner at `rect`'s origin.
    Text {
        text: String,
        rect: Rect,
        style: TextStyle,
    },
    /// An image scaled into `rect` (already fitted to its aspect ratio).
    Image {
        image: ImageData,
        rect: Rect,
    },
    /// Open polylines stroked `width` wide: line icons such as the
    /// navigation bar's back arrow. `round`: round caps and joins, else
    /// square ends and mitred corners.
    StrokePath {
        paths: Vec<Vec<(f32, f32)>>,
        width: f32,
        color: Color,
        round: bool,
    },
    /// SVG path data (an icon's outline), filled: its point (px, py) is
    /// drawn at (x + px × scale, y + py × scale).
    FillPath {
        svg: std::rc::Rc<str>,
        x: f32,
        y: f32,
        scale: f32,
        color: Color,
    },
    /// A filled circle centred on (`x`, `y`): the press ripple.
    FillCircle {
        x: f32,
        y: f32,
        radius: f32,
        color: Color,
    },
    /// Commands up to the matching [`DrawCmd::PopClip`] draw only inside
    /// `rect` with its corners rounded by `radius` (and inside any clip
    /// already pushed).
    PushClip {
        rect: Rect,
        radius: f32,
    },
    PopClip,
    /// Commands up to the matching [`DrawCmd::PopLayer`] are drawn as one
    /// group, scaled by `scale` (horizontally, vertically) and turned
    /// `rotation` degrees clockwise around `pivot`, moved by `offset`, then
    /// blended at `opacity` (0 to 1): a presented layer during its
    /// transition, a view with `.opacity/.scale/.rotation`, one coming in or
    /// going out, or a scroll's content stretched past its edge (Material's
    /// overscroll, scaled along one axis only).
    PushLayer {
        opacity: f32,
        scale: (f32, f32),
        rotation: f32,
        offset: (f32, f32),
        pivot: (f32, f32),
    },
    PopLayer,
    /// The text magnifier: a copy of what is already drawn inside `source`,
    /// scaled up to fill `dest`, clipped to `dest` with corners rounded by
    /// `radius`, over a soft shadow. Backends copy before drawing anything
    /// of it, so commands after it are not in the copy.
    Magnifier {
        source: Rect,
        dest: Rect,
        radius: f32,
    },
}

/// An immutable-by-convention list of drawing commands for one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayList {
    cmds: Vec<DrawCmd>,
}

impl DisplayList {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, cmd: DrawCmd) -> &mut Self {
        self.cmds.push(cmd);
        self
    }

    pub fn commands(&self) -> &[DrawCmd] {
        &self.cmds
    }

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
