//! The platform-neutral app: owns the view tree and turns host events into
//! frames. Hosts (Android, iOS, desktop) only forward size, pointer events and
//! draw the returned display list.

use std::cell::Cell;
use std::rc::Rc;

use crate::layer::{Curve, LayerId};
use crate::layout::{Alignment, Constraints, Insets, Modifier};
use crate::text::TextSystem;
use crate::tree::{Axis, Ink, Kind, NodeId};
use crate::view::{apply_pending, Cx, View};
use crate::{env, runtime, DisplayList, DrawCmd, Size};

/// How far (logical pixels) a pointer moves before it is a drag, not a tap.
const TOUCH_SLOP: f32 = 8.0;
/// A fling's speed falls by `e` every this many seconds; it travels
/// `velocity * FLING_TIME_CONSTANT` in all.
const FLING_TIME_CONSTANT: f32 = 0.325;
/// Below this speed (logical pixels per second) a release does not fling,
/// and a fling stops.
const FLING_STOP_SPEED: f32 = 50.0;
/// Pixels per wheel line on the desktop.
const WHEEL_LINE: f32 = 40.0;
/// Only the last part of a drag sets the fling speed.
const VELOCITY_WINDOW: f64 = 0.1;
/// No fling when the finger was still for this long before release (s).
const FLING_MAX_PAUSE: f64 = 0.05;
/// Inside a scroll a press shows only after this long without moving, so
/// starting a drag does not flash a ripple (Android's tap timeout).
const TAP_TIMEOUT: f64 = 0.1;
/// Ripple timings from Compose's `RippleAnimation`: the circle grows and
/// moves to the centre, fades in, and fades out once released and grown.
const RIPPLE_GROW: f64 = 0.225;
const RIPPLE_FADE_IN: f64 = 0.075;
const RIPPLE_FADE_OUT: f64 = 0.15;

/// A pointer that is down.
struct Pointer {
    start: (f32, f32),
    last: (f32, f32),
    /// Scroll nodes under the start point, innermost first.
    scrolls: Vec<NodeId>,
    /// The scroll node this pointer drags, once it moved past the slop.
    drag: Option<(NodeId, Axis)>,
    /// It moved past the slop, whether or not anything scrolled.
    slid: bool,
    /// (time, position along the drag axis), for the release speed.
    samples: Vec<(f64, f32)>,
}

/// A press on a node with a ripple, inside a scroll, not shown yet.
struct PendingPress {
    node: NodeId,
    origin: (f32, f32),
    time: f64,
}

/// A ripple on screen.
struct Ripple {
    node: NodeId,
    /// Where the effect draws: the node, or a part of it marked with
    /// `.press_target()`.
    target: NodeId,
    /// Touch point from the target's top-left corner.
    origin: (f32, f32),
    start: f64,
    /// When the finger lifted (or the press was cancelled).
    released: Option<f64>,
    effect: crate::view::PressEffect,
    color: crate::Color,
    /// How far the press has gone in, on a spring (0 out, 1 in; it
    /// overshoots on the way back).
    amount: f32,
    velocity: f32,
    stepped: f64,
}

/// The springs a press moves on: quick and firm going in, bouncy coming
/// back (Material 3 Expressive's fast spatial spring; on iOS a spring with
/// a little bounce, like an interactive glass control).
fn press_spring(look: crate::env::Look, released: bool) -> (f32, f32) {
    match (released, look) {
        (false, _) => (1600.0, 1.0),
        (true, crate::env::Look::Material) => match crate::animation::motion_scheme() {
            crate::animation::MotionScheme::Expressive => (800.0, 0.6),
            crate::animation::MotionScheme::Standard => (1400.0, 0.9),
        },
        (true, crate::env::Look::Cupertino) => (320.0, 0.7),
    }
}

/// A scroll still moving after a fast release.
struct Fling {
    node: NodeId,
    /// Logical pixels per second, in scroll offset terms.
    velocity: f32,
    time: f64,
}

type Teardown = Box<dyn FnOnce(&mut Cx)>;

/// A running app: its views, their tree and what the host feeds it (size, input, appearance). Hosts
/// own one, call [`App::frame`] for each frame and pass the events they receive.
pub struct App {
    cx: Cx,
    /// The window: a `zstack` holding `base`, then each presented layer's
    /// container, bottom to top.
    root: NodeId,
    /// A fixed container holding the root view, so the root view may replace
    /// its own node without the app noticing.
    base: NodeId,
    /// Tears the root view down; taken when the app is dropped.
    teardown: Option<Teardown>,
    size: Size,
    /// Device pixels per logical pixel, for pixel snapping.
    scale: f32,
    safe_area: Insets,
    needs_frame: Rc<Cell<bool>>,
    /// Node under the pointer when it went down, if it has a tap handler.
    pressed: Option<NodeId>,
    pointer: Option<Pointer>,
    fling: Option<Fling>,
    /// Scrolls pulled past an edge, or springing back (`overscroll.rs`).
    overscrolls: Vec<overscroll::Pull>,
    pending_press: Option<PendingPress>,
    ripples: Vec<Ripple>,
    /// Seconds since some fixed point; replaced in tests.
    clock: Box<dyn Fn() -> f64>,
    /// Focus and the keyboard.
    ime: ime::Ime,
    /// A press on a modal layer's scrim, which dismisses it on release.
    scrim_press: Option<LayerId>,
    /// A touch at the left edge that may pop a navigation stack (iOS).
    edge: Option<stacks::EdgeSwipe>,
    /// A finger moving a sheet.
    sheet_drag: Option<sheets::SheetDrag>,
    /// What the finger does to list rows with swipe actions.
    swipe: swipe::SwipeTouch,
    slider: slider::SliderTouch,
    /// The view that has the finger (`.on_touch(..)`).
    view_touch: Option<touch::ViewTouch>,
    /// A tap ran its action and no frame has shown the result yet. Taps
    /// until then are ignored: they would act on a screen that is out of
    /// date (a second tap on a row that already pushed a screen would push
    /// it again). Fingers are never that fast unless a frame is slow.
    tapped: bool,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("size", &self.size)
            .field("scale", &self.scale)
            .field("safe_area", &self.safe_area)
            .finish_non_exhaustive()
    }
}

impl App {
    /// Builds `root`. `text` measures text for layout; it must match the
    /// renderer that draws the frames.
    pub fn new<V: View>(root: V, text: Rc<dyn TextSystem>) -> Self {
        let needs_frame = Rc::new(Cell::new(true));
        let flag = needs_frame.clone();
        runtime::set_frame_requester(move || flag.set(true));

        let mut cx = Cx::new(text);
        let window = cx.tree.insert(Kind::ZStack {
            alignment: Alignment::TOP_START,
        });
        let container = cx.tree.insert(Kind::ZStack {
            alignment: Alignment::TOP_START,
        });
        cx.tree.append_child(window, container);
        let (view_node, state) = root.build(&mut cx);
        cx.tree.append_child(container, view_node);
        apply_pending(&mut cx);
        Self {
            cx,
            root: window,
            base: container,
            teardown: Some(Box::new(move |cx| root.teardown(state, cx))),
            size: Size::default(),
            scale: 1.0,
            safe_area: Insets::default(),
            needs_frame,
            pressed: None,
            pointer: None,
            fling: None,
            overscrolls: Vec::new(),
            pending_press: None,
            ripples: Vec::new(),
            clock: {
                let start = std::time::Instant::now();
                Box::new(move || start.elapsed().as_secs_f64())
            },
            ime: ime::Ime::default(),
            scrim_press: None,
            edge: None,
            sheet_drag: None,
            swipe: swipe::SwipeTouch::default(),
            slider: slider::SliderTouch::default(),
            view_touch: None,
            tapped: false,
        }
    }

    /// Window size in logical pixels.
    pub fn resize(&mut self, size: Size) {
        if size != self.size {
            self.size = size;
            self.needs_frame.set(true);
        }
    }

    /// Device pixels per logical pixel (Android density, the desktop scale
    /// factor, iOS `contentScaleFactor`). Edges in the display list are
    /// snapped to device pixels at this scale.
    pub fn set_scale(&mut self, scale: f32) {
        if scale != self.scale && scale > 0.0 {
            self.scale = scale;
            self.needs_frame.set(true);
        }
    }

    /// The window area covered by system bars and cutouts, logical pixels.
    /// The root view is laid out inside it unless it uses `.ignores_safe_area()`;
    /// components read it with [`crate::env::safe_area`].
    /// Light or dark, as the system is set; hosts report it at start and
    /// when it changes. Components reading [`crate::theme::colors`] rebuild.
    pub fn set_appearance(&mut self, appearance: crate::theme::Appearance) {
        crate::theme::set_system_appearance(appearance);
        // The window's colour changes even if no component reads the theme.
        self.needs_frame.set(true);
    }

    /// The wallpaper's palettes (Android 12+), for themes with
    /// `dynamic_color(true)`; `None` where the system has none.
    pub fn set_dynamic_palettes(&mut self, palettes: Option<crate::theme::Palettes>) {
        crate::theme::set_dynamic_palettes(palettes);
        self.needs_frame.set(true);
    }

    /// How much larger the user wants text (Android's font scale, iOS's
    /// Dynamic Type as a factor); `Font` styles follow it.
    pub fn set_font_scale(&mut self, scale: f32) {
        crate::font::set_font_scale(scale);
        self.needs_frame.set(true);
    }

    /// The system's "reduce motion" setting: animations jump to their end.
    pub fn set_reduce_motion(&mut self, reduce: bool) {
        crate::animation::set_reduce_motion(reduce);
        self.needs_frame.set(true);
    }

    /// The names and formats of dates and times in the user's language and
    /// region ([`crate::env::locale`]).
    pub fn set_locale(&mut self, locale: crate::env::Locale) {
        crate::env::set_locale(locale);
        self.needs_frame.set(true);
    }

    /// How far local time is ahead of UTC, in seconds
    /// ([`crate::env::utc_offset`]).
    pub fn set_utc_offset(&mut self, seconds: i32) {
        crate::env::set_utc_offset(seconds);
    }

    /// The system bars and cutouts, in logical pixels: content stays inside them unless the root
    /// view ignores the safe area.
    pub fn set_safe_area(&mut self, insets: Insets) {
        if insets != self.safe_area {
            self.safe_area = insets;
            env::set_safe_area(insets);
            self.needs_frame.set(true);
        }
    }

    /// Also calls `request` whenever state changes need a frame, so a host can
    /// schedule one (a vsync callback). Replaces any earlier hook.
    pub fn on_frame_request(&self, request: impl Fn() + 'static) {
        let flag = self.needs_frame.clone();
        runtime::set_frame_requester(move || {
            flag.set(true);
            request();
        });
    }

    /// True when state changed or the window changed since the last frame.
    pub fn needs_frame(&self) -> bool {
        let now = (self.clock)();
        self.needs_frame.get()
            || runtime::has_work()
            || self.blink_due()
            || self.long_press_at().is_some_and(|t| now >= t)
    }

    /// Seconds until the app needs a frame with no input (the caret's next
    /// blink, a finger becoming a long press), or `None`. When [`needs_frame`](Self::needs_frame) is false
    /// after a frame, hosts set a timer for this long and then draw.
    pub fn wake_in(&self) -> Option<f64> {
        let at = match (self.ime.next_blink, self.long_press_at()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        at.map(|t| (t - (self.clock)()).max(0.0))
    }

    /// Runs the app's work without drawing: applies values sent from other
    /// threads, polls tasks that woke, and recomposes the components they
    /// changed. Hosts call it while there is no window to draw into (the app
    /// is in the background), so downloads, timers and saves keep going for
    /// as long as the system lets the process run. The next
    /// [`frame`](Self::frame) shows the result.
    pub fn tick(&mut self) {
        self.run_work();
    }

    /// Values sent from other threads, tasks that woke, then the components
    /// they invalidated. Tasks started by views that just appeared run in
    /// the next round.
    fn run_work(&mut self) {
        for _ in 0..4 {
            runtime::apply_sent();
            runtime::run_ready();
            let cx = &mut self.cx;
            runtime::recompose_with(|| apply_pending(cx));
            if !runtime::has_work() {
                break;
            }
        }
    }

    /// Recomposes what changed, lays out and paints. Logical pixels.
    pub fn frame(&mut self) -> DisplayList {
        self.needs_frame.set(false);
        // Values that are still animating move to this frame's time.
        crate::animation::begin_frame((self.clock)());
        self.run_work();
        // Layers that finished leaving go; new ones start moving.
        self.step_layers();
        apply_pending(&mut self.cx);
        self.sync_layers();
        // Pages that finished leaving go before layout.
        let navs_moving = self.step_navs();
        // Sheets take their detent's height before layout.
        let sheets_moving = self.step_sheets();
        self.place_in_safe_area();
        // Before layout, so lazy stacks build what the fling uncovers.
        self.step_fling();
        self.layout();
        // Clear of the keyboard; lazy rows then fill what that uncovers.
        self.reveal_focus();
        // Lazy stacks build the rows that now show; their sizes can move
        // other rows in or out, so repeat a few times.
        for _ in 0..4 {
            if !self.show_lazy_rows() {
                break;
            }
            apply_pending(&mut self.cx);
            self.layout();
        }
        // `scroll(..).scroll_offset(state)`: the state follows the offset,
        // and an offset the app set scrolls there.
        let offsets_moved = self.cx.tree.sync_scroll_states();
        self.place_layers();
        // Menus next to their buttons, now that both are laid out.
        self.place_popups();
        // After layout, which gives the actions' widths.
        let swipes_moving = self.step_swipes();
        // Before the refresh, whose Cupertino indicator sits in the bounce.
        let overscroll_moving = self.step_overscroll();
        let refresh_moving = self.step_refresh();
        let spinners_turning = self.step_spinners();
        // Views coming in and pictures of views going out.
        let transitions_moving = self
            .cx
            .tree
            .step_transitions(crate::animation::frame_time());
        self.fire_long_press();
        self.step_ripples();
        self.blink_caret();
        let mut list = DisplayList::new();
        // The theme's surface, light or dark.
        list.push(DrawCmd::Clear(crate::theme::app_colors().surface));
        self.paint_layers(&mut list);
        self.paint_magnifier(&mut list);
        self.paint_handles(&mut list);
        self.paint_menu(&mut list);
        list.snap_to_pixels(self.scale);
        self.sync_ime();
        // This frame shows what the last tap did: taps count again.
        self.tapped = false;
        if self.fling.is_some()
            || self.pending_press.is_some()
            || !self.ripples.is_empty()
            || self.layers_moving()
            || navs_moving
            || sheets_moving
            || swipes_moving
            || refresh_moving
            || overscroll_moving
            || spinners_turning
            || offsets_moved
            || crate::animation::any_moving()
            || transitions_moving
        {
            runtime::request_frame();
        }
        list
    }

    /// Shows a press that waited out the tap timeout, advances every ripple
    /// and hands this frame's ones to the paint pass.
    fn step_ripples(&mut self) {
        let now = (self.clock)();
        if let Some(p) = &self.pending_press {
            if now - p.time >= TAP_TIMEOUT {
                let p = self.pending_press.take().unwrap();
                self.start_ripple(p.node, p.origin, None);
            }
        }
        let look = crate::env::look();
        for r in &mut self.ripples {
            // Held at least as long as the ripple grows, so a quick tap
            // still shows.
            let out = r
                .released
                .is_some_and(|up| now >= fade_out_start(r.start, up));
            let (k, z) = press_spring(look, out);
            let goal = if out { 0.0 } else { 1.0 };
            let c = 2.0 * z * k.sqrt();
            // A long gap (no frames while nothing showed) is caught up, up to 1 s.
            let mut dt = (now - r.stepped).clamp(0.0, 1.0) as f32;
            while dt > 0.0 {
                let h = dt.min(1.0 / 240.0);
                r.velocity += (-k * (r.amount - goal) - c * r.velocity) * h;
                r.amount += r.velocity * h;
                dt -= h;
            }
            r.stepped = now;
        }
        let tree = &self.cx.tree;
        self.ripples.retain(|r| {
            let fading = r
                .released
                .is_none_or(|up| now < fade_out_start(r.start, up) + RIPPLE_FADE_OUT);
            // Only scales and shapes move on the spring.
            let springs =
                r.effect.scale.is_some() || r.effect.corner.is_some() || r.effect.lift.is_some();
            let springing = springs && (r.amount.abs() > 0.002 || r.velocity.abs() > 0.02);
            tree.contains(r.node) && tree.contains(r.target) && (fading || springing)
        });
        self.cx.tree.ink = self
            .ripples
            .iter()
            .map(|r| {
                let t = now - r.start;
                let grown = (t / RIPPLE_GROW).clamp(0.0, 1.0) as f32;
                let fade_in = (t / RIPPLE_FADE_IN).clamp(0.0, 1.0) as f32;
                let fade_out = r.released.map_or(1.0, |up| {
                    1.0 - ((now - fade_out_start(r.start, up)) / RIPPLE_FADE_OUT).clamp(0.0, 1.0)
                        as f32
                });
                Ink {
                    target: r.target,
                    origin: r.origin,
                    grow: fast_out_slow_in(grown),
                    travel: grown,
                    alpha: fade_in.min(fade_out),
                    amount: r.amount,
                    effect: r.effect,
                    color: r.color,
                }
            })
            .collect();
    }

    fn start_ripple(&mut self, node: NodeId, origin: (f32, f32), released: Option<f64>) {
        let now = (self.clock)();
        let tree = &self.cx.tree;
        let modifiers = tree.modifiers(node);
        let color = modifiers
            .iter()
            .rev()
            .find_map(|m| match *m {
                Modifier::Ripple(c) => Some(c),
                _ => None,
            })
            .unwrap_or(crate::theme::colors().on_surface);
        let effect = modifiers
            .iter()
            .rev()
            .find_map(|m| match *m {
                Modifier::Press(e) => Some(e),
                _ => None,
            })
            .unwrap_or_else(|| crate::view::PressEffect::platform(crate::env::look()));
        // The finger, from the target's corner rather than the node's.
        let target = tree.press_target(node).unwrap_or(node);
        let (f, t) = (tree.frame(node), tree.frame(target));
        let origin = (origin.0 + f.x - t.x, origin.1 + f.y - t.y);
        self.ripples.push(Ripple {
            node,
            target,
            origin,
            start: now,
            released,
            effect,
            color: effect.ripple_color.unwrap_or(color),
            amount: 0.0,
            velocity: 0.0,
            stepped: now,
        });
        self.repaint();
    }

    /// Lets the held ripple fade out, and drops a press not shown yet
    /// (`show_pending`: show it first, for a quick tap inside a scroll).
    fn release_press(&mut self, show_pending: bool) {
        let now = (self.clock)();
        if let Some(p) = self.pending_press.take() {
            if show_pending {
                self.start_ripple(p.node, p.origin, Some(now));
            }
        }
        for r in self.ripples.iter_mut().filter(|r| r.released.is_none()) {
            r.released = Some(now);
        }
        self.repaint();
    }

    /// The press of a tappable node with a ripple: at once, or after the tap
    /// timeout inside a scroll.
    fn press(&mut self, node: NodeId, x: f32, y: f32, in_scroll: bool) {
        let has_ripple = self
            .cx
            .tree
            .modifiers(node)
            .iter()
            .any(|m| matches!(m, Modifier::Ripple(_)));
        if !has_ripple {
            return;
        }
        let frame = self.cx.tree.frame(node);
        let origin = (x - frame.x, y - frame.y);
        if in_scroll {
            self.pending_press = Some(PendingPress {
                node,
                origin,
                time: (self.clock)(),
            });
            self.repaint();
        } else {
            self.start_ripple(node, origin, None);
        }
    }

    fn layout(&mut self) {
        for error in self
            .cx
            .tree
            .layout(self.root, Constraints::tight(self.size))
        {
            eprintln!("morpho layout: {error}");
        }
    }

    /// Asks every lazy stack to build the rows near what shows. True if any
    /// changed.
    fn show_lazy_rows(&mut self) -> bool {
        self.cx.lazies.retain(|l| l.strong_count() > 0);
        let hosts: Vec<_> = self.cx.lazies.iter().filter_map(|l| l.upgrade()).collect();
        let mut changed = false;
        for host in hosts {
            let node = host.node();
            if !self.cx.tree.contains(node) || !self.cx.tree.is_attached(node, self.root) {
                continue;
            }
            let axis = host.axis();
            let (start, end) = self.cx.tree.visible_range(node, axis, self.size);
            let scrolls = self.cx.tree.in_scroll(node, axis);
            changed |= host.show(start, end, scrolls, &mut self.cx);
        }
        changed
    }

    /// Moves a flinging scroll by the time since the last frame, slowing it
    /// down; stops at the content's end or once it is slow.
    fn step_fling(&mut self) {
        let Some(mut fling) = self.fling.take() else {
            return;
        };
        if !self.cx.tree.contains(fling.node) {
            return;
        }
        let now = (self.clock)();
        let dt = (now - fling.time).max(0.0) as f32;
        let decay = (-dt / FLING_TIME_CONSTANT).exp();
        let want = fling.velocity * FLING_TIME_CONSTANT * (1.0 - decay);
        let moved = self.cx.tree.scroll_by(fling.node, want);
        let hit_end = (moved - want).abs() > 0.01;
        if hit_end {
            // Its speed when it reached the edge carries it past and back,
            // from then: `moved` = v T (1 - e^(-t/T)) gives that moment.
            let left = (1.0 - moved / (fling.velocity * FLING_TIME_CONSTANT)).max(1e-6);
            let reached = fling.time - (FLING_TIME_CONSTANT * left.ln()) as f64;
            self.overscroll_absorb(fling.node, fling.velocity * left, reached);
            return;
        }
        fling.velocity *= decay;
        fling.time = now;
        if fling.velocity.abs() > FLING_STOP_SPEED {
            self.fling = Some(fling);
        }
    }

    /// Pads the root container by the safe area, unless the root view opts out.
    fn place_in_safe_area(&mut self) {
        let tree = &self.cx.tree;
        let ignores = tree.children(self.base).first().is_some_and(|&view| {
            tree.modifiers(view)
                .iter()
                .any(|m| matches!(m, Modifier::IgnoresSafeArea))
        });
        let insets = self.root_insets(ignores);
        self.fill_window(self.base, insets);
    }

    fn tappable_at(&self, x: f32, y: f32) -> Option<NodeId> {
        let tree = &self.cx.tree;
        // Padding written after `.clickable(..)` is outside it.
        self.hit(x, y, |id| {
            self.cx.tap_handler(id).is_some() && tree.press_area(id).contains(x, y)
        })
    }

    /// A finger or mouse button went down at (x, y), logical pixels.
    ///
    /// Touching a flinging scroll stops it, and that touch is not a tap.
    pub fn pointer_down(&mut self, x: f32, y: f32) {
        if let Some(action) = self.menu_at(x, y) {
            // An edit menu item: it runs on release, over the same item.
            self.ime.menu.pressed = Some(action);
            self.pressed = None;
            self.ime.pressed = None;
            self.pointer = None;
            self.repaint();
            return;
        }
        // Any other touch closes the edit menu; a tap on the caret may
        // reopen it.
        self.ime.menu.was_open = self.ime.menu.open;
        self.hide_menu();
        // A missed release: the sheet it held settles.
        self.sheet_drag_cancel();
        self.scrim_press = self.scrim_at(x, y);
        // A scroll springing back stops where it is, as a fling does.
        let caught = self.catch_overscroll(x, y);
        let stopped_fling = self.fling.take().is_some() || caught;
        self.pressed = if stopped_fling || self.tapped {
            None
        } else {
            self.tappable_at(x, y)
        };
        self.ime.pressed = if stopped_fling {
            None
        } else {
            self.field_at(x, y)
        };
        let scrolls = self.scrolls_at(x, y);
        // A second finger or a missed up: the old press is over.
        self.release_press(false);
        if self.touch_field(x, y) {
            // A selection handle: nothing under it is pressed.
            self.pressed = None;
            self.ime.pressed = None;
        }
        if self.swipe_down(x, y) {
            // It closed an open row: nothing under it is pressed.
            self.pressed = None;
            self.ime.pressed = None;
        }
        if self.slider_down(x, y) {
            // A slider takes taps and drags; what holds it does not.
            self.pressed = None;
            self.ime.pressed = None;
        }
        if !stopped_fling && self.view_touch_down(x, y) {
            self.pressed = None;
            self.ime.pressed = None;
            self.pointer = None;
            return;
        }
        if let Some(node) = self.pressed {
            self.press(node, x, y, !scrolls.is_empty());
        }
        self.pointer = Some(Pointer {
            start: (x, y),
            last: (x, y),
            scrolls,
            drag: None,
            slid: false,
            samples: Vec::new(),
        });
        self.edge_swipe_down(x, y);
    }

    /// The pointer moved while down. Past the touch slop it drags the
    /// innermost scroll along the movement's main direction that can move,
    /// and the pending tap is cancelled.
    pub fn pointer_move(&mut self, x: f32, y: f32) {
        if self.ime.menu.pressed.is_some() {
            return;
        }
        if self.view_touch_move(x, y) {
            return;
        }
        if self.drag_field(x, y) {
            return;
        }
        if self.edge_swipe_move(x, y) {
            return;
        }
        if self.sheet_drag_move(x, y) {
            return;
        }
        if self.slider_move(x, y) {
            return;
        }
        if self.swipe_move(x, y) {
            return;
        }
        let refreshable = self.refreshable_scrolls();
        let now = (self.clock)();
        // Before a drag starts: which scrolls under the finger can be
        // pulled past their start and their end.
        let overscrollable: Vec<(NodeId, bool, bool)> = match &self.pointer {
            Some(p) if p.drag.is_none() => p
                .scrolls
                .iter()
                .map(|&s| {
                    (
                        s,
                        self.can_overscroll(s, true),
                        self.can_overscroll(s, false),
                    )
                })
                .collect(),
            _ => Vec::new(),
        };
        let Some(p) = &mut self.pointer else {
            return;
        };
        if p.drag.is_none() {
            let (dx, dy) = (x - p.start.0, y - p.start.1);
            if dx.hypot(dy) < TOUCH_SLOP {
                return;
            }
            p.slid = true;
            let axis = if dy.abs() >= dx.abs() {
                Axis::Vertical
            } else {
                Axis::Horizontal
            };
            let tree = &self.cx.tree;
            let can_scroll = |s: NodeId| {
                tree.scroll_axis(s) == Some(axis)
                    && (tree.max_scroll(s) > 0.0
                            // A pull to refresh, even when the content fits.
                            || (axis == Axis::Vertical && dy > 0.0 && refreshable.contains(&s)))
            };
            // The innermost that can still move this way (a text area at
            // its end hands the drag to the page), else the innermost that
            // can be pulled past its edge this way, else the innermost.
            let forward = if axis == Axis::Vertical { dy } else { dx } < 0.0;
            let can_move = |s: NodeId| {
                let at = tree.scroll_offset(s);
                if forward {
                    at < tree.max_scroll(s)
                } else {
                    // At the top, a pull to refresh still takes it.
                    at > 0.0 || (axis == Axis::Vertical && refreshable.contains(&s))
                }
            };
            let target = p
                .scrolls
                .iter()
                .copied()
                .find(|&s| can_scroll(s) && can_move(s))
                .or_else(|| {
                    overscrollable
                        .iter()
                        .find(|&&(s, start, end)| {
                            tree.scroll_axis(s) == Some(axis) && if forward { end } else { start }
                        })
                        .map(|&(s, _, _)| s)
                })
                .or_else(|| p.scrolls.iter().copied().find(|&s| can_scroll(s)));
            let Some(node) = target else {
                return;
            };
            p.drag = Some((node, axis));
            p.last = (x, y);
            self.pressed = None;
            self.ime.pressed = None;
            // A drag is not a press: a waiting press never shows and a
            // shown ripple fades (fields, as `p` still borrows the pointer).
            self.pending_press = None;
            for r in self.ripples.iter_mut().filter(|r| r.released.is_none()) {
                r.released = Some(now);
            }
        }
        let Some((node, axis)) = p.drag else {
            return;
        };
        let along = |(x, y): (f32, f32)| match axis {
            Axis::Vertical => y,
            Axis::Horizontal => x,
        };
        // Moving the finger down moves the content down: the offset shrinks.
        let delta = along(p.last) - along((x, y));
        p.last = (x, y);
        p.samples.push((now, along((x, y))));
        p.samples.retain(|(t, _)| now - t <= VELOCITY_WINDOW);
        // Material's pull to refresh takes the top, unless the scroll is
        // already pulled past an edge.
        if axis == Axis::Vertical && !self.pulled(node) && self.refresh_drag(node, delta) {
            return;
        }
        self.overscroll_drag(node, delta);
    }

    /// The pointer was released. A tap fires when it is released over the
    /// same control it went down on and did not drag; a fast drag flings.
    pub fn pointer_up(&mut self, x: f32, y: f32) {
        if let Some(action) = self.ime.menu.pressed.take() {
            self.repaint();
            if self.menu_at(x, y) == Some(action) {
                if let Some(session) = self.ime_session() {
                    self.edit_action(session, action);
                }
            }
            return;
        }
        if self.view_touch_end(Some((x, y))) {
            return;
        }
        // Whatever the touch became, what it pulled past an edge or caught
        // springs back; a drag that pulled does not fling.
        let held = self
            .pointer
            .as_ref()
            .and_then(|p| p.drag)
            .map(|(node, _)| node);
        let pulled = self.overscroll_release(held);
        if self.edge_swipe_up(x) {
            return;
        }
        if self.sheet_drag_up() {
            self.scrim_press = None;
            return;
        }
        if self.swipe_up() || self.slider_up(x, y) {
            self.pointer = None;
            self.pressed = None;
            self.ime.pressed = None;
            self.release_press(false);
            return;
        }
        if let Some(id) = self.scrim_press.take() {
            // A tap on a modal layer's scrim, not a drag across it.
            let slid = self.pointer.as_ref().is_some_and(|p| p.slid);
            if !slid && self.scrim_at(x, y) == Some(id) {
                self.dismiss_layer(id);
            }
        }
        if self.release_field() {
            // A long press or handle drag ended: not a tap.
            self.pointer = None;
            self.pressed = None;
            self.ime.pressed = None;
            self.release_press(false);
            return;
        }
        let mut dragged = false;
        let mut slid = false;
        if let Some(p) = self.pointer.take() {
            slid = p.slid;
            if let Some((node, _)) = p.drag {
                dragged = true;
                if !self.refresh_release(node) && !pulled {
                    self.start_fling(node, &p.samples);
                }
            }
        }
        if dragged && self.ime.menu.was_open {
            // A scroll hid the edit menu; it comes back where the
            // selection is now.
            self.show_menu();
        }
        self.release_press(true);
        // A tap on a field focuses it; a tap on nothing tappable ends focus.
        // A finger that slid over nothing (a page too short to scroll) did
        // not tap: the keyboard stays.
        let field = self.ime.pressed.take();
        if !dragged {
            match field.filter(|&f| self.field_at(x, y) == Some(f)) {
                Some(node) => self.tap_field(node, x, y),
                None if self.pressed.is_none() && !slid => self.blur(),
                None => {}
            }
        }
        let Some(pressed) = self.pressed.take() else {
            return;
        };
        if self.tappable_at(x, y) != Some(pressed) {
            return;
        }
        if let Some(handler) = self.cx.tap_handler(pressed).cloned() {
            (handler.borrow_mut())();
            // A tap on a row's action closes the row.
            self.close_swipes();
            self.tapped = true;
            self.repaint();
        }
    }

    /// The system took the pointer (a gesture elsewhere). A drag stops where
    /// it is.
    pub fn pointer_cancel(&mut self) {
        self.view_touch_end(None);
        self.overscroll_release(None);
        self.edge_swipe_cancel();
        self.swipe_cancel();
        self.slider_cancel();
        self.sheet_drag_cancel();
        self.ime.touch = None;
        self.scrim_press = None;
        if self.ime.menu.pressed.take().is_some() {
            self.repaint();
        }
        self.pressed = None;
        self.ime.pressed = None;
        self.pointer = None;
        self.release_press(false);
    }

    /// A mouse wheel or touchpad turned over (x, y). `lines` are wheel
    /// notches (positive = up / left, as winit reports them); `pixels` are
    /// logical pixels from a touchpad, same signs.
    pub fn wheel(&mut self, x: f32, y: f32, lines: (f32, f32), pixels: (f32, f32)) {
        let dx = -(lines.0 * WHEEL_LINE + pixels.0);
        let dy = -(lines.1 * WHEEL_LINE + pixels.1);
        self.fling = None;
        let scrolls = self.scrolls_at(x, y);
        let mut moved = false;
        for (axis, delta) in [(Axis::Vertical, dy), (Axis::Horizontal, dx)] {
            if delta == 0.0 {
                continue;
            }
            let tree = &mut self.cx.tree;
            if let Some(&node) = scrolls
                .iter()
                .find(|&&s| tree.scroll_axis(s) == Some(axis) && tree.max_scroll(s) > 0.0)
            {
                moved |= tree.scroll_by(node, delta) != 0.0;
            }
        }
        if moved {
            self.repaint();
        }
    }

    /// The release speed from the last samples, in scroll offset terms.
    fn start_fling(&mut self, node: NodeId, samples: &[(f64, f32)]) {
        let (Some(first), Some(last)) = (samples.first(), samples.last()) else {
            return;
        };
        // Held still, then released: the drag ends where it is.
        if (self.clock)() - last.0 > FLING_MAX_PAUSE {
            return;
        }
        let dt = (last.0 - first.0) as f32;
        if dt <= 0.0 {
            return;
        }
        let velocity = -(last.1 - first.1) / dt;
        if velocity.abs() > FLING_STOP_SPEED {
            self.fling = Some(Fling {
                node,
                velocity,
                time: (self.clock)(),
            });
            self.repaint();
        }
    }

    /// A scroll offset or a ripple changed: only a repaint is needed.
    fn repaint(&mut self) {
        self.needs_frame.set(true);
        runtime::request_frame();
    }

    /// Replaces the clock that times drags and flings (tests).
    #[cfg(test)]
    pub(crate) fn set_clock(&mut self, clock: impl Fn() -> f64 + 'static) {
        self.clock = Box::new(clock);
    }
}

/// A ripple starts fading once released and fully grown.
fn fade_out_start(start: f64, released: f64) -> f64 {
    released.max(start + RIPPLE_GROW)
}

/// Material's standard easing, `cubic-bezier(0.4, 0, 0.2, 1)`.
fn fast_out_slow_in(x: f32) -> f32 {
    Curve::STANDARD.apply(x)
}

impl Drop for App {
    /// Tears the views down, so their tasks end with the app. The runtime
    /// outlives it: an Android activity can be closed and opened again in
    /// the same process.
    fn drop(&mut self) {
        // A panic may have left views half updated: do not run them again.
        if std::thread::panicking() {
            return;
        }
        if let Some(teardown) = self.teardown.take() {
            teardown(&mut self.cx);
        }
    }
}

mod accessibility;
mod ime;
mod layers;
mod magnifier;
mod menu;
mod navigate;
mod overscroll;
mod popup;
mod refresh;
mod select;
mod sheets;
mod slider;
mod spinner;
mod stacks;
mod swipe;
mod touch;

pub use select::TextGestures;
#[cfg(test)]
mod controls_tests;
#[cfg(test)]
mod dialog_tests;
#[cfg(test)]
mod input_tests;
#[cfg(test)]
mod layer_tests;
#[cfg(test)]
mod list_tests;
#[cfg(test)]
mod menu_tests;
#[cfg(test)]
mod overscroll_tests;
#[cfg(test)]
mod picker_tests;
#[cfg(test)]
mod provide_tests;
#[cfg(test)]
mod sheet_tests;
#[cfg(test)]
mod slider_tests;
#[cfg(test)]
mod stack_tests;
#[cfg(test)]
mod tab_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tick_tests;
#[cfg(test)]
mod touch_tests;
