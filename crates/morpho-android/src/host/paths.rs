//! The app's folders (docs/app-basics.md §8), read once from the `Context`
//! at startup: `getFilesDir()` and `getCacheDir()`. Android has no temp
//! folder of its own, so temp files go in `cache/tmp`.

use std::path::PathBuf;

use jni_sys::{jobject, JNIEnv};

/// # Safety
/// `env` is the live env of the main thread and `context` a live `Context`.
pub(super) unsafe fn init(env: *mut JNIEnv, context: jobject) {
    // SAFETY: guaranteed by the caller.
    let (files, cache) = unsafe {
        (
            dir(env, context, c"getFilesDir"),
            dir(env, context, c"getCacheDir"),
        )
    };
    let (Some(data), Some(cache)) = (files, cache) else {
        super::log_error("Morpho: cannot read the app's folders from the Context");
        return;
    };
    morpho_core::paths::set(morpho_core::paths::Dirs {
        data,
        temp: cache.join("tmp"),
        cache,
    });
}

/// `context.<getter>().getAbsolutePath()`.
///
/// # Safety
/// As [`init`].
unsafe fn dir(env: *mut JNIEnv, context: jobject, getter: &std::ffi::CStr) -> Option<PathBuf> {
    // SAFETY: guaranteed by the caller; every reference made here is local
    // and freed before returning.
    unsafe {
        let f = &**env;
        let failed = |what: jobject| {
            if what.is_null() {
                (f.ExceptionClear.unwrap())(env);
                true
            } else {
                false
            }
        };
        let class = (f.GetObjectClass.unwrap())(env, context);
        let get =
            (f.GetMethodID.unwrap())(env, class, getter.as_ptr(), c"()Ljava/io/File;".as_ptr());
        (f.DeleteLocalRef.unwrap())(env, class);
        if get.is_null() {
            (f.ExceptionClear.unwrap())(env);
            return None;
        }
        let file = (f.CallObjectMethodA.unwrap())(env, context, get, std::ptr::null());
        if failed(file) {
            return None;
        }
        let file_class = (f.GetObjectClass.unwrap())(env, file);
        let path_of = (f.GetMethodID.unwrap())(
            env,
            file_class,
            c"getAbsolutePath".as_ptr(),
            c"()Ljava/lang/String;".as_ptr(),
        );
        (f.DeleteLocalRef.unwrap())(env, file_class);
        if path_of.is_null() {
            (f.ExceptionClear.unwrap())(env);
            (f.DeleteLocalRef.unwrap())(env, file);
            return None;
        }
        let path = (f.CallObjectMethodA.unwrap())(env, file, path_of, std::ptr::null());
        (f.DeleteLocalRef.unwrap())(env, file);
        if failed(path) {
            return None;
        }
        let len = (f.GetStringLength.unwrap())(env, path);
        let mut units = vec![0u16; len.max(0) as usize];
        (f.GetStringRegion.unwrap())(env, path, 0, len, units.as_mut_ptr());
        (f.DeleteLocalRef.unwrap())(env, path);
        Some(PathBuf::from(String::from_utf16_lossy(&units)))
    }
}
