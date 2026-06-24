//! Integration test: run the compiled binary against a temporary MOBI file.

use image::{ExtendedColorType, ImageEncoder, codecs::jpeg::JpegEncoder};
use std::process::Command;

/// Build a minimal PDB/MOBI byte stream with the given record payloads.
fn build_mobi(records: &[Vec<u8>]) -> Vec<u8> {
    const HEADER_LEN: usize = 78;
    let mut header = [0u8; HEADER_LEN];
    header[..7].copy_from_slice(b"Manga 1");
    header[60..68].copy_from_slice(b"BOOKMOBI"); // type "BOOK" + creator "MOBI"
    header[76..78].copy_from_slice(&(records.len() as u16).to_be_bytes());

    let gap = [0u8, 0u8];
    let record_list_end = HEADER_LEN + records.len() * 8;
    let mut offset = record_list_end + gap.len();

    let mut out = Vec::new();
    out.extend_from_slice(&header);
    for (i, r) in records.iter().enumerate() {
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.push(0); // attributes
        out.extend_from_slice(&[0, 0, i as u8]); // unique id
        offset += r.len();
    }
    out.extend_from_slice(&gap);
    for r in records {
        out.extend_from_slice(r);
    }
    out
}

/// Encode a noisy JPEG so it does not compress away to nothing.
fn noisy_jpeg(w: u32, h: u32, quality: u8) -> Vec<u8> {
    let mut state: u32 = 0xC0FFEE;
    let mut img = image::RgbImage::new(w, h);
    for px in img.pixels_mut() {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *px = image::Rgb([(state >> 16) as u8, (state >> 8) as u8, state as u8]);
    }
    let mut buf = Vec::new();
    JpegEncoder::new_with_quality(&mut buf, quality)
        .write_image(img.as_raw(), w, h, ExtendedColorType::Rgb8)
        .unwrap();
    buf
}

#[test]
fn compresses_a_mobi_into_the_output_dir() {
    let dir = tempfile::tempdir().unwrap();
    let input_path = dir.path().join("Manga 1.mobi");
    let output_dir = dir.path().join("out");

    let mobi = build_mobi(&[
        b"<html>page</html>".to_vec(),
        noisy_jpeg(256, 256, 95),
        b"FLISFCIS".to_vec(),
    ]);
    let input_len = mobi.len();
    std::fs::write(&input_path, &mobi).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_compress-mobi"))
        .arg(&input_path)
        .arg(&output_dir)
        .arg("--quality")
        .arg("40")
        .output()
        .expect("binary runs");

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let out_file = output_dir.join("Manga 1.mobi");
    assert!(out_file.exists(), "output file should be created");
    let out_len = std::fs::metadata(&out_file).unwrap().len() as usize;
    assert!(
        out_len < input_len,
        "output ({out_len}) should be smaller than input ({input_len})"
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Compressed 1 image"), "summary: {stdout}");
}

#[test]
fn rejects_non_mobi_input() {
    let dir = tempfile::tempdir().unwrap();
    let input_path = dir.path().join("not.mobi");
    // Valid PDB header but creator id is not "MOBI".
    let mut bogus = build_mobi(&[b"text".to_vec()]);
    bogus[60..68].copy_from_slice(b"BOOKTEST");
    std::fs::write(&input_path, &bogus).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_compress-mobi"))
        .arg(&input_path)
        .arg(dir.path().join("out"))
        .output()
        .expect("binary runs");

    assert!(!output.status.success(), "should reject non-MOBI input");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("MOBI"), "stderr: {stderr}");
}
