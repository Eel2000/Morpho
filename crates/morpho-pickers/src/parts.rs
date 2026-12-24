//! What both pickers share: the value they set, Material's field and dialog,
//! and the iOS button.

use std::rc::Rc;

use morpho_core::layer::{self, Curve, LayerStyle, Timing};
use morpho_core::prelude::*;
use morpho_core::theme::light_dark;
use morpho_core::view::{AnyView, Text};

use crate::{Date, Time};

/// The state a picker sets: a `State<Date>`, or a `State<Option<Date>>` that
/// starts empty (the same for [`Time`]). Both convert into it.
#[derive(Debug)]
pub struct Selection<T: 'static>(Source<T>);

#[derive(Debug)]
enum Source<T: 'static> {
    Value(State<T>),
    Optional(State<Option<T>>),
}

impl<T> Clone for Selection<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Selection<T> {}
impl<T> Clone for Source<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Source<T> {}

macro_rules! selection {
    ($($value:ty),+) => {$(
        impl From<State<$value>> for Selection<$value> {
            fn from(state: State<$value>) -> Self {
                Selection(Source::Value(state))
            }
        }
        impl From<State<Option<$value>>> for Selection<$value> {
            fn from(state: State<Option<$value>>) -> Self {
                Selection(Source::Optional(state))
            }
        }
    )+};
}
selection!(Date, Time);

impl<T: Copy + PartialEq> Selection<T> {
    pub(crate) fn get(self) -> Option<T> {
        match self.0 {
            Source::Value(state) => Some(state.get()),
            Source::Optional(state) => state.get(),
        }
    }

    pub(crate) fn set(self, value: T) {
        match self.0 {
            Source::Value(state) if state.try_get() != Some(value) => state.set(value),
            Source::Optional(state) if state.try_get() != Some(Some(value)) => {
                state.set(Some(value));
            }
            _ => {}
        }
    }
}

/// `View` for a control whose `inner()` builds what it shows.
macro_rules! control {
    ($name:ty) => {
        impl morpho_core::view::View for $name {
            type State = (morpho_core::view::AnyView, morpho_core::view::AnyViewState);

            fn build(
                &self,
                cx: &mut morpho_core::view::Cx,
            ) -> (morpho_core::tree::NodeId, Self::State) {
                let inner = self.inner();
                let (node, state) = inner.build(cx);
                (node, (inner, state))
            }

            fn rebuild(
                &self,
                _prev: &Self,
                state: &mut Self::State,
                cx: &mut morpho_core::view::Cx,
            ) {
                let inner = self.inner();
                inner.rebuild(&state.0, &mut state.1, cx);
                state.0 = inner;
            }

            fn teardown(&self, state: Self::State, cx: &mut morpho_core::view::Cx) {
                state.0.teardown(state.1, cx);
            }

            fn node(state: &Self::State) -> morpho_core::tree::NodeId {
                <morpho_core::view::AnyView as morpho_core::view::View>::node(&state.1)
            }
        }
    };
}
pub(crate) use control;

/// An empty box, to size and fill.
pub(crate) fn block() -> impl View {
    zstack(Vec::<Text>::new())
}

/// Something that cannot be chosen: Material's 38 %, a little less on iOS.
pub(crate) fn faded(color: Color, look: Look) -> Color {
    color.with_alpha(match look {
        Look::Material => 97,
        Look::Cupertino => 77,
    })
}

/// A round icon button, 48 dp (44 pt) across. Grey and dead when there is
/// nothing to do.
pub(crate) fn icon_button(
    icon_: Icon,
    name: &str,
    color: Color,
    look: Look,
    tap: Option<Rc<dyn Fn()>>,
) -> AnyView {
    let padding = match look {
        Look::Material => 12.0,
        Look::Cupertino => 10.0,
    };
    let view = |color| {
        icon(icon_)
            .color(color)
            .padding(padding)
            .corner_radius(24.0)
    };
    match tap {
        Some(tap) => view(color)
            .clickable(move || tap())
            .accessibility_label(name)
            .any(),
        None => view(faded(color, look)).any(),
    }
}

// --- Material -----------------------------------------------------------------

/// The closed picker: an outlined field, 56 dp tall like a text field, with
/// what it is for, its value and an icon.
pub(crate) fn field(label: &str, value: Option<String>, icon_: Icon) -> impl View {
    let c = colors();
    let lines = match value {
        Some(value) => vstack((
            (!label.is_empty()).then(|| {
                text(label.to_string())
                    .font_size(12.0)
                    .color(c.on_surface_variant)
            }),
            text(value)
                .font_size(16.0)
                .color(c.on_surface)
                .line_limit(1),
        )),
        None => vstack((
            Some(
                text(label.to_string())
                    .font_size(16.0)
                    .color(c.on_surface_variant),
            ),
            text("").font_size(1.0),
        )),
    };
    hstack((
        lines.weight(1.0),
        icon(icon_).color(c.on_surface_variant).icon_size(24.0),
    ))
    .spacing(12.0)
    .alignment(Align::Center)
    .padding_insets(Insets::new(16.0, 0.0, 12.0, 0.0))
    .height(56.0)
    .fill_max_width()
    .border(1.0, c.outline)
    .corner_radius(4.0)
}

/// Grows and fades in at the centre over a scrim; a tap outside or back
/// closes it without setting anything.
pub(crate) fn dialog_style() -> LayerStyle {
    LayerStyle {
        alignment: Alignment::CENTER,
        modal: true,
        scrim: Some(colors().scrim.with_alpha(82)), // 32 %
        dismiss_on_scrim_tap: true,
        dismiss_on_back: true,
        ignores_safe_area: false,
        hidden: layer::Appearance {
            scale: 0.9,
            opacity: 0.0,
            ..layer::Appearance::SHOWN
        },
        enter: Timing::new(0.25, Curve::EMPHASIZED_DECELERATE),
        exit: Timing::new(0.15, Curve::EMPHASIZED_ACCELERATE),
    }
}

/// The dialog round a picker: `header`, `body` in what is left of `height`
/// (it scrolls in a window too short for it, a phone on its side), `footer`.
pub(crate) fn dialog(
    header: AnyView,
    body: AnyView,
    footer: AnyView,
    width: f32,
    height: f32,
) -> impl View {
    zstack(
        vstack((
            header,
            scroll(body)
                .overscroll(Overscroll::WhenScrollable)
                .fill_max_width()
                .weight(1.0),
            footer,
        ))
        .width(width)
        .height(height)
        .background(colors().surface_container_high)
        .corner_radius(28.0),
    )
    .padding(16.0)
}

/// Cancel and OK at the dialog's end, after `leading`.
pub(crate) fn dialog_buttons(
    leading: Option<AnyView>,
    cancel: impl Fn() + 'static,
    ok: Option<Rc<dyn Fn()>>,
) -> AnyView {
    let locale = locale();
    let color = colors().primary;
    let word = |title: &str, color| {
        text(title.to_string())
            .font_size(14.0)
            .font_weight(FontWeight::MEDIUM)
            .color(color)
            .padding_insets(Insets::symmetric(12.0, 14.0))
            .corner_radius(24.0)
    };
    hstack((
        leading,
        spacer(),
        word(&locale.cancel, color).clickable(cancel),
        match ok {
            Some(ok) => word(&locale.ok, color).clickable(move || ok()).any(),
            None => word(&locale.ok, faded(colors().on_surface, Look::Material)).any(),
        },
    ))
    .alignment(Align::Center)
    .fill_max_width()
    .padding_insets(Insets::new(12.0, 0.0, 12.0, 8.0))
    .any()
}

// --- Cupertino ----------------------------------------------------------------

/// A line with what the picker is for and, at its end, `button`.
pub(crate) fn row(label: &str, button: impl View) -> impl View {
    hstack((
        text(label.to_string())
            .font_size(17.0)
            .color(colors().on_surface)
            .weight(1.0),
        button,
    ))
    .spacing(12.0)
    .alignment(Align::Center)
    .fill_max_width()
}

/// The grey button showing the value, blue while its popover is open; with
/// none, `hint` in grey.
pub(crate) fn pill(value: Option<String>, hint: String, open: State<bool>) -> impl View {
    let c = colors();
    let color = match (open.get(), &value) {
        (true, _) => c.primary,
        (false, Some(_)) => c.on_surface,
        (false, None) => faded(c.on_surface, Look::Cupertino),
    };
    let value = value.unwrap_or(hint);
    text(value.clone())
        .font_size(17.0)
        .color(color)
        .padding_insets(Insets::symmetric(12.0, 7.0))
        .background(light_dark(
            Color::rgb(0xEE, 0xEE, 0xEF),
            Color::rgb(0x2C, 0x2C, 0x2E),
        ))
        .corner_radius(8.0)
        .clickable(move || open.set(true))
        .accessibility_value(value)
}
