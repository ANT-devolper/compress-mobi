//! Image detection and lossy JPEG recompression.
//!
//! Detection is done by magic bytes so we can recognize image records inside a
//! PDB container without interpreting the book structure. The MVP only handles
//! JPEG, which is what classic Kindle MOBI manga use for their page images.

use crate::pdb::PdbError;
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};

/// Lowest JPEG quality we are willing to drop to while trying to fit a cap.
const MIN_QUALITY: u8 = 20;
/// Quality decrement applied each time the encoded image overflows the cap.
const QUALITY_STEP: u8 = 10;

/// Returns `true` if `bytes` start with the JPEG magic number (`FF D8 FF`).
pub fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF
}

/// Recompress a JPEG record so it is smaller and (best-effort) fits `size_cap`.
///
/// Starting from `quality`, the image is re-encoded; if the result still
/// exceeds `size_cap`, the quality is lowered in steps down to [`MIN_QUALITY`].
/// The smallest encoding produced is used. Non-JPEG input is returned
/// unchanged, and the original bytes are kept whenever recompression would not
/// make the record smaller (so a record never grows).
pub fn recompress(bytes: &[u8], quality: u8, size_cap: usize) -> Result<Vec<u8>, PdbError> {
    if !is_jpeg(bytes) {
        return Ok(bytes.to_vec());
    }

    let img = image::load_from_memory(bytes)
        .map_err(|e| PdbError::Image(format!("decode failed: {e}")))?
        .to_rgb8();

    let mut q = quality.clamp(MIN_QUALITY, 100);
    let mut best: Option<Vec<u8>> = None;
    loop {
        let candidate = encode_jpeg(&img, q)?;
        let fits = candidate.len() <= size_cap;
        // Track the smallest encoding seen so far as a fallback.
        if best.as_ref().is_none_or(|b| candidate.len() < b.len()) {
            best = Some(candidate);
        }
        if fits || q <= MIN_QUALITY {
            break;
        }
        q = q.saturating_sub(QUALITY_STEP).max(MIN_QUALITY);
    }

    let best = best.expect("loop always produces at least one encoding");
    // Never grow a record: keep the original if recompression didn't help.
    if best.len() < bytes.len() {
        Ok(best)
    } else {
        Ok(bytes.to_vec())
    }
}

/// Encode an RGB image as JPEG at the given quality.
fn encode_jpeg(img: &image::RgbImage, quality: u8) -> Result<Vec<u8>, PdbError> {
    let mut buf = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut buf, quality);
    encoder
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|e| PdbError::Image(format!("encode failed: {e}")))?;
    Ok(buf)
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// Build a JPEG of `w`x`h` filled with deterministic pseudo-random noise so
    /// it does not compress down to almost nothing (gradients would).
    pub fn make_noisy_jpeg(w: u32, h: u32, quality: u8) -> Vec<u8> {
        let mut state: u32 = 0x1234_5678;
        let mut img = image::RgbImage::new(w, h);
        for px in img.pixels_mut() {
            // Tiny LCG for reproducible noise.
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let r = (state >> 16) as u8;
            let g = (state >> 8) as u8;
            let b = state as u8;
            *px = image::Rgb([r, g, b]);
        }
        encode_jpeg(&img, quality).expect("encode test jpeg")
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::make_noisy_jpeg;
    use super::*;

    #[test]
    fn detects_jpeg_magic() {
        assert!(is_jpeg(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00]));
    }

    #[test]
    fn rejects_non_jpeg() {
        assert!(!is_jpeg(b"HELLO record text"));
        assert!(!is_jpeg(&[0x89, b'P', b'N', b'G'])); // PNG, not handled in MVP
        assert!(!is_jpeg(&[0xFF, 0xD8])); // too short to be sure
        assert!(!is_jpeg(&[]));
    }

    #[test]
    fn passes_through_non_jpeg_unchanged() {
        let data = b"not an image record".to_vec();
        assert_eq!(recompress(&data, 50, 1024).unwrap(), data);
    }

    #[test]
    fn lowering_quality_shrinks_the_jpeg() {
        let original = make_noisy_jpeg(256, 256, 95);
        let out = recompress(&original, 40, usize::MAX).unwrap();

        assert!(is_jpeg(&out), "output must still be a JPEG");
        assert!(
            out.len() < original.len(),
            "recompressed ({}) should be smaller than original ({})",
            out.len(),
            original.len()
        );
        // Output must still decode as a valid image.
        image::load_from_memory(&out).expect("output decodes");
    }

    #[test]
    fn fits_under_a_size_cap() {
        let original = make_noisy_jpeg(256, 256, 95);
        let cap = original.len() / 3;
        let out = recompress(&original, 90, cap).unwrap();

        assert!(is_jpeg(&out));
        assert!(
            out.len() <= cap,
            "output ({}) should fit the cap ({cap})",
            out.len()
        );
    }

    #[test]
    fn keeps_original_when_recompression_would_grow_it() {
        // A tiny JPEG already near the encoder's floor: re-encoding at high
        // quality should not be allowed to make it bigger.
        let original = make_noisy_jpeg(8, 8, 20);
        let out = recompress(&original, 100, usize::MAX).unwrap();
        assert!(out.len() <= original.len());
    }
}
