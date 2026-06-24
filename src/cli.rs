//! Command-line interface: argument parsing and the top-level run pipeline.

use crate::mobi::{CompressOptions, CompressStats, compress_bytes};
use anyhow::{Context, bail};
use clap::Parser;
use std::path::{Path, PathBuf};

/// Compress Kindle MOBI manga files by recompressing their embedded images.
#[derive(Debug, Parser)]
#[command(name = "compress-mobi", version, about, long_about = None)]
pub struct Cli {
    /// Path to a .mobi file, or a directory whose .mobi files are all compressed.
    pub input: PathBuf,

    /// Directory where the compressed file(s) are written (created if missing).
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

/// Result of compressing a single input file.
#[derive(Debug)]
pub struct FileOutcome {
    /// The input file this outcome refers to.
    pub path: PathBuf,
    /// `Ok` with stats, or `Err` with a human-readable message (the batch keeps
    /// going past failures, so errors are stored rather than propagated).
    pub result: Result<CompressStats, String>,
}

/// Aggregated report of a run over one file or a whole directory.
#[derive(Debug, Default)]
pub struct RunReport {
    pub outcomes: Vec<FileOutcome>,
}

impl RunReport {
    /// Number of files compressed successfully.
    pub fn succeeded(&self) -> usize {
        self.outcomes.iter().filter(|o| o.result.is_ok()).count()
    }

    /// Number of files that failed.
    pub fn failed(&self) -> usize {
        self.outcomes.iter().filter(|o| o.result.is_err()).count()
    }

    /// Whether any file failed.
    pub fn had_failures(&self) -> bool {
        self.failed() > 0
    }

    /// Total input bytes across successful files.
    pub fn total_input_bytes(&self) -> usize {
        self.successful_stats().map(|s| s.input_bytes).sum()
    }

    /// Total output bytes across successful files.
    pub fn total_output_bytes(&self) -> usize {
        self.successful_stats().map(|s| s.output_bytes).sum()
    }

    /// Total images recompressed across successful files.
    pub fn total_images(&self) -> usize {
        self.successful_stats().map(|s| s.images_recompressed).sum()
    }

    fn successful_stats(&self) -> impl Iterator<Item = &CompressStats> {
        self.outcomes.iter().filter_map(|o| o.result.as_ref().ok())
    }
}

/// Run the compression pipeline described by `cli`.
///
/// When `input` is a file, that single file is compressed. When it is a
/// directory, every `.mobi` file directly inside it (non-recursive) is
/// compressed; per-file failures are collected instead of aborting the batch.
pub fn run(cli: &Cli) -> anyhow::Result<RunReport> {
    let opts = cli.options();

    let meta = std::fs::metadata(&cli.input)
        .with_context(|| format!("failed to read input {}", cli.input.display()))?;

    let inputs = if meta.is_dir() {
        let mut files = list_mobi_files(&cli.input)?;
        files.sort();
        if files.is_empty() {
            bail!("no .mobi files found in {}", cli.input.display());
        }
        files
    } else {
        vec![cli.input.clone()]
    };

    let outcomes = inputs
        .into_iter()
        .map(|path| {
            let result =
                compress_one_file(&path, &cli.output_dir, opts).map_err(|e| format!("{e:#}"));
            FileOutcome { path, result }
        })
        .collect();

    Ok(RunReport { outcomes })
}

/// Compress one MOBI file and write it into `output_dir`.
fn compress_one_file(
    input_path: &Path,
    output_dir: &Path,
    opts: CompressOptions,
) -> anyhow::Result<CompressStats> {
    let input = std::fs::read(input_path)
        .with_context(|| format!("failed to read input file {}", input_path.display()))?;

    ensure_mobi(&input, input_path)?;

    let output_path = resolve_output_path(input_path, output_dir)?;
    if same_file(input_path, &output_path) {
        bail!(
            "output path {} would overwrite the input file",
            output_path.display()
        );
    }

    let (output, stats) = compress_bytes(&input, opts).context("failed to compress MOBI")?;

    std::fs::create_dir_all(output_dir)
        .with_context(|| format!("failed to create output dir {}", output_dir.display()))?;
    std::fs::write(&output_path, &output)
        .with_context(|| format!("failed to write output file {}", output_path.display()))?;

    Ok(stats)
}

/// List the `.mobi` files directly inside `dir` (non-recursive).
fn list_mobi_files(dir: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let entries =
        std::fs::read_dir(dir).with_context(|| format!("failed to read dir {}", dir.display()))?;
    for entry in entries {
        let path = entry
            .with_context(|| format!("failed to read an entry in {}", dir.display()))?
            .path();
        if path.is_file() && has_mobi_extension(&path) {
            files.push(path);
        }
    }
    Ok(files)
}

/// Whether `path` has a `.mobi` extension (case-insensitive).
fn has_mobi_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("mobi"))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_compress::test_support::make_noisy_jpeg;
    use crate::pdb::test_support::build_pdb;

    /// A valid synthetic MOBI with one text record and one large image record.
    fn valid_mobi() -> Vec<u8> {
        build_pdb(
            "Manga",
            b"BOOKMOBI",
            &[0, 0],
            &[b"<html>page</html>".to_vec(), make_noisy_jpeg(256, 256, 95)],
        )
    }

    fn cli_for(input: &Path, output_dir: &Path) -> Cli {
        Cli {
            input: input.to_path_buf(),
            output_dir: output_dir.to_path_buf(),
            quality: 40,
            max_size_kb: 127,
        }
    }

    #[test]
    fn compresses_all_mobi_files_in_a_directory() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        std::fs::write(dir.path().join("a.mobi"), valid_mobi()).unwrap();
        std::fs::write(dir.path().join("b.mobi"), valid_mobi()).unwrap();
        // A non-.mobi file must be ignored.
        std::fs::write(dir.path().join("notes.txt"), b"ignore me").unwrap();

        let report = run(&cli_for(dir.path(), &out)).unwrap();

        assert_eq!(report.succeeded(), 2);
        assert_eq!(report.failed(), 0);
        assert!(out.join("a.mobi").exists());
        assert!(out.join("b.mobi").exists());
        assert!(!out.join("notes.txt").exists());
    }

    #[test]
    fn continues_past_a_failing_file_and_reports_it() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        std::fs::write(dir.path().join("good.mobi"), valid_mobi()).unwrap();
        // Valid PDB but creator id is not MOBI -> ensure_mobi rejects it.
        let mut bad = valid_mobi();
        bad[60..68].copy_from_slice(b"BOOKTEST");
        std::fs::write(dir.path().join("bad.mobi"), bad).unwrap();

        let report = run(&cli_for(dir.path(), &out)).unwrap();

        assert_eq!(report.succeeded(), 1);
        assert_eq!(report.failed(), 1);
        assert!(report.had_failures());
        assert!(out.join("good.mobi").exists());
        let bad_outcome = report
            .outcomes
            .iter()
            .find(|o| o.path.ends_with("bad.mobi"))
            .unwrap();
        assert!(bad_outcome.result.as_ref().unwrap_err().contains("MOBI"));
    }

    #[test]
    fn errors_when_directory_has_no_mobi_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("readme.txt"), b"nothing here").unwrap();

        let err = run(&cli_for(dir.path(), &dir.path().join("out"))).unwrap_err();
        assert!(err.to_string().contains("no .mobi files found"));
    }

    #[test]
    fn single_file_input_still_works() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("solo.mobi");
        let out = dir.path().join("out");
        std::fs::write(&input, valid_mobi()).unwrap();

        let report = run(&cli_for(&input, &out)).unwrap();

        assert_eq!(report.outcomes.len(), 1);
        assert_eq!(report.succeeded(), 1);
        assert!(out.join("solo.mobi").exists());
    }
}
