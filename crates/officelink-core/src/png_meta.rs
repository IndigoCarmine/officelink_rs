use crate::Error;

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Pixel dimensions read from a PNG IHDR chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PngSize {
    pub width: u32,
    pub height: u32,
}

/// Reads width/height from the IHDR chunk of a PNG byte stream.
///
/// The host app supplies ready-made PNG bytes, so no decoder dependency is
/// needed — only the fixed-layout header is inspected (signature + first
/// chunk, which the PNG spec requires to be IHDR).
pub fn png_size(bytes: &[u8]) -> Result<PngSize, Error> {
    // signature(8) + chunk length(4) + "IHDR"(4) + width(4) + height(4)
    if bytes.len() < 24 || bytes[..8] != PNG_SIGNATURE {
        return Err(Error::NotPng);
    }
    let ihdr_len = u32::from_be_bytes(bytes[8..12].try_into().unwrap());
    if ihdr_len != 13 || &bytes[12..16] != b"IHDR" {
        return Err(Error::NotPng);
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    if width == 0 || height == 0 {
        return Err(Error::NotPng);
    }
    Ok(PngSize { width, height })
}

#[cfg(test)]
pub(crate) fn test_png(width: u32, height: u32) -> Vec<u8> {
    // Signature + IHDR only. Enough for png_size(); not a renderable PNG.
    let mut v = PNG_SIGNATURE.to_vec();
    v.extend_from_slice(&13u32.to_be_bytes());
    v.extend_from_slice(b"IHDR");
    v.extend_from_slice(&width.to_be_bytes());
    v.extend_from_slice(&height.to_be_bytes());
    v.extend_from_slice(&[8, 6, 0, 0, 0]); // bit depth, color type, comp, filter, interlace
    v.extend_from_slice(&[0, 0, 0, 0]); // CRC (not verified by png_size)
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dimensions() {
        let png = test_png(640, 480);
        assert_eq!(
            png_size(&png).unwrap(),
            PngSize {
                width: 640,
                height: 480
            }
        );
    }

    #[test]
    fn rejects_non_png() {
        assert!(matches!(
            png_size(b"not a png at all, sorry!"),
            Err(Error::NotPng)
        ));
        assert!(matches!(png_size(&[]), Err(Error::NotPng)));
    }

    #[test]
    fn rejects_truncated() {
        let png = test_png(1, 1);
        assert!(matches!(png_size(&png[..20]), Err(Error::NotPng)));
    }

    #[test]
    fn rejects_zero_dimensions() {
        assert!(matches!(png_size(&test_png(0, 10)), Err(Error::NotPng)));
        assert!(matches!(png_size(&test_png(10, 0)), Err(Error::NotPng)));
    }

    #[test]
    fn rejects_wrong_first_chunk() {
        let mut png = test_png(1, 1);
        png[12..16].copy_from_slice(b"IDAT");
        assert!(matches!(png_size(&png), Err(Error::NotPng)));
    }
}
