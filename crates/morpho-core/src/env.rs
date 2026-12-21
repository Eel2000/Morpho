//! Environment values: facts about the window that hosts report and
//! components read (docs/hosts.md §5). Reading one in a component body makes
//! it run again when the value changes.

use std::cell::Cell;
use std::rc::Rc;

use crate::layout::Insets;
use crate::runtime::State;

// The initialiser is const; the lint misfires on some targets.
#[allow(clippy::missing_const_for_thread_local)]
mod tls {
    use super::{Cell, Insets, State};
    thread_local! {
        pub(super) static SAFE_AREA: Cell<Option<State<Insets>>> = const { Cell::new(None) };
    }
}
use tls::SAFE_AREA;

fn safe_area_state() -> State<Insets> {
    SAFE_AREA.with(|slot| {
        slot.get().unwrap_or_else(|| {
            // Unowned: the first read may happen inside a component.
            let state = State::new_unowned(Insets::default());
            slot.set(Some(state));
            state
        })
    })
}

/// The parts of the window covered by the status bar, navigation bar and
/// display cutouts, in logical pixels. Zero on the desktop.
///
/// The root view is laid out inside this area unless it uses
/// `.ignores_safe_area()`; then use this value to pad what must stay visible.
pub fn safe_area() -> Insets {
    safe_area_state().get()
}

/// Called by [`crate::app::App::set_safe_area`]. Only notifies readers when the
/// value changed.
pub(crate) fn set_safe_area(insets: Insets) {
    let state = safe_area_state();
    if state.with(|current| *current != insets) {
        state.set(insets);
    }
}

/// Which platform's design controls follow: Material 3 or Cupertino.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Android's design: Material 3.
    Material,
    /// iOS's design.
    Cupertino,
}

impl Look {
    /// Cupertino on iOS, Material everywhere else (the desktop preview
    /// included).
    pub const fn native() -> Look {
        if cfg!(target_os = "ios") {
            Look::Cupertino
        } else {
            Look::Material
        }
    }
}

#[allow(clippy::missing_const_for_thread_local)]
mod look_tls {
    use super::{Cell, Look, State};
    thread_local! {
        pub(super) static LOOK: Cell<Option<State<Look>>> = const { Cell::new(None) };
    }
}

fn look_state() -> State<Look> {
    look_tls::LOOK.with(|slot| {
        slot.get().unwrap_or_else(|| {
            let state = State::new_unowned(Look::native());
            slot.set(Some(state));
            state
        })
    })
}

/// The design controls follow ([`Look::native`] unless the app set
/// another). Reading it in a component body makes it run again when it
/// changes.
pub fn look() -> Look {
    look_state().get()
}

/// Makes controls follow `look`: previewing the iOS design on the desktop,
/// or tests. Components that read it rebuild.
pub fn set_look(look: Look) {
    let state = look_state();
    if state.with(|current| *current != look) {
        state.set(look);
    }
}

/// How the user's language and region write dates and times. The hosts read
/// it from the system (Morpho carries no locale data); until one does, and
/// in the desktop preview, it is US English.
///
/// The patterns are Unicode's (CLDR), as `SimpleDateFormat` and
/// `NSDateFormatter` use them: `y` year, `M` or `L` month, `d` day, `E`
/// weekday, `H` or `h` hour, `m` minute, `a` AM or PM, text in quotes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locale {
    /// Its BCP 47 tag: `en-US`.
    pub tag: String,
    /// The months' names on their own, January first.
    pub months: [String; 12],
    /// Their short names, as in a date: `Jan`.
    pub months_short: [String; 12],
    /// The weekdays' short names, Monday first: `Mon`.
    pub weekdays_short: [String; 7],
    /// One or two letters for a calendar's columns, Monday first: `M`.
    pub weekdays_narrow: [String; 7],
    /// The day a week starts on: 0 is Monday, 6 Sunday.
    pub first_weekday: u8,
    /// Before noon: `AM`.
    pub am: String,
    /// From noon: `PM`.
    pub pm: String,
    /// A date in a line of text: `MMM d, y`.
    pub date_pattern: String,
    /// A month and its year: `MMMM y`.
    pub month_pattern: String,
    /// A day of the current year: `EEE, MMM d`.
    pub day_pattern: String,
    /// A date in digits: `MM/dd/y`.
    pub numeric_pattern: String,
    /// A time of day, on the user's 12- or 24-hour clock: `h:mm a`.
    pub time_pattern: String,
    /// The word on a button that accepts.
    pub ok: String,
    /// The word on a button that changes nothing.
    pub cancel: String,
}

impl Default for Locale {
    fn default() -> Self {
        let words = |list: &str| list.split(' ').map(str::to_string).collect::<Vec<_>>();
        fn array<const N: usize>(words: Vec<String>) -> [String; N] {
            words.try_into().expect("one word per item")
        }
        Locale {
            tag: "en-US".into(),
            months: array(words(
                "January February March April May June July August September October November December",
            )),
            months_short: array(words("Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec")),
            weekdays_short: array(words("Mon Tue Wed Thu Fri Sat Sun")),
            weekdays_narrow: array(words("M T W T F S S")),
            first_weekday: 6,
            am: "AM".into(),
            pm: "PM".into(),
            date_pattern: "MMM d, y".into(),
            month_pattern: "MMMM y".into(),
            day_pattern: "EEE, MMM d".into(),
            numeric_pattern: "MM/dd/y".into(),
            time_pattern: "h:mm a".into(),
            ok: "OK".into(),
            cancel: "Cancel".into(),
        }
    }
}

impl Locale {
    /// Whether times run from 0 to 23, without AM and PM.
    pub fn is_24_hour(&self) -> bool {
        self.time_pattern.contains(['H', 'k'])
    }

    /// The locale as the Android host sends it: one field per line in the
    /// struct's order, lists separated by tabs. `None` if a part is missing.
    #[doc(hidden)]
    pub fn from_lines(text: &str) -> Option<Self> {
        fn list<const N: usize>(line: &str) -> Option<[String; N]> {
            let items: Vec<String> = line.split('\t').map(str::to_string).collect();
            items.try_into().ok()
        }
        let mut lines = text.split('\n');
        let mut next = || lines.next().filter(|line| !line.is_empty());
        Some(Locale {
            tag: next()?.into(),
            months: list(next()?)?,
            months_short: list(next()?)?,
            weekdays_short: list(next()?)?,
            weekdays_narrow: list(next()?)?,
            first_weekday: next()?.parse().ok().filter(|day| *day < 7)?,
            am: next()?.into(),
            pm: next()?.into(),
            date_pattern: next()?.into(),
            month_pattern: next()?.into(),
            day_pattern: next()?.into(),
            numeric_pattern: next()?.into(),
            time_pattern: next()?.into(),
            ok: next()?.into(),
            cancel: next()?.into(),
        })
    }
}

#[allow(clippy::missing_const_for_thread_local)]
mod locale_tls {
    use super::{Cell, Locale, State};
    use std::rc::Rc;
    thread_local! {
        pub(super) static LOCALE: Cell<Option<State<Rc<Locale>>>> = const { Cell::new(None) };
        pub(super) static UTC_OFFSET: Cell<i32> = const { Cell::new(0) };
    }
}

fn locale_state() -> State<Rc<Locale>> {
    locale_tls::LOCALE.with(|slot| {
        slot.get().unwrap_or_else(|| {
            let state = State::new_unowned(Rc::new(Locale::default()));
            slot.set(Some(state));
            state
        })
    })
}

/// The user's names and formats for dates and times. Reading it in a
/// component body makes it run again when the user changes them.
pub fn locale() -> Rc<Locale> {
    locale_state().get()
}

/// Called by [`crate::app::App::set_locale`]. Only notifies readers when the
/// value changed.
pub(crate) fn set_locale(locale: Locale) {
    let state = locale_state();
    if state.with(|current| **current != locale) {
        state.set(Rc::new(locale));
    }
}

/// How far local time is ahead of UTC, in seconds (negative west of
/// Greenwich). The hosts report it at start and each time the app comes
/// back; 0 in the desktop preview.
pub fn utc_offset() -> i32 {
    locale_tls::UTC_OFFSET.get()
}

/// Called by [`crate::app::App::set_utc_offset`].
pub(crate) fn set_utc_offset(seconds: i32) {
    locale_tls::UTC_OFFSET.set(seconds);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `MorphoActivity.reportLocale` sends on a phone in French.
    const FRENCH: &str = "fr-FR
janvier\tfévrier\tmars\tavril\tmai\tjuin\tjuillet\taoût\tseptembre\toctobre\tnovembre\tdécembre
janv.\tfévr.\tmars\tavr.\tmai\tjuin\tjuil.\taoût\tsept.\toct.\tnov.\tdéc.
lun.\tmar.\tmer.\tjeu.\tven.\tsam.\tdim.
L\tM\tM\tJ\tV\tS\tD
0
AM
PM
d MMM y
MMMM y
EEE d MMM
dd/MM/y
HH:mm
OK
Annuler";

    #[test]
    fn a_locale_comes_from_the_android_host_s_lines() {
        let french = Locale::from_lines(FRENCH).expect("complete");
        assert_eq!(french.tag, "fr-FR");
        assert_eq!(french.months[7], "août");
        assert_eq!(french.weekdays_short[0], "lun.");
        assert_eq!(french.first_weekday, 0);
        assert_eq!(french.cancel, "Annuler");
        assert!(french.is_24_hour());
        assert!(!Locale::default().is_24_hour());
    }

    #[test]
    fn an_incomplete_locale_is_refused() {
        let cut = FRENCH.rsplit_once('\n').unwrap().0;
        assert_eq!(Locale::from_lines(cut), None, "no Cancel");
        assert_eq!(Locale::from_lines(&FRENCH.replace("mars\t", "")), None);
        assert_eq!(Locale::from_lines(&FRENCH.replace("\n0\n", "\n7\n")), None);
        assert_eq!(Locale::from_lines(""), None);
    }
}
