//! Minimal dependency-free PNG encoder for the demo.
//!
//! Emits a valid RGB PNG using zlib "stored" (uncompressed) deflate blocks —
//! big but spec-compliant, so Word/LibreOffice render it fine. Good enough
//! for a demo image; real host apps bring their own renderer.

/// Encodes an RGB image (row-major, 3 bytes/pixel) as a PNG.
pub fn encode_rgb(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    assert_eq!(rgb.len(), (width * height * 3) as usize);

    // Raw scanlines, each prefixed with filter type 0 (None).
    let stride = (width * 3) as usize;
    let mut raw = Vec::with_capacity(rgb.len() + height as usize);
    for row in rgb.chunks_exact(stride) {
        raw.push(0);
        raw.extend_from_slice(row);
    }

    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit, RGB
    push_chunk(&mut png, b"IHDR", &ihdr);
    push_chunk(&mut png, b"IDAT", &zlib_stored(&raw));
    push_chunk(&mut png, b"IEND", &[]);
    png
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = kind.to_vec();
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

/// zlib stream using stored (BTYPE=00) deflate blocks.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01]; // CMF/FLG, no compression preset
    let mut chunks = data.chunks(0xFFFF).peekable();
    while let Some(block) = chunks.next() {
        let bfinal = if chunks.peek().is_none() { 1u8 } else { 0u8 };
        out.push(bfinal); // BTYPE=00 in upper bits
        let len = block.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Renders the demo picture: colored background with `count` white bars.
pub fn render_demo(count: u32) -> Vec<u8> {
    const W: u32 = 320;
    const H: u32 = 160;
    let palette = [
        (0x2E, 0x86, 0xC1),
        (0x28, 0xB4, 0x63),
        (0xCA, 0x6F, 0x1E),
        (0x88, 0x4E, 0xA0),
        (0xC0, 0x39, 0x2B),
    ];
    let (r, g, b) = palette[(count as usize) % palette.len()];

    let mut rgb = Vec::with_capacity((W * H * 3) as usize);
    for y in 0..H {
        for x in 0..W {
            let bar_index = x / 32;
            let in_bar = bar_index % 2 == 0
                && bar_index / 2 < count % 10
                && (20..H - 20).contains(&y)
                && x % 32 < 24;
            if in_bar {
                rgb.extend_from_slice(&[0xFF, 0xFF, 0xFF]);
            } else {
                rgb.extend_from_slice(&[r, g, b]);
            }
        }
    }
    encode_rgb(W, H, &rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_parses_as_png() {
        let png = render_demo(3);
        let size = officelink_core::png_size(&png).unwrap();
        assert_eq!((size.width, size.height), (320, 160));
    }
}
