//! Material 3's clock dial: a finger on it turns the hand.

use std::f32::consts::TAU;

use morpho_core::prelude::*;
use morpho_core::view::AnyView;

use crate::parts::block;
use crate::Time;

/// Compose's sizes.
pub(crate) const SIZE: f32 = 256.0;
const OUTER: f32 = 101.0;
const INNER: f32 = 69.0;
const KNOB: f32 = 48.0;

/// What the dial sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hand {
    Hour,
    Minute,
}

/// How far the point is round the dial, in turns from the top, and its
/// distance from the centre, on a dial of [`SIZE`].
fn polar(position: (f32, f32), size: Size) -> (f32, f32) {
    let scale = SIZE / size.width.max(1.0);
    let x = position.0 * scale - SIZE / 2.0;
    let y = position.1 * scale - SIZE / 2.0;
    (x.atan2(-y).rem_euclid(TAU) / TAU, x.hypot(y))
}

/// The hour under the finger. A 24-hour dial has noon to 23 on an inner ring.
fn hour_at(turn: f32, distance: f32, is_24_hour: bool, pm: bool) -> u8 {
    let hour = (turn * 12.0).round() as u8 % 12;
    let later = if is_24_hour {
        distance < (OUTER + INNER) / 2.0
    } else {
        pm
    };
    hour + if later { 12 } else { 0 }
}

/// The minute under the finger, a multiple of `step`.
fn minute_at(turn: f32, step: u8) -> u8 {
    let step = f32::from(step);
    ((turn * 60.0 / step).round() * step) as u8 % 60
}

/// The dial for `hand`. A drag sets `time` as it goes; a tap on the minutes
/// goes to the numbers written there, as in Compose. Letting go of the hours
/// moves on to the minutes.
pub(crate) fn dial(
    time: State<Time>,
    hand: State<Hand>,
    is_24_hour: bool,
    interval: u8,
) -> AnyView {
    let c = colors();
    let (now, which) = (time.get(), hand.get());
    let (turn, radius) = match which {
        Hand::Hour => (
            f32::from(now.hour() % 12) / 12.0,
            if is_24_hour && now.is_pm() {
                INNER
            } else {
                OUTER
            },
        ),
        Hand::Minute => (f32::from(now.minute()) / 60.0, OUTER),
    };
    // Between two numbers the knob covers none: a dot marks the minute.
    let between = which == Hand::Minute && now.minute() % 5 != 0;
    let centre = SIZE / 2.0;
    let pointer = zstack((
        block()
            .size(2.0, radius)
            .background(c.primary)
            .offset(centre - 1.0, centre - radius),
        block()
            .size(KNOB, KNOB)
            .background(c.primary)
            .corner_radius(KNOB / 2.0)
            .offset(centre - KNOB / 2.0, centre - radius - KNOB / 2.0),
        between.then(|| {
            block()
                .size(4.0, 4.0)
                .background(c.on_primary)
                .corner_radius(2.0)
                .offset(centre - 2.0, centre - radius - 2.0)
        }),
    ))
    .size(SIZE, SIZE)
    .rotation(turn * 360.0);

    let number = |index: u8, radius: f32, value: u8| {
        let on = match which {
            Hand::Hour => value % 24 == now.hour() || (!is_24_hour && value == now.hour12()),
            Hand::Minute => value == now.minute(),
        };
        let angle = f32::from(index) / 12.0 * TAU;
        let label = if which == Hand::Hour && !is_24_hour {
            value.to_string()
        } else {
            format!("{value:02}")
        };
        zstack(
            text(label)
                .font_size(if radius == INNER { 12.0 } else { 16.0 })
                .color(match (on, radius == INNER) {
                    (true, _) => c.on_primary,
                    (false, true) => c.on_surface_variant,
                    (false, false) => c.on_surface,
                }),
        )
        .alignment(Alignment::CENTER)
        .size(KNOB, KNOB)
        .offset(
            centre + radius * angle.sin() - KNOB / 2.0,
            centre - radius * angle.cos() - KNOB / 2.0,
        )
        .any()
    };
    let mut numbers: Vec<AnyView> = (0..12)
        .map(|index| {
            let value = match which {
                Hand::Hour if is_24_hour => index,
                Hand::Hour if index == 0 => 12,
                Hand::Hour => index,
                Hand::Minute => index * 5,
            };
            number(index, OUTER, value)
        })
        .collect();
    if which == Hand::Hour && is_24_hour {
        numbers.extend((0..12).map(|index| number(index, INNER, index + 12)));
    }

    zstack((
        block()
            .size(SIZE, SIZE)
            .background(c.surface_container_highest)
            .corner_radius(centre),
        pointer,
        block()
            .size(8.0, 8.0)
            .background(c.primary)
            .corner_radius(4.0)
            .offset(centre - 4.0, centre - 4.0),
        zstack(numbers).size(SIZE, SIZE),
    ))
    .size(SIZE, SIZE)
    .on_touch(move |touch: TouchEvent| {
        if touch.phase == TouchPhase::Cancel {
            return;
        }
        let (turn, distance) = polar(touch.position, touch.size);
        let old = time.get();
        let new = match hand.get() {
            Hand::Hour => old.with_hour(hour_at(turn, distance, is_24_hour, old.is_pm())),
            Hand::Minute => {
                let step = if touch.dragged {
                    interval
                } else {
                    interval.max(5)
                };
                old.with_minute(minute_at(turn, step))
            }
        };
        if new != old {
            time.set(new);
        }
        if touch.phase == TouchPhase::Up {
            hand.set(Hand::Minute);
        }
    })
    .any()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIAL: Size = Size {
        width: SIZE,
        height: SIZE,
    };

    /// The point at `clock` (12 is the top), `radius` from the centre.
    fn at(clock: f32, radius: f32) -> (f32, f32) {
        let angle = clock / 12.0 * TAU;
        (128.0 + radius * angle.sin(), 128.0 - radius * angle.cos())
    }

    fn hour(clock: f32, radius: f32, is_24_hour: bool, pm: bool) -> u8 {
        let (turn, distance) = polar(at(clock, radius), DIAL);
        hour_at(turn, distance, is_24_hour, pm)
    }

    #[test]
    fn hours_on_a_12_hour_dial() {
        assert_eq!(hour(12.0, OUTER, false, false), 0);
        assert_eq!(hour(12.0, OUTER, false, true), 12);
        assert_eq!(hour(3.0, OUTER, false, true), 15);
        assert_eq!(hour(9.0, 20.0, false, false), 9, "near the centre too");
        // Rounded to the nearest number, across the top as well.
        assert_eq!(hour(11.6, OUTER, false, false), 0);
        assert_eq!(hour(11.4, OUTER, false, false), 11);
    }

    #[test]
    fn hours_on_a_24_hour_dial_have_two_rings() {
        assert_eq!(hour(12.0, OUTER, true, true), 0);
        assert_eq!(hour(12.0, INNER, true, false), 12);
        assert_eq!(hour(11.0, INNER, true, false), 23);
        assert_eq!(hour(11.0, OUTER, true, true), 11);
    }

    #[test]
    fn minutes_snap_to_a_step() {
        let minute = |clock: f32, step| minute_at(polar(at(clock, OUTER), DIAL).0, step);
        assert_eq!(minute(3.2, 1), 16);
        assert_eq!(minute(3.2, 5), 15);
        assert_eq!(minute(11.95, 1), 0, "not 60");
        assert_eq!(minute(11.9, 5), 0);
        assert_eq!(minute(6.0, 15), 30);
    }

    #[test]
    fn a_dial_drawn_smaller_reads_the_same() {
        let (x, y) = at(3.0, OUTER);
        let small = Size::new(SIZE / 2.0, SIZE / 2.0);
        let (turn, distance) = polar((x / 2.0, y / 2.0), small);
        assert!((turn - 0.25).abs() < 1e-3 && (distance - OUTER).abs() < 0.1);
    }
}
