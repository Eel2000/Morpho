//! Waking the main thread from any thread, through the main dispatch queue
//! (docs/architecture.md §11, "UI executor").
//!
//! The host calls [`install_wake_hook`] on the main thread after building
//! its `App`, with a function that requests a frame (starts the view's
//! `CADisplayLink`). Tasks woken
//! on other threads and values sent with `StateSender` then reach the app.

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
    fn dispatch_time(when: u64, delta: i64) -> u64;
    fn dispatch_after_f(
        when: u64,
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
}

/// `DISPATCH_TIME_NOW`.
const DISPATCH_TIME_NOW: u64 = 0;

/// A wake-up is already queued on the main queue: later ones are folded
/// into it.
static PENDING: AtomicBool = AtomicBool::new(false);

extern "C" fn on_main(context: *mut c_void) {
    PENDING.store(false, Ordering::Release);
    // SAFETY: `context` is the `fn()` passed to `install_wake_hook`.
    let request_frame: fn() = unsafe { std::mem::transmute::<*mut c_void, fn()>(context) };
    request_frame();
}

extern "C" fn call(context: *mut c_void) {
    // SAFETY: `context` is the `fn()` passed to `after`.
    let f: fn() = unsafe { std::mem::transmute::<*mut c_void, fn()>(context) };
    f();
}

/// Calls `f` on the main thread in `seconds`. Call it on the main thread.
pub fn after(seconds: f64, f: fn()) {
    let nanos = (seconds.max(0.0) * 1e9) as i64;
    // SAFETY: the main queue lives for the whole process; `call` gets back
    // the function pointer stored in the context.
    unsafe {
        dispatch_after_f(
            dispatch_time(DISPATCH_TIME_NOW, nanos),
            std::ptr::addr_of!(_dispatch_main_q),
            f as *mut c_void,
            call,
        );
    }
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
