//! compress-mobi: lossy image compression for Kindle MOBI manga files.
//!
//! The crate exposes a small library used by the CLI binary. The core idea is
//! to treat a MOBI file as a Palm Database (PDB) container, recompress the
//! image records (JPEG) in place and rewrite the container, keeping every other
//! record untouched so the Kindle can still open the book.

pub mod cli;
pub mod image_compress;
pub mod mobi;
pub mod pdb;

pub use cli::{Cli, FileOutcome, RunReport, run};
pub use mobi::{CompressOptions, CompressStats, compress_bytes};

#[cfg(test)]
mod tests {
    #[test]
    fn crate_builds() {
        assert_eq!(2 + 2, 4);
    }
}
