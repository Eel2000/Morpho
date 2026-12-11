//! Calls into the Android platform for Morpho's plugin crates
//! (`morpho-permissions`, `morpho-notifications`): static methods of the
//! host's Kotlin classes, called on the main thread, and their answers
//! coming back later through `nativeCallback` (docs/polish.md §13).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CString;

use jni_sys::{jclass, jint, jintArray, jlong, jobject, jvalue, JNIEnv, JNI_TRUE};

/// An argument of a call into Kotlin.
#[derive(Clone, Copy, Debug)]
pub enum Arg<'a> {
    /// A `java.lang.String`.
    Str(&'a str),
    /// A `String[]`.
    Strs(&'a [String]),
    /// A `long`.
    Long(i64),
    /// An `int`.
    Int(i32),
    /// The application `Context`.
    Context,
}

type Callback = Box<dyn FnOnce(i32, Vec<i32>)>;

thread_local! {
    /// What to do with each answer Kotlin has yet to give.
    static CALLBACKS: RefCell<HashMap<i64, Callback>> = RefCell::new(HashMap::new());
    static NEXT: Cell<i64> = const { Cell::new(1) };
}

/// Keeps `f` until Kotlin answers with this id (`MorphoPlatform.result`):
/// a code (0 for success) and some numbers.
pub fn on_result(f: impl FnOnce(i32, Vec<i32>) + 'static) -> i64 {
    let id = NEXT.get();
    NEXT.set(id + 1);
    CALLBACKS.with_borrow_mut(|c| c.insert(id, Box::new(f)));
    id
}

/// Drops a kept answer (the call into Kotlin failed).
pub fn forget(id: i64) {
    CALLBACKS.with_borrow_mut(|c| c.remove(&id));
}

/// `nativeCallback`: Kotlin's answer to call `id`.
///
/// # Safety
/// `env` live; `data` null or an `int[]`.
pub unsafe fn platform_callback(env: *mut JNIEnv, id: jlong, code: jint, data: jintArray) {
    let numbers = if data.is_null() {
        Vec::new()
    } else {
        // SAFETY: guaranteed by the caller.
        unsafe {
            let f = &**env;
            let len = (f.GetArrayLength.unwrap())(env, data);
            let mut out = vec![0i32; len.max(0) as usize];
            (f.GetIntArrayRegion.unwrap())(env, data, 0, len, out.as_mut_ptr());
            out
        }
    };
    let callback = CALLBACKS.with_borrow_mut(|c| c.remove(&id));
    if let Some(callback) = callback {
        callback(code, numbers);
    }
    super::request_frame();
}

/// Calls static `method` (JNI signature `sig`) of Kotlin class `class`
/// (dots: `dev.morpho.MorphoPermissions`), returning nothing.
pub fn call_static_void(
    class: &str,
    method: &str,
    sig: &str,
    args: &[Arg<'_>],
) -> Result<(), String> {
    call(class, method, sig, args, false).map(drop)
}

/// The same, for a method returning an `int`.
pub fn call_static_int(
    class: &str,
    method: &str,
    sig: &str,
    args: &[Arg<'_>],
) -> Result<i32, String> {
    call(class, method, sig, args, true)
}

fn call(class: &str, method: &str, sig: &str, args: &[Arg<'_>], int: bool) -> Result<i32, String> {
    let env = super::ime::main_env().ok_or("no JNI env on this thread")?;
    let context = ndk_context::android_context().context() as jobject;
    // SAFETY: `env` is the main thread's live env and `context` the
    // application Context; every local reference made in `call_in_frame` is
    // freed with the frame pushed around it.
    unsafe {
        let f = &**env;
        if (f.PushLocalFrame.unwrap())(env, 16 + args.len() as jint * 2) != 0 {
            return Err("out of JNI local references".into());
        }
        let result = call_in_frame(env, context, class, method, sig, args, int);
        (f.PopLocalFrame.unwrap())(env, std::ptr::null_mut());
        result
    }
}

/// # Safety
/// `env` live, `context` a Context, inside a pushed local frame.
unsafe fn call_in_frame(
    env: *mut JNIEnv,
    context: jobject,
    class: &str,
    method: &str,
    sig: &str,
    args: &[Arg<'_>],
    int: bool,
) -> Result<i32, String> {
    // SAFETY: guaranteed by the caller.
    unsafe {
        let f = &**env;
        let cls = load_class(env, context, class)?;
        let name = CString::new(method).map_err(|e| e.to_string())?;
        let signature = CString::new(sig).map_err(|e| e.to_string())?;
        let mid = (f.GetStaticMethodID.unwrap())(env, cls, name.as_ptr(), signature.as_ptr());
        if mid.is_null() || thrown(env) {
            return Err(format!("{class}.{method}{sig} not found"));
        }
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            values.push(match arg {
                Arg::Str(s) => jvalue { l: to_java(env, s) },
                Arg::Strs(list) => jvalue {
                    l: string_array(env, list),
                },
                Arg::Long(n) => jvalue { j: *n },
                Arg::Int(n) => jvalue { i: *n },
                Arg::Context => jvalue { l: context },
            });
        }
        let out = if int {
            (f.CallStaticIntMethodA.unwrap())(env, cls, mid, values.as_ptr())
        } else {
            (f.CallStaticVoidMethodA.unwrap())(env, cls, mid, values.as_ptr());
            0
        };
        if thrown(env) {
            return Err(format!("{class}.{method} threw"));
        }
        Ok(out)
    }
}

/// Loads a class through the app's class loader, which works from any
/// call stack (`FindClass` from native code only sees the system's).
///
/// # Safety
/// `env` live, `context` a Context.
unsafe fn load_class(env: *mut JNIEnv, context: jobject, name: &str) -> Result<jclass, String> {
    // SAFETY: the caller's contract; each object is checked for null, and
    // each call for a pending exception, before the next uses it.
    unsafe {
        let f = &**env;
        let context_class = (f.GetObjectClass.unwrap())(env, context);
        let get_loader = (f.GetMethodID.unwrap())(
            env,
            context_class,
            c"getClassLoader".as_ptr(),
            c"()Ljava/lang/ClassLoader;".as_ptr(),
        );
        if get_loader.is_null() || thrown(env) {
            return Err("Context.getClassLoader not found".into());
        }
        let loader = (f.CallObjectMethodA.unwrap())(env, context, get_loader, std::ptr::null());
        if loader.is_null() || thrown(env) {
            return Err("the Context has no class loader".into());
        }
        let loader_class = (f.GetObjectClass.unwrap())(env, loader);
        let load = (f.GetMethodID.unwrap())(
            env,
            loader_class,
            c"loadClass".as_ptr(),
            c"(Ljava/lang/String;)Ljava/lang/Class;".as_ptr(),
        );
        if load.is_null() || thrown(env) {
            return Err("ClassLoader.loadClass not found".into());
        }
        let args = [jvalue {
            l: to_java(env, name),
        }];
        let class = (f.CallObjectMethodA.unwrap())(env, loader, load, args.as_ptr());
        if class.is_null() || thrown(env) {
            return Err(format!("class {name} not found (an older Kotlin host?)"));
        }
        Ok(class as jclass)
    }
}

/// # Safety
/// `env` live.
unsafe fn to_java(env: *mut JNIEnv, s: &str) -> jobject {
    // SAFETY: guaranteed by the caller.
    unsafe { super::ime::to_java(env, s) as jobject }
}

/// # Safety
/// `env` live.
unsafe fn string_array(env: *mut JNIEnv, list: &[String]) -> jobject {
    // SAFETY: the caller's contract; the array has `list.len()` slots.
    unsafe {
        let f = &**env;
        let string = (f.FindClass.unwrap())(env, c"java/lang/String".as_ptr());
        let array =
            (f.NewObjectArray.unwrap())(env, list.len() as jint, string, std::ptr::null_mut());
        for (i, s) in list.iter().enumerate() {
            (f.SetObjectArrayElement.unwrap())(env, array, i as jint, to_java(env, s));
        }
        array as jobject
    }
}

/// Clears a pending Java exception, logging it. True if there was one.
///
/// # Safety
/// `env` live.
unsafe fn thrown(env: *mut JNIEnv) -> bool {
    // SAFETY: the caller's contract; these three are always in the table.
    unsafe {
        let f = &**env;
        if (f.ExceptionCheck.unwrap())(env) == JNI_TRUE {
            (f.ExceptionDescribe.unwrap())(env);
            (f.ExceptionClear.unwrap())(env);
            return true;
        }
    }
    false
}
