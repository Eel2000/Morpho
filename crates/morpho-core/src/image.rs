//! Images. Core keeps the encoded bytes and reads the pixel size from the
//! header for layout; the backend decodes and draws them (Skia in V1), so
//! this crate stays free of image codecs.

use std::fmt;
use std::rc::Rc;

/// An encoded image (PNG) and its size in pixels. Cheap to clone: the bytes
/// are shared, and two clones compare equal.
#[derive(Clone)]
pub struct ImageData {
    bytes: Rc<[u8]>,
    width: u32,
    height: u32,
}

/// Why bytes could not be used as an image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageError {
    /// Only PNG is read for now.
    NotPng,
    /// A PNG whose header says it has no pixels.
    Empty,
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImageError::NotPng => f.write_str("not a PNG image"),
            ImageError::Empty => f.write_str("a PNG of zero width or height"),
        }
    }
}

impl std::error::Error for ImageError {}

impl ImageData {
    /// A PNG, for example `ImageData::png(include_bytes!("../assets/logo.png"))`.
    pub fn png(bytes: &[u8]) -> Result<Self, ImageError> {
        const SIGNATURE: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        // The signature, then the IHDR chunk: length, "IHDR", width, height.
        if bytes.len() < 24 || &bytes[..8] != SIGNATURE || &bytes[12..16] != b"IHDR" {
            return Err(ImageError::NotPng);
        }
        let be = |at: usize| {
            u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let (width, height) = (be(16), be(20));
        if width == 0 || height == 0 {
            return Err(ImageError::Empty);
        }
        Ok(Self {
            bytes: bytes.into(),
            width,
            height,
        })
    }

    /// The encoded bytes, for the backend to decode.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Identifies these bytes while any clone is alive, for decode caches.
    pub fn key(&self) -> usize {
        self.bytes.as_ptr() as usize
    }
}

impl PartialEq for ImageData {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.bytes, &other.bytes)
    }
}

impl fmt::Debug for ImageData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ImageData({}x{} PNG)", self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(width: u32, height: u32) -> Vec<u8> {
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
        png.extend(b"IHDR");
        png.extend(width.to_be_bytes());
        png.extend(height.to_be_bytes());
        png
    }

    #[test]
    fn reads_the_png_size() {
        let image = ImageData::png(&header(555, 300)).unwrap();
        assert_eq!((image.width(), image.height()), (555, 300));
        assert_eq!(image.clone(), image);
    }

    #[test]
    fn rejects_other_bytes() {
        assert_eq!(ImageData::png(b"GIF89a").unwrap_err(), ImageError::NotPng);
        assert_eq!(
            ImageData::png(&header(0, 5)).unwrap_err(),
            ImageError::Empty
        );
    }
}
