//! Back on Android 13 and up: Rust tells Kotlin whether it has something
//! to close (`App::wants_back`), and the activity registers an
//! `OnBackInvokedCallback` only then (docs/app-basics.md §5). Apps target
//! API 36, where Android 16 no longer calls `onBackPressed`; and leaving
//! the app keeps the system's predictive-back animation.

use std::cell::Cell;

use jni_sys::{jclass, jmethodID, jvalue, JNIEnv, JNI_FALSE, JNI_TRUE};

use super::{invalidate, with_host, HOST};

#[allow(clippy::missing_const_for_thread_local)]
mod tls {
    use super::{jclass, jmethodID, Cell};
    thread_local! {
        /// `MorphoBack` and its static `setWanted(Z)V`.
        pub(super) static SET_WANTED: Cell<Option<(jclass, jmethodID)>> = const { Cell::new(None) };
        /// What Kotlin was last told.
        pub(super) static SENT: Cell<Option<bool>> = const { Cell::new(None) };
    }
}
use tls::{SENT, SET_WANTED};

/// Finds `MorphoBack.setWanted`. Without it (an older Kotlin host), back
/// only reaches Rust through `onBackPressed`.
///
/// # Safety
/// `env` is the main thread's live env.
pub(super) unsafe fn init(env: *mut JNIEnv) {
    SENT.set(None);
    // SAFETY: `env` is live (the caller's contract); FindClass, GetStaticMethodID
    // and NewGlobalRef are always in the JNI function table.
    unsafe {
        let f = &**env;
        let class = (f.FindClass.unwrap())(env, c"dev/morpho/MorphoBack".as_ptr());
        if class.is_null() {
            (f.ExceptionClear.unwrap())(env);
            super::log_error(
                "Morpho: dev.morpho.MorphoBack not found; back uses onBackPressed only",
            );
            return;
        }
        let method =
            (f.GetStaticMethodID.unwrap())(env, class, c"setWanted".as_ptr(), c"(Z)V".as_ptr());
        if method.is_null() {
            (f.ExceptionClear.unwrap())(env);
            super::log_error("Morpho: MorphoBack.setWanted not found");
            return;
        }
        let global = (f.NewGlobalRef.unwrap())(env, class);
        SET_WANTED.set(Some((global, method)));
    }
}

/// Tells Kotlin when `App::wants_back` changed. Called after a frame, with
/// the host not borrowed.
pub(super) fn flush() {
    let Some(wanted) = HOST.with_borrow(|host| host.as_ref().map(|h| h.ui.wants_back())) else {
        return;
    };
    if SENT.get() == Some(wanted) {
        return;
    }
    let (Some((class, method)), Some(env)) = (SET_WANTED.get(), super::ime::main_env()) else {
        return;
    };
    SENT.set(Some(wanted));
    let args = [jvalue {
        z: if wanted { JNI_TRUE } else { JNI_FALSE },
    }];
    // SAFETY: `class` is a live global reference to `MorphoBack` and
    // `method` its static `setWanted(Z)V`; `args` matches.
    unsafe {
        let f = &**env;
        (f.CallStaticVoidMethodA.unwrap())(env, class, method, args.as_ptr());
        if (f.ExceptionCheck.unwrap())(env) == JNI_TRUE {
            (f.ExceptionDescribe.unwrap())(env);
            (f.ExceptionClear.unwrap())(env);
        }
    }
}

/// `nativeBack`: the back button or gesture. Closes what Morpho has open
/// (a sheet, a dialog, the edit menu) and returns true, or returns false
/// so the activity lets the system handle it.
pub fn pressed() -> bool {
    let mut handled = false;
    with_host(|host| handled = host.ui.back());
    if handled {
        invalidate();
    }
    handled
}
