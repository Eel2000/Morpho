//! Calls into the Android platform for Morpho's plugin crates
//! (`morpho-permissions`, `morpho-notifications`, `morpho-files`): static
//! methods of the host's Kotlin classes, called from any thread, and their
//! answers coming back later on the main thread through `nativeCallback`
//! (docs/polish.md §13).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CString;
use std::fmt;

use jni_sys::{
    jclass, jint, jintArray, jlong, jobject, jstring, jvalue, JNIEnv, JavaVM, JNI_OK, JNI_TRUE,
    JNI_VERSION_1_6,
};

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

/// Why a call into Kotlin failed. A Java exception is logged (logcat,
/// `System.err`) and cleared before this is returned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformError {
    /// This thread has no JNI env, and the JVM would not attach it.
    NoEnv,
    /// The JVM could not make room for the call's local references.
    OutOfReferences,
    /// The app's class loader could not be reached through its `Context`.
    NoClassLoader,
    /// No such class in the app: an older Kotlin host than the plugin
    /// expects?
    ClassNotFound(String),
    /// The class has no static method of this name and JNI signature.
    MethodNotFound {
        /// The class, with dots.
        class: String,
        /// The method's name.
        method: String,
        /// Its JNI signature.
        signature: String,
    },
    /// The method threw.
    Threw {
        /// The class, with dots.
        class: String,
        /// The method's name.
        method: String,
    },
    /// A class, method or signature name holds a NUL byte.
    Nul(String),
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlatformError::NoEnv => f.write_str("no JNI env on this thread"),
            PlatformError::OutOfReferences => f.write_str("out of JNI local references"),
            PlatformError::NoClassLoader => f.write_str("the app's class loader is out of reach"),
            PlatformError::ClassNotFound(name) => {
                write!(f, "class {name} not found (an older Kotlin host?)")
            }
            PlatformError::MethodNotFound {
                class,
                method,
                signature,
            } => write!(f, "{class}.{method}{signature} not found"),
            PlatformError::Threw { class, method } => write!(f, "{class}.{method} threw"),
            PlatformError::Nul(name) => write!(f, "{name:?} holds a NUL byte"),
        }
    }
}

impl std::error::Error for PlatformError {}

type Callback = Box<dyn FnOnce(i32, Vec<i32>, Option<String>)>;

thread_local! {
    /// What to do with each answer Kotlin has yet to give.
    static CALLBACKS: RefCell<HashMap<i64, Callback>> = RefCell::new(HashMap::new());
    static NEXT: Cell<i64> = const { Cell::new(1) };
}

/// Keeps `f` until Kotlin answers with this id (`MorphoPlatform.result`):
/// a code (0 for success) and some numbers. Call it on the main thread,
/// where the answer comes.
pub fn on_result(f: impl FnOnce(i32, Vec<i32>) + 'static) -> i64 {
    keep(Box::new(|code, numbers, _| f(code, numbers)))
}

/// The same, for an answer that is a text (`MorphoPlatform.textResult`).
pub fn on_text_result(f: impl FnOnce(i32, Option<String>) + 'static) -> i64 {
    keep(Box::new(|code, _, text| f(code, text)))
}

fn keep(f: Callback) -> i64 {
    let id = NEXT.get();
    NEXT.set(id + 1);
    CALLBACKS.with_borrow_mut(|c| c.insert(id, f));
    id
}

/// Drops a kept answer (the call into Kotlin failed).
pub fn forget(id: i64) {
    CALLBACKS.with_borrow_mut(|c| c.remove(&id));
}

/// `nativeCallback`: Kotlin's answer to call `id`.
///
/// # Safety
/// `env` live; `data` null or an `int[]`; `text` null or a `String`.
pub unsafe fn platform_callback(
    env: *mut JNIEnv,
    id: jlong,
    code: jint,
    data: jintArray,
    text: jstring,
) {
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
    // SAFETY: guaranteed by the caller.
    let text = (!text.is_null()).then(|| unsafe { super::ime::from_java(env, text) });
    let callback = CALLBACKS.with_borrow_mut(|c| c.remove(&id));
    if let Some(callback) = callback {
        callback(code, numbers, text);
    }
    super::request_frame();
}

/// Calls static `method` (JNI signature `sig`) of Kotlin class `class`
/// (dots: `dev.morpho.MorphoPermissions`), returning nothing. Callable from
/// any thread, like the next two.
pub fn call_static_void(
    class: &str,
    method: &str,
    sig: &str,
    args: &[Arg<'_>],
) -> Result<(), PlatformError> {
    call(class, method, sig, args, Returns::Nothing).map(drop)
}

/// The same, for a method returning an `int`.
pub fn call_static_int(
    class: &str,
    method: &str,
    sig: &str,
    args: &[Arg<'_>],
) -> Result<i32, PlatformError> {
    call(class, method, sig, args, Returns::Int).map(|r| r.int)
}

/// The same, for a method returning a `String` (`None` for null).
pub fn call_static_string(
    class: &str,
    method: &str,
    sig: &str,
    args: &[Arg<'_>],
) -> Result<Option<String>, PlatformError> {
    call(class, method, sig, args, Returns::Text).map(|r| r.text)
}

/// What a Kotlin method returns.
#[derive(Clone, Copy)]
enum Returns {
    Nothing,
    Int,
    Text,
}

/// What it returned: `int` for [`Returns::Int`], `text` for
/// [`Returns::Text`].
#[derive(Default)]
struct Returned {
    int: i32,
    text: Option<String>,
}

fn call(
    class: &str,
    method: &str,
    sig: &str,
    args: &[Arg<'_>],
    returns: Returns,
) -> Result<Returned, PlatformError> {
    let thread = AttachedThread::current().ok_or(PlatformError::NoEnv)?;
    let env = thread.env;
    let context = ndk_context::android_context().context() as jobject;
    // SAFETY: `env` is this thread's live env while `thread` is, and
    // `context` the application Context; every local reference made in
    // `call_in_frame` is freed with the frame pushed around it.
    unsafe {
        let f = &**env;
        if (f.PushLocalFrame.unwrap())(env, 16 + args.len() as jint * 2) != 0 {
            thrown(env);
            return Err(PlatformError::OutOfReferences);
        }
        let result = call_in_frame(env, context, class, method, sig, args, returns);
        (f.PopLocalFrame.unwrap())(env, std::ptr::null_mut());
        result
    }
}

/// This thread's JNI env. The main thread always has one; another (one of
/// the I/O runtime's) is attached to the JVM for as long as this lives,
/// unless other code (a certificate check, say) attached it already.
struct AttachedThread {
    env: *mut JNIEnv,
    /// The JVM to detach from, if this attached the thread.
    attached_to: Option<*mut JavaVM>,
}

impl AttachedThread {
    fn current() -> Option<Self> {
        if let Some(env) = super::ime::main_env() {
            return Some(AttachedThread {
                env,
                attached_to: None,
            });
        }
        let vm = ndk_context::android_context().vm().cast::<JavaVM>();
        if vm.is_null() {
            return None;
        }
        let mut env = std::ptr::null_mut();
        // SAFETY: `vm` is the process's JavaVM, and `env` takes a pointer.
        let attached = unsafe { ((**vm).GetEnv.unwrap())(vm, &mut env, JNI_VERSION_1_6) };
        if attached == JNI_OK && !env.is_null() {
            return Some(AttachedThread {
                env: env.cast(),
                attached_to: None,
            });
        }
        // SAFETY: as above; no arguments means a thread with the default
        // name and group.
        let ok =
            unsafe { ((**vm).AttachCurrentThread.unwrap())(vm, &mut env, std::ptr::null_mut()) };
        (ok == JNI_OK && !env.is_null()).then_some(AttachedThread {
            env: env.cast(),
            attached_to: Some(vm),
        })
    }
}

impl Drop for AttachedThread {
    fn drop(&mut self) {
        if let Some(vm) = self.attached_to {
            // SAFETY: `current` attached this thread, no Java frame is on
            // its stack, and `env` is not used again.
            unsafe { ((**vm).DetachCurrentThread.unwrap())(vm) };
        }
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
    returns: Returns,
) -> Result<Returned, PlatformError> {
    // SAFETY: guaranteed by the caller.
    unsafe {
        let f = &**env;
        let cls = load_class(env, context, class)?;
        let name = CString::new(method).map_err(|_| PlatformError::Nul(method.into()))?;
        let signature = CString::new(sig).map_err(|_| PlatformError::Nul(sig.into()))?;
        let mid = (f.GetStaticMethodID.unwrap())(env, cls, name.as_ptr(), signature.as_ptr());
        if mid.is_null() || thrown(env) {
            return Err(PlatformError::MethodNotFound {
                class: class.into(),
                method: method.into(),
                signature: sig.into(),
            });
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
        let mut out = Returned::default();
        let mut object = std::ptr::null_mut();
        match returns {
            Returns::Nothing => {
                (f.CallStaticVoidMethodA.unwrap())(env, cls, mid, values.as_ptr());
            }
            Returns::Int => {
                out.int = (f.CallStaticIntMethodA.unwrap())(env, cls, mid, values.as_ptr());
            }
            Returns::Text => {
                object = (f.CallStaticObjectMethodA.unwrap())(env, cls, mid, values.as_ptr());
            }
        }
        if thrown(env) {
            return Err(PlatformError::Threw {
                class: class.into(),
                method: method.into(),
            });
        }
        if !object.is_null() {
            out.text = Some(super::ime::from_java(env, object as jstring));
        }
        Ok(out)
    }
}

/// Loads a class through the app's class loader, which works from any
/// call stack (`FindClass` from native code only sees the system's).
///
/// # Safety
/// `env` live, `context` a Context.
unsafe fn load_class(
    env: *mut JNIEnv,
    context: jobject,
    name: &str,
) -> Result<jclass, PlatformError> {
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
            return Err(PlatformError::NoClassLoader);
        }
        let loader = (f.CallObjectMethodA.unwrap())(env, context, get_loader, std::ptr::null());
        if loader.is_null() || thrown(env) {
            return Err(PlatformError::NoClassLoader);
        }
        let loader_class = (f.GetObjectClass.unwrap())(env, loader);
        let load = (f.GetMethodID.unwrap())(
            env,
            loader_class,
            c"loadClass".as_ptr(),
            c"(Ljava/lang/String;)Ljava/lang/Class;".as_ptr(),
        );
        if load.is_null() || thrown(env) {
            return Err(PlatformError::NoClassLoader);
        }
        let args = [jvalue {
            l: to_java(env, name),
        }];
        let class = (f.CallObjectMethodA.unwrap())(env, loader, load, args.as_ptr());
        if class.is_null() || thrown(env) {
            return Err(PlatformError::ClassNotFound(name.into()));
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
