use crate::{Color, Rect};

/// One drawing command. Backends replay these in order.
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
