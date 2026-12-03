//! Waking the main thread from any thread, through the main dispatch queue
//! (docs/architecture.md §11, "UI executor").
//!
//! The Rust iOS host (progress.md, "iOS host in Rust") calls
//! [`install_wake_hook`] on the main thread after building its `App`, with a
//! function that requests a frame (starts its `CADisplayLink`). Tasks woken
//! on other threads and values sent with `StateSender` then reach the app.
//!
//! Not run yet: the current Swift host shows the M0 scene and has no `App`.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

#[allow(non_upper_case_globals)]
extern "C" {
    /// The main queue; `dispatch_get_main_queue()` is a macro for its
    /// address. libdispatch is part of libSystem.
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
}

/// A wake-up is already queued on the main queue: later ones are folded
/// into it.
static PENDING: AtomicBool = AtomicBool::new(false);

extern "C" fn on_main(context: *mut c_void) {
    PENDING.store(false, Ordering::Release);
    // SAFETY: `context` is the `fn()` passed to `install_wake_hook`.
    let request_frame: fn() = unsafe { std::mem::transmute::<*mut c_void, fn()>(context) };
    request_frame();
}

/// Points the runtime's wake hook at the main dispatch queue: any thread
/// can then get `request_frame` called on the main thread. Call it on the
/// main thread.
pub fn install_wake_hook(request_frame: fn()) {
    let context = request_frame as *mut c_void;
    let context = context as usize; // `Send` for the hook
    morpho_core::runtime::set_wake_hook(move || {
        if PENDING.swap(true, Ordering::AcqRel) {
            return;
        }
        // SAFETY: the main queue lives for the whole process; `on_main` gets
        // back the function pointer stored in `context`.
        unsafe {
            dispatch_async_f(
                std::ptr::addr_of!(_dispatch_main_q),
                context as *mut c_void,
                on_main,
            );
        }
    });
}
