//! Dates and times written with the user's patterns
//! ([`morpho_core::env::Locale`]), and dates typed in digits.

use morpho_core::env::{locale, Locale};

use crate::{Date, Time};

/// A piece of a pattern: a letter and how many times it repeats, or text.
#[derive(Debug, PartialEq)]
enum Piece {
    Field(char, usize),
    Text(String),
}

fn pieces(pattern: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let text = |out: &mut Vec<Piece>, c: char| match out.last_mut() {
        Some(Piece::Text(t)) => t.push(c),
        _ => out.push(Piece::Text(c.into())),
    };
    let mut chars = pattern.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        match c {
            // Two quotes are an apostrophe, inside quotes or out.
            '\'' if chars.peek() == Some(&'\'') => {
                chars.next();
                text(&mut out, '\'');
            }
            '\'' => quoted = !quoted,
            c if !quoted && c.is_ascii_alphabetic() => {
                let mut count = 1;
                while chars.next_if_eq(&c).is_some() {
                    count += 1;
                }
                out.push(Piece::Field(c, count));
            }
            // Recent systems put narrow or no-break spaces in times.
            '\u{202f}' | '\u{a0}' => text(&mut out, ' '),
            // Marks that set the writing direction draw nothing.
            '\u{200e}' | '\u{200f}' => {}
            c => text(&mut out, c),
        }
    }
    out
}

fn write(pattern: &str, date: Date, time: Time, locale: &Locale) -> String {
    let padded = |value: i32, width: usize| format!("{value:0width$}");
    pieces(pattern)
        .into_iter()
        .map(|piece| match piece {
            Piece::Text(text) => text,
            Piece::Field('y' | 'u', 2) => padded(date.year() % 100, 2),
            Piece::Field('y' | 'u', n) => padded(date.year(), n),
            Piece::Field('M' | 'L', n) => {
                let index = usize::from(date.month()) - 1;
                match n {
                    1 | 2 => padded(date.month().into(), n),
                    3 => locale.months_short[index].clone(),
                    _ => locale.months[index].clone(),
                }
            }
            Piece::Field('d', n) => padded(date.day().into(), n),
            Piece::Field('E' | 'c' | 'e', _) => {
                locale.weekdays_short[usize::from(date.weekday())].clone()
            }
            Piece::Field('H', n) => padded(time.hour().into(), n),
            Piece::Field('k', n) => {
                padded(if time.hour() == 0 { 24 } else { time.hour() }.into(), n)
            }
            Piece::Field('h', n) => padded(time.hour12().into(), n),
            Piece::Field('K', n) => padded((time.hour() % 12).into(), n),
            Piece::Field('m', n) => padded(time.minute().into(), n),
            Piece::Field('a' | 'b' | 'B', _) => {
                if time.is_pm() { &locale.pm } else { &locale.am }.clone()
            }
            // Eras and the like: the calendar is always Gregorian.
            Piece::Field(..) => String::new(),
        })
        .collect::<String>()
        .trim()
        .to_string()
}

pub(crate) fn date(pattern: &str, date: Date, locale: &Locale) -> String {
    write(pattern, date, Time::default(), locale)
}

pub(crate) fn time(time: Time, locale: &Locale) -> String {
    write(&locale.time_pattern, Date::MIN, time, locale)
}

impl Date {
    /// The date as the user writes it: `Dec 21, 2026`, `21 déc. 2026`.
    /// In a component body, follows a change of the user's language.
    pub fn localized(self) -> String {
        let locale = locale();
        date(&locale.date_pattern, self, &locale)
    }
}

impl Time {
    /// The time as the user writes it, on their 12- or 24-hour clock:
    /// `9:30 PM`, `21:30`. In a component body, follows a change of it.
    pub fn localized(self) -> String {
        time(self, &locale())
    }
}

// --- Dates typed in digits --------------------------------------------------

/// A date typed as digits only: the user's order of day, month and year,
/// with the separators put in as they type (number keyboards have none).
#[derive(Debug)]
pub(crate) struct Digits {
    /// `y`, `M` or `d`, and the text before it.
    fields: Vec<(char, String)>,
}

impl Digits {
    pub(crate) fn new(locale: &Locale) -> Digits {
        let mut fields = Vec::new();
        let mut between = String::new();
        for piece in pieces(&locale.numeric_pattern) {
            match piece {
                Piece::Text(text) => between.push_str(&text),
                Piece::Field(c, _) => {
                    let c = match c {
                        'y' | 'u' => 'y',
                        'M' | 'L' => 'M',
                        'd' => 'd',
                        _ => continue,
                    };
                    fields.push((c, std::mem::take(&mut between)));
                }
            }
        }
        // Text before the first field would come before what is typed.
        if let Some(first) = fields.first_mut() {
            first.1.clear();
        }
        Digits { fields }
    }

    fn width(field: char) -> usize {
        if field == 'y' {
            4
        } else {
            2
        }
    }

    /// What to type: `MM/DD/YYYY`.
    pub(crate) fn hint(&self) -> String {
        self.fields
            .iter()
            .map(|(c, before)| {
                let letters = c.to_ascii_uppercase().to_string().repeat(Self::width(*c));
                format!("{before}{letters}")
            })
            .collect()
    }

    /// `typed` with the separators where they belong: `1221` is `12/21`. One
    /// comes with the digit after it, so deleting works.
    pub(crate) fn group(&self, typed: &str) -> String {
        let mut digits = typed.chars().filter(char::is_ascii_digit).peekable();
        let mut out = String::new();
        for (c, before) in &self.fields {
            if digits.peek().is_none() {
                break;
            }
            out.push_str(before);
            out.extend(digits.by_ref().take(Self::width(*c)));
        }
        out
    }

    /// All the digits are there, whether or not they make a date.
    pub(crate) fn is_complete(&self, typed: &str) -> bool {
        typed.chars().filter(char::is_ascii_digit).count() >= 8
    }

    pub(crate) fn parse(&self, typed: &str) -> Option<Date> {
        if !self.is_complete(typed) {
            return None;
        }
        let mut digits = typed.chars().filter(char::is_ascii_digit);
        let (mut year, mut month, mut day) = (0, 0, 0);
        for (c, _) in &self.fields {
            let part: String = digits.by_ref().take(Self::width(*c)).collect();
            let value: i32 = part.parse().ok()?;
            match c {
                'y' => year = value,
                'M' => month = value,
                _ => day = value,
            }
        }
        Date::new(year, month as u8, day as u8)
    }

    pub(crate) fn write(&self, date: Date) -> String {
        let digits: String = self
            .fields
            .iter()
            .map(|(c, _)| match c {
                'y' => format!("{:04}", date.year()),
                'M' => format!("{:02}", date.month()),
                _ => format!("{:02}", date.day()),
            })
            .collect();
        self.group(&digits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(pattern: &str) -> String {
        write(
            pattern,
            "2026-02-05".parse().unwrap(),
            "21:05".parse().unwrap(),
            &Locale::default(),
        )
    }

    #[test]
    fn patterns_from_several_languages() {
        assert_eq!(with("MMM d, y"), "Feb 5, 2026");
        assert_eq!(with("EEE, MMM d"), "Thu, Feb 5");
        assert_eq!(with("d 'de' MMMM 'de' y"), "5 de February de 2026");
        assert_eq!(with("y年M月d日"), "2026年2月5日");
        assert_eq!(with("dd.MM.yy"), "05.02.26");
        assert_eq!(with("d MMM y G"), "5 Feb 2026", "no era");
        assert_eq!(with("h 'o''clock'"), "9 o'clock");
    }

    #[test]
    fn times_on_both_clocks() {
        assert_eq!(with("h:mm\u{202f}a"), "9:05 PM");
        assert_eq!(with("HH:mm"), "21:05");
        assert_eq!(with("a h:mm"), "PM 9:05");
        let midnight =
            |pattern: &str| write(pattern, Date::MIN, Time::default(), &Locale::default());
        assert_eq!(midnight("h:mm a"), "12:00 AM");
        assert_eq!(midnight("H:mm"), "0:00");
        assert_eq!(midnight("kk:mm"), "24:00");
    }

    fn digits(pattern: &str) -> Digits {
        Digits::new(&Locale {
            numeric_pattern: pattern.into(),
            ..Locale::default()
        })
    }

    #[test]
    fn typed_digits_get_their_separators() {
        let us = digits("MM/dd/y");
        assert_eq!(us.hint(), "MM/DD/YYYY");
        for (typed, shown) in [
            ("", ""),
            ("12", "12"),
            ("122", "12/2"),
            // Deleting the last digit leaves "12/": the slash goes too.
            ("12/", "12"),
            ("12/21/2026", "12/21/2026"),
            ("122120269", "12/21/2026"),
        ] {
            assert_eq!(us.group(typed), shown, "{typed}");
        }
        assert_eq!(digits("y. MM. dd.").hint(), "YYYY. MM. DD");
    }

    #[test]
    fn typed_dates_follow_the_user_s_order() {
        let day: Date = "2026-12-21".parse().unwrap();
        for (pattern, text) in [
            ("MM/dd/y", "12/21/2026"),
            ("dd.MM.y", "21.12.2026"),
            ("y/MM/dd", "2026/12/21"),
        ] {
            let digits = digits(pattern);
            assert_eq!(digits.write(day), text);
            assert_eq!(digits.parse(text), Some(day), "{pattern}");
        }
        let us = digits("MM/dd/y");
        assert_eq!(us.parse("12/21/202"), None, "not finished");
        assert_eq!(us.parse("21/12/2026"), None, "no month 21");
        assert!(us.is_complete("21/12/2026"));
    }
}
