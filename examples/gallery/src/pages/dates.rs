use morpho_core::prelude::*;
use morpho_pickers::{date_picker, time_picker, Date, DatePickerStyle, Time};

use crate::components::{heading, screen};
use crate::routes::Page;
use crate::theme::muted;

/// Date and time pickers: one that starts empty, ranges, minutes in steps
/// and a calendar in the page.
#[component]
pub fn dates() -> impl View {
    let birthday = state(None::<Date>);
    let meeting = state(Date::today());
    let reminder = state(Time::new(9, 30).unwrap_or_default());
    let alarm = state(Time::now());
    let trip = state(Date::today().add_days(7));

    screen(
        Page::Dates,
        vstack((
            vstack((
                heading("Dates"),
                date_picker("Birthday", birthday).range(..=Date::today()),
                date_picker("Meeting", meeting),
                text(match birthday.get() {
                    Some(day) => format!("Born on {}, meeting on {}", day, meeting.get()),
                    None => format!("No birthday yet, meeting on {}", meeting.get()),
                })
                .font_size(13.0)
                .color(muted()),
            ))
            .spacing(12.0),
            vstack((
                heading("Times"),
                time_picker("Reminder, every 5 minutes", reminder).minute_interval(5),
                time_picker("Alarm", alarm),
                text(format!(
                    "Reminder at {}, alarm at {}",
                    reminder.get(),
                    alarm.get()
                ))
                .font_size(13.0)
                .color(muted()),
            ))
            .spacing(12.0),
            vstack((
                heading("In the page, from today"),
                date_picker("Trip", trip)
                    .range(Date::today()..)
                    .date_picker_style(DatePickerStyle::Graphical),
                text(format!("Leaving on {}", trip.get().localized()))
                    .font_size(13.0)
                    .color(muted()),
            ))
            .spacing(12.0),
        ))
        .spacing(24.0),
    )
}
