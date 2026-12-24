//! `date_picker`: a day, from a calendar.

use std::ops::RangeBounds;
use std::rc::Rc;

use morpho_core::prelude::*;
use morpho_core::view::AnyView;

use crate::calendar::{calendar, Bounds, Shown, MATERIAL_HEIGHT};
use crate::format::{self, Digits};
use crate::parts::{
    block, control, dialog, dialog_buttons, dialog_style, field, icon_button, pill, row, Selection,
};
use crate::Date;

/// How a [`date_picker`] shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DatePickerStyle {
    /// The date, and a calendar when it is tapped: Material's modal date
    /// picker, or iOS's compact button with the calendar in a popover.
    #[default]
    Compact,
    /// The calendar itself, in the page. A tap on a day sets it at once.
    Graphical,
}

/// Picks a day: see [`date_picker`].
#[derive(Debug)]
pub struct DatePicker {
    label: String,
    selection: Selection<Date>,
    bounds: Bounds,
    style: DatePickerStyle,
}

/// Picks a day into `selection`: a `State<Date>`, or a `State<Option<Date>>`
/// that is empty until the user picks one. `label` says what it is for.
///
/// ```ignore
/// date_picker("Birthday", birthday).range(..=Date::today())
/// date_picker("Trip", trip).date_picker_style(DatePickerStyle::Graphical)
/// ```
pub fn date_picker(label: impl Into<String>, selection: impl Into<Selection<Date>>) -> DatePicker {
    DatePicker {
        label: label.into(),
        selection: selection.into(),
        bounds: Bounds::default(),
        style: DatePickerStyle::Compact,
    }
}

impl DatePicker {
    /// The days that can be picked: `min..=max`, `..=Date::today()`,
    /// `Date::today()..`. An open end stops at 1900 or 2100. A value that is
    /// already outside stays until the user picks another.
    pub fn range(mut self, range: impl RangeBounds<Date>) -> Self {
        self.bounds = Bounds::from_range(range);
        self
    }

    /// A field that opens the calendar, or the calendar itself.
    pub fn date_picker_style(mut self, style: DatePickerStyle) -> Self {
        self.style = style;
        self
    }

    fn inner(&self) -> AnyView {
        let (label, selection, bounds) = (self.label.clone(), self.selection, self.bounds);
        match (self.style, look()) {
            (DatePickerStyle::Graphical, _) => graphical(label, selection, bounds),
            (DatePickerStyle::Compact, Look::Material) => material(label, selection, bounds),
            (DatePickerStyle::Compact, Look::Cupertino) => cupertino(label, selection, bounds),
        }
    }
}

control!(DatePicker);

/// The month to open on: the value's, or today's if there is none.
fn opening(value: Option<Date>, bounds: Bounds) -> Date {
    bounds.clamp(value.unwrap_or_else(Date::today))
}

fn graphical(label: String, selection: Selection<Date>, bounds: Bounds) -> AnyView {
    component(move || {
        let value = selection.get();
        let shown = Shown::at(opening(value, bounds));
        let c = colors();
        let title = (!label.is_empty()).then(|| match look() {
            Look::Material => text(label.clone())
                .font_size(12.0)
                .color(c.on_surface_variant)
                .padding_insets(Insets::new(12.0, 0.0, 12.0, 4.0)),
            Look::Cupertino => text(label.clone())
                .font_size(17.0)
                .color(c.on_surface)
                .padding_insets(Insets::new(8.0, 0.0, 8.0, 4.0)),
        });
        vstack((
            title,
            calendar(shown, value, bounds, move |day| selection.set(day)),
        ))
        .fill_max_width()
    })
    .any()
}

fn cupertino(label: String, selection: Selection<Date>, bounds: Bounds) -> AnyView {
    component(move || {
        let open = state(false);
        // Without a value the button says what a date looks like.
        let hint = Digits::new(&locale()).hint();
        let button = pill(selection.get().map(Date::localized), hint, open)
            .accessibility_label(label.clone())
            .popover(open, || {
                component(move || {
                    let value = selection.get();
                    let shown = Shown::at(opening(value, bounds));
                    calendar(shown, value, bounds, move |day| selection.set(day))
                })
                .padding_insets(Insets::new(12.0, 6.0, 12.0, 10.0))
                .width(328.0)
            });
        row(&label, button)
    })
    .any()
}

fn material(label: String, selection: Selection<Date>, bounds: Bounds) -> AnyView {
    component(move || {
        let open = state(false);
        let content = open
            .get()
            .then(|| modal(label.clone(), selection, bounds, open));
        field(
            &label,
            selection.get().map(Date::localized),
            Icon::CalendarToday,
        )
        .clickable(move || open.set(true))
        .present(content, dialog_style(), move || open.set(false))
    })
    .any()
}

/// Material's modal date picker: the day chosen so far, the calendar or a
/// field to type it, Cancel and OK.
fn modal(label: String, selection: Selection<Date>, bounds: Bounds, open: State<bool>) -> AnyView {
    const HEADER: f32 = 112.0;
    const FOOTER: f32 = 56.0;
    const TYPING: f32 = 112.0;
    component(move || {
        let c = colors();
        let locale = locale();
        let digits = Rc::new(Digits::new(&locale));
        let draft = state(selection.get());
        let shown = Shown::at(opening(draft.get(), bounds));
        let typing = state(false);
        let typed = state(String::new());

        // While typing, what the field says is the draft.
        let day = if typing.get() {
            digits
                .parse(&typed.get())
                .filter(|day| bounds.contains(*day))
        } else {
            draft.get()
        };
        let headline = day.map_or_else(
            || "–".to_string(),
            |day| format::date(&locale.day_pattern, day, &locale),
        );
        let switch = {
            let digits = digits.clone();
            Rc::new(move || {
                if typing.get() {
                    if let Some(day) = day {
                        draft.set(Some(day));
                        shown.show(day);
                    }
                } else {
                    typed.set(
                        draft
                            .get()
                            .map_or_else(String::new, |day| digits.write(day)),
                    );
                }
                typing.set(!typing.get());
            }) as Rc<dyn Fn()>
        };
        let (switch_icon, switch_name) = if typing.get() {
            (Icon::CalendarToday, "Show the calendar")
        } else {
            (Icon::Edit, "Type the date")
        };
        let header = vstack((
            text(label.clone())
                .font_size(14.0)
                .color(c.on_surface_variant)
                .line_limit(1)
                .padding_insets(Insets::new(24.0, 16.0, 24.0, 0.0)),
            spacer(),
            hstack((
                text(headline)
                    .font_size(32.0)
                    .color(c.on_surface)
                    .line_limit(1)
                    .weight(1.0),
                icon_button(
                    switch_icon,
                    switch_name,
                    c.on_surface_variant,
                    Look::Material,
                    Some(switch),
                ),
            ))
            .alignment(Align::Center)
            .padding_insets(Insets::new(24.0, 0.0, 12.0, 8.0)),
            block()
                .fill_max_width()
                .height(1.0)
                .background(c.outline_variant),
        ))
        .fill_max_width()
        .height(HEADER)
        .any();

        let (body, body_height) = if typing.get() {
            (type_a_date(typed, &digits, bounds), TYPING)
        } else {
            let days = calendar(shown, draft.get(), bounds, move |day| draft.set(Some(day)))
                .padding_insets(Insets::symmetric(12.0, 4.0));
            (days.any(), MATERIAL_HEIGHT + 8.0)
        };
        let ok = day.map(|day| {
            Rc::new(move || {
                selection.set(day);
                open.set(false);
            }) as Rc<dyn Fn()>
        });
        let footer = dialog_buttons(None, move || open.set(false), ok);
        dialog(header, body, footer, 360.0, HEADER + body_height + FOOTER)
    })
    .any()
}

/// The date in digits, in the user's order. A finished one that is no date,
/// or out of range, says so.
fn type_a_date(typed: State<String>, digits: &Digits, bounds: Bounds) -> AnyView {
    let raw = typed.get();
    let grouped = digits.group(&raw);
    if grouped != raw {
        typed.set(grouped);
    }
    let hint = digits.hint();
    let error = digits
        .is_complete(&raw)
        .then(|| match digits.parse(&raw) {
            Some(day) if bounds.contains(day) => None,
            Some(_) => Some(format!(
                "{} – {}",
                bounds.min.localized(),
                bounds.max.localized()
            )),
            None => Some(hint.clone()),
        })
        .flatten();
    text_field(typed)
        .placeholder(hint.clone())
        .supporting_text(hint.clone())
        .error(error)
        .keyboard(Keyboard::Number)
        .submit_label(Submit::Done)
        .max_length(hint.chars().count())
        .filter(|text| text.chars().filter(char::is_ascii_digit).collect())
        .fill_max_width()
        .padding_insets(Insets::new(24.0, 16.0, 24.0, 8.0))
        .any()
}
