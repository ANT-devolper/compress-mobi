# compress-mobi

A command-line tool (Rust) that shrinks **Kindle MOBI manga files** by recompressing their
embedded images in a lossy way, while keeping the file readable on a Kindle.

## How it works
A MOBI file is a Palm Database (PDB) container whose images are stored as individual JPEG records.
`compress-mobi` rewrites only those image records — recompressing each one (and lowering quality
until it fits the per-image size cap) — and leaves everything else untouched, so the book still
opens normally.

## Usage
```
compress-mobi <INPUT> <OUTPUT_DIR> [--quality N] [--max-size-kb N]
```
- `INPUT` is either a `.mobi` file or a directory. When it is a directory, every `.mobi` file
  directly inside it is compressed (non-recursive). Failures on individual files are reported at
  the end and the process exits non-zero if any file failed.
- `OUTPUT_DIR` is resolved relative to the current directory; each output reuses its input name.
- `--quality` JPEG quality 0-100 (default 75).
- `--max-size-kb` per-image size cap in KB (default 127).

## Status
MVP in progress: classic MOBI only, recompress-only (no downscale yet). A graphical UI is planned
for a later phase. See `CLAUDE.md` for project guidelines.

## Development
```
cargo test            # full suite (unit + CLI integration)
cargo build --release
```
