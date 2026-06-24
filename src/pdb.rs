//! Minimal Palm Database (PDB) container parsing and serialization.
//!
//! A PDB file is laid out as:
//! - a fixed 78-byte header (name, dates, type/creator, record count, ...);
//! - a list of `num_records` record-info entries, 8 bytes each
//!   (`u32` absolute data offset + 1 attribute byte + 3-byte unique id);
//! - an optional gap (padding) before the first record;
//! - the record data, stored contiguously.
//!
//! We keep the 78-byte header verbatim (only patching the record count on
//! write) and store each record's attribute/unique-id bytes and payload, so a
//! parse/serialize round-trip reproduces the file while letting us swap a
//! record's payload and recompute every offset.

use thiserror::Error;

/// Size of the fixed PDB header in bytes.
pub const HEADER_LEN: usize = 78;
/// Size of a single record-info entry in bytes.
pub const RECORD_INFO_LEN: usize = 8;
/// Offset of the `u16` record count inside the header.
const NUM_RECORDS_OFFSET: usize = 76;

/// Errors produced while parsing or serializing a PDB container.
#[derive(Debug, Error)]
pub enum PdbError {
    #[error("input is too small to be a valid PDB file ({0} bytes)")]
    TooSmall(usize),
    #[error("record offset {offset} is out of bounds (file is {len} bytes)")]
    OffsetOutOfBounds { offset: usize, len: usize },
    #[error("record offsets are not in ascending order")]
    UnorderedOffsets,
    #[error("image recompression failed: {0}")]
    Image(String),
}

/// A single PDB record: its metadata bytes plus its raw payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Record attribute byte from the record-info entry.
    pub attributes: u8,
    /// 3-byte unique id from the record-info entry.
    pub unique_id: [u8; 3],
    /// Raw payload bytes of the record.
    pub data: Vec<u8>,
}

/// A parsed PDB container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdbFile {
    /// The verbatim 78-byte header.
    pub header: [u8; HEADER_LEN],
    /// Padding bytes between the record-info list and the first record.
    pub gap: Vec<u8>,
    /// The records, in file order.
    pub records: Vec<Record>,
}

impl PdbFile {
    /// Parse a PDB container from raw bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, PdbError> {
        if bytes.len() < HEADER_LEN {
            return Err(PdbError::TooSmall(bytes.len()));
        }

        let mut header = [0u8; HEADER_LEN];
        header.copy_from_slice(&bytes[..HEADER_LEN]);

        let num_records =
            u16::from_be_bytes([bytes[NUM_RECORDS_OFFSET], bytes[NUM_RECORDS_OFFSET + 1]]) as usize;

        let record_list_end = HEADER_LEN + num_records * RECORD_INFO_LEN;
        if bytes.len() < record_list_end {
            return Err(PdbError::TooSmall(bytes.len()));
        }

        // Read the record-info entries: absolute data offset + attributes + id.
        let mut offsets = Vec::with_capacity(num_records);
        let mut metas = Vec::with_capacity(num_records);
        for i in 0..num_records {
            let entry = HEADER_LEN + i * RECORD_INFO_LEN;
            let offset = u32::from_be_bytes([
                bytes[entry],
                bytes[entry + 1],
                bytes[entry + 2],
                bytes[entry + 3],
            ]) as usize;
            let attributes = bytes[entry + 4];
            let unique_id = [bytes[entry + 5], bytes[entry + 6], bytes[entry + 7]];
            offsets.push(offset);
            metas.push((attributes, unique_id));
        }

        // Offsets must be in ascending order and within the file.
        for &offset in &offsets {
            if offset > bytes.len() {
                return Err(PdbError::OffsetOutOfBounds {
                    offset,
                    len: bytes.len(),
                });
            }
        }
        for pair in offsets.windows(2) {
            if pair[0] > pair[1] {
                return Err(PdbError::UnorderedOffsets);
            }
        }

        // The gap is everything between the record list and the first record.
        let first_data = offsets.first().copied().unwrap_or(bytes.len());
        if first_data < record_list_end {
            return Err(PdbError::OffsetOutOfBounds {
                offset: first_data,
                len: bytes.len(),
            });
        }
        let gap = bytes[record_list_end..first_data].to_vec();

        // Each record spans from its offset to the next offset (or EOF).
        let mut records = Vec::with_capacity(num_records);
        for i in 0..num_records {
            let start = offsets[i];
            let end = offsets.get(i + 1).copied().unwrap_or(bytes.len());
            let (attributes, unique_id) = metas[i];
            records.push(Record {
                attributes,
                unique_id,
                data: bytes[start..end].to_vec(),
            });
        }

        Ok(PdbFile {
            header,
            gap,
            records,
        })
    }

    /// The `type`/`creator` 8 bytes from the header (offsets 60..68).
    pub fn type_creator(&self) -> &[u8] {
        &self.header[60..68]
    }

    /// Serialize the container back to bytes, recomputing every record offset
    /// from the current record sizes. The header's record count is patched to
    /// match `records`; all other header bytes are kept verbatim.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut header = self.header;
        let num = self.records.len() as u16;
        header[NUM_RECORDS_OFFSET..NUM_RECORDS_OFFSET + 2].copy_from_slice(&num.to_be_bytes());

        let record_list_end = HEADER_LEN + self.records.len() * RECORD_INFO_LEN;
        let first_offset = record_list_end + self.gap.len();

        // Compute sequential, contiguous offsets from the record sizes.
        let mut offsets = Vec::with_capacity(self.records.len());
        let mut cur = first_offset;
        for r in &self.records {
            offsets.push(cur);
            cur += r.data.len();
        }

        let total = cur;
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&header);
        for (i, r) in self.records.iter().enumerate() {
            out.extend_from_slice(&(offsets[i] as u32).to_be_bytes());
            out.push(r.attributes);
            out.extend_from_slice(&r.unique_id);
        }
        out.extend_from_slice(&self.gap);
        for r in &self.records {
            out.extend_from_slice(&r.data);
        }
        out
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// Build a synthetic PDB file from record payloads, for tests.
    ///
    /// `name` is truncated/zero-padded to 32 bytes; `type_creator` fills header
    /// bytes 60..68; `gap` is the padding before the first record.
    pub fn build_pdb(
        name: &str,
        type_creator: &[u8; 8],
        gap: &[u8],
        records: &[Vec<u8>],
    ) -> Vec<u8> {
        let mut header = [0u8; HEADER_LEN];
        let name_bytes = name.as_bytes();
        let n = name_bytes.len().min(32);
        header[..n].copy_from_slice(&name_bytes[..n]);
        header[60..68].copy_from_slice(type_creator);
        let num = records.len() as u16;
        header[NUM_RECORDS_OFFSET..NUM_RECORDS_OFFSET + 2].copy_from_slice(&num.to_be_bytes());

        let record_list_end = HEADER_LEN + records.len() * RECORD_INFO_LEN;
        let first_offset = record_list_end + gap.len();

        let mut offsets = Vec::with_capacity(records.len());
        let mut cur = first_offset;
        for r in records {
            offsets.push(cur);
            cur += r.len();
        }

        let mut out = Vec::new();
        out.extend_from_slice(&header);
        for (i, r) in records.iter().enumerate() {
            let _ = r;
            out.extend_from_slice(&(offsets[i] as u32).to_be_bytes());
            out.push(0); // attributes
            out.extend_from_slice(&[0, 0, (i & 0xff) as u8]); // unique id
        }
        out.extend_from_slice(gap);
        for r in records {
            out.extend_from_slice(r);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::build_pdb;
    use super::*;

    #[test]
    fn parses_header_and_records() {
        let records = vec![b"HELLO".to_vec(), vec![0xFF, 0xD8, 0xFF, b'w', b'o']];
        let bytes = build_pdb("My Manga", b"BOOKMOBI", &[0, 0], &records);

        let pdb = PdbFile::parse(&bytes).expect("should parse");

        assert_eq!(pdb.records.len(), 2);
        assert_eq!(pdb.records[0].data, b"HELLO");
        assert_eq!(pdb.records[1].data, vec![0xFF, 0xD8, 0xFF, b'w', b'o']);
        assert_eq!(pdb.gap, vec![0, 0]);
        assert_eq!(&pdb.header[..8], b"My Manga");
        assert_eq!(pdb.type_creator(), b"BOOKMOBI");
        // Unique id of the third record-info slot encodes the index.
        assert_eq!(pdb.records[1].unique_id, [0, 0, 1]);
    }

    #[test]
    fn rejects_too_small_input() {
        let err = PdbFile::parse(&[0u8; 10]).unwrap_err();
        assert!(matches!(err, PdbError::TooSmall(10)));
    }

    #[test]
    fn parses_empty_record_list() {
        let bytes = build_pdb("Empty", b"BOOKMOBI", &[], &[]);
        let pdb = PdbFile::parse(&bytes).expect("should parse");
        assert_eq!(pdb.records.len(), 0);
    }

    #[test]
    fn round_trips_byte_for_byte() {
        let records = vec![b"first".to_vec(), b"second-record".to_vec(), b"3".to_vec()];
        let bytes = build_pdb("Round Trip", b"BOOKMOBI", &[0, 0], &records);

        let pdb = PdbFile::parse(&bytes).expect("should parse");
        assert_eq!(pdb.to_bytes(), bytes, "serialize must reproduce the input");
    }

    #[test]
    fn recomputes_offsets_after_resizing_a_record() {
        let records = vec![b"AAA".to_vec(), b"BBBBBB".to_vec(), b"CC".to_vec()];
        let bytes = build_pdb("Resize", b"BOOKMOBI", &[0, 0], &records);

        let mut pdb = PdbFile::parse(&bytes).expect("should parse");
        // Shrink the middle record; offsets of later records must follow.
        pdb.records[1].data = b"B".to_vec();

        let reserialized = pdb.to_bytes();
        let reparsed = PdbFile::parse(&reserialized).expect("should re-parse");

        assert_eq!(reparsed.records[0].data, b"AAA");
        assert_eq!(reparsed.records[1].data, b"B");
        assert_eq!(reparsed.records[2].data, b"CC");
        // The third record now starts earlier; the file is shorter by 5 bytes.
        assert_eq!(reserialized.len(), bytes.len() - 5);
    }
}
