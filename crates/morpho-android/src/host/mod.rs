//! The running app, and what the activity calls on it through JNI
//! (everything on the main thread). This module holds the app's state,
//! creates and destroys it; each kind of call has its own module:
//!
//! - [`frame`]: frames from the choreographer and the window to draw into;
//! - [`wake`]: waking the main thread from other threads;
//! - [`system`]: density, system bars, appearance, text size, reduced motion;
//! - [`touch`]: fingers;
//! - [`ime`]: the keyboard; [`back`]: the back button and gesture;
//! - [`a11y`]: TalkBack; [`lifecycle`]: the activity's state;
//! - [`paths`]: the app's folders; [`platform`]: calls for plugin crates;
//! - [`logging`] and [`debug`]: Logcat, panics, waiting for a debugger.

mod a11y;
mod back;
mod debug;
mod frame;
mod ime;
mod lifecycle;
mod logging;
mod paths;
pub mod platform;
mod system;
mod touch;
mod wake;

pub use a11y::{accessibility_action, accessibility_enabled, accessibility_nodes};
pub use back::pressed as back;
pub use frame::{surface_changed, surface_destroyed};
pub use ime::{ime_config, ime_edit, ime_state, ime_text, keyboard_inset};
pub use lifecycle::lifecycle;
pub use system::{appearance, density, insets, locale};
pub use touch::touch;

use frame::request_frame;
use logging::log_error;

use super::PROTOCOL_VERSION;
use jni_sys::{jobject, JNIEnv};
use morpho_core::app::App;
use morpho_core::view::IntoRoot;
use morpho_skia::Renderer;
use ndk::native_window::NativeWindow;
use std::cell::{Cell, RefCell};
use std::sync::Once;

/// The running app. Everything happens on the main thread: JNI calls from
/// the activity and choreographer callbacks alike.
struct Host {
    ui: App,
    renderer: Renderer,
    window: Option<NativeWindow>,
    /// Device pixels per logical pixel (`DisplayMetrics.density`).
    scale: f32,
    /// System bars and cutouts, device pixels: left, top, right, bottom.
    insets: [i32; 4],
    /// Redraw even if the app has nothing to recompose (new size, density…).
    dirty: bool,
}

// FRAME_POSTED and HAS_WINDOW live outside HOST because state changes
// request frames while the host is borrowed (a tap handler runs inside
// `pointer_up`). The initialisers are const; the lint misfires on them.
#[allow(clippy::missing_const_for_thread_local)]
mod tls {
    use super::{Cell, Host, RefCell};
    thread_local! {
        pub(super) static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
        pub(super) static FRAME_POSTED: Cell<bool> = const { Cell::new(false) };
        pub(super) static WAKE_POSTED: Cell<bool> = const { Cell::new(false) };
        pub(super) static HAS_WINDOW: Cell<bool> = const { Cell::new(false) };
    }
}
use tls::{FRAME_POSTED, HAS_WINDOW, HOST, WAKE_POSTED};

fn with_host(f: impl FnOnce(&mut Host)) {
    HOST.with_borrow_mut(|host| {
        if let Some(host) = host {
            f(host);
        }
    });
}

/// Marks the host for a redraw and schedules a frame.
fn invalidate() {
    with_host(|host| host.dirty = true);
    request_frame();
}

/// `nativeCreate`: builds the app. Returns [`PROTOCOL_VERSION`] for the
/// Kotlin side to check.
///
/// # Safety
/// `env` and `context` must be the live JNI env and an `android.content.Context`.
pub unsafe fn create<A: IntoRoot>(
    env: *mut JNIEnv,
    context: jobject,
    app: impl FnOnce() -> A,
    density: f32,
) -> i32 {
    logging::install_panic_hook();
    logging::install_logging();
    // SAFETY: guaranteed by the caller.
    unsafe { init_android_context(env, context) };
    // SAFETY: `env` is the live env of the main thread.
    unsafe { ime::init(env) };
    // SAFETY: as above.
    unsafe { back::init(env) };
    // SAFETY: as above.
    unsafe { a11y::init(env) };
    // SAFETY: as above; `context` is the live Context.
    unsafe { paths::init(env, context) };
    debug::wait_if_requested();
    let renderer = Renderer::new();
    let ui = App::new(app().into_root(), renderer.text());
    ui.on_frame_request(request_frame);
    wake::install_wake_hook();
    HOST.set(Some(Host {
        ui,
        renderer,
        window: None,
        scale: density.max(0.1),
        insets: [0; 4],
        dirty: true,
    }));
    PROTOCOL_VERSION
}

/// `nativeDestroy`: the activity is gone; drop the app. A frame callback
/// still in flight finds no host and does nothing.
pub fn destroy() {
    HAS_WINDOW.set(false);
    HOST.set(None);
}

/// Gives crates that call Android APIs the `JavaVM` and the application
/// `Context` through [`ndk_context`], once per process (the activity may
/// be created again; the application outlives it).
///
/// # Safety
/// `env` and `context` must be the live JNI env and an `android.content.Context`.
unsafe fn init_android_context(env: *mut JNIEnv, context: jobject) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: `env` is live; GetJavaVM and NewGlobalRef are always
        // present in the JNI function table.
        unsafe {
            let functions = &**env;
            let mut vm = std::ptr::null_mut();
            if (functions.GetJavaVM.unwrap())(env, &mut vm) != 0 || vm.is_null() {
                log_error("Morpho: GetJavaVM failed; ndk-context is not set");
                return;
            }
            // A global reference keeps the Context valid on every thread.
            let global = (functions.NewGlobalRef.unwrap())(env, context);
            ndk_context::initialize_android_context(vm.cast(), global.cast());
        }
    });
}
