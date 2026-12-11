//! `cargo xtask android run --debug` and `--debug-server` (docs/debugging.md):
//! holding the app until a debugger attaches.

use std::ffi::{c_char, CStr};
use std::time::{Duration, Instant};

/// The system property `run --debug` sets to the package that should
/// wait. Properties under `debug.` are writable from `adb shell`.
const WAIT_PROPERTY: &CStr = c"debug.morpho.wait";
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// Holds the app in `nativeCreate` until a debugger attaches, when
/// `debug.morpho.wait` names this process, so breakpoints in startup
/// code (the root view, the first composition) hit.
pub fn wait_if_requested() {
    let Some(wanted) = property(WAIT_PROPERTY) else {
        return;
    };
    if wanted.is_empty() || process_name().as_deref() != Some(wanted.as_str()) {
        return;
    }
    log::info!(target: "Morpho", "Waiting for a debugger to attach to {wanted}…");
    let start = Instant::now();
    while !debugger_attached() {
        if start.elapsed() > WAIT_LIMIT {
            log::warn!(target: "Morpho", "No debugger after {WAIT_LIMIT:?}; starting");
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    log::info!(target: "Morpho", "Debugger attached");
}

fn property(name: &CStr) -> Option<String> {
    let mut value = [0 as c_char; 92]; // PROP_VALUE_MAX
                                       // SAFETY: `value` has room for PROP_VALUE_MAX bytes, as the call requires.
    let len = unsafe { libc::__system_property_get(name.as_ptr(), value.as_mut_ptr()) };
    (len > 0).then(|| {
        // SAFETY: the call wrote a NUL-terminated value into `value`.
        unsafe { CStr::from_ptr(value.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    })
}

/// The package name: Android names an app's process after it.
fn process_name() -> Option<String> {
    let cmdline = std::fs::read("/proc/self/cmdline").ok()?;
    let name = cmdline.split(|&b| b == 0).next()?;
    Some(String::from_utf8_lossy(name).into_owned())
}

fn debugger_attached() -> bool {
    std::fs::read_to_string("/proc/self/status").is_ok_and(|status| {
        status
            .lines()
            .find_map(|line| line.strip_prefix("TracerPid:"))
            .is_some_and(|pid| pid.trim() != "0")
    })
}
