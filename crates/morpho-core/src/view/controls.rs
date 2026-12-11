//! Selection and progress controls built from stacks and modifiers
//! (docs/controls.md §3, §4; docs/app-basics.md §11): `toggle`,
//! `radio_group`, `slider`, `progress` and `progress_value`, in the
//! Material or Cupertino look.
//!
//! Each reads its state in a component of its own, so a change updates the
//! control without running the screen's body again.

use std::cell::{Cell, RefCell};
use std::ops::RangeInclusive;
use std::rc::Rc;

use super::any::{AnyView, AnyViewState};
use super::{
    component, glyph_icon, hstack, layout, spacer, text, vstack, zstack, Cx, Glyph, View, ViewExt,
};
use crate::animation::{animate, Animation, MotionSpeed};
use crate::env::{look, Look};
use crate::layout::{Align, Constraints, Insets, Modifier};
use crate::runtime::{Derived, State};
use crate::tree::{Content, LayoutChildren, LayoutPolicy, NodeId};
use crate::view::{spinner_size, Spinner};
use crate::{Color, Size};

mod material {
    use crate::theme::colors;
    use crate::Color;
    pub fn primary() -> Color {
        colors().primary
    }
    pub fn on_surface() -> Color {
        colors().on_surface
    }
    pub fn on_surface_variant() -> Color {
        colors().on_surface_variant
    }
    pub fn outline() -> Color {
        colors().outline
    }
    pub fn surface_container_highest() -> Color {
        colors().surface_container_highest
    }
    pub fn secondary_container() -> Color {
        colors().secondary_container
    }
}

mod cupertino {
    use crate::theme::{colors, light_dark};
    use crate::Color;
    pub fn blue() -> Color {
        colors().primary
    }
    pub fn green() -> Color {
        light_dark(Color::rgb(0x34, 0xC7, 0x59), Color::rgb(0x30, 0xD1, 0x58))
    }
    pub fn switch_off() -> Color {
        light_dark(Color::rgb(0xE9, 0xE9, 0xEA), Color::rgb(0x39, 0x39, 0x3D))
    }
    pub fn gray() -> Color {
        light_dark(Color::rgb(0xC7, 0xC7, 0xCC), Color::rgb(0x48, 0x48, 0x4A))
    }
    pub fn track() -> Color {
        colors().secondary_container
    }
    pub fn separator() -> Color {
        colors().outline
    }
    pub fn label() -> Color {
        colors().on_surface
    }
    /// The thin edge that shows a white thumb on a light track.
    pub const THUMB_EDGE: Color = Color::rgba(0, 0, 0, 24);
}

/// A plain box: a size, filled and rounded. In a `zstack`, because a bare
/// spacer takes a stack's leftover space.
fn shape(width: f32, height: f32, fill: Color, radius: f32) -> impl View {
    zstack(
        spacer()
            .size(width, height)
            .background(fill)
            .corner_radius(radius),
    )
}

/// A box filled, outlined and rounded. The outline goes on the rounded
/// node itself: on the `zstack` around it, it would be drawn square.
fn edged_shape(
    width: f32,
    height: f32,
    fill: Color,
    radius: f32,
    stroke: f32,
    edge: Color,
) -> impl View {
    zstack(
        spacer()
            .size(width, height)
            .background(fill)
            .border(stroke, edge)
            .corner_radius(radius),
    )
}

/// The white iOS thumb of a switch or a slider: a disc with a hairline edge
/// over a soft shadow, which is what shows it on a white page.
fn cupertino_thumb(size: f32) -> impl View {
    zstack(
        spacer()
            .size(size, size)
            .background(Color::WHITE)
            .border(0.5, cupertino::THUMB_EDGE)
            .shadow(
                crate::view::Shadow::new(Color::rgba(0, 0, 0, 40))
                    .offset(0.0, 2.5)
                    .blur(4.0),
            )
            .corner_radius(size / 2.0),
    )
}

/// A box outlined and rounded.
fn ring(width: f32, height: f32, stroke: f32, color: Color, radius: f32) -> impl View {
    zstack(
        spacer()
            .size(width, height)
            .border(stroke, color)
            .corner_radius(radius),
    )
}

// --- toggle -------------------------------------------------------------

/// How a [`toggle`] draws its control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToggleStyle {
    /// A switch: Material 3's, or the iOS one.
    #[default]
    Switch,
    /// A checkbox: Material's square, or on iOS a circle with a checkmark
    /// (as in Reminders: iOS has no checkbox).
    Checkbox,
}

/// A labelled on / off control: see [`toggle`].
#[derive(Debug)]
pub struct Toggle {
    label: String,
    on: State<bool>,
    style: ToggleStyle,
}

/// A row with a label and a switch that sets `on`. Tapping anywhere on the
/// row flips it.
///
/// ```ignore
/// toggle("Dark mode", dark)
/// toggle("Accept terms", accepted).toggle_style(ToggleStyle::Checkbox)
/// ```
pub fn toggle(label: impl Into<String>, on: State<bool>) -> Toggle {
    Toggle {
        label: label.into(),
        on,
        style: ToggleStyle::Switch,
    }
}

impl Toggle {
    /// A switch or a checkbox.
    pub fn toggle_style(mut self, style: ToggleStyle) -> Self {
        self.style = style;
        self
    }

    fn inner(&self) -> AnyView {
        let (label, on, style) = (self.label.clone(), self.on, self.style);
        component(move || {
            let look = look();
            let value = on.get();
            // The thumb and mark move on a fast spatial spring (a little
            // bounce on Material 3 Expressive), the colours on an effects
            // spring.
            let goal = if value { 1.0 } else { 0.0 };
            let travel = animate(goal, Animation::spatial(MotionSpeed::Fast));
            let tint = animate(goal, Animation::effects(MotionSpeed::Fast)).clamp(0.0, 1.0);
            let control = match style {
                ToggleStyle::Switch => switch(travel, tint, look),
                ToggleStyle::Checkbox => checkbox(travel, tint, look),
            };
            let label_color = match look {
                Look::Material => material::on_surface(),
                Look::Cupertino => cupertino::label(),
            };
            hstack((text(label.clone()).color(label_color).weight(1.0), control))
                .spacing(16.0)
                .alignment(Align::Center)
                .padding_insets(Insets::symmetric(0.0, 8.0))
                .fill_max_width()
                .clickable(move || on.update(|v| *v = !*v))
                // Screen readers: "Dark mode, switch, on".
                .accessibility_role(match style {
                    ToggleStyle::Switch => crate::accessibility::AccessibilityRole::Switch,
                    ToggleStyle::Checkbox => crate::accessibility::AccessibilityRole::Checkbox,
                })
                .accessibility_checked(value)
        })
        .any()
    }
}

/// `from` blended towards `to` by `t` (0 to 1), channel by channel.
fn mix(from: Color, to: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let ch = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    Color::rgba(
        ch(from.r, to.r),
        ch(from.g, to.g),
        ch(from.b, to.b),
        ch(from.a, to.a),
    )
}

/// The switch alone, `travel` of the way from off (0) to on (1) for the
/// thumb, `tint` for the colours.
fn switch(travel: f32, tint: f32, look: Look) -> AnyView {
    match look {
        // Material 3: a 52 × 32 track; the thumb grows from 16 (off) to 24
        // (on) as it slides, and the outline fades as the track fills.
        Look::Material => {
            let track = mix(
                material::surface_container_highest(),
                material::primary(),
                tint,
            );
            let edge = material::outline();
            let edge = edge.with_alpha((f32::from(edge.a) * (1.0 - tint)).round() as u8);
            let thumb = mix(material::outline(), crate::theme::colors().on_primary, tint);
            let size = (16.0 + 8.0 * travel).max(0.0);
            let centre = 16.0 + 20.0 * travel;
            zstack((
                edged_shape(52.0, 32.0, track, 16.0, 2.0, edge),
                shape(size, size, thumb, size / 2.0).offset(centre - size / 2.0, 16.0 - size / 2.0),
            ))
            .any()
        }
        // iOS: a 51 × 31 track that turns green, and a 27 point thumb that
        // slides on a spring.
        Look::Cupertino => {
            let track = mix(cupertino::switch_off(), cupertino::green(), tint);
            zstack((
                shape(51.0, 31.0, track, 15.5),
                cupertino_thumb(27.0).offset(2.0 + 20.0 * travel, 2.0),
            ))
            .any()
        }
    }
}

/// The checkbox alone: the box fills with `tint` and the mark grows in
/// with `travel`.
fn checkbox(travel: f32, tint: f32, look: Look) -> AnyView {
    let mark = travel.max(0.0);
    match look {
        Look::Material => {
            let fill = material::primary();
            let fill = fill.with_alpha((f32::from(fill.a) * tint).round() as u8);
            let edge = mix(material::on_surface_variant(), material::primary(), tint);
            zstack((
                edged_shape(18.0, 18.0, fill, 2.0, 2.0, edge),
                (mark > 0.01).then(|| {
                    glyph_icon(Glyph::CHECK.color(crate::theme::colors().on_primary), 14.0)
                        .offset(2.0, 2.0)
                        .scale(mark)
                }),
            ))
            .any()
        }
        Look::Cupertino => {
            let fill = cupertino::blue();
            let fill = fill.with_alpha((f32::from(fill.a) * tint).round() as u8);
            let edge = mix(cupertino::gray(), cupertino::blue(), tint);
            zstack((
                edged_shape(22.0, 22.0, fill, 11.0, 1.5, edge),
                (mark > 0.01).then(|| {
                    glyph_icon(Glyph::CHECK.color(Color::WHITE), 14.0)
                        .offset(4.0, 4.0)
                        .scale(mark)
                }),
            ))
            .any()
        }
    }
}

impl View for Toggle {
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

// --- radio_group --------------------------------------------------------

/// One choice among several: see [`radio_group`].
#[derive(Debug)]
pub struct RadioGroup<T: 'static> {
    selection: State<T>,
    options: Rc<Vec<(String, T)>>,
}

/// A column of choices; tapping one sets `selection` to its value. Material
/// radio buttons on Android; on iOS a list with a checkmark on the chosen
/// row, the platform's convention.
///
/// ```ignore
/// radio_group(size, [("Small", Size::S), ("Medium", Size::M), ("Large", Size::L)])
/// ```
pub fn radio_group<T, L>(
    selection: State<T>,
    options: impl IntoIterator<Item = (L, T)>,
) -> RadioGroup<T>
where
    T: Clone + PartialEq + 'static,
    L: Into<String>,
{
    RadioGroup {
        selection,
        options: Rc::new(
            options
                .into_iter()
                .map(|(label, value)| (label.into(), value))
                .collect(),
        ),
    }
}

impl<T: Clone + PartialEq + 'static> RadioGroup<T> {
    fn inner(&self) -> AnyView {
        let (selection, options) = (self.selection, self.options.clone());
        component(move || {
            let look = look();
            let chosen = selection.get();
            let count = options.len();
            let rows: Vec<AnyView> = options
                .iter()
                .enumerate()
                .map(|(i, (label, value))| {
                    let picked = *value == chosen;
                    let value = value.clone();
                    let row = match look {
                        Look::Material => material_radio_row(label, picked),
                        Look::Cupertino => cupertino_radio_row(label, picked, i + 1 == count),
                    };
                    row.clickable(move || selection.set(value.clone()))
                        .accessibility_role(crate::accessibility::AccessibilityRole::RadioButton)
                        .accessibility_checked(picked)
                        .any()
                })
                .collect();
            vstack(rows).fill_max_width()
        })
        .any()
    }
}

fn material_radio_row(label: &str, picked: bool) -> AnyView {
    let ring_color = if picked {
        material::primary()
    } else {
        material::on_surface_variant()
    };
    let dot = picked.then(|| shape(10.0, 10.0, material::primary(), 5.0).offset(5.0, 5.0));
    hstack((
        zstack((ring(20.0, 20.0, 2.0, ring_color, 10.0), dot)),
        text(label.to_owned())
            .color(material::on_surface())
            .weight(1.0),
    ))
    .spacing(16.0)
    .alignment(Align::Center)
    .padding_insets(Insets::symmetric(0.0, 12.0))
    .fill_max_width()
    .any()
}

fn cupertino_radio_row(label: &str, picked: bool, last: bool) -> AnyView {
    let check = picked.then(|| glyph_icon(Glyph::CHECK.color(cupertino::blue()), 18.0));
    let row = hstack((
        text(label.to_owned()).color(cupertino::label()).weight(1.0),
        check,
    ))
    .spacing(12.0)
    .alignment(Align::Center)
    .padding_insets(Insets::symmetric(0.0, 11.0))
    .fill_max_width();
    // A hairline under each row but the last, as in an iOS list.
    let line = (!last).then(|| {
        zstack(
            spacer()
                .height(0.5)
                .fill_max_width()
                .background(cupertino::separator()),
        )
        .fill_max_width()
    });
    vstack((row, line)).fill_max_width().any()
}

impl<T: Clone + PartialEq + 'static> View for RadioGroup<T> {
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

// --- progress -----------------------------------------------------------

/// A spinning indicator for work of unknown length: see [`progress`].
#[derive(Debug)]
pub struct Progress;

/// A spinner: Material's circular indicator, or the iOS activity
/// indicator. It turns for as long as it is shown.
pub fn progress() -> Progress {
    Progress
}

/// What the app turns each frame: a spinner's node, and when it started.
/// Public only as [`Progress`]'s state; nothing outside the crate can name it.
#[doc(hidden)]
#[derive(Debug)]
pub struct SpinnerCtl {
    pub(crate) node: NodeId,
    pub(crate) look: Look,
    pub(crate) start: Cell<Option<f64>>,
}

impl View for Progress {
    type State = Rc<SpinnerCtl>;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let look = look();
        let size = spinner_size(look);
        let node = cx.tree.fixed(size, size);
        cx.tree.set_content(
            node,
            Some(Content::Spinner(Spinner {
                look,
                progress: 1.0,
                phase: Some(0.0),
                framed: false,
            })),
        );
        let ctl = Rc::new(SpinnerCtl {
            node,
            look,
            start: Cell::new(None),
        });
        cx.spinners.push(Rc::downgrade(&ctl));
        (node, ctl)
    }

    fn rebuild(&self, _prev: &Self, _state: &mut Self::State, _cx: &mut Cx) {}

    // Dropping the state ends the spinner: the app holds it weakly.
    fn teardown(&self, _state: Self::State, _cx: &mut Cx) {}

    fn node(state: &Self::State) -> NodeId {
        state.node
    }
}

/// A value from 0 to 1 for [`progress_value`]: a number, a state or
/// derived value, or a closure.
pub trait IntoFraction {
    /// A function returning the current fraction.
    fn read(self) -> Rc<dyn Fn() -> f32>;
}

impl IntoFraction for f32 {
    fn read(self) -> Rc<dyn Fn() -> f32> {
        Rc::new(move || self)
    }
}

impl IntoFraction for State<f32> {
    fn read(self) -> Rc<dyn Fn() -> f32> {
        Rc::new(move || self.get())
    }
}

impl IntoFraction for Derived<f32> {
    fn read(self) -> Rc<dyn Fn() -> f32> {
        Rc::new(move || self.get())
    }
}

impl<F: Fn() -> f32 + 'static> IntoFraction for F {
    fn read(self) -> Rc<dyn Fn() -> f32> {
        Rc::new(self)
    }
}

/// A bar filled to a fraction: see [`progress_value`].
pub struct ProgressValue {
    value: Rc<dyn Fn() -> f32>,
}

impl std::fmt::Debug for ProgressValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProgressValue").finish_non_exhaustive()
    }
}

/// A linear bar filled to `value`, from 0 to 1 (outside that is clamped).
/// It takes the width it is given.
///
/// ```ignore
/// progress_value(download)              // a State<f32>
/// progress_value(rx!(done.get() / total))
/// ```
pub fn progress_value(value: impl IntoFraction) -> ProgressValue {
    ProgressValue {
        value: value.read(),
    }
}

impl ProgressValue {
    fn inner(&self) -> AnyView {
        let value = self.value.clone();
        component(move || {
            let fraction = value().clamp(0.0, 1.0);
            let (track, fill) = match look() {
                Look::Material => (material::secondary_container(), material::primary()),
                Look::Cupertino => (cupertino::track(), cupertino::blue()),
            };
            zstack((
                spacer()
                    .height(4.0)
                    .fill_max_width()
                    .background(track)
                    .corner_radius(2.0),
                spacer()
                    .height(4.0)
                    .modifier(Modifier::FillMax {
                        width: Some(fraction),
                        height: None,
                    })
                    .background(fill)
                    .corner_radius(2.0),
            ))
            .fill_max_width()
            .accessibility_role(crate::accessibility::AccessibilityRole::ProgressBar)
            .accessibility_value(format!("{}%", (fraction * 100.0).round()))
        })
        .any()
    }
}

impl View for ProgressValue {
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

// --- slider -------------------------------------------------------------

/// A value picked by moving a thumb along a track: see [`slider`].
pub struct Slider {
    value: State<f32>,
    range: (f32, f32),
    step: f32,
    on_editing: Option<Editing>,
}

impl std::fmt::Debug for Slider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Slider")
            .field("value", &self.value)
            .field("range", &self.range)
            .field("step", &self.step)
            .finish_non_exhaustive()
    }
}

/// Told `true` when a finger starts moving a slider and `false` when it
/// lets go.
type Editing = Rc<RefCell<dyn FnMut(bool)>>;

/// A track with a thumb that sets `value`, between the ends of `range`.
///
/// In the Material look a tap on the track moves the thumb there and a drag
/// keeps it under the finger. In the Cupertino look, as with `UISlider`, a
/// tap does nothing and a drag moves the thumb by as much as the finger
/// moves. A drag that is more vertical than horizontal scrolls instead.
///
/// ```ignore
/// slider(volume, 0.0..=1.0)
/// slider(size, 8.0..=32.0).step(1.0).on_editing_changed(move |editing| {
///     if !editing {
///         save(size.get());
///     }
/// })
/// ```
pub fn slider(value: State<f32>, range: RangeInclusive<f32>) -> Slider {
    Slider {
        value,
        range: (*range.start(), *range.end()),
        step: 0.0,
        on_editing: None,
    }
}

impl Slider {
    /// Runs with `true` when a finger starts moving the thumb and `false`
    /// when it lets go (a tap runs both): to save a value once, not at
    /// every step of a drag.
    pub fn on_editing_changed(mut self, f: impl FnMut(bool) + 'static) -> Self {
        self.on_editing = Some(Rc::new(RefCell::new(f)));
        self
    }

    /// Values the thumb snaps to, every `step` from the range's start. 0 (the
    /// default) does not snap.
    pub fn step(mut self, step: f32) -> Self {
        self.step = step.max(0.0);
        self
    }

    fn inner(&self) -> AnyView {
        let (value, (lo, hi)) = (self.value, self.range);
        component(move || {
            let look = look();
            let fraction = fraction_of(value.get(), lo, hi);
            let (track, fill, height) = match look {
                Look::Material => (material::secondary_container(), material::primary(), 48.0),
                Look::Cupertino => (cupertino::track(), cupertino::blue(), 44.0),
            };
            let thumb = slider_thumb(look);
            let thumb_view = match look {
                Look::Material => shape(thumb, thumb, material::primary(), thumb / 2.0).any(),
                Look::Cupertino => cupertino_thumb(thumb).any(),
            };
            layout(
                (
                    spacer().background(track).corner_radius(2.0),
                    spacer().background(fill).corner_radius(2.0),
                    thumb_view,
                ),
                SliderLayout {
                    fraction,
                    thumb,
                    track: 4.0,
                    height,
                },
            )
            // Screen readers: "Volume, slider, 40 percent".
            .accessibility_role(crate::accessibility::AccessibilityRole::Slider)
            .accessibility_value(format!("{}%", (fraction * 100.0).round()))
        })
        .any()
    }
}

fn fraction_of(value: f32, lo: f32, hi: f32) -> f32 {
    if hi > lo {
        ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The thumb's width: the track is shorter than the slider by as much, so
/// the thumb stays inside at both ends.
pub(crate) fn slider_thumb(look: Look) -> f32 {
    match look {
        Look::Material => 20.0,
        Look::Cupertino => 28.0,
    }
}

/// The track, the filled part up to the thumb's centre, and the thumb,
/// across the whole width.
#[derive(Clone, PartialEq)]
struct SliderLayout {
    fraction: f32,
    thumb: f32,
    track: f32,
    height: f32,
}

impl LayoutPolicy for SliderLayout {
    fn layout(&self, children: &mut LayoutChildren<'_>, c: Constraints) -> Size {
        let width = if c.max_w.is_finite() {
            c.max_w
        } else {
            c.min_w.max(200.0)
        };
        let size = c.constrain(Size::new(width, self.height));
        let centre = self.thumb / 2.0 + self.fraction * (size.width - self.thumb).max(0.0);
        let y = (size.height - self.track) / 2.0;
        let track = self.track;
        children.measure(0, Constraints::new(size.width, size.width, track, track));
        children.place(0, 0.0, y);
        children.measure(1, Constraints::new(centre, centre, track, track));
        children.place(1, 0.0, y);
        let thumb = children.measure(2, Constraints::new(0.0, size.width, 0.0, size.height));
        children.place(
            2,
            centre - thumb.width / 2.0,
            (size.height - thumb.height) / 2.0,
        );
        size
    }
}

/// What the app needs to move a slider. Public only as [`Slider`]'s state.
#[doc(hidden)]
pub struct SliderCtl {
    pub(crate) node: Cell<NodeId>,
    pub(crate) value: Cell<State<f32>>,
    pub(crate) range: Cell<(f32, f32)>,
    pub(crate) step: Cell<f32>,
    pub(crate) on_editing: RefCell<Option<Editing>>,
}

impl std::fmt::Debug for SliderCtl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SliderCtl")
            .field("node", &self.node.get())
            .finish_non_exhaustive()
    }
}

impl SliderCtl {
    /// A finger started (`true`) or stopped moving the thumb.
    pub(crate) fn editing(&self, editing: bool) {
        let f = self.on_editing.borrow().clone();
        if let Some(f) = f {
            (f.borrow_mut())(editing);
        }
    }

    /// Where the thumb is, from 0 to 1.
    pub(crate) fn fraction(&self) -> f32 {
        let (lo, hi) = self.range.get();
        self.value
            .get()
            .try_get()
            .map_or(0.0, |v| fraction_of(v, lo, hi))
    }

    /// Puts the thumb at `fraction` of the track, snapped to the step.
    pub(crate) fn set_fraction(&self, fraction: f32) {
        let (lo, hi) = self.range.get();
        let mut value = lo + fraction.clamp(0.0, 1.0) * (hi - lo);
        let step = self.step.get();
        if step > 0.0 {
            value = (lo + ((value - lo) / step).round() * step).min(hi);
        }
        let state = self.value.get();
        if state.try_get() != Some(value) {
            state.set(value);
        }
    }
}

impl View for Slider {
    type State = (AnyView, AnyViewState, Rc<SliderCtl>);

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let inner = self.inner();
        let (node, state) = inner.build(cx);
        let ctl = Rc::new(SliderCtl {
            node: Cell::new(node),
            value: Cell::new(self.value),
            range: Cell::new(self.range),
            step: Cell::new(self.step),
            on_editing: RefCell::new(self.on_editing.clone()),
        });
        cx.sliders.push(Rc::downgrade(&ctl));
        (node, (inner, state, ctl))
    }

    fn rebuild(&self, _prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        let inner = self.inner();
        inner.rebuild(&state.0, &mut state.1, cx);
        state.0 = inner;
        let ctl = &state.2;
        ctl.node.set(AnyView::node(&state.1));
        ctl.value.set(self.value);
        ctl.range.set(self.range);
        ctl.step.set(self.step);
        *ctl.on_editing.borrow_mut() = self.on_editing.clone();
    }

    // Dropping the state ends the slider: the app holds it weakly.
    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        state.0.teardown(state.1, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        AnyView::node(&state.1)
    }
}
