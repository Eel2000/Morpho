// QOI decoding for preview frames (https://qoiformat.org). Loaded by the
// panel's webview, and by the extension's tests through `require`.
(function (root) {
  'use strict';

  /** Decodes QOI bytes into RGBA pixels. */
  function qoiDecode(bytes) {
    if (bytes[0] !== 0x71 || bytes[1] !== 0x6f || bytes[2] !== 0x69 || bytes[3] !== 0x66) {
      throw new Error('not a QOI image');
    }
    const width = ((bytes[4] << 24) | (bytes[5] << 16) | (bytes[6] << 8) | bytes[7]) >>> 0;
    const height = ((bytes[8] << 24) | (bytes[9] << 16) | (bytes[10] << 8) | bytes[11]) >>> 0;
    const total = width * height * 4;
    const pixels = new Uint8ClampedArray(total);
    const seen = new Uint8Array(64 * 4);
    let r = 0, g = 0, b = 0, a = 255;
    let p = 14;
    let o = 0;
    while (o < total) {
      const op = bytes[p++];
      let run = 0;
      if (op === 0xfe) {
        r = bytes[p++]; g = bytes[p++]; b = bytes[p++];
      } else if (op === 0xff) {
        r = bytes[p++]; g = bytes[p++]; b = bytes[p++]; a = bytes[p++];
      } else {
        switch (op >> 6) {
          case 0: {
            const i = op * 4;
            r = seen[i]; g = seen[i + 1]; b = seen[i + 2]; a = seen[i + 3];
            break;
          }
          case 1:
            r = (r + ((op >> 4) & 3) - 2) & 255;
            g = (g + ((op >> 2) & 3) - 2) & 255;
            b = (b + (op & 3) - 2) & 255;
            break;
          case 2: {
            const dg = (op & 63) - 32;
            const second = bytes[p++];
            r = (r + dg - 8 + (second >> 4)) & 255;
            g = (g + dg) & 255;
            b = (b + dg - 8 + (second & 15)) & 255;
            break;
          }
          default:
            run = op & 63;
        }
      }
      const h = ((r * 3 + g * 5 + b * 7 + a * 11) % 64) * 4;
      seen[h] = r; seen[h + 1] = g; seen[h + 2] = b; seen[h + 3] = a;
      for (let k = 0; k <= run && o < total; k++) {
        pixels[o++] = r; pixels[o++] = g; pixels[o++] = b; pixels[o++] = a;
      }
    }
    return { width, height, pixels };
  }

  /** Base64 text to bytes. */
  function fromBase64(text) {
    const binary = atob(text);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
    return bytes;
  }

  root.qoiDecode = qoiDecode;
  root.fromBase64 = fromBase64;
  if (typeof module !== 'undefined') module.exports = { qoiDecode, fromBase64 };
})(typeof window !== 'undefined' ? window : globalThis);
