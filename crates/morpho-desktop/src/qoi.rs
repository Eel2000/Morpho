//! QOI ("Quite OK Image") encoding, for the frames the preview server
//! sends: lossless, a few times smaller than raw pixels for a UI, and far
//! faster to encode than PNG. Spec: https://qoiformat.org/qoi-specification.pdf

const INDEX: u8 = 0x00;
const DIFF: u8 = 0x40;
const LUMA: u8 = 0x80;
const RUN: u8 = 0xc0;
const RGB: u8 = 0xfe;
const RGBA: u8 = 0xff;

fn hash([r, g, b, a]: [u8; 4]) -> usize {
    (r as usize * 3 + g as usize * 5 + b as usize * 7 + a as usize * 11) % 64
}

/// Encodes `width` x `height` RGBA pixels (4 bytes each, rows packed).
pub fn encode(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    assert_eq!(rgba.len(), width as usize * height as usize * 4);
    let mut out = Vec::with_capacity(14 + rgba.len() / 4 + 8);
    out.extend_from_slice(b"qoif");
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.push(4); // RGBA
    out.push(0); // sRGB with linear alpha
    let mut seen = [[0u8; 4]; 64];
    let mut prev = [0u8, 0, 0, 255];
    let mut run = 0u8;
    let pixels = rgba.chunks_exact(4);
    let last = pixels.len().saturating_sub(1);
    for (i, px) in pixels.enumerate() {
        let px = [px[0], px[1], px[2], px[3]];
        if px == prev {
            run += 1;
            if run == 62 || i == last {
                out.push(RUN | (run - 1));
                run = 0;
            }
            continue;
        }
        if run > 0 {
            out.push(RUN | (run - 1));
            run = 0;
        }
        let h = hash(px);
        if seen[h] == px {
            out.push(INDEX | h as u8);
        } else {
            seen[h] = px;
            if px[3] == prev[3] {
                let dr = px[0].wrapping_sub(prev[0]) as i8;
                let dg = px[1].wrapping_sub(prev[1]) as i8;
                let db = px[2].wrapping_sub(prev[2]) as i8;
                let (dr_dg, db_dg) = (dr.wrapping_sub(dg), db.wrapping_sub(dg));
                if (-2..2).contains(&dr) && (-2..2).contains(&dg) && (-2..2).contains(&db) {
                    out.push(
                        DIFF | (((dr + 2) as u8) << 4) | (((dg + 2) as u8) << 2) | (db + 2) as u8,
                    );
                } else if (-32..32).contains(&dg)
                    && (-8..8).contains(&dr_dg)
                    && (-8..8).contains(&db_dg)
                {
                    out.push(LUMA | (dg + 32) as u8);
                    out.push((((dr_dg + 8) as u8) << 4) | (db_dg + 8) as u8);
                } else {
                    out.extend_from_slice(&[RGB, px[0], px[1], px[2]]);
                }
            } else {
                out.extend_from_slice(&[RGBA, px[0], px[1], px[2], px[3]]);
            }
        }
        prev = px;
    }
    out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
    out
}

/// Decodes what [`encode`] made: for tests (the VS Code panel has its own
/// decoder, in JavaScript).
#[cfg(test)]
pub fn decode(data: &[u8]) -> (u32, u32, Vec<u8>) {
    let width = u32::from_be_bytes(data[4..8].try_into().unwrap());
    let height = u32::from_be_bytes(data[8..12].try_into().unwrap());
    let count = width as usize * height as usize;
    let mut out = Vec::with_capacity(count * 4);
    let mut seen = [[0u8; 4]; 64];
    let mut px = [0u8, 0, 0, 255];
    let mut i = 14;
    while out.len() < count * 4 {
        let b = data[i];
        i += 1;
        if b == RGB {
            px[..3].copy_from_slice(&data[i..i + 3]);
            i += 3;
        } else if b == RGBA {
            px.copy_from_slice(&data[i..i + 4]);
            i += 4;
        } else {
            match b & 0xc0 {
                INDEX => px = seen[(b & 0x3f) as usize],
                DIFF => {
                    px[0] = px[0].wrapping_add((b >> 4) & 3).wrapping_sub(2);
                    px[1] = px[1].wrapping_add((b >> 2) & 3).wrapping_sub(2);
                    px[2] = px[2].wrapping_add(b & 3).wrapping_sub(2);
                }
                LUMA => {
                    let b2 = data[i];
                    i += 1;
                    let dg = (b & 0x3f).wrapping_sub(32);
                    px[0] = px[0].wrapping_add(dg.wrapping_sub(8).wrapping_add(b2 >> 4));
                    px[1] = px[1].wrapping_add(dg);
                    px[2] = px[2].wrapping_add(dg.wrapping_sub(8).wrapping_add(b2 & 0x0f));
                }
                _ => {
                    for _ in 0..(b & 0x3f) {
                        out.extend_from_slice(&px);
                    }
                }
            }
        }
        seen[hash(px)] = px;
        out.extend_from_slice(&px);
    }
    (width, height, out)
}

/// Standard base64 with padding, for frames inside JSON.
pub fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = ((chunk[0] as u32) << 16)
            | ((*chunk.get(1).unwrap_or(&0) as u32) << 8)
            | *chunk.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(TABLE[((n >> (18 - 6 * k)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_survive_a_round_trip() {
        // Flat areas, gradients, a sharp edge and transparency: every op.
        let (w, h) = (37u32, 23u32);
        let mut rgba = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let px = match (x, y) {
                    (x, _) if x < 10 => [250, 250, 250, 255],
                    (x, y) if x < 20 => [x as u8 * 3, y as u8 * 2, 100, 255],
                    (x, _) if x < 30 => [(x * 37 % 256) as u8, 9, 200, 128],
                    _ => [0, 0, 0, 0],
                };
                rgba.extend_from_slice(&px);
            }
        }
        let data = encode(&rgba, w, h);
        assert_eq!(&data[..4], b"qoif");
        assert!(data.len() < rgba.len());
        assert_eq!(decode(&data), (w, h, rgba));
    }

    #[test]
    fn base64_pads() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
    }
}
