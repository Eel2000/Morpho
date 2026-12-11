//! Sheets, alerts and confirmation dialogs (docs/app-basics.md §4), drawn
//! in the platform's look ([`crate::env::look`]) on presented layers.

use std::cell::RefCell;
use std::rc::Rc;

use super::{
    text, vstack, zstack, AnyView, Button, Cx, Present, Role, SheetFrame, Text, View, ViewExt,
};
use crate::env::{look, safe_area, Look};
use crate::layer::{Appearance, Curve, LayerStyle, Timing};
use crate::layout::{Align, Alignment, Insets, Modifier};
use crate::runtime::State;
use crate::text::TextAlign;
use crate::tree::NodeId;
use crate::Color;

mod material {
    use crate::theme::colors;
    use crate::Color;
    pub const SCRIM: Color = Color::rgba(0, 0, 0, 82); // 32 %
    pub fn sheet() -> Color {
        // surface container low
        colors().surface_container_low
    }
    pub fn dialog() -> Color {
        // surface container high
        colors().surface_container_high
    }
    pub fn handle() -> Color {
        // on surface variant, 40 %
        colors().on_surface_variant.with_alpha(102)
    }
    pub fn on_surface() -> Color {
        colors().on_surface
    }
    pub fn on_surface_variant() -> Color {
        colors().on_surface_variant
    }
    pub fn primary() -> Color {
        colors().primary
    }
    pub fn error() -> Color {
        colors().error
    }
}

mod cupertino {
    use crate::theme::{colors, light_dark};
    use crate::Color;
    pub const SHEET_SCRIM: Color = Color::rgba(0, 0, 0, 64); // 25 %
    pub const ALERT_SCRIM: Color = Color::rgba(0, 0, 0, 102); // 40 %
    pub fn sheet() -> Color {
        colors().surface
    }
    pub fn group() -> Color {
        colors().grouped_background
    }
    pub fn grabber() -> Color {
        light_dark(Color::rgb(0xC7, 0xC7, 0xCC), Color::rgb(0x48, 0x48, 0x4A))
    }
    pub fn separator() -> Color {
        light_dark(Color::rgb(0xD1, 0xD1, 0xD6), Color::rgb(0x38, 0x38, 0x3A))
    }
    pub fn label() -> Color {
        colors().on_surface
    }
    pub fn secondary() -> Color {
        light_dark(Color::rgb(0x8A, 0x8A, 0x8E), Color::rgb(0x8D, 0x8D, 0x93))
    }
    pub fn blue() -> Color {
        colors().primary
    }
    pub fn red() -> Color {
        colors().error
    }
}

/// An empty box filled with `color`.
fn block(color: Color) -> impl View {
    zstack(Vec::<Text>::new()).background(color)
}

/// Sheets slide up from the bottom over a scrim; a tap outside or back
/// closes them.
fn sheet_style(look: Look) -> LayerStyle {
    let (scrim, enter, exit) = match look {
        Look::Material => (
            material::SCRIM,
            Timing::new(0.4, Curve::EMPHASIZED_DECELERATE),
            Timing::new(0.25, Curve::EMPHASIZED_ACCELERATE),
        ),
        Look::Cupertino => (
            cupertino::SHEET_SCRIM,
            Timing::new(0.35, Curve::IOS_EASE_OUT),
            Timing::new(0.3, Curve::IOS_EASE_OUT),
        ),
    };
    LayerStyle {
        alignment: Alignment::BOTTOM_CENTER,
        modal: true,
        scrim: Some(scrim),
        dismiss_on_scrim_tap: true,
        dismiss_on_back: true,
        ignores_safe_area: false,
        hidden: Appearance {
            offset_fraction: (0.0, 1.0),
            ..Appearance::SHOWN
        },
        enter,
        exit,
    }
}

/// The sheet around `content`: the surface with rounded top corners and
/// the drag handle. It sits inside the safe area (above the navigation bar
/// and the keyboard); a filler carries its colour down under the navigation
/// bar and squares off the bottom corners. The finger can drag it.
fn sheet_chrome<W: View>(content: W, look: Look) -> SheetFrame<W> {
    let (surface, radius, handle) = match look {
        Look::Material => (
            material::sheet(),
            28.0,
            block(material::handle())
                .size(32.0, 4.0)
                .corner_radius(2.0)
                .padding_insets(Insets::symmetric(0.0, 22.0)),
        ),
        Look::Cupertino => (
            cupertino::sheet(),
            10.0,
            block(cupertino::grabber())
                .size(36.0, 5.0)
                .corner_radius(2.5)
                .padding_insets(Insets::new(0.0, 5.0, 0.0, 8.0)),
        ),
    };
    let below = safe_area().bottom;
    let filler = block(surface)
        .fill_max_width()
        .height(radius + below)
        .offset(0.0, below)
        .align(Alignment::BOTTOM_CENTER);
    SheetFrame::new(content, handle.any(), filler.any(), surface, radius)
}

pub(super) fn sheet<V: View, W: View>(
    view: V,
    show: State<bool>,
    content: impl FnOnce() -> W,
) -> Present<V, SheetFrame<W>> {
    let look = look();
    let content = show.get().then(|| sheet_chrome(content(), look));
    Present::new(view, content, sheet_style(look), move || show.set(false))
}

pub(super) fn sheet_item<V: View, T: Clone + 'static, W: View>(
    view: V,
    item: State<Option<T>>,
    content: impl FnOnce(T) -> W,
) -> Present<V, SheetFrame<W>> {
    let look = look();
    let content = item.get().map(|item| sheet_chrome(content(item), look));
    Present::new(view, content, sheet_style(look), move || item.set(None))
}

/// A cover slides up over the whole window, with no scrim; back closes it.
fn cover_style(look: Look) -> LayerStyle {
    LayerStyle {
        alignment: Alignment::TOP_START,
        scrim: None,
        dismiss_on_scrim_tap: false,
        ..sheet_style(look)
    }
}

pub(super) fn full_screen_cover<V: View, W: View>(
    view: V,
    show: State<bool>,
    content: impl FnOnce() -> W,
) -> Present<V, impl View> {
    let look = look();
    let content = show.get().then(|| {
        // The surface reaches under the status and navigation bars; the
        // content stays inside the safe area.
        let insets = safe_area();
        let surface = match look {
            Look::Material => crate::theme::colors().surface,
            Look::Cupertino => cupertino::sheet(),
        };
        zstack((
            block(surface)
                .fill_max_width()
                .height(insets.top)
                .offset(0.0, -insets.top)
                .align(Alignment::TOP_CENTER),
            block(surface)
                .fill_max_width()
                .height(insets.bottom)
                .offset(0.0, insets.bottom)
                .align(Alignment::BOTTOM_CENTER),
            content().fill_max_size(),
        ))
        .fill_max_size()
        .background(surface)
    });
    Present::new(view, content, cover_style(look), move || show.set(false))
}

/// One button of a dialog.
#[derive(Clone)]
struct Action {
    label: String,
    role: Role,
    run: Rc<RefCell<Box<dyn FnMut()>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Alert,
    Confirmation,
}

/// The inside of an alert or a confirmation dialog. Built by
/// [`ViewExt::alert`] and [`ViewExt::confirmation_dialog`].
pub struct Dialog {
    kind: Kind,
    title: String,
    message: Option<String>,
    actions: Vec<Action>,
    look: Look,
    show: State<bool>,
}

impl std::fmt::Debug for Dialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dialog")
            .field("title", &self.title)
            .field("message", &self.message)
            .field("look", &self.look)
            .field("show", &self.show)
            .finish_non_exhaustive()
    }
}

impl<V> Present<V, Dialog> {
    /// Text under the title.
    pub fn message(mut self, message: impl Into<String>) -> Self {
        if let Some(dialog) = self.content_mut() {
            dialog.message = Some(message.into());
        }
        self
    }
}

pub(super) fn dialog<V: View>(
    view: V,
    show: State<bool>,
    title: String,
    actions: impl IntoIterator<Item = Button>,
    confirmation: bool,
) -> Present<V, Dialog> {
    let kind = if confirmation {
        Kind::Confirmation
    } else {
        Kind::Alert
    };
    let look = look();
    let mut actions: Vec<Action> = actions
        .into_iter()
        .map(|button| {
            let (label, role, run) = button.into_action();
            Action {
                label,
                role,
                run: Rc::new(RefCell::new(run)),
            }
        })
        .collect();
    // Cancel last (iOS stacks it at the bottom or sets it apart); Material
    // alerts draw it first instead, left of the confirming action.
    actions.sort_by_key(|a| a.role == Role::Cancel);
    let cancel = actions
        .iter()
        .find(|a| a.role == Role::Cancel)
        .map(|a| Rc::clone(&a.run));
    let style = match kind {
        Kind::Confirmation => sheet_style(look),
        Kind::Alert => alert_style(look, cancel.is_some()),
    };
    let content = show.get().then(|| Dialog {
        kind,
        title,
        message: None,
        actions,
        look,
        show,
    });
    Present::new(view, content, style, move || {
        show.set(false);
        if let Some(cancel) = &cancel {
            (cancel.borrow_mut())();
        }
    })
}

/// Alerts grow and fade in at the centre. The scrim does not close them;
/// back runs the `Cancel` button, if there is one.
fn alert_style(look: Look, cancellable: bool) -> LayerStyle {
    let (scrim, hidden, enter, exit) = match look {
        Look::Material => (
            material::SCRIM,
            Appearance {
                scale: 0.9,
                opacity: 0.0,
                ..Appearance::SHOWN
            },
            Timing::new(0.25, Curve::EMPHASIZED_DECELERATE),
            Timing::new(0.15, Curve::EMPHASIZED_ACCELERATE),
        ),
        Look::Cupertino => (
            cupertino::ALERT_SCRIM,
            Appearance {
                scale: 1.15,
                opacity: 0.0,
                ..Appearance::SHOWN
            },
            Timing::new(0.3, Curve::IOS_EASE_OUT),
            Timing::new(0.2, Curve::IOS_EASE_OUT),
        ),
    };
    LayerStyle {
        alignment: Alignment::CENTER,
        modal: true,
        scrim: Some(scrim),
        dismiss_on_scrim_tap: false,
        dismiss_on_back: cancellable,
        ignores_safe_area: false,
        hidden,
        enter,
        exit,
    }
}

impl Dialog {
    /// Runs an action after closing the dialog.
    fn tap(&self, action: &Action) -> impl FnMut() + 'static {
        let (show, run) = (self.show, Rc::clone(&action.run));
        move || {
            show.set(false);
            (run.borrow_mut())();
        }
    }

    fn body(&self) -> AnyView {
        match (self.kind, self.look) {
            (Kind::Alert, Look::Material) => self.material_alert(),
            (Kind::Alert, Look::Cupertino) => self.cupertino_alert(),
            (Kind::Confirmation, Look::Material) => self.material_actions(),
            (Kind::Confirmation, Look::Cupertino) => self.action_sheet(),
        }
    }

    fn material_alert(&self) -> AnyView {
        let mut column: Vec<AnyView> = vec![text(self.title.clone())
            .font_size(24.0)
            .color(material::on_surface())
            .fill_max_width()
            .any()];
        if let Some(message) = &self.message {
            column.push(
                text(message.clone())
                    .font_size(14.0)
                    .color(material::on_surface_variant())
                    .fill_max_width()
                    .padding_insets(Insets::new(0.0, 16.0, 0.0, 0.0))
                    .any(),
            );
        }
        // The dismissive action sits left of the confirming one.
        let mut ordered: Vec<&Action> = self.actions.iter().collect();
        ordered.sort_by_key(|a| a.role != Role::Cancel);
        let buttons: Vec<AnyView> = ordered
            .into_iter()
            .map(|a| {
                let color = match a.role {
                    Role::Destructive => material::error(),
                    _ => material::primary(),
                };
                text(a.label.clone())
                    .font_size(14.0)
                    .bold()
                    .color(color)
                    .padding_insets(Insets::symmetric(12.0, 10.0))
                    .corner_radius(20.0)
                    .clickable(self.tap(a))
                    .any()
            })
            .collect();
        column.push(
            super::hstack(buttons)
                .spacing(8.0)
                .padding_insets(Insets::new(0.0, 24.0, 0.0, 0.0))
                .align(Alignment::BOTTOM_END)
                .any(),
        );
        vstack(column)
            .alignment(Align::End)
            .padding(24.0)
            .background(material::dialog())
            .corner_radius(28.0)
            .modifier(Modifier::SizeIn {
                min_w: Some(280.0),
                max_w: Some(560.0),
                min_h: None,
                max_h: None,
            })
            .padding(48.0)
            .any()
    }

    /// One tappable row of an iOS alert or action sheet.
    fn cupertino_row(&self, action: &Action, size: f32, height: f32) -> AnyView {
        let color = match action.role {
            Role::Destructive => cupertino::red(),
            _ => cupertino::blue(),
        };
        let label = text(action.label.clone())
            .font_size(size)
            .color(color)
            .text_align(TextAlign::Center);
        let label = if action.role == Role::Cancel {
            label.bold()
        } else {
            label
        };
        zstack((label,))
            .alignment(Alignment::CENTER)
            .fill_max_width()
            .height(height)
            .clickable(self.tap(action))
            .any()
    }

    fn header(&self, title_size: f32, bold: bool, message_size: f32, color: Color) -> Vec<AnyView> {
        let title = text(self.title.clone())
            .font_size(title_size)
            .color(color)
            .text_align(TextAlign::Center);
        let title = if bold { title.bold() } else { title };
        let mut out = vec![title.fill_max_width().any()];
        if let Some(message) = &self.message {
            out.push(
                text(message.clone())
                    .font_size(message_size)
                    .color(color)
                    .text_align(TextAlign::Center)
                    .fill_max_width()
                    .padding_insets(Insets::new(0.0, 4.0, 0.0, 0.0))
                    .any(),
            );
        }
        out
    }

    fn cupertino_alert(&self) -> AnyView {
        let separator = || {
            block(cupertino::separator())
                .fill_max_width()
                .height(0.5)
                .any()
        };
        let mut column = vec![vstack(self.header(17.0, true, 13.0, cupertino::label()))
            .padding_insets(Insets::new(16.0, 19.0, 16.0, 19.0))
            .any()];
        if self.actions.len() == 2 {
            // Side by side, `Cancel` on the left.
            let mut pair: Vec<&Action> = self.actions.iter().collect();
            pair.sort_by_key(|a| a.role != Role::Cancel);
            column.push(separator());
            column.push(
                super::hstack((
                    self.cupertino_row(pair[0], 17.0, 44.0).weight(1.0),
                    block(cupertino::separator()).size(0.5, 44.0),
                    self.cupertino_row(pair[1], 17.0, 44.0).weight(1.0),
                ))
                .any(),
            );
        } else {
            for action in &self.actions {
                column.push(separator());
                column.push(self.cupertino_row(action, 17.0, 44.0));
            }
        }
        vstack(column)
            .width(270.0)
            .background(cupertino::group())
            .corner_radius(14.0)
            .any()
    }

    fn material_actions(&self) -> AnyView {
        let mut column = vec![text(self.title.clone())
            .font_size(14.0)
            .color(material::on_surface_variant())
            .fill_max_width()
            .padding_insets(Insets::new(24.0, 0.0, 24.0, 8.0))
            .any()];
        if let Some(message) = &self.message {
            column.push(
                text(message.clone())
                    .font_size(14.0)
                    .color(material::on_surface_variant())
                    .fill_max_width()
                    .padding_insets(Insets::new(24.0, 0.0, 24.0, 8.0))
                    .any(),
            );
        }
        for action in &self.actions {
            let color = match action.role {
                Role::Destructive => material::error(),
                _ => material::on_surface(),
            };
            column.push(
                text(action.label.clone())
                    .font_size(16.0)
                    .color(color)
                    .fill_max_width()
                    .padding_insets(Insets::symmetric(24.0, 16.0))
                    .clickable(self.tap(action))
                    .any(),
            );
        }
        sheet_chrome(
            vstack(column).padding_insets(Insets::new(0.0, 0.0, 0.0, 8.0)),
            Look::Material,
        )
        .any()
    }

    fn action_sheet(&self) -> AnyView {
        let separator = || {
            block(cupertino::separator())
                .fill_max_width()
                .height(0.5)
                .any()
        };
        let mut group = vec![
            vstack(self.header(13.0, true, 13.0, cupertino::secondary()))
                .padding_insets(Insets::symmetric(16.0, 14.0))
                .any(),
        ];
        let mut cancel = None;
        for action in &self.actions {
            if action.role == Role::Cancel {
                cancel = Some(action);
                continue;
            }
            group.push(separator());
            group.push(self.cupertino_row(action, 20.0, 57.0));
        }
        let mut column = vec![vstack(group)
            .background(cupertino::group())
            .corner_radius(14.0)
            .any()];
        if let Some(cancel) = cancel {
            column.push(
                self.cupertino_row(cancel, 20.0, 57.0)
                    .background(crate::theme::light_dark(
                        Color::WHITE,
                        Color::rgb(0x2C, 0x2C, 0x2E),
                    ))
                    .corner_radius(14.0)
                    .any(),
            );
        }
        vstack(column)
            .spacing(8.0)
            .fill_max_width()
            .padding(8.0)
            .any()
    }
}

impl View for Dialog {
    type State = <AnyView as View>::State;

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        self.body().build(cx)
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.body().rebuild(&prev.body(), state, cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        self.body().teardown(state, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        AnyView::node(state)
    }
}
