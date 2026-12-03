//! iOS host glue. Swift owns the window and view; Rust draws the frame.
//!
//! M0 uses Skia's CPU raster path and hands pixels to the view. The Metal
//! surface described in docs/hosts.md replaces this at milestone M1i.

#[cfg(target_os = "ios")]
pub mod wake;

/// Draw the M0 scene into `out` as BGRA8 premultiplied pixels.
/// `out` must hold `width * height * 4` bytes. Returns false on bad input.
///
/// # Safety
/// `out` must be valid for writes of `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn morpho_render_bgra(
    width: i32,
    height: i32,
    out: *mut u8,
    len: usize,
) -> bool {
    if width <= 0 || height <= 0 || out.is_null() {
        return false;
    }
    let needed = width as usize * height as usize * 4;
    if len < needed {
        return false;
    }
    let scene = morpho_core::demo::m0_scene(width as f32, height as f32);
    match morpho_skia::Renderer::new().render_bgra(&scene, width, height, 1.0) {
        Some(pixels) => {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), out, needed);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_scene_into_buffer() {
        let (w, h) = (100, 100);
        let mut buf = vec![0u8; w * h * 4];
        assert!(unsafe { morpho_render_bgra(w as i32, h as i32, buf.as_mut_ptr(), buf.len()) });
        let centre = (50 * w + 50) * 4;
        assert_eq!(&buf[centre..centre + 4], &[0x1C, 0x6B, 0xF7, 0xFF]); // orange, BGRA
        assert_eq!(&buf[0..4], &[0xFF, 0xFF, 0xFF, 0xFF]); // white corner
    }

    #[test]
    fn rejects_bad_input() {
        let mut buf = [0u8; 16];
        assert!(!unsafe { morpho_render_bgra(0, 10, buf.as_mut_ptr(), buf.len()) });
        assert!(!unsafe { morpho_render_bgra(10, 10, buf.as_mut_ptr(), buf.len()) });
        assert!(!unsafe { morpho_render_bgra(2, 2, std::ptr::null_mut(), 16) });
    }
}
