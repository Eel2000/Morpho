//! `label`: an icon before a title, the building block of rows, menus and
//! buttons (docs/controls.md §2).

use super::any::{AnyView, AnyViewState};
use super::{component, hstack, text, tinted, Cx, Icon, View, ViewExt};
use crate::env::{look, Look};
use crate::layout::Align;
use crate::tree::NodeId;
use crate::Color;

/// An icon and a title side by side: see [`label`].
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub(crate) title: String,
    pub(crate) icon: Icon,
    color: Option<Color>,
}

/// `icon` before `title`, 8 apart and centred on each other: a 24 dp icon
/// with 16 dp text (Material), or a 22 pt icon with 17 pt text (iOS).
///
/// ```ignore
/// label("Settings", Glyph::SETTINGS)
/// label("Delete", Glyph::TRASH).color(Color::rgb(0xB3, 0x26, 0x1E))
/// ```
pub fn label(title: impl Into<String>, icon: impl Into<Icon>) -> Label {
    Label {
        title: title.into(),
        icon: icon.into(),
        color: None,
    }
}

impl Label {
    /// The colour of the title and the icon (default: the look's text
    /// colour).
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    fn inner(&self) -> AnyView {
        let this = self.clone();
        component(move || {
            let (default, icon_size, text_size) = match look() {
                Look::Material => (crate::theme::colors().on_surface, 24.0, 16.0),
                Look::Cupertino => (crate::theme::colors().on_surface, 22.0, 17.0),
            };
            let color = this.color.unwrap_or(default);
            hstack((
                tinted(&this.icon, color, icon_size),
                text(this.title.clone()).font_size(text_size).color(color),
            ))
            .spacing(8.0)
            .alignment(Align::Center)
        })
        .any()
    }
}

impl View for Label {
    type State = (AnyView, AnyViewState);

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let inner = self.inner();
        let (node, state) = inner.build(cx);
        (node, (inner, state))
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        if self == prev {
            return;
        }
        let inner = self.inner();
        inner.rebuild(&state.0, &mut state.1, cx);
        state.0 = inner;
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        state.0.teardown(state.1, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        AnyView::node(&state.1)
    }
}

#[cfg(test)]
#[path = "../app/label_tests.rs"]
mod tests;
