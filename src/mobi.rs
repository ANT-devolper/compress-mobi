//! Orchestration: load a MOBI (PDB) file, recompress its image records and
//! produce a smaller file that the Kindle can still open.

use crate::image_compress::{is_jpeg, recompress};
use crate::pdb::{PdbError, PdbFile};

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

impl CompressStats {
    /// Bytes saved by the run (0 if it grew, which should not happen).
    pub fn bytes_saved(&self) -> usize {
        self.input_bytes.saturating_sub(self.output_bytes)
    }

    /// Size reduction as a percentage of the input (0.0 if input is empty).
    pub fn reduction_percent(&self) -> f64 {
        if self.input_bytes == 0 {
            0.0
        } else {
            self.bytes_saved() as f64 / self.input_bytes as f64 * 100.0
        }
    }
}

/// Compress every image record in a MOBI file held in memory.
///
/// The book structure is left untouched: each JPEG record is recompressed in
/// place (only when that makes it smaller) and the PDB container is rewritten
/// with recomputed offsets, so record count and order are preserved.
pub fn compress_bytes(
    input: &[u8],
    opts: CompressOptions,
) -> Result<(Vec<u8>, CompressStats), PdbError> {
    let mut pdb = PdbFile::parse(input)?;
    let mut images_recompressed = 0;

    for record in &mut pdb.records {
        if !is_jpeg(&record.data) {
            continue;
        }
        let recompressed = recompress(&record.data, opts.quality, opts.max_image_bytes)?;
        if recompressed.len() < record.data.len() {
            record.data = recompressed;
            images_recompressed += 1;
        }
    }

    let output = pdb.to_bytes();
    let stats = CompressStats {
        input_bytes: input.len(),
        output_bytes: output.len(),
        images_recompressed,
    };
    Ok((output, stats))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_compress::test_support::make_noisy_jpeg;
    use crate::pdb::test_support::build_pdb;

    #[test]
    fn recompresses_images_and_preserves_other_records() {
        let text_a = b"<html>cover page</html>".to_vec();
        let big_jpeg = make_noisy_jpeg(256, 256, 95);
        let text_b = b"FLISFCIS-trailing-metadata".to_vec();
        let records = vec![text_a.clone(), big_jpeg.clone(), text_b.clone()];
        let input = build_pdb("Manga Vol 1", b"BOOKMOBI", &[0, 0], &records);

        let opts = CompressOptions {
            quality: 50,
            max_image_bytes: usize::MAX,
        };
        let (output, stats) = compress_bytes(&input, opts).expect("compresses");

        assert!(
            output.len() < input.len(),
            "output ({}) should be smaller than input ({})",
            output.len(),
            input.len()
        );
        assert_eq!(stats.images_recompressed, 1);
        assert_eq!(stats.input_bytes, input.len());
        assert_eq!(stats.output_bytes, output.len());

        // The output is still a valid PDB with the same record count and order.
        let parsed = PdbFile::parse(&output).expect("output parses");
        assert_eq!(parsed.records.len(), 3);
        assert_eq!(parsed.records[0].data, text_a, "non-image record untouched");
        assert_eq!(parsed.records[2].data, text_b, "trailing record untouched");
        assert!(is_jpeg(&parsed.records[1].data), "image still a JPEG");
        assert!(
            parsed.records[1].data.len() < big_jpeg.len(),
            "image record got smaller"
        );
        // Header (type/creator) preserved.
        assert_eq!(parsed.type_creator(), b"BOOKMOBI");
    }

    #[test]
    fn no_image_records_leaves_file_effectively_unchanged() {
        let records = vec![b"only text".to_vec(), b"more text".to_vec()];
        let input = build_pdb("No Images", b"BOOKMOBI", &[0, 0], &records);

        let (output, stats) = compress_bytes(&input, CompressOptions::default()).unwrap();

        assert_eq!(stats.images_recompressed, 0);
        assert_eq!(output, input, "round-trips byte-for-byte");
    }
}
