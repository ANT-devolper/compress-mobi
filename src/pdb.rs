//! Minimal Palm Database (PDB) container parsing and serialization.
//!
//! Implemented incrementally via TDD in later steps.

use thiserror::Error;

/// Errors produced while parsing or serializing a PDB container.
#[derive(Debug, Error)]
pub enum PdbError {
    #[error("input is too small to be a valid PDB file ({0} bytes)")]
    TooSmall(usize),
    #[error("record offset {offset} is out of bounds (file is {len} bytes)")]
    OffsetOutOfBounds { offset: usize, len: usize },
    #[error("image recompression failed: {0}")]
    Image(String),
}
