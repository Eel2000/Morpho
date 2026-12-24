//! [`Time`]: a time of day, in minutes.

use std::fmt;
use std::str::FromStr;

use crate::date::{local_seconds, ParseError};

/// A time of day, from 00:00 to 23:59.
///
/// ```
/// use morpho_pickers::Time;
///
/// let time = Time::new(9, 30).unwrap();
/// assert_eq!(time.to_string(), "09:30");
/// assert_eq!("21:05".parse(), Ok(Time::new(21, 5).unwrap()));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    hour: u8,
    minute: u8,
}

impl Time {
    /// `hour` from 0 to 23 and `minute` from 0 to 59, or `None`.
    pub const fn new(hour: u8, minute: u8) -> Option<Time> {
        if hour > 23 || minute > 59 {
            return None;
        }
        Some(Time { hour, minute })
    }

    /// The time where the user is. In the desktop preview, the time in UTC.
    pub fn now() -> Time {
        let minutes = local_seconds().rem_euclid(86_400) / 60;
        Time {
            hour: (minutes / 60) as u8,
            minute: (minutes % 60) as u8,
        }
    }

    /// The hour, 0 to 23.
    pub const fn hour(self) -> u8 {
        self.hour
    }

    /// The minute, 0 to 59.
    pub const fn minute(self) -> u8 {
        self.minute
    }

    /// From noon on.
    pub const fn is_pm(self) -> bool {
        self.hour >= 12
    }

    /// The hour on a 12-hour clock: 12, then 1 to 11.
    pub(crate) const fn hour12(self) -> u8 {
        match self.hour % 12 {
            0 => 12,
            hour => hour,
        }
    }

    /// `hour` wraps at 24.
    pub(crate) const fn with_hour(self, hour: u8) -> Time {
        Time {
            hour: hour % 24,
            ..self
        }
    }

    /// `minute` wraps at 60, the hour stays.
    pub(crate) const fn with_minute(self, minute: u8) -> Time {
        Time {
            minute: minute % 60,
            ..self
        }
    }

    /// The same time in the morning or the afternoon.
    pub(crate) const fn with_pm(self, pm: bool) -> Time {
        self.with_hour(self.hour % 12 + if pm { 12 } else { 0 })
    }
}

/// ISO 8601, 24 hours: `09:30`.
impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

/// Reads ISO 8601, 24 hours: `09:30`.
impl FromStr for Time {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Time, ParseError> {
        let number = |part: &str| {
            Some(part)
                .filter(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|p| p.parse::<u8>().ok())
                .ok_or(ParseError)
        };
        let (hour, minute) = text.split_once(':').ok_or(ParseError)?;
        Time::new(number(hour)?, number(minute)?).ok_or(ParseError)
    }
}

#[cfg(feature = "chrono")]
mod with_chrono {
    use super::Time;
    use chrono::{NaiveTime, Timelike};

    impl From<Time> for NaiveTime {
        fn from(time: Time) -> NaiveTime {
            NaiveTime::from_hms_opt(time.hour.into(), time.minute.into(), 0)
                .expect("a Time is a time of day")
        }
    }

    /// Drops the seconds.
    impl From<NaiveTime> for Time {
        fn from(time: NaiveTime) -> Time {
            Time {
                hour: time.hour() as u8,
                minute: time.minute() as u8,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(text: &str) -> Time {
        text.parse().expect(text)
    }

    #[test]
    fn a_12_hour_clock_has_no_zero() {
        assert_eq!((time("00:05").hour12(), time("00:05").is_pm()), (12, false));
        assert_eq!((time("12:05").hour12(), time("12:05").is_pm()), (12, true));
        assert_eq!((time("21:05").hour12(), time("21:05").is_pm()), (9, true));
        assert_eq!(time("00:05").with_pm(true), time("12:05"));
        assert_eq!(time("23:59").with_pm(false), time("11:59"));
    }

    #[test]
    fn only_times_of_a_day() {
        assert!(Time::new(24, 0).is_none() && Time::new(0, 60).is_none());
        for wrong in ["", "9:30", "24:00", "09:60", "09:30:00", "+9:30"] {
            assert_eq!(wrong.parse::<Time>(), Err(ParseError), "{wrong}");
        }
    }

    #[cfg(feature = "chrono")]
    #[test]
    fn chrono_times_convert_both_ways() {
        let chrono = chrono::NaiveTime::from(time("21:05"));
        assert_eq!(chrono.to_string(), "21:05:00");
        assert_eq!(Time::from(chrono), time("21:05"));
    }
}
