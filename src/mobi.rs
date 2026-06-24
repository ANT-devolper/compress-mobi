//! Orchestration: load a MOBI (PDB) file, recompress its image records and
//! produce a smaller file that the Kindle can still open.

/// Options controlling the lossy recompression.
#[derive(Debug, Clone, Copy)]
pub struct CompressOptions {
    /// JPEG quality (0-100) used as the starting point for recompression.
    pub quality: u8,
    /// Maximum size in bytes allowed per image record. Larger results force the
    /// quality down until the image fits.
    pub max_image_bytes: usize,
}

impl Default for CompressOptions {
    fn default() -> Self {
        Self {
            quality: 75,
            // Kindle classic MOBI caps embedded images at ~127 KB.
            max_image_bytes: 127 * 1024,
        }
    }
}

/// Summary of a compression run.
#[derive(Debug, Default, Clone, Copy)]
pub struct CompressStats {
    pub input_bytes: usize,
    pub output_bytes: usize,
    pub images_recompressed: usize,
}

/// Compress every image record in a MOBI file held in memory.
///
/// Implemented incrementally via TDD in later steps.
pub fn compress_bytes(
    _input: &[u8],
    _opts: CompressOptions,
) -> Result<(Vec<u8>, CompressStats), crate::pdb::PdbError> {
    todo!("implemented in the orchestration step")
}
