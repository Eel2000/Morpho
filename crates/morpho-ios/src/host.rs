//! The running app and what the UIKit classes in [`crate::view`] call.
//! Everything happens on the main thread.

use crate::gpu::Gpu;
use crate::view::{MorphoSceneObserver, MorphoView, MorphoViewController};
use crate::PROTOCOL_VERSION;
use morpho_core::app::App;
use morpho_core::layout::Insets;
use morpho_core::view::IntoRoot;
use morpho_core::Size;
use morpho_skia::{PixelFormat, Renderer};
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_core_foundation::CGRect;
use objc2_foundation::NSString;
use objc2_quartz_core::CAMetalLayer;
use objc2_ui_kit::{UIScreen, UIWindow, UIWindowScene};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::Once;

/// Application states passed to [`lifecycle`].
pub mod lifecycle {
    /// Active and in front: draw.
    pub const ACTIVE: i32 = 0;
    /// Visible but not taking input (Control Center, an alert, the app switcher).
    pub const INACTIVE: i32 = 1;
    /// Not visible: no frames until the app is active again.
    pub const BACKGROUND: i32 = 2;
}

struct Host {
    ui: App,
    renderer: Renderer,
    gpu: Option<Gpu>,
    /// Pixels per point (`UIScreen.scale`).
    scale: f32,
    /// Redraw even if the app has nothing to recompose (new size, resume…).
    dirty: bool,
}

/// UIKit objects the app keeps for its lifetime.
struct Ui {
    _window: Retained<UIWindow>,
    _observer: Retained<MorphoSceneObserver>,
}

// The view and the background flag live outside HOST because state changes
// request frames while the host is borrowed (a tap handler runs inside
// `pointer_up`).
thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static VIEW: RefCell<Option<Retained<MorphoView>>> = const { RefCell::new(None) };
    static IN_BACKGROUND: Cell<bool> = const { Cell::new(false) };
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

fn with_host<R>(f: impl FnOnce(&mut Host) -> R) -> Option<R> {
    HOST.with_borrow_mut(|h| h.as_mut().map(f))
}

/// Restarts the view's display link, unless the app is in the background.
fn request_frame() {
    if IN_BACKGROUND.get() {
        return;
    }
    VIEW.with_borrow(|v| {
        if let Some(v) = v {
            v.wake();
        }
    });
}

/// A task woke or a value was sent from another thread: schedule a frame,
/// or in the background, where there are none, run that work now. The next
/// frame shows the result.
fn wake() {
    if IN_BACKGROUND.get() {
        with_host(|h| h.ui.tick());
    } else {
        request_frame();
    }
}

/// Marks the host for a redraw and schedules a frame.
fn invalidate() {
    with_host(|h| h.dirty = true);
    request_frame();
}

/// `morpho_start`: builds the app, its window and view controller in
/// `window_scene`. Returns [`PROTOCOL_VERSION`] for the Swift side to check.
///
/// # Safety
/// `window_scene` must be a `UIWindowScene`; call on the main thread.
pub unsafe fn start<A: IntoRoot>(window_scene: *mut c_void, app: impl FnOnce() -> A) -> i32 {
    install_panic_hook();
    install_logging();
    let mtm = MainThreadMarker::new().expect("morpho_start must be called on the main thread");
    // SAFETY: the caller passes a UIWindowScene, alive during this call.
    let scene = unsafe { &*window_scene.cast::<UIWindowScene>() };

    set_paths();
    let renderer = Renderer::new();
    let mut ui = App::new(app().into_root(), renderer.text());
    ui.set_text_gestures(morpho_core::app::TextGestures::Ios);
    ui.on_frame_request(request_frame);
    crate::wake::install_wake_hook(wake);
    HOST.set(Some(Host {
        ui,
        renderer,
        gpu: Gpu::new(),
        scale: 1.0,
        dirty: true,
    }));

    let window = UIWindow::initWithWindowScene(mtm.alloc(), scene);
    let controller = MorphoViewController::new(mtm);
    window.setRootViewController(Some(&controller));
    window.makeKeyAndVisible();
    UI.set(Some(Ui {
        _window: window,
        _observer: MorphoSceneObserver::register(mtm),
    }));
    request_frame();
    PROTOCOL_VERSION
}

pub(crate) fn screen_bounds(mtm: MainThreadMarker) -> CGRect {
    #[allow(deprecated)]
    UIScreen::mainScreen(mtm).bounds()
}

/// The app's folders (docs/app-basics.md §8). iOS gives every app its
/// sandbox container as `HOME` (what `NSHomeDirectory` reads) and its own
/// temp folder as `TMPDIR`.
fn set_paths() {
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    morpho_core::paths::set(morpho_core::paths::Dirs {
        data: home.join("Library/Application Support"),
        cache: home.join("Library/Caches"),
        temp: std::env::temp_dir(),
    });
}

pub(crate) fn set_view(view: Retained<MorphoView>) {
    VIEW.set(Some(view));
    invalidate();
}

pub(crate) fn configure_layer(layer: &CAMetalLayer) {
    with_host(|h| {
        if let Some(gpu) = &h.gpu {
            gpu.configure(layer);
        }
    });
}

/// The view's size in points and the screen scale.
pub(crate) fn resize(width: f32, height: f32, scale: f32) {
    with_host(|h| {
        h.scale = scale.max(0.1);
        h.ui.resize(Size::new(width, height));
    });
    invalidate();
}

/// Light or dark, as the system is set.
pub(crate) fn appearance(dark: bool) {
    use morpho_core::theme::Appearance;
    with_host(|h| {
        h.ui.set_appearance(if dark {
            Appearance::Dark
        } else {
            Appearance::Light
        })
    });
    invalidate();
}

/// The text size the user chose (Dynamic Type), as a factor.
pub(crate) fn font_scale(scale: f32) {
    with_host(|h| h.ui.set_font_scale(scale));
    invalidate();
}

#[link(name = "UIKit", kind = "framework")]
extern "C" {
    fn UIAccessibilityIsReduceMotionEnabled() -> objc2::runtime::Bool;
}

/// Reads Settings > Accessibility > Motion > Reduce Motion and passes it to
/// the app (it changes no trait, so it is read again when the scene
/// becomes active).
pub(crate) fn report_reduce_motion() {
    // SAFETY: a plain UIKit query without arguments, on the main thread.
    let reduce = unsafe { UIAccessibilityIsReduceMotionEnabled() }.as_bool();
    if reduce != morpho_core::animation::reduce_motion() {
        with_host(|h| h.ui.set_reduce_motion(reduce));
        invalidate();
    }
}

/// Whether the app is dark: the system's appearance unless the app's theme
/// forces one.
pub(crate) fn dark() -> bool {
    morpho_core::theme::appearance() == morpho_core::theme::Appearance::Dark
}

/// Status bar, home indicator and cutouts, in points.
pub(crate) fn safe_area(left: f32, top: f32, right: f32, bottom: f32) {
    with_host(|h| h.ui.set_safe_area(Insets::new(left, top, right, bottom)));
    invalidate();
}

/// What VoiceOver reads (points).
pub(crate) fn accessibility_nodes() -> Vec<morpho_core::accessibility::AccessibilityNode> {
    HOST.with_borrow(|h| h.as_ref().map(|h| h.ui.accessibility_nodes()))
        .unwrap_or_default()
}

/// VoiceOver's double tap on node `id`.
pub(crate) fn accessibility_action(id: u64) -> bool {
    let done = with_host(|h| {
        h.ui.accessibility_action(
            id,
            morpho_core::accessibility::AccessibilityAction::Activate,
        )
    })
    .unwrap_or(false);
    flush_ime();
    if needs_frame() {
        request_frame();
    }
    done
}

/// One finger, in points.
pub(crate) fn touch(phase: i32, x: f32, y: f32) {
    use crate::view::phase;
    // A touch may move the selection: when it lifts (a tap), or while it
    // is down (a long press, a handle drag). The keyboard hears
    // `selectionWillChange` as the finger goes down, while the editor still
    // holds the old selection, and `selectionDidChange` once it lifts.
    if phase == phase::DOWN {
        crate::input::begin_touch();
    }
    with_host(|h| match phase {
        phase::DOWN => h.ui.pointer_down(x, y),
        phase::MOVE => h.ui.pointer_move(x, y),
        phase::UP => h.ui.pointer_up(x, y),
        _ => h.ui.pointer_cancel(),
    });
    if phase != phase::DOWN && phase != phase::MOVE {
        flush_ime();
        crate::input::end_touch();
    }
    if needs_frame() {
        request_frame();
    }
}

pub(crate) fn cancel_touch() {
    let view = VIEW.with_borrow(|v| v.clone());
    if let Some(v) = view {
        v.cancel_touch();
    }
}

/// See [`lifecycle`]. Nothing is drawn in the background; becoming active
/// redraws.
pub(crate) fn lifecycle(state: i32) {
    IN_BACKGROUND.set(state == lifecycle::BACKGROUND);
    match state {
        lifecycle::ACTIVE => invalidate(),
        lifecycle::BACKGROUND => {
            with_host(|h| h.ui.pointer_cancel());
        }
        _ => {}
    }
}

/// Whether the display link should keep running.
pub(crate) fn needs_frame() -> bool {
    !IN_BACKGROUND.get() && with_host(|h| h.dirty || h.ui.needs_frame()).unwrap_or(false)
}

/// The display link stops: if the app wants a frame later with no input
/// (the caret's blink), wake it then on the main queue.
pub(crate) fn sleep() {
    if IN_BACKGROUND.get() {
        return;
    }
    if let Some(seconds) = with_host(|h| h.ui.wake_in()).flatten() {
        crate::wake::after(seconds, request_frame);
    }
}

/// The height of the keyboard over the bottom of the view, in points.
pub(crate) fn keyboard_inset(bottom: f32) {
    with_host(|h| h.ui.set_keyboard_inset(bottom));
    request_frame();
}

/// The focused field as the keyboard sees it.
pub(crate) fn ime_snapshot() -> Option<morpho_core::edit::ImeSnapshot> {
    with_host(|h| h.ui.ime_snapshot()).flatten()
}

pub(crate) fn ime_caret_at(session: u64, pos: usize) -> Option<morpho_core::Rect> {
    with_host(|h| h.ui.ime_caret_at(session, pos)).flatten()
}

pub(crate) fn ime_position_by_rows(session: u64, pos: usize, rows: isize) -> Option<usize> {
    with_host(|h| h.ui.ime_position_by_rows(session, pos, rows)).flatten()
}

/// Whether the field can undo and redo, for the input view's undo manager.
pub(crate) fn ime_history(session: u64) -> Option<(bool, bool)> {
    with_host(|h| {
        h.ui.with_ime_editor(session, |e| (e.can_undo(), e.can_redo()))
    })
    .flatten()
}

pub(crate) fn ime_position_at(session: u64, x: f32, y: f32) -> Option<usize> {
    with_host(|h| h.ui.ime_position_at(session, x, y)).flatten()
}

/// Builds a command from the focused editor (for unit conversions) and
/// applies it. False if `session` ended.
pub(crate) fn ime_command(
    session: u64,
    build: impl FnOnce(&morpho_core::edit::Editor) -> Option<morpho_core::edit::Command>,
) -> bool {
    let done = with_host(|h| {
        let command = h.ui.with_ime_editor(session, build).flatten()?;
        Some(h.ui.ime_command(session, command))
    })
    .flatten()
    .unwrap_or(false);
    request_frame();
    done
}

/// The return key in a single-line field.
pub(crate) fn ime_action(session: u64) {
    with_host(|h| h.ui.ime_action(session));
    // `Next` focuses the next field now: hand its input view the keyboard
    // before returning, or keys typed before the next frame reach the old
    // view, whose session has ended, and are lost.
    flush_ime();
    request_frame();
}

/// An edit menu item chosen on the system menu.
pub(crate) fn edit_action(session: u64, action: morpho_core::edit::EditAction) {
    with_host(|h| h.ui.edit_action(session, action));
    flush_ime();
    request_frame();
}

/// What the edit menu can do now (`canPerformAction:withSender:`).
pub(crate) fn edit_actions() -> Vec<morpho_core::edit::EditAction> {
    with_host(|h| h.ui.edit_actions()).unwrap_or_default()
}

/// The clipboard's text, read for Paste.
pub(crate) fn ime_paste(session: u64, text: String) {
    with_host(|h| h.ui.ime_paste(session, text));
    flush_ime();
    request_frame();
}

pub(crate) fn set_clipboard_has_text(has_text: bool) {
    with_host(|h| h.ui.set_clipboard_has_text(has_text));
}

/// The system menu went away (an item was chosen, or a touch elsewhere).
pub(crate) fn edit_menu_dismissed() {
    with_host(|h| h.ui.edit_menu_dismissed());
}

/// Hands the app's keyboard requests to the input views, with the host not
/// borrowed (UIKit calls back synchronously).
pub(crate) fn flush_ime() {
    let requests = with_host(|h| h.ui.take_ime_requests()).unwrap_or_default();
    if requests.is_empty() {
        return;
    }
    let view = VIEW.with_borrow(|v| v.clone());
    if let Some(view) = view {
        crate::input::apply(requests, &view);
    }
}

/// Runs a frame and presents it on `layer`.
pub(crate) fn render(layer: &CAMetalLayer) {
    with_host(|h| {
        h.dirty = false;
        h.ui.set_scale(h.scale);
        let list = h.ui.frame();
        let Host {
            renderer,
            gpu,
            scale,
            ..
        } = h;
        let Some(gpu) = gpu else {
            return;
        };
        gpu.present(layer, |pixels, width, height, row_bytes| {
            renderer.render_into(
                &list,
                width,
                height,
                *scale,
                PixelFormat::Bgra8,
                pixels,
                row_bytes,
            )
        });
    });
}

unsafe extern "C" {
    /// Foundation's logger: the unified log, readable in Console.app or with
    /// `xcrun simctl spawn booted log stream`.
    fn NSLog(format: *const NSString, ...);
}

/// The unified log's subsystem for this app: its bundle ID.
static SUBSYSTEM: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Sends `log` records to the unified log (subsystem: the bundle ID,
/// category: the record's target), and stdout and stderr there too under the
/// `stdout` category, as on Android: iOS discards them outside the simulator
/// console. Once per process.
fn install_logging() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let level = if cfg!(debug_assertions) {
            log::LevelFilter::Debug
        } else {
            log::LevelFilter::Info
        };
        let subsystem = SUBSYSTEM.get_or_init(|| {
            objc2_foundation::NSBundle::mainBundle()
                .bundleIdentifier()
                .map(|id| id.to_string())
                .unwrap_or_else(|| "dev.morpho".into())
        });
        let _ = oslog::OsLogger::new(subsystem).level_filter(level).init();
        redirect_stdio(subsystem.clone());
    });
}

/// Points file descriptors 1 and 2 at a pipe and copies its lines to the
/// unified log from a background thread.
fn redirect_stdio(subsystem: String) {
    use std::io::{BufRead, BufReader};
    use std::os::fd::AsRawFd;

    unsafe extern "C" {
        fn dup2(from: i32, to: i32) -> i32;
    }
    let Ok((reader, writer)) = std::io::pipe() else {
        return;
    };
    // SAFETY: replaces 1 and 2 with the pipe's write end, which stays open
    // for the life of the process (forgotten below).
    unsafe {
        dup2(writer.as_raw_fd(), 1);
        dup2(writer.as_raw_fd(), 2);
    }
    std::mem::forget(writer);
    let spawned = std::thread::Builder::new()
        .name("morpho-stdio".into())
        .spawn(move || {
            let log = oslog::OsLog::new(&subsystem, "stdout");
            for line in BufReader::new(reader).split(b'\n').map_while(Result::ok) {
                log.default(&String::from_utf8_lossy(&line));
            }
        });
    if spawned.is_err() {
        log_error("Morpho: could not start the stdout thread");
    }
}

/// Errors and panics: the unified log at fault level, under the app's
/// subsystem once logging is set up, else through NSLog.
fn log_error(message: &str) {
    if let Some(subsystem) = SUBSYSTEM.get() {
        oslog::OsLog::new(subsystem, "Morpho").fault(message);
        return;
    }
    let format = NSString::from_str("%@");
    let text = NSString::from_str(message);
    // SAFETY: "%@" takes one object argument.
    unsafe { NSLog(&*format, &*text as *const NSString) };
}

/// Panics abort at the C boundary; send the message and a backtrace to the
/// unified log first, like the Logcat hook on Android.
fn install_panic_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let backtrace = std::backtrace::Backtrace::force_capture();
            log_error(&format!("Morpho: {info}\n{backtrace}"));
            previous(info);
        }));
    });
}
