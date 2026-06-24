//! Image detection and lossy JPEG recompression.
//!
//! Detection is done by magic bytes so we can recognize image records inside a
//! PDB container without interpreting the book structure. The MVP only handles
//! JPEG, which is what classic Kindle MOBI manga use for their page images.

/// Returns `true` if `bytes` start with the JPEG magic number (`FF D8 FF`).
pub fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF
}

#[cfg(test)]
mod tests {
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
}
