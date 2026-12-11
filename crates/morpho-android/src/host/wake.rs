//! Waking the main thread from any thread: a pipe the main looper watches.

use std::ffi::{c_int, c_void};

use super::{request_frame, with_host, HAS_WINDOW};

/// The write end of a pipe the main looper watches. Any thread writes a
/// byte to it to get a frame scheduled on the main thread (tasks woken by
/// other threads, values sent to states).
static WAKE_FD: std::sync::OnceLock<c_int> = std::sync::OnceLock::new();

/// Watches the wake pipe on the main looper (once per process) and points
/// the runtime's wake hook at it. Called on the main thread.
pub(super) fn install_wake_hook() {
    let fd = *WAKE_FD.get_or_init(|| {
        let mut fds = [0 as c_int; 2];
        // SAFETY: `fds` has room for the two descriptors pipe2 writes.
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) } != 0 {
            return -1;
        }
        // SAFETY: called on the main thread, which has a looper; the
        // read end stays open for the life of the process.
        unsafe {
            let looper = ndk_sys::ALooper_forThread();
            ndk_sys::ALooper_addFd(
                looper,
                fds[0],
                ndk_sys::ALOOPER_POLL_CALLBACK,
                ndk_sys::ALOOPER_EVENT_INPUT as c_int,
                Some(on_wake),
                std::ptr::null_mut(),
            );
        }
        fds[1]
    });
    if fd < 0 {
        return;
    }
    morpho_core::runtime::set_wake_hook(move || {
        let byte = 1u8;
        // SAFETY: a one-byte write to our own non-blocking pipe. A full
        // pipe already has a wake-up pending, so a failed write is fine.
        unsafe { libc::write(fd, (&byte as *const u8).cast(), 1) };
    });
}

/// Main looper callback: drains the wake pipe and schedules a frame,
/// which applies sent values and polls woken tasks. Without a window
/// (the app is in the background) there are no frames, so it runs that
/// work now; the next frame shows the result.
unsafe extern "C" fn on_wake(fd: c_int, _events: c_int, _data: *mut c_void) -> c_int {
    let mut buf = [0u8; 64];
    // SAFETY: reading into a local buffer from our non-blocking pipe.
    while unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) } > 0 {}
    if HAS_WINDOW.get() {
        request_frame();
    } else {
        with_host(|host| host.ui.tick());
    }
    1 // keep watching
}
