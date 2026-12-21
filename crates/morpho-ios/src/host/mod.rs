//! The running app, and what the UIKit classes call on it (everything on
//! the main thread). This module holds the app's state and starts it; each
//! kind of call has its own module:
//!
//! - [`frame`]: the view's size, drawing each frame, the display link;
//! - [`system`]: the screen, folders, light or dark, text size, reduced
//!   motion, safe area, keyboard;
//! - [`touch`]: fingers;
//! - [`text_input`]: the keyboard and the edit menu;
//! - [`accessibility`]: VoiceOver;
//! - [`lifecycle`]: active, inactive, background;
//! - [`logging`]: the unified log and panics.

pub(crate) mod accessibility;
pub(crate) mod frame;
pub mod lifecycle;
mod logging;
pub(crate) mod system;
pub(crate) mod text_input;
pub(crate) mod touch;

use crate::gpu::Gpu;
use crate::view::{MorphoSceneObserver, MorphoView, MorphoViewController};
use crate::PROTOCOL_VERSION;
use morpho_core::app::App;
use morpho_core::view::IntoRoot;
use morpho_skia::Renderer;
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_ui_kit::{UIViewController, UIWindow, UIWindowScene};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;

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
    window: Retained<UIWindow>,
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
    logging::install_panic_hook();
    logging::install_logging();
    let mtm = MainThreadMarker::new().expect("morpho_start must be called on the main thread");
    // SAFETY: the caller passes a UIWindowScene, alive during this call.
    let scene = unsafe { &*window_scene.cast::<UIWindowScene>() };

    system::set_paths();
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
        window,
        _observer: MorphoSceneObserver::register(mtm),
    }));
    request_frame();
    PROTOCOL_VERSION
}

/// Calls `f` with the view controller that is in front, to present another
/// over the app (docs/hosts.md §11): the app's own, or the last one
/// presented over it. `None` off the main thread, or before the app starts.
pub fn with_view_controller<R>(f: impl FnOnce(&UIViewController) -> R) -> Option<R> {
    let mut front = UI.with_borrow(|ui| ui.as_ref()?.window.rootViewController())?;
    while let Some(over) = front.presentedViewController() {
        front = over;
    }
    Some(f(&front))
}

pub(crate) fn set_view(view: Retained<MorphoView>) {
    VIEW.set(Some(view));
    invalidate();
}
