# compress-mobi — Project Guidelines

## Vision
A Rust **command-line tool** that takes a **MOBI manga file** (image-heavy) and produces a
**smaller copy** by recompressing the embedded images in a **lossy** way, while preserving the
container structure so the **Kindle keeps reading it normally**. A graphical UI is planned for a
later phase; the core lives in a **reusable library** (`src/lib.rs`) consumed by the CLI binary.

## How MOBI stores images (technical basis)
A MOBI file is a **Palm Database (PDB)** container: a 78-byte header, a list of record-info
entries (each holding a record's absolute offset), then the record bytes. **Images live in their
own records**, usually **JPEG** (magic `FF D8 FF`). Classic Kindle MOBI caps each image at ~127 KB.

The MVP is **content-agnostic**: we do not interpret the book text/index. We iterate records,
detect image records by magic bytes, recompress each one, and **rewrite the PDB recomputing the
offsets**. Keeping the same record count and order means every internal MOBI index (e.g. "first
image record") stays valid — only image record *contents* change. This avoids depending on a
mature MOBI *writer* crate (none exists in Rust: `mobi` is read-only, `rbook` lacks MOBI).

## Scope (MVP)
- **Format:** classic MOBI only (no AZW3/KF8 yet).
- **Compression:** `--quality` (default 75) **plus a per-image size cap** (default 127 KB); lower
  the quality automatically until the recompressed image fits the cap.
- **Resolution:** recompress only, keep original resolution (no downscale yet).
- **CLI:** `compress-mobi <INPUT> <OUTPUT_DIR> [--quality N] [--max-size-kb N]`, where `INPUT` is
  either a `.mobi` file or a directory. For a directory, every `.mobi` directly inside it is
  compressed (non-recursive); per-file failures are collected and reported instead of aborting the
  batch, and the process exits non-zero if any file failed. The output reuses each input file name.

## Stack & architecture
- Rust (edition 2024), single crate with both a library and a binary.
- `clap` (derive) for CLI parsing.
- `image` (pure Rust, JPEG feature only) for decode/encode with adjustable quality.
- `anyhow` at the binary boundary, `thiserror` for typed library errors.
- `tempfile` (dev-dependency) for fixtures and I/O tests.
- PDB parsing uses native `from_be_bytes`/slices (no `byteorder`).

Modules:
- `src/pdb.rs` — parse/serialize the PDB container (recomputes offsets on write).
- `src/image_compress.rs` — magic-byte detection + lossy JPEG recompression.
- `src/mobi.rs` — orchestration: recompress image records, return a smaller file + stats.
- `src/main.rs` — thin CLI: read file, call lib, write to output dir, print a summary.

## Working method (mandatory)
- **TDD always:** every feature follows **red → green → refactor**. No production code without a
  failing test written first.
- **Keep tests green:** run `cargo test` after any change; if something breaks, fix it before
  moving on or committing.
- **Bugs become regression tests:** every identified bug is first reproduced by a **failing
  regression test**, then fixed — so it can never silently return.
- **Run tests before committing.**
- **Automatic, descriptive commits:** commits may be made automatically using **Conventional
  Commits** (`feat:`, `fix:`, `test:`, `refactor:`, `chore:`), small and focused on one coherent
  change.
- **Kindle compatibility is a hard requirement:** no change may break opening the file on a
  Kindle; preserve PDB structure and per-image size limits.
- **English is the project's default language:** all artifacts are written **in English only** —
  code and identifiers, comments, `CLAUDE.md`, `README.md`, other docs, commit messages, and CLI
  text (help/errors/output).

## Commands
- `cargo test` — run the full test suite (unit + CLI integration).
- `cargo build --release` — build the optimized binary.
- `cargo run -- <FILE.mobi> <OUTPUT_DIR>` — run the tool.
