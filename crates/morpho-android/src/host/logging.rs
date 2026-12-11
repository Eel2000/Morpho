//! Logcat: `log` records, stdout and stderr, errors and panics.

use std::ffi::{c_char, c_int, CString};
use std::sync::Once;

/// Sends `log` records to Logcat (tagged with their target) and the
/// process's stdout and stderr to Logcat under the `stdout` tag, which
/// Android otherwise discards. Once per process.
pub(super) fn install_logging() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let level = if cfg!(debug_assertions) {
            log::LevelFilter::Debug
        } else {
            log::LevelFilter::Info
        };
        android_logger::init_once(android_logger::Config::default().with_max_level(level));
        redirect_stdio();
    });
}

/// Points file descriptors 1 and 2 at a pipe and copies its lines to
/// Logcat from a background thread.
fn redirect_stdio() {
    use std::io::{BufRead, BufReader};
    use std::os::fd::FromRawFd;

    let mut fds = [0 as c_int; 2];
    // SAFETY: `fds` has room for the two descriptors pipe2 writes; dup2
    // replaces 1 and 2 with the write end, which stays open for the life
    // of the process.
    unsafe {
        if libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
            return;
        }
        libc::dup2(fds[1], 1);
        libc::dup2(fds[1], 2);
    }
    // SAFETY: the read end is ours alone from here on.
    let reader = unsafe { std::fs::File::from_raw_fd(fds[0]) };
    let spawned = std::thread::Builder::new()
        .name("morpho-stdio".into())
        .spawn(move || {
            for line in BufReader::new(reader).split(b'\n').map_while(Result::ok) {
                let text = CString::new(line.into_iter().filter(|&b| b != 0).collect::<Vec<_>>())
                    .unwrap_or_default();
                // SAFETY: both strings are valid and NUL-terminated.
                unsafe { __android_log_write(ANDROID_LOG_INFO, c"stdout".as_ptr(), text.as_ptr()) };
            }
        });
    if spawned.is_err() {
        log_error("Morpho: could not start the stdout thread");
    }
}

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

const ANDROID_LOG_INFO: c_int = 4;
const ANDROID_LOG_ERROR: c_int = 6;

pub(super) fn log_error(message: &str) {
    let text = CString::new(message.replace('\0', "\\0")).unwrap_or_default();
    // SAFETY: both strings are valid and NUL-terminated.
    unsafe { __android_log_write(ANDROID_LOG_ERROR, c"Morpho".as_ptr(), text.as_ptr()) };
}

/// Panics abort at the JNI boundary; write the message and a backtrace to
/// Logcat first so the crash is readable (docs/hosts.md §8).
pub(super) fn install_panic_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let backtrace = std::backtrace::Backtrace::force_capture();
            log_error(&format!("{info}\n{backtrace}"));
            previous(info);
        }));
    });
}
