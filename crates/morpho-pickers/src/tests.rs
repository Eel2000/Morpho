//! Both pickers, driven through an `App`: what they draw and what a finger
//! does, in both looks.

use std::rc::Rc;

use morpho_core::edit::Command;
use morpho_core::env::{set_look, Locale};
use morpho_core::prelude::*;
use morpho_core::text::FixedWidthText;
use morpho_core::view::View;
use morpho_core::{DisplayList, DrawCmd, Rect};

use crate::{date_picker, time_picker, Date, DatePickerStyle, Time};

fn date(text: &str) -> Date {
    text.parse().expect(text)
}

fn time(text: &str) -> Time {
    text.parse().expect(text)
}

/// A phone with the picker near its top.
struct Phone {
    app: App,
    frame: DisplayList,
}

impl Phone {
    fn new(look: Look, view: impl View) -> Phone {
        Phone::sized(look, view, Size::new(400.0, 800.0))
    }

    fn sized(look: Look, view: impl View, size: Size) -> Phone {
        set_look(look);
        let mut app = App::new(vstack((view, text("Below"))), Rc::new(FixedWidthText));
        app.set_locale(Locale::default());
        app.set_reduce_motion(true);
        app.resize(size);
        let frame = app.frame();
        let mut phone = Phone { app, frame };
        phone.settle();
        phone
    }

    /// Enough frames for a layer to finish coming or going.
    fn settle(&mut self) {
        let since = std::time::Instant::now();
        loop {
            self.frame = self.app.frame();
            if !self.app.needs_frame() || since.elapsed().as_secs() > 5 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn all(&self, wanted: &str) -> Vec<(Rect, Color)> {
        self.frame
            .commands()
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCmd::Text { text, rect, style } if text == wanted => Some((*rect, style.color)),
                _ => None,
            })
            .collect()
    }

    fn shows(&self, text: &str) -> bool {
        !self.all(text).is_empty()
    }

    /// The last one drawn: the one on top.
    fn find(&self, wanted: &str) -> (Rect, Color) {
        *self.all(wanted).last().unwrap_or_else(|| {
            let texts: Vec<&str> = self
                .frame
                .commands()
                .iter()
                .filter_map(|cmd| match cmd {
                    DrawCmd::Text { text, .. } => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            panic!("{wanted:?} is not drawn, only {texts:?}")
        })
    }

    fn tap_at(&mut self, x: f32, y: f32) {
        self.app.pointer_down(x, y);
        self.app.pointer_up(x, y);
        self.settle();
    }

    fn tap(&mut self, wanted: &str) {
        let rect = self.find(wanted).0;
        self.tap_at(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    }

    /// Taps what a screen reader calls `label`.
    fn tap_label(&mut self, label: &str) {
        let nodes = self.app.accessibility_nodes();
        let node = nodes
            .iter()
            .find(|node| node.label == label)
            .unwrap_or_else(|| panic!("no {label:?} among {nodes:#?}"));
        let rect = node.rect;
        self.tap_at(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    }

    fn has_label(&self, label: &str) -> bool {
        self.app
            .accessibility_nodes()
            .iter()
            .any(|node| node.label == label)
    }

    /// Types into the focused field, over what it says.
    fn type_text(&mut self, text: &str) {
        let session = self.app.ime_session().expect("a field has the focus");
        self.app.ime_command(session, Command::SelectAll);
        for c in text.chars() {
            self.app.ime_command(
                session,
                Command::Commit {
                    text: c.into(),
                    cursor: 1,
                },
            );
            self.settle();
        }
    }
}

// --- Dates --------------------------------------------------------------------

#[test]
fn a_material_date_is_set_by_ok() {
    let day = State::new(date("2026-12-21"));
    let mut phone = Phone::new(Look::Material, date_picker("Birthday", day));
    assert!(phone.shows("Birthday") && phone.shows("Dec 21, 2026"));
    assert!(!phone.shows("OK"), "closed");

    phone.tap("Dec 21, 2026");
    assert!(phone.shows("Mon, Dec 21") && phone.shows("December 2026"));
    assert_eq!(phone.find("21").1, colors().on_primary, "the chosen day");
    phone.tap("24");
    assert!(phone.shows("Thu, Dec 24"), "the title follows");
    assert_eq!(day.get(), date("2026-12-21"), "but nothing is set yet");
    phone.tap("OK");
    assert_eq!(day.get(), date("2026-12-24"));
    assert!(phone.shows("Dec 24, 2026") && !phone.shows("OK"));
}

#[test]
fn cancel_back_and_a_tap_outside_set_nothing() {
    let day = State::new(date("2026-12-21"));
    let mut phone = Phone::new(Look::Material, date_picker("Birthday", day));
    for close in ["cancel", "back", "outside"] {
        phone.tap("Dec 21, 2026");
        phone.tap("24");
        match close {
            "cancel" => phone.tap("Cancel"),
            "back" => assert!(phone.app.back()),
            _ => phone.tap_at(200.0, 5.0),
        }
        phone.settle();
        assert!(!phone.shows("Cancel"), "closed by {close}");
        assert_eq!(day.get(), date("2026-12-21"), "{close}");
    }
    // It opens again on the value, not on what was left.
    phone.tap("Dec 21, 2026");
    assert!(phone.shows("Mon, Dec 21"));
}

#[test]
fn an_empty_date_waits_for_a_choice() {
    let day = State::new(None::<Date>);
    let limit = date("2020-06-15");
    let mut phone = Phone::new(Look::Material, date_picker("Birthday", day).range(..=limit));
    phone.tap("Birthday");
    assert!(phone.shows("June 2020"), "the last month it can be");
    phone.tap("OK");
    assert_eq!(day.get(), None, "OK does nothing yet");
    phone.tap("9");
    phone.tap("OK");
    assert_eq!(day.get(), Some(date("2020-06-09")));
}

#[test]
fn days_out_of_range_cannot_be_picked() {
    let day = State::new(date("2026-12-21"));
    let range = date("2026-12-10")..=date("2027-01-05");
    let mut phone = Phone::new(Look::Material, date_picker("Trip", day).range(range));
    phone.tap("Dec 21, 2026");
    phone.tap("9");
    assert!(phone.shows("Mon, Dec 21"), "the 9th is before the range");
    assert!(!phone.has_label("Previous month"));
    phone.tap_label("Next month");
    assert!(phone.shows("January 2027") && !phone.has_label("Next month"));
    phone.tap("6");
    assert!(phone.shows("Mon, Dec 21"), "the 6th is after it");
    phone.tap("5");
    phone.tap("OK");
    assert_eq!(day.get(), date("2027-01-05"));
}

#[test]
fn the_year_is_picked_from_a_list() {
    let day = State::new(date("2026-12-21"));
    let mut phone = Phone::new(Look::Material, date_picker("Birthday", day));
    phone.tap("Dec 21, 2026");
    phone.tap("December 2026");
    // The list opens on the year shown.
    assert_eq!(phone.find("2026").1, colors().on_primary);
    phone.tap("2024");
    assert!(phone.shows("December 2024"));
    phone.tap("25");
    phone.tap("OK");
    assert_eq!(day.get(), date("2024-12-25"));
}

#[test]
fn a_date_can_be_typed() {
    let day = State::new(date("2026-12-21"));
    let range = date("2000-01-01")..=date("2026-12-31");
    let mut phone = Phone::new(Look::Material, date_picker("Birthday", day).range(range));
    phone.tap("Dec 21, 2026");
    phone.tap_label("Type the date");
    phone.tap("12/21/2026");
    phone.type_text("0229");
    assert!(phone.shows("02/29"), "the slash comes by itself");
    phone.tap("OK");
    assert_eq!(day.get(), date("2026-12-21"), "not finished: OK is dead");
    phone.tap("02/29");
    phone.type_text("02292023");
    assert_eq!(phone.find("MM/DD/YYYY").1, colors().error, "no such day");
    phone.type_text("02291996");
    assert!(phone.shows("Jan 1, 2000 – Dec 31, 2026"), "out of range");
    phone.type_text("02292024");
    assert!(phone.shows("Thu, Feb 29"));
    // Back to the calendar, which shows what was typed.
    phone.tap_label("Show the calendar");
    assert!(phone.shows("February 2024"));
    phone.tap("OK");
    assert_eq!(day.get(), date("2024-02-29"));
}

#[test]
fn an_ios_date_is_set_at_once_from_a_popover() {
    let day = State::new(date("2026-12-21"));
    let mut phone = Phone::new(Look::Cupertino, date_picker("Birthday", day));
    let button = phone.find("Dec 21, 2026");
    assert_eq!(button.1, colors().on_surface);
    phone.tap("Dec 21, 2026");
    assert_eq!(phone.find("Dec 21, 2026").1, colors().primary, "open");
    let title = phone.find("December 2026").0;
    assert!(title.y > button.0.y + button.0.height, "below the button");
    assert!(phone.shows("SUN") && !phone.shows("OK"));

    phone.tap("24");
    assert_eq!(day.get(), date("2026-12-24"));
    assert!(phone.shows("December 2026"), "still open");
    // The months and years stand in for the wheels.
    phone.tap("December 2026");
    phone.tap("November");
    assert!(phone.shows("November 2026"));
    phone.tap("November 2026");
    phone.tap("5");
    assert_eq!(day.get(), date("2026-11-05"));
    phone.tap_at(200.0, 790.0);
    assert!(!phone.shows("November 2026"), "closed by a tap outside");
    set_look(Look::Material);
}

#[test]
fn a_calendar_in_the_page_sets_at_once() {
    let day = State::new(date("2026-12-21"));
    for look in [Look::Material, Look::Cupertino] {
        day.set(date("2026-12-21"));
        let picker = date_picker("Trip", day).date_picker_style(DatePickerStyle::Graphical);
        let mut phone = Phone::new(look, picker);
        assert!(phone.shows("Trip") && phone.shows("December 2026"));
        phone.tap_label("Next month");
        phone.tap("14");
        assert_eq!(day.get(), date("2027-01-14"), "{look:?}");
    }
    set_look(Look::Material);
}

#[test]
fn ios_months_out_of_range_cannot_be_picked() {
    let day = State::new(date("2026-11-20"));
    let picker = date_picker("Trip", day)
        .range(date("2026-10-05")..=date("2027-02-10"))
        .date_picker_style(DatePickerStyle::Graphical);
    let mut phone = Phone::new(Look::Cupertino, picker);
    phone.tap("November 2026");
    let grey = phone.find("September").1;
    assert_ne!(grey, colors().on_surface, "before the range");
    assert_eq!(phone.find("October").1, colors().on_surface);
    phone.tap("September");
    assert!(phone.shows("November 2026"), "dead");
    phone.tap("October");
    assert!(phone.shows("October 2026"));
    // Another year brings the month back into the range.
    phone.tap("2027");
    assert!(phone.shows("February 2027"));
    assert_eq!(day.get(), date("2026-11-20"), "looking sets nothing");
}

#[test]
fn the_calendar_follows_the_user_s_week_and_words() {
    let day = State::new(date("2026-12-21"));
    let mut phone = Phone::new(Look::Material, date_picker("Voyage", day));
    let column = |phone: &Phone, text: &str| phone.find(text).0.x;
    phone.tap("Dec 21, 2026");
    // The 20th is a Sunday, the 21st a Monday: weeks start on Sunday.
    assert!(column(&phone, "20") < column(&phone, "21"));
    phone.tap("Cancel");

    let mut french = Locale {
        first_weekday: 0,
        date_pattern: "d MMM y".into(),
        cancel: "Annuler".into(),
        ..Locale::default()
    };
    french.months[11] = "décembre".into();
    french.months_short[11] = "déc.".into();
    phone.app.set_locale(french);
    phone.settle();
    phone.tap("21 déc. 2026");
    assert!(phone.shows("décembre 2026") && phone.shows("Annuler"));
    assert!(column(&phone, "20") > column(&phone, "21"), "from Monday");
    phone.app.set_locale(Locale::default());
}

#[test]
fn the_dialog_fits_a_phone_on_its_side() {
    let day = State::new(date("2026-12-21"));
    let screen = Size::new(800.0, 360.0);
    let mut phone = Phone::sized(Look::Material, date_picker("Trip", day), screen);
    phone.tap("Dec 21, 2026");
    let ok = phone.find("OK").0;
    assert!(ok.y + ok.height < 360.0, "OK stays on the screen: {ok:?}");
}

// --- Times --------------------------------------------------------------------

/// The middle of the open dial: its numbers 6 and 12 are above each other.
fn dial_centre(phone: &Phone, top: &str, bottom: &str) -> (f32, f32) {
    let (a, b) = (phone.find(top).0, phone.find(bottom).0);
    (
        a.x + a.width / 2.0,
        (a.y + b.y + (a.height + b.height) / 2.0) / 2.0,
    )
}

#[test]
fn a_material_time_is_set_with_the_dial() {
    let at = State::new(time("09:30"));
    let mut phone = Phone::new(Look::Material, time_picker("Reminder", at));
    assert!(phone.shows("Reminder") && phone.shows("9:30 AM"));
    phone.tap("9:30 AM");
    assert!(phone.shows("09") && phone.shows("30") && phone.shows("AM"));

    // Hours first; letting go moves on to the minutes.
    phone.tap("4");
    assert!(phone.shows("04") && phone.shows("55"), "the minutes' dial");
    phone.tap("45");
    phone.tap("PM");
    assert_eq!(at.get(), time("09:30"), "nothing is set yet");
    phone.tap("OK");
    assert_eq!(at.get(), time("16:45"));
    assert!(phone.shows("4:45 PM"));
}

#[test]
fn a_drag_on_the_dial_reaches_every_minute() {
    let at = State::new(time("09:30"));
    let mut phone = Phone::new(Look::Material, time_picker("Reminder", at));
    phone.tap("9:30 AM");
    phone.tap("30");
    let (x, y) = dial_centre(&phone, "00", "30");
    let point = |minute: f32| {
        let angle = minute / 60.0 * std::f32::consts::TAU;
        (x + 100.0 * angle.sin(), y - 100.0 * angle.cos())
    };
    let (from, to) = (point(30.0), point(17.0));
    phone.app.pointer_down(from.0, from.1);
    phone.app.pointer_move(to.0, to.1);
    phone.settle();
    assert!(phone.shows("17"), "the time follows the finger");
    phone.app.pointer_up(to.0, to.1);
    // A tap between two numbers goes to the nearest one written there.
    phone.settle();
    let tapped = point(42.0);
    phone.tap("OK");
    assert_eq!(at.get(), time("09:17"));
    phone.tap("9:17 AM");
    phone.tap("17");
    phone.tap_at(tapped.0, tapped.1);
    phone.tap("OK");
    assert_eq!(at.get(), time("09:40"));
}

#[test]
fn a_24_hour_dial_has_two_rings() {
    let at = State::new(time("21:05"));
    let mut phone = Phone::new(Look::Material, time_picker("Alarm", at));
    phone.app.set_locale(Locale {
        time_pattern: "HH:mm".into(),
        ..Locale::default()
    });
    phone.settle();
    phone.tap("21:05");
    assert!(!phone.shows("PM"));
    phone.tap("18");
    phone.tap("OK");
    assert_eq!(at.get(), time("18:05"));
    phone.app.set_locale(Locale::default());
}

#[test]
fn a_time_can_be_typed() {
    let at = State::new(time("21:30"));
    let mut phone = Phone::new(Look::Material, time_picker("Alarm", at).minute_interval(5));
    phone.tap("9:30 PM");
    phone.tap_label("Type the time");
    phone.tap("09");
    phone.type_text("13");
    assert!(phone.shows("1–12"), "no hour 13 on a 12-hour clock");
    phone.tap("OK");
    assert_eq!(at.get(), time("21:30"), "OK is dead");
    phone.tap("13");
    phone.type_text("11");
    phone.tap("30");
    phone.type_text("42");
    phone.tap("OK");
    assert_eq!(at.get(), time("23:40"), "still PM, on the interval");
}

#[test]
fn ios_times_are_columns_in_a_popover() {
    let at = State::new(time("09:30"));
    let mut phone = Phone::new(
        Look::Cupertino,
        time_picker("Reminder", at).minute_interval(5),
    );
    phone.tap("9:30 AM");
    assert_eq!(phone.find("9").1, colors().primary, "the hour");
    assert_eq!(phone.find("30").1, colors().primary, "the minutes");
    phone.tap("PM");
    assert_eq!(at.get(), time("21:30"));
    phone.tap("10");
    // "10" is also a minute: the hours' column is drawn first.
    phone.tap("35");
    assert_eq!(at.get().minute(), 35);
    assert!(at.get().is_pm());
    set_look(Look::Material);
}

#[test]
fn an_empty_time_shows_what_to_fill() {
    let at = State::new(None::<Time>);
    let mut phone = Phone::new(Look::Cupertino, time_picker("Reminder", at));
    assert_ne!(phone.find("--:--").1, colors().on_surface, "grey");
    phone.tap("--:--");
    assert_eq!(at.get(), None, "opening it sets nothing");
    phone.tap(if Time::now().is_pm() { "AM" } else { "PM" });
    assert!(at.get().is_some());
    set_look(Look::Material);
}
