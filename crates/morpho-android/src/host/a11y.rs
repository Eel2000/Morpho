//! TalkBack (docs/polish.md §11): Kotlin's `MorphoAccessibility` asks for
//! the nodes Rust reports (`App::accessibility_nodes`, in view pixels) and
//! sends TalkBack's double tap back. While a screen reader is on, Rust tells
//! Kotlin after each frame whose nodes changed.

use std::cell::{Cell, RefCell};

use jni_sys::{jclass, jint, jlong, jmethodID, jstring, JNIEnv, JNI_TRUE};
use morpho_core::accessibility::{encode, AccessibilityAction};

use super::{with_host, HOST};

#[allow(clippy::missing_const_for_thread_local)]
mod tls {
    use super::{jclass, jmethodID, Cell, RefCell};
    thread_local! {
        /// `MorphoAccessibility` and its static `changed()V`.
        pub(super) static CHANGED: Cell<Option<(jclass, jmethodID)>> = const { Cell::new(None) };
        /// A screen reader is on.
        pub(super) static ENABLED: Cell<bool> = const { Cell::new(false) };
        /// The nodes Kotlin last read, encoded.
        pub(super) static SENT: RefCell<String> = const { RefCell::new(String::new()) };
    }
}
use tls::{CHANGED, ENABLED, SENT};

/// Finds `MorphoAccessibility.changed`. Without it (an older Kotlin host)
/// TalkBack still reads the nodes, but is not told when they change.
///
/// # Safety
/// `env` is the main thread's live env.
pub(super) unsafe fn init(env: *mut JNIEnv) {
    // SAFETY: `env` is live (the caller's contract); FindClass, GetStaticMethodID
    // and NewGlobalRef are always in the JNI function table.
    unsafe {
        let f = &**env;
        let class = (f.FindClass.unwrap())(env, c"dev/morpho/MorphoAccessibility".as_ptr());
        if class.is_null() {
            (f.ExceptionClear.unwrap())(env);
            return;
        }
        let method =
            (f.GetStaticMethodID.unwrap())(env, class, c"changed".as_ptr(), c"()V".as_ptr());
        if method.is_null() {
            (f.ExceptionClear.unwrap())(env);
            return;
        }
        let global = (f.NewGlobalRef.unwrap())(env, class);
        CHANGED.set(Some((global, method)));
    }
}

/// The nodes now, encoded, in view pixels.
fn current() -> Option<String> {
    HOST.with_borrow(|host| {
        let host = host.as_ref()?;
        let scale = host.scale;
        let mut nodes = host.ui.accessibility_nodes();
        for n in &mut nodes {
            n.rect.x *= scale;
            n.rect.y *= scale;
            n.rect.width *= scale;
            n.rect.height *= scale;
        }
        Some(encode(&nodes))
    })
}

/// After a frame, with the host not borrowed: tells Kotlin when the nodes
/// changed, while a screen reader is on.
pub(super) fn flush() {
    if !ENABLED.get() {
        return;
    }
    let Some(now) = current() else {
        return;
    };
    if SENT.with_borrow(|sent| *sent == now) {
        return;
    }
    SENT.set(now);
    let (Some((class, method)), Some(env)) = (CHANGED.get(), super::ime::main_env()) else {
        return;
    };
    // SAFETY: `class` is a live global reference to `MorphoAccessibility`
    // and `method` its static `changed()V`.
    unsafe {
        let f = &**env;
        (f.CallStaticVoidMethodA.unwrap())(env, class, method, std::ptr::null());
        if (f.ExceptionCheck.unwrap())(env) == JNI_TRUE {
            (f.ExceptionDescribe.unwrap())(env);
            (f.ExceptionClear.unwrap())(env);
        }
    }
}

/// `nativeAccessibilityEnabled`.
pub fn accessibility_enabled(enabled: bool) {
    ENABLED.set(enabled);
    if enabled {
        SENT.set(String::new());
        super::request_frame();
    }
}

/// `nativeAccessibilityNodes`.
///
/// # Safety
/// `env` live.
pub unsafe fn accessibility_nodes(env: *mut JNIEnv) -> jstring {
    let Some(now) = current() else {
        return std::ptr::null_mut();
    };
    SENT.set(now.clone());
    // SAFETY: guaranteed by the caller.
    unsafe { super::ime::to_java(env, &now) }
}

/// `nativeAccessibilityAction`: 0 is a double tap.
pub fn accessibility_action(id: jlong, action: jint) -> bool {
    if action != 0 {
        return false;
    }
    let mut done = false;
    with_host(|host| {
        done = host
            .ui
            .accessibility_action(id as u64, AccessibilityAction::Activate);
    });
    if done {
        super::request_frame();
    }
    done
}
