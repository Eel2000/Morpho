//! What the system sets and the app follows: density, system bars and
//! cutouts, light or dark, the wallpaper's colours, text size, reduced
//! motion.

use jni_sys::JNIEnv;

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
