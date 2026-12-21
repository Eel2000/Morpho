//! What the system sets and the app follows: density, system bars and
//! cutouts, light or dark, the wallpaper's colours, text size, reduced
//! motion, language and time zone.

use jni_sys::{jstring, JNIEnv};

use super::{invalidate, with_host};

/// `nativeDensity`: the display density changed (configuration change).
pub fn density(density: f32) {
    with_host(|host| host.scale = density.max(0.1));
    invalidate();
}

/// `nativeInsets`: the system bars and cutouts, in device pixels.
pub fn insets(left: i32, top: i32, right: i32, bottom: i32) {
    with_host(|host| host.insets = [left, top, right, bottom]);
    invalidate();
}

/// `nativeAppearance`: light or dark, the wallpaper's palettes (Android
/// 12+) for themes with dynamic colour, and the font scale.
///
/// # Safety
/// `env` must be the live JNI env and `palettes` a Java `int[]` or null.
pub unsafe fn appearance(
    env: *mut JNIEnv,
    dark: bool,
    palettes: jni_sys::jintArray,
    font_scale: f32,
    reduce_motion: bool,
) {
    let colors = if palettes.is_null() {
        None
    } else {
        // SAFETY: the caller's contract; jni-sys's functions are set on a
        // live env.
        unsafe {
            let len = ((**env).GetArrayLength.unwrap())(env, palettes);
            let mut buf = vec![0i32; len.max(0) as usize];
            ((**env).GetIntArrayRegion.unwrap())(env, palettes, 0, len, buf.as_mut_ptr());
            let argb: Vec<u32> = buf.into_iter().map(|c| c as u32).collect();
            morpho_core::theme::Palettes::from_android(&argb)
        }
    };
    with_host(|host| {
        host.ui.set_appearance(if dark {
            morpho_core::theme::Appearance::Dark
        } else {
            morpho_core::theme::Appearance::Light
        });
        host.ui.set_dynamic_palettes(colors);
        host.ui.set_font_scale(font_scale);
        host.ui.set_reduce_motion(reduce_motion);
    });
    invalidate();
}

/// `nativeLocale`: the user's names and formats for dates and times (see
/// `morpho_core::env::Locale::from_lines`), and how far local time is ahead
/// of UTC, in seconds.
///
/// # Safety
/// `env` must be the live JNI env and `lines` a Java `String`.
pub unsafe fn locale(env: *mut JNIEnv, lines: jstring, utc_offset: i32) {
    // SAFETY: the caller's contract.
    let text = unsafe { super::ime::from_java(env, lines) };
    let locale = morpho_core::env::Locale::from_lines(&text);
    if locale.is_none() {
        log::warn!("the system's date formats are incomplete; dates stay in English");
    }
    with_host(|host| {
        host.ui.set_utc_offset(utc_offset);
        if let Some(locale) = locale {
            host.ui.set_locale(locale);
        }
    });
    invalidate();
}
