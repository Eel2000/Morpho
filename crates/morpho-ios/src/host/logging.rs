//! The unified log: `log` records, stdout and stderr, errors and panics.

use objc2_foundation::NSString;
use std::sync::Once;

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
pub(super) fn install_logging() {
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
    // SAFETY: replaces 1 and 2 with copies of the pipe's write end; `writer`
    // is still open during both calls.
    unsafe {
        dup2(writer.as_raw_fd(), 1);
        dup2(writer.as_raw_fd(), 2);
    }
    // 1 and 2 keep the pipe open for the life of the process: the original
    // descriptor is not needed any more.
    drop(writer);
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
    unsafe { NSLog(&raw const *format, &raw const *text) };
}

/// Panics abort at the C boundary; send the message and a backtrace to the
/// unified log first, like the Logcat hook on Android.
pub(super) fn install_panic_hook() {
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
