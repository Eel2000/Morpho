//! A month of days to tap, with the way to other months and years.

use std::ops::{Bound, RangeBounds};
use std::rc::Rc;

use morpho_core::env::Locale;
use morpho_core::prelude::*;
use morpho_core::view::AnyView;

use crate::columns::{column, column_where, columns, HEIGHT as COLUMNS_HEIGHT};
use crate::date::days_in_month;
use crate::parts::{block, faded, icon_button};
use crate::{format, Date};

/// Six weeks always, so the calendar keeps its height from month to month.
const WEEKS: usize = 6;

/// The calendar's height, in each look.
pub(crate) const MATERIAL_HEIGHT: f32 = 48.0 * (2 + WEEKS) as f32;

/// The days that can be chosen, ends included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bounds {
    pub(crate) min: Date,
    pub(crate) max: Date,
}

impl Default for Bounds {
    /// Compose's: 1900 to 2100.
    fn default() -> Self {
        let day = |year, month, day| Date::new(year, month, day).expect("a real day");
        Bounds {
            min: day(1900, 1, 1),
            max: day(2100, 12, 31),
        }
    }
}

impl Bounds {
    /// An open end keeps the default one, unless the other end is past it.
    pub(crate) fn from_range(range: impl RangeBounds<Date>) -> Self {
        let default = Bounds::default();
        let min = match range.start_bound() {
            Bound::Included(day) => Some(*day),
            Bound::Excluded(day) => Some(day.add_days(1)),
            Bound::Unbounded => None,
        };
        let max = match range.end_bound() {
            Bound::Included(day) => Some(*day),
            Bound::Excluded(day) => Some(day.add_days(-1)),
            Bound::Unbounded => None,
        };
        let min = min.unwrap_or(default.min.min(max.unwrap_or(default.min)));
        Bounds {
            min,
            // An empty range leaves its first day.
            max: max.unwrap_or(default.max.max(min)).max(min),
        }
    }

    pub(crate) fn contains(&self, day: Date) -> bool {
        self.min <= day && day <= self.max
    }

    pub(crate) fn clamp(&self, day: Date) -> Date {
        day.clamp(self.min, self.max)
    }

    /// Whether `month` (its first day) has a day in it.
    fn has_month(&self, month: Date) -> bool {
        self.min.first_of_month() <= month && month <= self.max
    }
}

/// A calendar's state: the month it shows and whether it shows the choice of
/// months and years instead.
#[derive(Clone, Copy)]
pub(crate) struct Shown {
    /// The month's first day.
    month: State<Date>,
    choosing: State<bool>,
}

impl Shown {
    /// Call it in a component body: it makes states.
    pub(crate) fn at(day: Date) -> Self {
        Shown {
            month: state(day.first_of_month()),
            choosing: state(false),
        }
    }

    pub(crate) fn show(self, day: Date) {
        self.month.set(day.first_of_month());
        self.choosing.set(false);
    }
}

/// The calendar in the current look; `pick` runs with the day tapped.
pub(crate) fn calendar(
    shown: Shown,
    picked: Option<Date>,
    bounds: Bounds,
    pick: impl Fn(Date) + 'static,
) -> AnyView {
    let look = look();
    let locale = locale();
    let month = shown.month.get();
    let choosing = shown.choosing.get();
    let header = header(shown, month, choosing, bounds, &locale, look);
    let body = match (choosing, look) {
        (false, _) => days(month, picked, bounds, Rc::new(pick), &locale, look),
        (true, Look::Material) => years(shown, month, bounds),
        (true, Look::Cupertino) => months_and_years(shown, month, bounds, &locale),
    };
    vstack((header, body)).fill_max_width().any()
}

/// The month's name, which opens the choice of years, and the arrows.
fn header(
    shown: Shown,
    month: Date,
    choosing: bool,
    bounds: Bounds,
    locale: &Locale,
    look: Look,
) -> AnyView {
    let c = colors();
    let title = format::date(&locale.month_pattern, month, locale);
    let toggle = move || shown.choosing.set(!choosing);
    let title = match look {
        Look::Material => hstack((
            text(title)
                .font_size(14.0)
                .font_weight(FontWeight::MEDIUM)
                .color(c.on_surface_variant),
            icon(if choosing {
                Icon::ExpandLess
            } else {
                Icon::ExpandMore
            })
            .icon_size(18.0)
            .color(c.on_surface_variant),
        ))
        .spacing(8.0)
        .alignment(Align::Center)
        .padding_insets(Insets::symmetric(12.0, 14.0))
        .corner_radius(24.0)
        .clickable(toggle)
        .any(),
        Look::Cupertino => hstack((
            text(title)
                .font_size(17.0)
                .font_weight(FontWeight::SEMIBOLD)
                .color(if choosing { c.primary } else { c.on_surface }),
            icon(if choosing {
                Icon::ExpandMore
            } else {
                Icon::ChevronRight
            })
            .icon_size(18.0)
            .color(c.primary),
        ))
        .spacing(2.0)
        .alignment(Align::Center)
        .padding_insets(Insets::symmetric(8.0, 11.0))
        .clickable(toggle)
        .any(),
    };
    let arrow = |icon: Icon, name: &str, months: i32| {
        let to = month.add_months(months);
        // At the ends of the calendar, a month later is the same month.
        let tap = (to != month && bounds.has_month(to))
            .then(|| Rc::new(move || shown.month.set(to)) as Rc<dyn Fn()>);
        let color = match look {
            Look::Material => c.on_surface_variant,
            Look::Cupertino => c.primary,
        };
        icon_button(icon, name, color, look, tap)
    };
    let arrows = (!choosing).then(|| {
        hstack((
            arrow(Icon::ChevronLeft, "Previous month", -1),
            arrow(Icon::ChevronRight, "Next month", 1),
        ))
    });
    hstack((title, spacer(), arrows))
        .alignment(Align::Center)
        .fill_max_width()
        .height(48.0)
        .any()
}

/// The weekdays' letters over the month's days.
fn days(
    month: Date,
    picked: Option<Date>,
    bounds: Bounds,
    pick: Rc<dyn Fn(Date)>,
    locale: &Locale,
    look: Look,
) -> AnyView {
    let c = colors();
    let today = Date::today();
    let mut rows: Vec<AnyView> = Vec::with_capacity(WEEKS + 1);
    let row = |cells: Vec<AnyView>, height: f32| {
        hstack(cells)
            .alignment(Align::Center)
            .fill_max_width()
            .height(height)
            .any()
    };
    let (names_height, week_height) = match look {
        Look::Material => (48.0, 48.0),
        Look::Cupertino => (24.0, 42.0),
    };
    let names = (0..7)
        .map(|column| {
            let day = usize::from((locale.first_weekday + column) % 7);
            let name = match look {
                Look::Material => text(locale.weekdays_narrow[day].clone())
                    .font_size(16.0)
                    .color(c.on_surface),
                Look::Cupertino => text(locale.weekdays_short[day].to_uppercase())
                    .font_size(13.0)
                    .font_weight(FontWeight::SEMIBOLD)
                    .color(faded(c.on_surface, look)),
            };
            cell(name.accessibility_hidden(true))
        })
        .collect();
    rows.push(row(names, names_height));
    // Empty cells before the first, in the user's week.
    let before = usize::from((month.weekday() + 7 - locale.first_weekday) % 7);
    let count = usize::from(days_in_month(month.year(), month.month()));
    for week in 0..WEEKS {
        let cells = (0..7)
            .map(|column| {
                let day = (week * 7 + column + 1)
                    .checked_sub(before)
                    .filter(|day| (1..=count).contains(day))
                    .and_then(|day| Date::new(month.year(), month.month(), day as u8));
                match day {
                    Some(day) => {
                        let tap = bounds.contains(day).then(|| {
                            let pick = pick.clone();
                            move || pick(day)
                        });
                        cell(day_view(
                            day,
                            picked == Some(day),
                            day == today,
                            tap,
                            locale,
                            look,
                        ))
                    }
                    None => cell(block()),
                }
            })
            .collect();
        rows.push(row(cells, week_height));
    }
    vstack(rows).fill_max_width().any()
}

/// A seventh of the width, `view` in its middle.
fn cell(view: impl View) -> AnyView {
    zstack(view)
        .alignment(Alignment::CENTER)
        .fill_max_height()
        .weight(1.0)
        .any()
}

/// A day, 40 across: filled when chosen, marked when it is today.
fn day_view(
    day: Date,
    picked: bool,
    today: bool,
    tap: Option<impl FnMut() + 'static>,
    locale: &Locale,
    look: Look,
) -> AnyView {
    let c = colors();
    let (color, fill) = match (look, picked, today) {
        (Look::Material, true, _) => (c.on_primary, c.primary),
        // iOS: today is solid when chosen, another day is tinted.
        (Look::Cupertino, true, true) => (c.on_primary, c.primary),
        (Look::Cupertino, true, false) => (c.primary, c.primary.with_alpha(38)),
        (_, false, true) => (c.primary, Color::TRANSPARENT),
        (_, false, false) => (c.on_surface, Color::TRANSPARENT),
    };
    let label = text(day.day().to_string())
        .font_size(match look {
            Look::Material => 16.0,
            Look::Cupertino => 20.0,
        })
        .font_weight(if picked && look == Look::Cupertino {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::REGULAR
        })
        .color(color);
    let Some(tap) = tap else {
        let color = faded(c.on_surface, look);
        return zstack(label.color(color))
            .alignment(Alignment::CENTER)
            .size(40.0, 40.0)
            .accessibility_hidden(true)
            .any();
    };
    let ring = today && !picked && look == Look::Material;
    zstack(label)
        .alignment(Alignment::CENTER)
        .size(40.0, 40.0)
        .background(fill)
        .border(if ring { 1.0 } else { 0.0 }, c.primary)
        .corner_radius(20.0)
        .clickable(tap)
        .accessibility_label(format::date(&locale.date_pattern, day, locale))
        .accessibility_selected(picked)
        .any()
}

const YEAR_ROW: f32 = 52.0;

/// Material: the years, three to a row, the shown one in the middle.
fn years(shown: Shown, month: Date, bounds: Bounds) -> AnyView {
    const HEIGHT: f32 = MATERIAL_HEIGHT - 48.0;
    component(move || {
        let c = colors();
        let (first, last) = (bounds.min.year(), bounds.max.year());
        let current = Date::today().year();
        let rows = (last - first) / 3 + 1;
        let at = (month.year() - first) / 3;
        let longest = (rows as f32 * YEAR_ROW - HEIGHT).max(0.0);
        let offset = state((at as f32 * YEAR_ROW - (HEIGHT - YEAR_ROW) / 2.0).clamp(0.0, longest));
        let year = move |year: i32| {
            if year > last {
                return cell(block());
            }
            let on = year == month.year();
            let color = match (on, year == current) {
                (true, _) => c.on_primary,
                (false, true) => c.primary,
                (false, false) => c.on_surface_variant,
            };
            let ring = !on && year == current;
            cell(
                zstack(text(year.to_string()).font_size(16.0).color(color))
                    .alignment(Alignment::CENTER)
                    .size(72.0, 36.0)
                    .background(if on { c.primary } else { Color::TRANSPARENT })
                    .border(if ring { 1.0 } else { 0.0 }, c.primary)
                    .corner_radius(18.0)
                    .clickable(move || {
                        let months = (year - month.year()) * 12;
                        shown.show(bounds.clamp(month.add_months(months)));
                    }),
            )
        };
        let rows: Vec<AnyView> = (0..rows)
            .map(|row| {
                let start = first + row * 3;
                hstack(((year)(start), (year)(start + 1), (year)(start + 2)))
                    .fill_max_width()
                    .height(YEAR_ROW)
                    .any()
            })
            .collect();
        scroll(vstack(rows).fill_max_width())
            .scroll_offset(offset)
            .fill_max_width()
            .height(HEIGHT)
    })
    .any()
}

/// iOS: a column of months and one of years.
fn months_and_years(shown: Shown, month: Date, bounds: Bounds, locale: &Locale) -> AnyView {
    let (first, last) = (bounds.min.year(), bounds.max.year());
    let to = move |months: i32| {
        let day = month.add_months(months);
        shown.month.set(bounds.clamp(day).first_of_month());
    };
    let height = 24.0 + 42.0 * WEEKS as f32;
    zstack(columns([
        column_where(
            locale.months.to_vec(),
            Some(usize::from(month.month()) - 1),
            1.6,
            move |index| {
                Date::new(month.year(), index as u8 + 1, 1).is_some_and(|m| bounds.has_month(m))
            },
            move |index| to(index as i32 + 1 - i32::from(month.month())),
        ),
        column(
            (first..=last).map(|year| year.to_string()).collect(),
            usize::try_from(month.year() - first).ok(),
            1.0,
            move |index| to((first + index as i32 - month.year()) * 12),
        ),
    ]))
    .padding_insets(Insets::symmetric(0.0, (height - COLUMNS_HEIGHT) / 2.0))
    .fill_max_width()
    .any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> Date {
        text.parse().unwrap()
    }

    #[test]
    fn ranges_of_every_kind() {
        let (a, b) = (date("2026-01-10"), date("2026-02-10"));
        let of = |bounds: Bounds| (bounds.min.to_string(), bounds.max.to_string());
        assert_eq!(
            of(Bounds::from_range(a..=b)),
            ("2026-01-10".into(), "2026-02-10".into())
        );
        assert_eq!(of(Bounds::from_range(a..b)).1, "2026-02-09");
        assert_eq!(of(Bounds::from_range(..=b)).0, "1900-01-01");
        assert_eq!(of(Bounds::from_range(a..)).1, "2100-12-31");
        assert_eq!(Bounds::from_range(..), Bounds::default());
        // Past the default years, and the wrong way round.
        assert_eq!(
            of(Bounds::from_range(..=date("1800-05-05"))).0,
            "1800-05-05"
        );
        assert_eq!(of(Bounds::from_range(date("2150-05-05")..)).1, "2150-05-05");
        assert_eq!(of(Bounds::from_range(b..=a)).1, "2026-02-10");
    }

    #[test]
    fn the_months_with_a_day_in_range() {
        let bounds = Bounds::from_range(date("2026-01-10")..=date("2026-02-10"));
        assert!(!bounds.has_month(date("2025-12-01")));
        assert!(bounds.has_month(date("2026-01-01")));
        assert!(bounds.has_month(date("2026-02-01")));
        assert!(!bounds.has_month(date("2026-03-01")));
    }
}
