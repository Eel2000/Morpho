//! Animations apps can use (docs/polish.md §5): tweens and springs, and
//! `animate(target, animation)` in a component body.
//!
//! ```ignore
//! #[component]
//! fn card(open: State<bool>) -> impl View {
//!     let height = animate(if open.get() { 240.0 } else { 80.0 }, Animation::spring());
//!     let fade = animate(if open.get() { 1.0 } else { 0.4 }, Animation::tween(0.2));
//!     content().height(height).opacity(fade)
//! }
//! ```
//!
//! `animate` returns the value for this frame, moving towards the latest
//! target; while it moves, the body runs again each frame, and the app asks
//! for frames only while something moves. A new target starts from where
//! the value is, and a spring keeps its velocity, so animations can be
//! interrupted at any time.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::layer::Curve;
use crate::layout::Insets;
use crate::runtime::{remember, state, State};
use crate::{Color, Size};

/// A value that can be animated: interpolated and split into numbers (a
/// spring moves each number).
pub trait Animatable: Clone + PartialEq + 'static {
    fn components(&self) -> Vec<f32>;
    fn from_components(c: &[f32]) -> Self;
}

impl Animatable for f32 {
    fn components(&self) -> Vec<f32> {
        vec![*self]
    }
    fn from_components(c: &[f32]) -> Self {
        c[0]
    }
}

impl Animatable for (f32, f32) {
    fn components(&self) -> Vec<f32> {
        vec![self.0, self.1]
    }
    fn from_components(c: &[f32]) -> Self {
        (c[0], c[1])
    }
}

impl Animatable for Size {
    fn components(&self) -> Vec<f32> {
        vec![self.width, self.height]
    }
    fn from_components(c: &[f32]) -> Self {
        Size::new(c[0], c[1])
    }
}

impl Animatable for Insets {
    fn components(&self) -> Vec<f32> {
        vec![self.left, self.top, self.right, self.bottom]
    }
    fn from_components(c: &[f32]) -> Self {
        Insets {
            left: c[0],
            top: c[1],
            right: c[2],
            bottom: c[3],
        }
    }
}

/// Channels interpolated as they are stored (sRGB, straight alpha).
impl Animatable for Color {
    fn components(&self) -> Vec<f32> {
        vec![self.r as f32, self.g as f32, self.b as f32, self.a as f32]
    }
    fn from_components(c: &[f32]) -> Self {
        let byte = |v: f32| v.round().clamp(0.0, 255.0) as u8;
        Color::rgba(byte(c[0]), byte(c[1]), byte(c[2]), byte(c[3]))
    }
}

/// How many times an animation runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Repeat {
    Times(u32),
    Forever,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Tween { duration: f64, curve: Curve },
    Spring { stiffness: f32, damping: f32 },
}

/// How a value moves to its target: a tween (a duration and a curve) or a
/// spring (physics, interruptible with its velocity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Animation {
    kind: Kind,
    delay: f64,
    repeat: Repeat,
    autoreverse: bool,
}

impl Animation {
    /// `seconds` long, on Material's standard curve.
    pub fn tween(seconds: f64) -> Self {
        Animation {
            kind: Kind::Tween {
                duration: seconds.max(0.0),
                curve: Curve::STANDARD,
            },
            delay: 0.0,
            repeat: Repeat::Times(1),
            autoreverse: false,
        }
    }

    /// A spring that settles without bouncing in about 0.4 s (SwiftUI's
    /// `.smooth`).
    pub fn spring() -> Self {
        Animation {
            kind: Kind::Spring {
                stiffness: 200.0,
                damping: 1.0,
            },
            ..Self::tween(0.0)
        }
    }

    /// The curve of a tween.
    pub fn curve(mut self, curve: Curve) -> Self {
        if let Kind::Tween { duration, .. } = self.kind {
            self.kind = Kind::Tween { duration, curve };
        }
        self
    }

    /// A spring's stiffness (higher: faster).
    pub fn stiffness(mut self, k: f32) -> Self {
        if let Kind::Spring { damping, .. } = self.kind {
            self.kind = Kind::Spring {
                stiffness: k.max(1.0),
                damping,
            };
        }
        self
    }

    /// A spring's damping ratio: 1 settles without bouncing, less bounces.
    pub fn damping(mut self, ratio: f32) -> Self {
        if let Kind::Spring { stiffness, .. } = self.kind {
            self.kind = Kind::Spring {
                stiffness,
                damping: ratio.max(0.05),
            };
        }
        self
    }

    pub fn delay(mut self, seconds: f64) -> Self {
        self.delay = seconds.max(0.0);
        self
    }

    /// Runs a tween again (`Repeat::Forever`, or a number of times).
    pub fn repeat(mut self, repeat: Repeat) -> Self {
        self.repeat = repeat;
        self
    }

    /// With a repeat, every other run goes back to the start.
    pub fn autoreverse(mut self) -> Self {
        self.autoreverse = true;
        self
    }
}

// --- The app's frame clock and the moving values ------------------------------

mod tls {
    use super::{Cell, RefCell, State};
    thread_local! {
        /// The time of the frame being made, from the app's clock.
        pub(super) static NOW: Cell<f64> = const { Cell::new(0.0) };
        /// The ticks of values still moving: bumped next frame.
        pub(super) static MOVING: RefCell<Vec<State<u64>>> = const { RefCell::new(Vec::new()) };
        /// The user asked for less motion.
        pub(super) static REDUCE: Cell<bool> = const { Cell::new(false) };
    }
}

/// The time of the frame being made, in seconds of the app's clock.
pub fn frame_time() -> f64 {
    tls::NOW.get()
}

/// Whether the user asked the system for less motion (Android's "Remove
/// animations", iOS's "Reduce Motion"). Then [`animate`] jumps straight to
/// each new target; apps can read it to swap a movement for a fade.
pub fn reduce_motion() -> bool {
    tls::REDUCE.get()
}

/// Set by the host from the system setting; see [`reduce_motion`].
pub fn set_reduce_motion(reduce: bool) {
    tls::REDUCE.set(reduce);
}

/// Called by the app at the start of each frame: values still moving run
/// their bodies again. True if any moves.
pub(crate) fn begin_frame(now: f64) -> bool {
    tls::NOW.set(now);
    let moving = tls::MOVING.take();
    for tick in &moving {
        if let Some(n) = tick.try_get() {
            tick.set(n.wrapping_add(1));
        }
    }
    !moving.is_empty()
}

/// Whether a value asked for another frame.
pub(crate) fn any_moving() -> bool {
    tls::MOVING.with_borrow(|m| !m.is_empty())
}

struct Motion {
    from: Vec<f32>,
    to: Vec<f32>,
    value: Vec<f32>,
    velocity: Vec<f32>,
    start: f64,
    last: f64,
    animation: Animation,
    done: bool,
}

impl Motion {
    fn new(at: Vec<f32>, now: f64, animation: Animation) -> Self {
        let n = at.len();
        Motion {
            from: at.clone(),
            to: at.clone(),
            value: at,
            velocity: vec![0.0; n],
            start: now,
            last: now,
            animation,
            done: true,
        }
    }

    fn retarget(&mut self, to: Vec<f32>, now: f64, animation: Animation) {
        self.from = self.value.clone();
        self.to = to;
        self.start = now;
        self.last = now;
        self.animation = animation;
        self.done = false;
    }

    /// Moves the value to time `now`.
    fn step(&mut self, now: f64) {
        if self.done {
            return;
        }
        let elapsed = now - self.start - self.animation.delay;
        if elapsed < 0.0 {
            self.last = now;
            return;
        }
        match self.animation.kind {
            Kind::Tween { duration, curve } => {
                let runs = match self.animation.repeat {
                    Repeat::Times(n) => n.max(1) as f64,
                    Repeat::Forever => f64::INFINITY,
                };
                let (mut t, run) = if duration <= 0.0 {
                    (1.0, runs - 1.0)
                } else {
                    let total = elapsed / duration;
                    let run = total.floor().min(runs - 1.0);
                    ((total - run).min(1.0), run)
                };
                if self.animation.autoreverse && !(run as u64).is_multiple_of(2) {
                    t = 1.0 - t;
                }
                let k = curve.apply(t as f32);
                for i in 0..self.value.len() {
                    self.value[i] = self.from[i] + (self.to[i] - self.from[i]) * k;
                }
                if duration <= 0.0 || elapsed >= duration * runs {
                    if !(self.animation.autoreverse && (runs as u64).is_multiple_of(2)) {
                        self.value = self.to.clone();
                    }
                    self.done = true;
                }
            }
            Kind::Spring { stiffness, damping } => {
                let c = 2.0 * damping * stiffness.sqrt();
                let mut dt = (now - self.last).clamp(0.0, 0.1) as f32;
                // Small steps keep the integration stable at any frame rate.
                while dt > 0.0 {
                    let h = dt.min(1.0 / 240.0);
                    for i in 0..self.value.len() {
                        let force =
                            -stiffness * (self.value[i] - self.to[i]) - c * self.velocity[i];
                        self.velocity[i] += force * h;
                        self.value[i] += self.velocity[i] * h;
                    }
                    dt -= h;
                }
                let settled = self
                    .value
                    .iter()
                    .zip(&self.to)
                    .zip(&self.velocity)
                    .all(|((x, to), v)| (x - to).abs() < 0.01 && v.abs() < 0.05);
                if settled {
                    self.value = self.to.clone();
                    self.velocity.iter_mut().for_each(|v| *v = 0.0);
                    self.done = true;
                }
            }
        }
        self.last = now;
    }
}

/// The value of an animation towards `target`, for this frame. Call it in
/// a component body, always in the same order (like `remember`): the first
/// call starts at `target`; a later, different target moves there with
/// `animation`, from wherever the value is.
pub fn animate<T: Animatable>(target: T, animation: Animation) -> T {
    let tick = state(0u64);
    tick.get();
    let motion = remember(|| {
        Rc::new(RefCell::new(Motion::new(
            target.components(),
            frame_time(),
            animation,
        )))
    });
    let mut m = motion.borrow_mut();
    let now = frame_time();
    let goal = target.components();
    if goal != m.to {
        m.retarget(goal, now, animation);
        if reduce_motion() {
            m.value = m.to.clone();
            m.done = true;
        }
    }
    m.step(now);
    if !m.done {
        tls::MOVING.with_borrow_mut(|moving| moving.push(tick));
    }
    T::from_components(&m.value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(m: &mut Motion, from: f64, to: f64) -> Vec<f32> {
        let mut t = from;
        while t < to {
            t += 1.0 / 60.0;
            m.step(t);
        }
        m.value.clone()
    }

    #[test]
    fn a_tween_follows_its_curve_and_ends_on_the_target() {
        let linear = Animation::tween(1.0).curve(Curve::Linear);
        let mut m = Motion::new(vec![0.0], 0.0, linear);
        m.retarget(vec![10.0], 0.0, linear);
        m.step(0.25);
        assert!((m.value[0] - 2.5).abs() < 1e-4);
        m.step(2.0);
        assert_eq!(m.value, vec![10.0]);
        assert!(m.done);
    }

    #[test]
    fn delays_repeats_and_autoreverse() {
        let a = Animation::tween(1.0)
            .curve(Curve::Linear)
            .delay(0.5)
            .repeat(Repeat::Times(2))
            .autoreverse();
        let mut m = Motion::new(vec![0.0], 0.0, a);
        m.retarget(vec![1.0], 0.0, a);
        m.step(0.4);
        assert_eq!(m.value, vec![0.0], "still waiting");
        m.step(1.0);
        assert!((m.value[0] - 0.5).abs() < 1e-4);
        m.step(2.0);
        assert!((m.value[0] - 0.5).abs() < 1e-4, "on its way back");
        m.step(3.0);
        assert!(m.done);
        assert_eq!(
            m.value,
            vec![0.0],
            "an even number of runs ends at the start"
        );
    }

    #[test]
    fn a_spring_settles_and_keeps_its_velocity_when_interrupted() {
        let spring = Animation::spring();
        let mut m = Motion::new(vec![0.0], 0.0, spring);
        m.retarget(vec![100.0], 0.0, spring);
        run(&mut m, 0.0, 0.1);
        let v = m.velocity[0];
        assert!(v > 0.0 && m.value[0] > 0.0 && m.value[0] < 100.0);
        m.retarget(vec![0.0], 0.1, spring);
        assert_eq!(m.velocity[0], v, "the velocity carries over");
        run(&mut m, 0.1, 3.0);
        assert!(m.done);
        assert_eq!(m.value, vec![0.0]);
    }

    /// An app whose root shows `animate(..)` of its `open` state as text.
    fn app(animation: Animation) -> (crate::app::App, State<bool>, Rc<Cell<f64>>) {
        use crate::prelude::*;
        let slot = Rc::new(Cell::new(None));
        let s = slot.clone();
        let root = component(move || {
            let open = state(false);
            s.set(Some(open));
            let w = animate(if open.get() { 100.0 } else { 0.0 }, animation);
            text(format!("w={}", w.round() as i32))
        });
        let mut app = App::new(root, Rc::new(crate::text::FixedWidthText));
        app.resize(Size::new(200.0, 200.0));
        let clock = Rc::new(Cell::new(0.0));
        let c = clock.clone();
        app.set_clock(move || c.get());
        app.frame();
        (app, slot.get().unwrap(), clock)
    }

    fn shown(list: &crate::DisplayList) -> String {
        list.commands()
            .iter()
            .find_map(|cmd| match cmd {
                crate::DrawCmd::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn animate_moves_frame_by_frame_and_then_rests() {
        let (mut app, open, clock) = app(Animation::tween(1.0).curve(Curve::Linear));
        assert_eq!(shown(&app.frame()), "w=0");
        open.set(true);
        clock.set(1.0);
        assert_eq!(shown(&app.frame()), "w=0", "starts where it was");
        assert!(any_moving(), "asks for the next frame");
        clock.set(1.25);
        assert_eq!(shown(&app.frame()), "w=25");
        clock.set(2.5);
        assert_eq!(shown(&app.frame()), "w=100");
        assert!(!any_moving(), "nothing moves once it arrives");
    }

    #[test]
    fn reduced_motion_jumps_to_the_target() {
        let (mut app, open, clock) = app(Animation::spring());
        app.set_reduce_motion(true);
        open.set(true);
        clock.set(0.1);
        assert_eq!(shown(&app.frame()), "w=100");
        assert!(!any_moving());
        set_reduce_motion(false);
    }

    #[test]
    fn colors_and_pairs_split_into_numbers() {
        let c = Color::rgba(10, 20, 30, 40);
        assert_eq!(Color::from_components(&c.components()), c);
        assert_eq!(<(f32, f32)>::from_components(&[1.0, 2.0]), (1.0, 2.0));
    }
}
