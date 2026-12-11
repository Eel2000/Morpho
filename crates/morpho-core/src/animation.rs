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
    /// The value as numbers, each animated on its own.
    fn components(&self) -> Vec<f32>;
    /// The value back from its numbers.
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

/// The speed of a motion token: by the size of what moves or how far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MotionSpeed {
    /// Small things, short distances (a switch's thumb).
    Fast,
    /// Most things: medium distances.
    #[default]
    Default,
    /// Large things, long distances (a sheet, a screen).
    Slow,
}

/// Material's two motion schemes. Android 16's Material 3 Expressive uses
/// `Expressive` for prominent elements; `Standard` is the calmer,
/// utilitarian one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MotionScheme {
    /// Calm, utilitarian motion: little overshoot.
    Standard,
    /// Material 3 Expressive: springs that overshoot a little.
    #[default]
    Expressive,
}

/// How many times an animation runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Repeat {
    /// This many times (1 is once).
    Times(u32),
    /// Until it is stopped.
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

    /// Material's spring for things that move on screen (position, size,
    /// shape), in the app's [`MotionScheme`]: Material 3 Expressive's
    /// motion physics. Expressive springs overshoot a little. On iOS a
    /// critically damped spring like SwiftUI's `.smooth`.
    pub fn spatial(speed: MotionSpeed) -> Self {
        use MotionSpeed::*;
        let (stiffness, damping) = match (crate::env::look(), motion_scheme()) {
            (crate::env::Look::Cupertino, _) => (ios_stiffness(speed), 1.0),
            (_, MotionScheme::Expressive) => match speed {
                Fast => (800.0, 0.6),
                Default => (380.0, 0.8),
                Slow => (200.0, 0.8),
            },
            (_, MotionScheme::Standard) => match speed {
                Fast => (1400.0, 0.9),
                Default => (700.0, 0.9),
                Slow => (300.0, 0.9),
            },
        };
        Self::spring().stiffness(stiffness).damping(damping)
    }

    /// Material's spring for colour and opacity: never overshoots (the same
    /// in both schemes). On iOS like [`Animation::spatial`].
    pub fn effects(speed: MotionSpeed) -> Self {
        let stiffness = match crate::env::look() {
            crate::env::Look::Cupertino => ios_stiffness(speed),
            crate::env::Look::Material => match speed {
                MotionSpeed::Fast => 3800.0,
                MotionSpeed::Default => 1600.0,
                MotionSpeed::Slow => 800.0,
            },
        };
        Self::spring().stiffness(stiffness).damping(1.0)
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

    /// Waits `seconds` before starting.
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
        /// The motion scheme of `Animation::spatial`.
        pub(super) static SCHEME: Cell<super::MotionScheme> =
            const { Cell::new(super::MotionScheme::Expressive) };
    }
}

/// SwiftUI's spring responses (0.3, 0.5 and 0.7 s) as stiffness, for a
/// mass of 1: (2π / response)².
fn ios_stiffness(speed: MotionSpeed) -> f32 {
    let response: f32 = match speed {
        MotionSpeed::Fast => 0.3,
        MotionSpeed::Default => 0.5,
        MotionSpeed::Slow => 0.7,
    };
    (std::f32::consts::TAU / response).powi(2)
}

/// The scheme [`Animation::spatial`] follows (`Expressive` unless the app
/// set another).
pub fn motion_scheme() -> MotionScheme {
    tls::SCHEME.get()
}

/// Sets the app's [`MotionScheme`].
pub fn set_motion_scheme(scheme: MotionScheme) {
    tls::SCHEME.set(scheme);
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

pub(crate) struct Motion {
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
    pub(crate) fn new(at: Vec<f32>, now: f64, animation: Animation) -> Self {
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

    pub(crate) fn retarget(&mut self, to: Vec<f32>, now: f64, animation: Animation) {
        self.from = self.value.clone();
        self.to = to;
        self.start = now;
        self.last = now;
        self.animation = animation;
        self.done = false;
    }

    /// Moves the value to time `now`.
    pub(crate) fn step(&mut self, now: f64) {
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
                let mut dt = (now - self.last).clamp(0.0, 1.0) as f32;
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

// --- Controllers: values driven by code and gestures ---------------------------

/// A value that handlers move: a finger drags it with
/// [`snap_to`](Self::snap_to), and on release
/// [`animate_to_with_velocity`](Self::animate_to_with_velocity) lets it go
/// with the finger's speed. Made with [`animation_controller`]; cheap to
/// clone into handlers.
///
/// ```ignore
/// let x = animation_controller(0.0f32);
/// card().offset(x.value(), 0.0)
///     // in the drag handlers:
///     // x.snap_to(dx);  then  x.animate_to_with_velocity(0.0, Animation::spring(), vx);
/// ```
pub struct AnimationController<T> {
    motion: Rc<RefCell<Motion>>,
    tick: State<u64>,
    _value: std::marker::PhantomData<fn() -> T>,
}

impl<T> std::fmt::Debug for AnimationController<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnimationController")
            .finish_non_exhaustive()
    }
}

impl<T> Clone for AnimationController<T> {
    fn clone(&self) -> Self {
        AnimationController {
            motion: self.motion.clone(),
            tick: self.tick,
            _value: std::marker::PhantomData,
        }
    }
}

/// An [`AnimationController`] remembered by the running component, starting
/// at `initial`.
pub fn animation_controller<T: Animatable>(initial: T) -> AnimationController<T> {
    let tick = state(0u64);
    let motion = remember(|| {
        Rc::new(RefCell::new(Motion::new(
            initial.components(),
            frame_time(),
            Animation::tween(0.0),
        )))
    });
    AnimationController {
        motion,
        tick,
        _value: std::marker::PhantomData,
    }
}

impl<T: Animatable> AnimationController<T> {
    /// The value for this frame. Read in a body, the body runs again each
    /// frame while the value moves.
    pub fn value(&self) -> T {
        self.tick.get();
        let mut m = self.motion.borrow_mut();
        m.step(frame_time());
        if !m.done {
            let tick = self.tick;
            tls::MOVING.with_borrow_mut(|moving| moving.push(tick));
        }
        T::from_components(&m.value)
    }

    /// The target it moves to (the value once it rests).
    pub fn target(&self) -> T {
        T::from_components(&self.motion.borrow().to)
    }

    /// Its speed, in units per second (springs only; zero for tweens).
    pub fn velocity(&self) -> T {
        T::from_components(&self.motion.borrow().velocity)
    }

    /// Whether the value is still moving.
    pub fn is_running(&self) -> bool {
        !self.motion.borrow().done
    }

    /// Jumps to `value` and stops there (a finger dragging it).
    pub fn snap_to(&self, value: T) {
        {
            let mut m = self.motion.borrow_mut();
            let v = value.components();
            m.from = v.clone();
            m.to = v.clone();
            m.value = v;
            m.velocity.iter_mut().for_each(|x| *x = 0.0);
            m.done = true;
        }
        self.bump();
    }

    /// Moves from where it is to `target`, keeping a spring's velocity.
    pub fn animate_to(&self, target: T, animation: Animation) {
        self.start(target, animation, None);
    }

    /// Moves to `target` starting at `velocity` (a released finger's speed,
    /// in units per second). Tweens ignore the velocity.
    pub fn animate_to_with_velocity(&self, target: T, animation: Animation, velocity: T) {
        self.start(target, animation, Some(velocity.components()));
    }

    /// Stops where it is.
    pub fn stop(&self) {
        let now = self.motion.borrow().value.clone();
        self.snap_to(T::from_components(&now));
    }

    fn start(&self, target: T, animation: Animation, velocity: Option<Vec<f32>>) {
        {
            let mut m = self.motion.borrow_mut();
            let now = frame_time();
            m.step(now);
            m.retarget(target.components(), now, animation);
            if let Some(v) = velocity {
                m.velocity = v;
            }
            if reduce_motion() {
                m.value = m.to.clone();
                m.velocity.iter_mut().for_each(|x| *x = 0.0);
                m.done = true;
            }
        }
        self.bump();
    }

    fn bump(&self) {
        if let Some(n) = self.tick.try_get() {
            self.tick.set(n.wrapping_add(1));
        }
    }
}

// --- Transitions: views that come and go ---------------------------------------

/// A side of a view or of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// The top edge.
    Top,
    /// The bottom edge.
    Bottom,
    /// The leading edge (the left, in left-to-right languages).
    Leading,
    /// The trailing edge (the right, in left-to-right languages).
    Trailing,
}

/// How a view comes in and goes out when an optional view
/// (`cond.then(|| ..)`) changes: `.transition(Transition::fade())`.
/// Combine with [`and`](Self::and):
/// `Transition::fade().and(Transition::slide(Edge::Bottom))`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    opacity: Option<f32>,
    scale: Option<f32>,
    slide: Option<Edge>,
    offset: (f32, f32),
    animation: Animation,
}

impl Transition {
    fn none() -> Self {
        Transition {
            opacity: None,
            scale: None,
            slide: None,
            offset: (0.0, 0.0),
            animation: Animation::tween(0.25),
        }
    }

    /// Fades in from transparent and out to transparent.
    pub fn fade() -> Self {
        Transition {
            opacity: Some(0.0),
            ..Self::none()
        }
    }

    /// Grows from `from` times its size, and shrinks back to it.
    pub fn scale(from: f32) -> Self {
        Transition {
            scale: Some(from.max(0.0)),
            ..Self::none()
        }
    }

    /// Comes in from `edge` and leaves towards it, by its own size.
    pub fn slide(edge: Edge) -> Self {
        Transition {
            slide: Some(edge),
            ..Self::none()
        }
    }

    /// Comes in from (x, y) logical pixels away and leaves towards there.
    pub fn offset(x: f32, y: f32) -> Self {
        Transition {
            offset: (x, y),
            ..Self::none()
        }
    }

    /// Both at once. The animation is `self`'s.
    pub fn and(self, other: Transition) -> Self {
        Transition {
            opacity: self.opacity.or(other.opacity),
            scale: self.scale.or(other.scale),
            slide: self.slide.or(other.slide),
            offset: (
                self.offset.0 + other.offset.0,
                self.offset.1 + other.offset.1,
            ),
            animation: self.animation,
        }
    }

    /// The animation it runs with (a 0.25 s standard tween by default).
    pub fn animation(mut self, animation: Animation) -> Self {
        self.animation = animation;
        self
    }

    /// Opacity, scale and offset at `p`: 0 is the transition's state (out
    /// of sight), 1 the view as it is. A spring may go a little past 1.
    pub(crate) fn at(&self, p: f32, size: crate::Size) -> (f32, f32, (f32, f32)) {
        let mix = |from: f32, to: f32| from + (to - from) * p;
        let opacity = self.opacity.map_or(1.0, |o| mix(o, 1.0)).clamp(0.0, 1.0);
        let scale = self.scale.map_or(1.0, |s| mix(s, 1.0)).max(0.0);
        let (mut x, mut y) = self.offset;
        match self.slide {
            Some(Edge::Top) => y -= size.height,
            Some(Edge::Bottom) => y += size.height,
            Some(Edge::Leading) => x -= size.width,
            Some(Edge::Trailing) => x += size.width,
            None => {}
        }
        (opacity, scale, (mix(x, 0.0), mix(y, 0.0)))
    }
}

/// A view coming in, or the picture of one going out, on a tree node.
pub(crate) struct TransitionRun {
    pub(crate) transition: Transition,
    progress: Motion,
    /// Going out: 1 at the start, 0 at the end.
    pub(crate) leaving: bool,
}

impl TransitionRun {
    pub(crate) fn new(transition: Transition, leaving: bool, now: f64) -> Self {
        // Less motion: a short fade instead.
        let transition = if reduce_motion() {
            Transition::fade().animation(Animation::tween(0.15))
        } else {
            transition
        };
        let mut progress = Motion::new(vec![0.0], now, transition.animation);
        progress.retarget(vec![1.0], now, transition.animation);
        TransitionRun {
            transition,
            progress,
            leaving,
        }
    }

    /// Moves to `now`; false once it is over.
    pub(crate) fn step(&mut self, now: f64) -> bool {
        self.progress.step(now);
        !self.progress.done
    }

    /// The effect to draw with now.
    pub(crate) fn effect(&self, size: crate::Size) -> (f32, f32, (f32, f32)) {
        let p = self.progress.value[0];
        self.transition
            .at(if self.leaving { 1.0 - p } else { p }, size)
    }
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

    fn tick(app: &mut crate::app::App, clock: &Cell<f64>, at: f64) -> crate::DisplayList {
        clock.set(at);
        app.frame()
    }

    #[test]
    fn a_controller_follows_a_finger_then_springs_back_with_its_speed() {
        use crate::prelude::*;
        let slot = Rc::new(RefCell::new(None));
        let s = slot.clone();
        let root = component(move || {
            let x = animation_controller(0.0f32);
            *s.borrow_mut() = Some(x.clone());
            text(format!("{}", x.value().round() as i32))
        });
        let mut app = App::new(root, Rc::new(crate::text::FixedWidthText));
        app.resize(Size::new(200.0, 200.0));
        let clock = Rc::new(Cell::new(0.0));
        let c = clock.clone();
        app.set_clock(move || c.get());
        app.frame();
        let x: AnimationController<f32> = slot.borrow().clone().unwrap();
        let number = |list: &crate::DisplayList| shown(list).parse::<i32>().unwrap();

        x.snap_to(40.0);
        assert_eq!(number(&tick(&mut app, &clock, 1.0)), 40);
        assert!(!x.is_running());

        x.animate_to_with_velocity(0.0, Animation::spring(), 500.0);
        assert_eq!(x.velocity(), 500.0);
        assert!(
            number(&tick(&mut app, &clock, 1.0 + 1.0 / 60.0)) > 40,
            "the finger's speed carries it on first"
        );
        assert!(x.is_running() && any_moving());
        for i in 2..240 {
            tick(&mut app, &clock, 1.0 + i as f64 / 60.0);
        }
        assert_eq!(number(&tick(&mut app, &clock, 5.0)), 0);
        assert!(!x.is_running());
    }

    #[test]
    fn transitions_give_an_offset_scale_and_opacity() {
        let size = crate::Size::new(10.0, 20.0);
        let t = Transition::slide(Edge::Bottom).and(Transition::fade());
        assert_eq!(t.at(0.0, size), (0.0, 1.0, (0.0, 20.0)));
        assert_eq!(t.at(1.0, size), (1.0, 1.0, (0.0, 0.0)));
        let (_, scale, offset) = Transition::scale(0.5)
            .and(Transition::offset(8.0, 0.0))
            .at(0.5, size);
        assert_eq!((scale, offset), (0.75, (4.0, 0.0)));
        assert_eq!(
            Transition::slide(Edge::Leading).at(0.0, size).2,
            (-10.0, 0.0)
        );
    }

    /// The opacity of the group drawn around the text `wanted`, or 1 if it
    /// is drawn plainly; `None` if it isn't drawn.
    fn opacity_of(list: &crate::DisplayList, wanted: &str) -> Option<f32> {
        let cmds = list.commands();
        let at = cmds
            .iter()
            .position(|c| matches!(c, crate::DrawCmd::Text { text, .. } if text == wanted))?;
        let mut depth = 0;
        for cmd in cmds[..at].iter().rev() {
            match cmd {
                crate::DrawCmd::PopLayer => depth += 1,
                crate::DrawCmd::PushLayer { opacity, .. } if depth == 0 => return Some(*opacity),
                crate::DrawCmd::PushLayer { .. } => depth -= 1,
                _ => {}
            }
        }
        Some(1.0)
    }

    #[test]
    fn an_optional_view_fades_in_and_its_picture_fades_out() {
        use crate::prelude::*;
        let slot = Rc::new(Cell::new(None));
        let s = slot.clone();
        let fade = Transition::fade().animation(Animation::tween(1.0).curve(Curve::Linear));
        let root = component(move || {
            let show = state(false);
            s.set(Some(show));
            vstack((show.get().then(|| text("Hi").transition(fade)), text("End")))
        });
        let mut app = App::new(root, Rc::new(crate::text::FixedWidthText));
        app.resize(Size::new(200.0, 200.0));
        let clock = Rc::new(Cell::new(0.0));
        let c = clock.clone();
        app.set_clock(move || c.get());
        app.frame();
        let show = slot.get().unwrap();

        show.set(true);
        assert_eq!(
            opacity_of(&tick(&mut app, &clock, 1.0), "Hi"),
            None,
            "starts unseen"
        );
        let half = opacity_of(&tick(&mut app, &clock, 1.5), "Hi").unwrap();
        assert!((half - 0.5).abs() < 1e-3);
        assert_eq!(opacity_of(&tick(&mut app, &clock, 2.5), "Hi"), Some(1.0));

        show.set(false);
        let list = tick(&mut app, &clock, 3.0);
        assert_eq!(opacity_of(&list, "Hi"), Some(1.0), "its picture stays");
        let half = opacity_of(&tick(&mut app, &clock, 3.5), "Hi").unwrap();
        assert!((half - 0.5).abs() < 1e-3);
        assert_eq!(
            opacity_of(&tick(&mut app, &clock, 4.5), "Hi"),
            None,
            "then it is gone"
        );
        assert_eq!(opacity_of(&tick(&mut app, &clock, 4.6), "End"), Some(1.0));
    }

    #[test]
    fn colors_and_pairs_split_into_numbers() {
        let c = Color::rgba(10, 20, 30, 40);
        assert_eq!(Color::from_components(&c.components()), c);
        assert_eq!(<(f32, f32)>::from_components(&[1.0, 2.0]), (1.0, 2.0));
    }
}
