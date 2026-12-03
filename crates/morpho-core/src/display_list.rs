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
    /// Commands up to the matching [`DrawCmd::PopClip`] draw only inside
    /// `rect` (and inside any clip already pushed).
    PushClip {
        rect: Rect,
    },
    PopClip,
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
}
