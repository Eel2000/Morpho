//! Images. Core keeps the encoded bytes (PNG or JPEG) and reads the pixel
//! size from the header for layout; the backend decodes and draws them (Skia in V1), so
//! this crate stays free of image codecs.

use std::fmt;
use std::rc::Rc;

/// An encoded image (PNG or JPEG) and its size in pixels. Cheap to clone: the bytes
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
    /// [`ImageData::png`] was given something else.
    NotPng,
    /// [`ImageData::jpeg`] was given something else, or a JPEG whose size
    /// could not be found.
    NotJpeg,
    /// [`ImageData::decode`] was given neither a PNG nor a JPEG.
    Unsupported,
    /// A PNG whose header says it has no pixels.
    Empty,
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImageError::NotPng => f.write_str("not a PNG image"),
            ImageError::NotJpeg => f.write_str("not a JPEG image"),
            ImageError::Unsupported => f.write_str("neither a PNG nor a JPEG image"),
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

    /// A JPEG. Its size comes from its first frame header (`SOFn`).
    pub fn jpeg(bytes: &[u8]) -> Result<Self, ImageError> {
        if bytes.len() < 4 || bytes[..3] != [0xFF, 0xD8, 0xFF] {
            return Err(ImageError::NotJpeg);
        }
        let be16 = |at: usize| u32::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]));
        let mut at = 2;
        while at + 4 <= bytes.len() {
            if bytes[at] != 0xFF {
                return Err(ImageError::NotJpeg);
            }
            let marker = bytes[at + 1];
            match marker {
                // Fill bytes before a marker.
                0xFF => at += 1,
                // Markers without a length.
                0x01 | 0xD0..=0xD7 => at += 2,
                // The start of the image data or its end: no frame header.
                0xD9 | 0xDA => break,
                // A frame header, except DHT, JPG and DAC.
                0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                    if at + 9 > bytes.len() {
                        break;
                    }
                    let (height, width) = (be16(at + 5), be16(at + 7));
                    if width == 0 || height == 0 {
                        return Err(ImageError::Empty);
                    }
                    return Ok(Self {
                        bytes: bytes.into(),
                        width,
                        height,
                    });
                }
                _ => at += 2 + be16(at + 2) as usize,
            }
        }
        Err(ImageError::NotJpeg)
    }

    /// A PNG or a JPEG, told apart by their first bytes: what a server or a
    /// file sends.
    pub fn decode(bytes: &[u8]) -> Result<Self, ImageError> {
        match bytes {
            [0x89, b'P', b'N', b'G', ..] => Self::png(bytes),
            [0xFF, 0xD8, 0xFF, ..] => Self::jpeg(bytes),
            _ => Err(ImageError::Unsupported),
        }
    }

    /// The encoded bytes, for the backend to decode.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The width, in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// The height, in pixels.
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
        write!(f, "ImageData({}x{})", self.width, self.height)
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

    /// SOI, an APP0 segment, then a baseline frame header.
    fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 11, 8];
        jpeg.extend(height.to_be_bytes());
        jpeg.extend(width.to_be_bytes());
        jpeg.extend([1, 1, 0x11, 0]);
        jpeg
    }

    #[test]
    fn reads_the_jpeg_size() {
        let image = ImageData::jpeg(&jpeg(640, 480)).unwrap();
        assert_eq!((image.width(), image.height()), (640, 480));
        assert_eq!(
            ImageData::jpeg(&header(5, 5)).unwrap_err(),
            ImageError::NotJpeg
        );
        assert_eq!(ImageData::jpeg(&jpeg(0, 9)).unwrap_err(), ImageError::Empty);
    }

    #[test]
    fn decode_tells_png_from_jpeg() {
        assert_eq!(ImageData::decode(&header(3, 4)).unwrap().width(), 3);
        assert_eq!(ImageData::decode(&jpeg(7, 8)).unwrap().height(), 8);
        assert_eq!(
            ImageData::decode(b"GIF89a").unwrap_err(),
            ImageError::Unsupported
        );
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
