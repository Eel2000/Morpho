//! `picker`: one value out of a few, as a button that opens a menu of them
//! or as segments side by side (docs/controls.md §4, docs/app-basics.md §11).
//!
//! ```ignore
//! picker(sort, [("Newest", Sort::New), ("Popular", Sort::Top)])
//!     .picker_style(PickerStyle::Segmented)
//! picker(country, countries)
//! ```

use std::cell::RefCell;
use std::rc::Rc;

use super::any::{AnyView, AnyViewState};
use super::menu::{anchored, PopupRow};
use super::{component, glyph_icon, hstack, text, zstack, Cx, Glyph, Role, Text, View, ViewExt};
use crate::animation::{animate, Animation, MotionSpeed};
use crate::env::{look, Look};
use crate::layout::{Align, Alignment, Insets};
use crate::runtime::{state, State};
use crate::tree::NodeId;
use crate::Color;

mod material {
    use crate::theme::colors;
    use crate::Color;
    pub fn on_surface() -> Color {
        colors().on_surface
    }
    pub fn on_surface_variant() -> Color {
        colors().on_surface_variant
    }
    pub fn outline() -> Color {
        colors().outline
    }
    pub fn secondary_container() -> Color {
        colors().secondary_container
    }
    pub fn on_secondary_container() -> Color {
        colors().on_secondary_container
    }
}

mod cupertino {
    use crate::theme::{colors, light_dark};
    use crate::Color;
    pub fn blue() -> Color {
        colors().primary
    }
    pub fn label() -> Color {
        colors().on_surface
    }
    /// `tertiarySystemFill` on white.
    pub fn track() -> Color {
        light_dark(Color::rgb(0xEE, 0xEE, 0xEF), Color::rgb(0x1C, 0x1C, 0x1E))
    }
    pub fn divider() -> Color {
        light_dark(Color::rgb(0xC7, 0xC7, 0xCC), Color::rgb(0x48, 0x48, 0x4A))
    }
}

/// How a [`picker`] shows its options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PickerStyle {
    /// A button showing the value that opens a menu of the options:
    /// Material's exposed dropdown menu, the iOS pop-up button.
    #[default]
    Menu,
    /// The options side by side, the chosen one marked: Material's
    /// segmented button, the iOS segmented control. For two to five short
    /// options.
    Segmented,
}

/// One value out of a few: see [`picker`].
#[derive(Debug)]
pub struct Picker<T: 'static> {
    selection: State<T>,
    options: Rc<Vec<(String, T)>>,
    style: PickerStyle,
}

/// Picks `selection` out of `options` (titles and values). A value that is
/// not among the options shows as the first title in the menu style, and
/// marks no segment.
pub fn picker<T, L>(selection: State<T>, options: impl IntoIterator<Item = (L, T)>) -> Picker<T>
where
    T: Clone + PartialEq + 'static,
    L: Into<String>,
{
    Picker {
        selection,
        options: Rc::new(
            options
                .into_iter()
                .map(|(title, value)| (title.into(), value))
                .collect(),
        ),
        style: PickerStyle::Menu,
    }
}

impl<T: Clone + PartialEq + 'static> Picker<T> {
    /// A menu or segments.
    pub fn picker_style(mut self, style: PickerStyle) -> Self {
        self.style = style;
        self
    }

    fn inner(&self) -> AnyView {
        let (selection, options, style) = (self.selection, self.options.clone(), self.style);
        component(move || {
            let look = look();
            let chosen = selection.get();
            match style {
                PickerStyle::Menu => {
                    let open = state(false);
                    let title = options
                        .iter()
                        .find(|(_, v)| *v == chosen)
                        .or(options.first())
                        .map(|(t, _)| t.clone())
                        .unwrap_or_default();
                    let rows = options
                        .iter()
                        .map(|(title, value)| {
                            let checked = *value == chosen;
                            let value = value.clone();
                            let run: Box<dyn FnMut()> = Box::new(move || {
                                if selection.try_get().as_ref() != Some(&value) {
                                    selection.set(value.clone());
                                }
                            });
                            PopupRow {
                                title: title.clone(),
                                role: Role::Normal,
                                checked: Some(checked),
                                run: Rc::new(RefCell::new(run)),
                            }
                        })
                        .collect();
                    anchored(menu_button(title, look), open, rows, look)
                }
                PickerStyle::Segmented => segments(&options, &chosen, selection, look),
            }
        })
        .any()
    }
}

impl<T: Clone + PartialEq + 'static> View for Picker<T> {
    type State = (AnyView, AnyViewState);

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let inner = self.inner();
        let (node, state) = inner.build(cx);
        (node, (inner, state))
    }

    fn rebuild(&self, _prev: &Self, state: &mut Self::State, cx: &mut Cx) {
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

/// The closed menu picker. Material: an outlined field, 56 dp tall, with
/// the value and a down arrow. iOS: the value in blue with up and down
/// chevrons.
fn menu_button(title: String, look: Look) -> AnyView {
    match look {
        Look::Material => hstack((
            text(title)
                .font_size(16.0)
                .color(material::on_surface())
                .weight(1.0),
            glyph_icon(
                Glyph::CHEVRON_DOWN.color(material::on_surface_variant()),
                24.0,
            ),
        ))
        .spacing(12.0)
        .alignment(Align::Center)
        .padding_insets(Insets::new(16.0, 0.0, 12.0, 0.0))
        .height(56.0)
        .fill_max_width()
        .border(1.0, material::outline())
        .corner_radius(4.0)
        .any(),
        Look::Cupertino => hstack((
            text(title).font_size(17.0).color(cupertino::blue()),
            glyph_icon(Glyph::CHEVRON_UP_DOWN.color(cupertino::blue()), 14.0),
        ))
        .spacing(4.0)
        .alignment(Align::Center)
        .padding_insets(Insets::symmetric(0.0, 11.0))
        .any(),
    }
}

/// Segments of equal width across the picker's width.
fn segments<T: Clone + PartialEq + 'static>(
    options: &[(String, T)],
    chosen: &T,
    selection: State<T>,
    look: Look,
) -> AnyView {
    let count = options.len();
    let picked = options.iter().position(|(_, v)| v == chosen);
    // iOS: the white pill slides to the chosen segment on a spring.
    let slot = animate(
        picked.unwrap_or(0) as f32,
        Animation::spatial(MotionSpeed::Default),
    )
    .clamp(0.0, count.saturating_sub(1) as f32);
    let views: Vec<AnyView> = options
        .iter()
        .enumerate()
        .map(|(i, (title, value))| {
            let on = picked == Some(i);
            let value = value.clone();
            let tap = move || {
                if selection.try_get().as_ref() != Some(&value) {
                    selection.set(value.clone());
                }
            };
            let segment = match look {
                Look::Material => material_segment(title, on, i, count),
                Look::Cupertino => {
                    // A divider between two segments neither of which is
                    // chosen.
                    let divider = i > 0 && !on && picked != Some(i - 1);
                    cupertino_segment(title, on, divider)
                }
            };
            segment.weight(1.0).clickable(tap).any()
        })
        .collect();
    match look {
        Look::Material => hstack(views)
            .height(40.0)
            .fill_max_width()
            .border(1.0, material::outline())
            .corner_radius(20.0)
            .any(),
        Look::Cupertino => zstack((
            picked.map(|_| sliding_pill(slot, count)),
            hstack(views).fill_max_size(),
        ))
        .padding(2.0)
        .height(32.0)
        .fill_max_width()
        .background(cupertino::track())
        .corner_radius(9.0)
        .any(),
    }
}

/// Material 3: the chosen segment filled, a check before its title, an
/// outline between segments.
fn material_segment(title: &str, on: bool, i: usize, count: usize) -> AnyView {
    let (fill, color) = if on {
        (
            Some(material::secondary_container()),
            material::on_secondary_container(),
        )
    } else {
        (None, material::on_surface())
    };
    let check = on.then(|| glyph_icon(Glyph::CHECK.color(color), 18.0));
    let content = hstack((check, text(title.to_string()).font_size(14.0).color(color)))
        .spacing(8.0)
        .alignment(Align::Center);
    let cell = zstack(content).alignment(Alignment::CENTER).fill_max_size();
    let cell = match fill {
        // Rounded at the ends only: the outer segments meet the outline.
        Some(fill) if i == 0 || i + 1 == count => cell.background(fill).corner_radius(20.0).any(),
        Some(fill) => cell.background(fill).any(),
        None => cell.any(),
    };
    let divider = (i > 0).then(|| {
        zstack(Vec::<Text>::new())
            .background(material::outline())
            .width(1.0)
            .fill_max_height()
    });
    hstack((divider, cell.weight(1.0))).fill_max_size().any()
}

/// iOS: the white raised pill under the chosen segment, `slot` segments
/// from the start (between two while it slides): empty space weighted
/// before and after it.
fn sliding_pill(slot: f32, count: usize) -> AnyView {
    let gap = |weight: f32| zstack(Vec::<Text>::new()).weight(weight.max(0.0));
    hstack((
        gap(slot),
        zstack(Vec::<Text>::new())
            .background(crate::theme::light_dark(
                Color::WHITE,
                Color::rgb(0x63, 0x63, 0x66),
            ))
            .border(0.5, Color::rgba(0, 0, 0, 10))
            .corner_radius(7.0)
            .shadow(
                crate::view::Shadow::new(Color::rgba(0, 0, 0, 20))
                    .offset(0.0, 3.0)
                    .blur(8.0),
            )
            .fill_max_height()
            .weight(1.0),
        gap(count as f32 - 1.0 - slot),
    ))
    .fill_max_size()
    .any()
}

/// iOS: a segment's title (and the divider before it); the chosen one's
/// pill is drawn under all of them by [`sliding_pill`].
fn cupertino_segment(title: &str, on: bool, divider: bool) -> AnyView {
    let label = text(title.to_string())
        .font_size(13.0)
        .color(cupertino::label());
    let label = if on { label.bold() } else { label };
    let cell = zstack(label)
        .alignment(Alignment::CENTER)
        .fill_max_size()
        .any();
    let divider = divider.then(|| {
        zstack(Vec::<Text>::new())
            .background(cupertino::divider())
            .size(1.0, 16.0)
    });
    hstack((divider, cell.weight(1.0)))
        .alignment(Align::Center)
        .fill_max_size()
        .any()
}
