//! [`Date`]: a day in the calendar, without a time or a time zone.

use std::fmt;
use std::str::FromStr;

const DAY: i64 = 86_400;

/// A day of the Gregorian calendar, from year 1 to 9999.
///
/// ```
/// use morpho_pickers::Date;
///
/// let day = Date::new(2026, 12, 21).unwrap();
/// assert_eq!(day.to_string(), "2026-12-21");
/// assert_eq!(day.add_days(11).to_string(), "2027-01-01");
/// assert!(Date::new(2026, 2, 29).is_none());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i32,
    month: u8,
    day: u8,
}

impl Date {
    /// The first day a `Date` can hold.
    pub const MIN: Date = Date {
        year: 1,
        month: 1,
        day: 1,
    };
    /// The last day a `Date` can hold.
    pub const MAX: Date = Date {
        year: 9999,
        month: 12,
        day: 31,
    };

    /// The day `day` of `month` (1 to 12), or `None` if there is no such day.
    pub const fn new(year: i32, month: u8, day: u8) -> Option<Date> {
        if year < 1 || year > 9999 || month < 1 || month > 12 {
            return None;
        }
        if day < 1 || day > days_in_month(year, month) {
            return None;
        }
        Some(Date { year, month, day })
    }

    /// Today where the user is. In the desktop preview, today in UTC.
    pub fn today() -> Date {
        Date::from_days(local_seconds().div_euclid(DAY))
    }

    /// The year.
    pub const fn year(self) -> i32 {
        self.year
    }

    /// The month, 1 to 12.
    pub const fn month(self) -> u8 {
        self.month
    }

    /// The day of the month, from 1.
    pub const fn day(self) -> u8 {
        self.day
    }

    /// The day of the week: 0 is Monday, 6 Sunday.
    pub fn weekday(self) -> u8 {
        // 1 January 1970 was a Thursday.
        (self.to_days() + 3).rem_euclid(7) as u8
    }

    /// This day `days` later (earlier if negative), within [`Date::MIN`] and
    /// [`Date::MAX`].
    pub fn add_days(self, days: i64) -> Date {
        Date::from_days(self.to_days().saturating_add(days))
    }

    /// The same day `months` later (earlier if negative), or the month's last
    /// day if it is shorter: a month after 31 January is 28 or 29 February.
    pub fn add_months(self, months: i32) -> Date {
        let index = i64::from(self.year) * 12 + i64::from(self.month) - 1 + i64::from(months);
        let (year, month) = (index.div_euclid(12), index.rem_euclid(12) as u8 + 1);
        if year < 1 {
            return Date::MIN;
        }
        if year > 9999 {
            return Date::MAX;
        }
        Date {
            year: year as i32,
            month,
            day: self.day.min(days_in_month(year as i32, month)),
        }
    }

    /// The first day of its month.
    pub(crate) fn first_of_month(self) -> Date {
        Date { day: 1, ..self }
    }

    /// Days since 1 January 1970 (Howard Hinnant's `days_from_civil`).
    fn to_days(self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let year_of_era = y.rem_euclid(400);
        let month = (i64::from(self.month) + 9) % 12;
        let day_of_year = (153 * month + 2) / 5 + i64::from(self.day) - 1;
        era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year
            - 719_468
    }

    fn from_days(days: i64) -> Date {
        let days = days.clamp(Date::MIN.to_days(), Date::MAX.to_days()) + 719_468;
        let era = days.div_euclid(146_097);
        let doe = days.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u8;
        Date {
            year: (yoe + era * 400 + i64::from(month <= 2)) as i32,
            month,
            day: (doy - (153 * mp + 2) / 5 + 1) as u8,
        }
    }
}

/// How many days `month` (1 to 12) has.
pub(crate) const fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

/// Seconds since 1970 on the user's clock.
pub(crate) fn local_seconds() -> i64 {
    let utc = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    utc + i64::from(morpho_core::env::utc_offset())
}

/// ISO 8601: `2026-12-21`.
impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// The text is not a date or a time in ISO 8601.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError;

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a date (2026-12-21) or a time (09:30)")
    }
}

impl std::error::Error for ParseError {}

/// Reads ISO 8601: `2026-12-21`.
impl FromStr for Date {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Date, ParseError> {
        let mut parts = text.splitn(3, '-');
        let mut number = |width: usize| {
            parts
                .next()
                .filter(|p| p.len() == width && p.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|p| p.parse::<i32>().ok())
                .ok_or(ParseError)
        };
        let (year, month, day) = (number(4)?, number(2)?, number(2)?);
        Date::new(year, month as u8, day as u8).ok_or(ParseError)
    }
}

#[cfg(feature = "chrono")]
mod with_chrono {
    use super::{Date, ParseError};
    use chrono::{Datelike, NaiveDate};

    impl From<Date> for NaiveDate {
        fn from(date: Date) -> NaiveDate {
            NaiveDate::from_ymd_opt(date.year, date.month.into(), date.day.into())
                .expect("chrono holds every year from 1 to 9999")
        }
    }

    /// Fails for years outside 1 to 9999.
    impl TryFrom<NaiveDate> for Date {
        type Error = ParseError;

        fn try_from(date: NaiveDate) -> Result<Date, ParseError> {
            Date::new(date.year(), date.month() as u8, date.day() as u8).ok_or(ParseError)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> Date {
        text.parse().expect(text)
    }

    #[test]
    fn days_convert_both_ways() {
        assert_eq!(date("1970-01-01").to_days(), 0);
        assert_eq!(date("2000-03-01").to_days(), 11_017);
        // Every day of four centuries, in order.
        let (mut day, last) = (date("1800-01-01"), date("2200-01-01"));
        while day < last {
            let next = Date::from_days(day.to_days() + 1);
            assert!(next > day, "{day} then {next}");
            assert!(next.day == day.day + 1 || next.day == 1);
            assert_eq!(next.weekday(), (day.weekday() + 1) % 7);
            day = next;
        }
        assert_eq!(day, last);
    }

    #[test]
    fn weekdays_count_from_monday() {
        assert_eq!(date("2026-12-21").weekday(), 0);
        assert_eq!(date("2024-02-29").weekday(), 3);
        assert_eq!(date("1969-12-28").weekday(), 6, "before 1970");
    }

    #[test]
    fn only_days_that_exist() {
        assert!(Date::new(2024, 2, 29).is_some());
        assert!(
            Date::new(2100, 2, 29).is_none(),
            "a century is no leap year"
        );
        assert!(Date::new(2000, 2, 29).is_some(), "but 2000 was");
        assert!(Date::new(2026, 13, 1).is_none());
        assert!(Date::new(2026, 4, 31).is_none());
        assert!(Date::new(0, 1, 1).is_none());
    }

    #[test]
    fn adding_months_keeps_the_day_or_the_month_s_last() {
        assert_eq!(date("2026-01-31").add_months(1), date("2026-02-28"));
        assert_eq!(date("2026-12-21").add_months(1), date("2027-01-21"));
        assert_eq!(date("2026-01-15").add_months(-1), date("2025-12-15"));
        assert_eq!(Date::MAX.add_months(1), Date::MAX);
        assert_eq!(Date::MIN.add_days(-1), Date::MIN);
    }

    #[test]
    fn iso_text_is_read_strictly() {
        for wrong in [
            "",
            "2026-1-2",
            "2026-02-30",
            "21/12/2026",
            "2026-12-21T",
            "+026-12-21",
        ] {
            assert_eq!(wrong.parse::<Date>(), Err(ParseError), "{wrong}");
        }
    }

    #[cfg(feature = "chrono")]
    #[test]
    fn chrono_dates_convert_both_ways() {
        let day = date("2024-02-29");
        let chrono = chrono::NaiveDate::from(day);
        assert_eq!(chrono.to_string(), "2024-02-29");
        assert_eq!(Date::try_from(chrono), Ok(day));
        assert!(Date::try_from(chrono::NaiveDate::MAX).is_err());
    }
}
