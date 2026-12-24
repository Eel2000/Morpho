//! `time_picker`: a time of day, from a clock dial or columns.

use std::rc::Rc;

use morpho_core::prelude::*;
use morpho_core::view::AnyView;

use crate::columns::{column, columns};
use crate::dial::{dial, Hand, SIZE};
use crate::parts::{
    block, control, dialog, dialog_buttons, dialog_style, field, icon_button, pill, row, Selection,
};
use crate::Time;

/// Picks a time of day: see [`time_picker`].
#[derive(Debug)]
pub struct TimePicker {
    label: String,
    selection: Selection<Time>,
    interval: u8,
}

/// Picks a time of day into `selection`: a `State<Time>`, or a
/// `State<Option<Time>>` that is empty until the user picks one. `label`
/// says what it is for.
///
/// Material: a field that opens a clock dial, where the time can be typed
/// too. iOS: a button that opens columns of hours and minutes. Both follow
/// the user's 12- or 24-hour clock.
///
/// ```ignore
/// time_picker("Reminder", reminder).minute_interval(5)
/// ```
pub fn time_picker(label: impl Into<String>, selection: impl Into<Selection<Time>>) -> TimePicker {
    TimePicker {
        label: label.into(),
        selection: selection.into(),
        interval: 1,
    }
}

impl TimePicker {
    /// Minutes in steps of `minutes`, a divisor of 60 (5, 10, 15, 30); other
    /// numbers go down to the next one. A time typed on Material is rounded.
    pub fn minute_interval(mut self, minutes: u8) -> Self {
        self.interval = (1..=minutes.clamp(1, 30))
            .rev()
            .find(|step| 60 % step == 0)
            .unwrap_or(1);
        self
    }

    fn inner(&self) -> AnyView {
        let (label, selection, interval) = (self.label.clone(), self.selection, self.interval);
        match look() {
            Look::Material => material(label, selection, interval),
            Look::Cupertino => cupertino(label, selection, interval),
        }
    }
}

control!(TimePicker);

/// The nearest time on the interval; the last one of the hour, not the next
/// hour's first.
fn rounded(time: Time, interval: u8) -> Time {
    let steps = (f32::from(time.minute()) / f32::from(interval)).round() as u8;
    time.with_minute((steps * interval).min(60 - interval))
}

/// The time to open on: the value, or now.
fn opening(value: Option<Time>, interval: u8) -> Time {
    value.unwrap_or_else(|| rounded(Time::now(), interval))
}

// --- Cupertino ----------------------------------------------------------------

fn cupertino(label: String, selection: Selection<Time>, interval: u8) -> AnyView {
    component(move || {
        let open = state(false);
        let value = selection.get().map(Time::localized);
        let button = pill(value, "--:--".into(), open)
            .accessibility_label(label.clone())
            .popover(open, || {
                component(move || hours_and_minutes(selection, interval))
                    .padding(8.0)
                    .width(if locale().is_24_hour() { 180.0 } else { 240.0 })
            });
        row(&label, button)
    })
    .any()
}

fn hours_and_minutes(selection: Selection<Time>, interval: u8) -> AnyView {
    let locale = locale();
    let is_24_hour = locale.is_24_hour();
    let time = opening(selection.get(), interval);
    // The other parts are read as the finger taps: another column may have
    // changed them.
    let set = move |change: &dyn Fn(Time) -> Time| {
        selection.set(change(opening(selection.get(), interval)));
    };
    let hours = if is_24_hour {
        column(
            (0..24).map(|hour| format!("{hour:02}")).collect(),
            Some(usize::from(time.hour())),
            1.0,
            move |index| set(&|time| time.with_hour(index as u8)),
        )
    } else {
        column(
            (0..12)
                .map(|hour| if hour == 0 { 12 } else { hour }.to_string())
                .collect(),
            Some(usize::from(time.hour() % 12)),
            1.0,
            move |index| set(&|time| time.with_hour(index as u8).with_pm(time.is_pm())),
        )
    };
    let minutes = column(
        (0..60)
            .step_by(interval.into())
            .map(|minute| format!("{minute:02}"))
            .collect(),
        // A value between two steps marks none.
        time.minute()
            .is_multiple_of(interval)
            .then(|| usize::from(time.minute() / interval)),
        1.0,
        move |index| set(&|time| time.with_minute(index as u8 * interval)),
    );
    let mut all = vec![hours, minutes];
    if !is_24_hour {
        all.push(column(
            vec![locale.am.clone(), locale.pm.clone()],
            Some(usize::from(time.is_pm())),
            1.0,
            move |index| set(&|time| time.with_pm(index == 1)),
        ));
    }
    columns(all).any()
}

// --- Material -----------------------------------------------------------------

fn material(label: String, selection: Selection<Time>, interval: u8) -> AnyView {
    component(move || {
        let open = state(false);
        let content = open
            .get()
            .then(|| modal(label.clone(), selection, interval, open));
        field(&label, selection.get().map(Time::localized), Icon::Schedule)
            .clickable(move || open.set(true))
            .present(content, dialog_style(), move || open.set(false))
    })
    .any()
}

/// The states of the open dialog.
#[derive(Clone, Copy)]
struct Draft {
    time: State<Time>,
    hand: State<Hand>,
    typing: State<bool>,
    /// What the two fields say while typing.
    hour: State<String>,
    minute: State<String>,
}

impl Draft {
    /// The typed time, if both numbers make one.
    fn typed(self, is_24_hour: bool) -> (Option<u8>, Option<u8>) {
        let number = |text: State<String>| text.get().parse::<u8>().ok();
        let hours = if is_24_hour { 0..=23 } else { 1..=12 };
        (
            number(self.hour).filter(|hour| hours.contains(hour)),
            number(self.minute).filter(|minute| *minute < 60),
        )
    }
}

/// Material's time picker: the time, the dial or two fields, Cancel and OK.
fn modal(label: String, selection: Selection<Time>, interval: u8, open: State<bool>) -> AnyView {
    const HEADER: f32 = 52.0;
    const FOOTER: f32 = 56.0;
    const NUMBERS: f32 = 80.0;
    component(move || {
        let c = colors();
        let is_24_hour = locale().is_24_hour();
        let draft = Draft {
            time: state(opening(selection.get(), interval)),
            hand: state(Hand::Hour),
            typing: state(false),
            hour: state(String::new()),
            minute: state(String::new()),
        };
        let time = if draft.typing.get() {
            match draft.typed(is_24_hour) {
                (Some(hour), Some(minute)) => {
                    let pm = draft.time.get().is_pm();
                    let time = draft.time.get().with_hour(hour).with_minute(minute);
                    let time = if is_24_hour { time } else { time.with_pm(pm) };
                    Some(rounded(time, interval))
                }
                _ => None,
            }
        } else {
            Some(draft.time.get())
        };
        let switch = Rc::new(move || {
            if draft.typing.get() {
                if let Some(time) = time {
                    draft.time.set(time);
                }
                draft.hand.set(Hand::Hour);
            } else {
                let time = draft.time.get();
                let hour = if is_24_hour {
                    time.hour()
                } else {
                    time.hour12()
                };
                draft.hour.set(format!("{hour:02}"));
                draft.minute.set(format!("{:02}", time.minute()));
            }
            draft.typing.set(!draft.typing.get());
        }) as Rc<dyn Fn()>;

        let header = text(label.clone())
            .font_size(12.0)
            .font_weight(FontWeight::MEDIUM)
            .color(c.on_surface_variant)
            .line_limit(1)
            .fill_max_width()
            .padding_insets(Insets::new(24.0, 24.0, 24.0, 0.0))
            .height(HEADER)
            .any();
        let typing = draft.typing.get();
        let numbers = hstack((
            number_box(draft, Hand::Hour, is_24_hour),
            zstack(text(":").font_size(52.0).color(c.on_surface))
                .alignment(Alignment::CENTER)
                .size(24.0, NUMBERS),
            number_box(draft, Hand::Minute, is_24_hour),
            (!is_24_hour).then(|| am_pm(draft)),
        ));
        let (body, body_height) = if typing {
            (numbers.any(), NUMBERS + 32.0)
        } else {
            let clock = dial(draft.time, draft.hand, is_24_hour, interval)
                .padding_insets(Insets::new(0.0, 24.0, 0.0, 16.0));
            (
                vstack((numbers, clock)).alignment(Align::Center).any(),
                NUMBERS + 24.0 + SIZE + 16.0,
            )
        };
        let body = zstack(body)
            .alignment(Alignment::TOP_CENTER)
            .fill_max_width()
            .any();
        let (icon, name) = if typing {
            (Icon::Schedule, "Show the clock")
        } else {
            (Icon::Keyboard, "Type the time")
        };
        let ok = time.map(|time| {
            Rc::new(move || {
                selection.set(time);
                open.set(false);
            }) as Rc<dyn Fn()>
        });
        let footer = dialog_buttons(
            Some(icon_button(
                icon,
                name,
                c.on_surface_variant,
                Look::Material,
                Some(switch),
            )),
            move || open.set(false),
            ok,
        );
        dialog(header, body, footer, 328.0, HEADER + body_height + FOOTER)
    })
    .any()
}

/// The hour or the minute, 96 × 80: a button that turns the dial to it, or
/// a field while typing.
fn number_box(draft: Draft, hand: Hand, is_24_hour: bool) -> AnyView {
    let c = colors();
    if draft.typing.get() {
        let (hour, minute) = draft.typed(is_24_hour);
        let (state, valid, range) = match hand {
            Hand::Hour if is_24_hour => (draft.hour, hour.is_some(), "0–23"),
            Hand::Hour => (draft.hour, hour.is_some(), "1–12"),
            Hand::Minute => (draft.minute, minute.is_some(), "0–59"),
        };
        return text_field(state)
            .font_size(32.0)
            .error((!valid && !state.get().is_empty()).then(|| range.to_string()))
            .keyboard(Keyboard::Number)
            .submit_label(match hand {
                Hand::Hour => Submit::Next,
                Hand::Minute => Submit::Done,
            })
            .max_length(2)
            .filter(|text| text.chars().filter(char::is_ascii_digit).collect())
            .width(96.0)
            .any();
    }
    let time = draft.time.get();
    let on = draft.hand.get() == hand;
    let value = match hand {
        Hand::Hour if is_24_hour => time.hour(),
        Hand::Hour => time.hour12(),
        Hand::Minute => time.minute(),
    };
    let (fill, color) = if on {
        (c.primary_container, c.on_primary_container)
    } else {
        (c.surface_container_highest, c.on_surface)
    };
    zstack(text(format!("{value:02}")).font_size(52.0).color(color))
        .alignment(Alignment::CENTER)
        .size(96.0, 80.0)
        .background(fill)
        .corner_radius(8.0)
        .clickable(move || draft.hand.set(hand))
        .any()
}

/// AM over PM, 52 × 80.
fn am_pm(draft: Draft) -> AnyView {
    let c = colors();
    let locale = locale();
    let pm = draft.time.get().is_pm();
    let half = |title: &str, on: bool, to_pm: bool| {
        zstack(
            text(title.to_string())
                .font_size(14.0)
                .font_weight(FontWeight::MEDIUM)
                .color(if on {
                    c.on_tertiary_container
                } else {
                    c.on_surface_variant
                }),
        )
        .alignment(Alignment::CENTER)
        .size(52.0, 40.0)
        .background(if on {
            c.tertiary_container
        } else {
            Color::TRANSPARENT
        })
        .corner_radius(8.0)
        .clickable(move || draft.time.set(draft.time.get().with_pm(to_pm)))
    };
    // The outline goes over the chosen half's fill.
    let outline = block()
        .size(52.0, 80.0)
        .border(1.0, c.outline)
        .corner_radius(8.0);
    zstack((
        vstack((half(&locale.am, !pm, false), half(&locale.pm, pm, true))),
        outline,
    ))
    .padding_insets(Insets::new(12.0, 0.0, 0.0, 0.0))
    .any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals_divide_the_hour() {
        let of = |minutes| {
            let time = State::new(Time::default());
            time_picker("", time).minute_interval(minutes).interval
        };
        assert_eq!((of(5), of(15), of(30)), (5, 15, 30));
        assert_eq!((of(0), of(7), of(45)), (1, 6, 30));
    }

    #[test]
    fn rounding_stays_in_the_hour() {
        let time = |text: &str| text.parse::<Time>().unwrap();
        assert_eq!(rounded(time("09:58"), 15), time("09:45"));
        assert_eq!(rounded(time("09:38"), 15), time("09:45"));
        assert_eq!(rounded(time("23:59"), 5), time("23:55"));
        assert_eq!(rounded(time("09:07"), 1), time("09:07"));
    }
}
