//! Command-line interface: argument parsing and the top-level run pipeline.

use crate::mobi::{CompressOptions, CompressStats, compress_bytes};
use anyhow::{Context, bail};
use clap::Parser;
use std::path::{Path, PathBuf};

/// Compress a Kindle MOBI manga file by recompressing its embedded images.
#[derive(Debug, Parser)]
#[command(name = "compress-mobi", version, about, long_about = None)]
pub struct Cli {
    /// Path to the input .mobi file.
    pub input: PathBuf,

    /// Directory where the compressed file is written (created if missing).
    pub output_dir: PathBuf,

    /// JPEG quality (0-100) used as the starting point for recompression.
    #[arg(long, default_value_t = 75)]
    pub quality: u8,

    /// Per-image size cap in KB; quality is lowered until images fit.
    #[arg(long = "max-size-kb", default_value_t = 127)]
    pub max_size_kb: usize,
}

impl Cli {
    fn options(&self) -> CompressOptions {
        CompressOptions {
            quality: self.quality,
            max_image_bytes: self.max_size_kb.saturating_mul(1024),
        }
    }
}

/// Run the compression pipeline described by `cli`, writing the output file and
/// returning the run statistics.
pub fn run(cli: &Cli) -> anyhow::Result<CompressStats> {
    let input = std::fs::read(&cli.input)
        .with_context(|| format!("failed to read input file {}", cli.input.display()))?;

    ensure_mobi(&input, &cli.input)?;

    let output_path = resolve_output_path(&cli.input, &cli.output_dir)?;
    if same_file(&cli.input, &output_path) {
        bail!(
            "output path {} would overwrite the input file",
            output_path.display()
        );
    }

    let (output, stats) =
        compress_bytes(&input, cli.options()).context("failed to compress MOBI")?;

    std::fs::create_dir_all(&cli.output_dir)
        .with_context(|| format!("failed to create output dir {}", cli.output_dir.display()))?;
    std::fs::write(&output_path, &output)
        .with_context(|| format!("failed to write output file {}", output_path.display()))?;

    Ok(stats)
}

/// Validate that `bytes` look like a MOBI book (PDB creator id "MOBI").
fn ensure_mobi(bytes: &[u8], path: &Path) -> anyhow::Result<()> {
    let pdb = crate::pdb::PdbFile::parse(bytes)
        .with_context(|| format!("{} is not a valid PDB/MOBI file", path.display()))?;
    if &pdb.type_creator()[4..8] != b"MOBI" {
        bail!(
            "{} does not look like a MOBI file (creator id is not \"MOBI\")",
            path.display()
        );
    }
    Ok(())
}

/// Build the output file path: `output_dir` joined with the input file name.
fn resolve_output_path(input: &Path, output_dir: &Path) -> anyhow::Result<PathBuf> {
    let name = input
        .file_name()
        .with_context(|| format!("input path {} has no file name", input.display()))?;
    Ok(output_dir.join(name))
}

/// Best-effort check whether two paths point at the same file.
fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        // If `b` does not exist yet it cannot be the same file as `a`.
        _ => false,
    }
}
