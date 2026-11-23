//! A recorder of what hosts give documents, for replaying real pages in the timings (feature `record`, never in the
//! default build). With `LILYFRAME_RECORD` set to a file, every document appends its creation, its fonts, its
//! committed batches (operations as the ABI lays them out, and the batch's text) and its destruction to it;
//! `replay_tests.rs` reads it back. Without the variable, nothing is written.
//!
//! Records, little-endian, each a tag byte then the document's handle address (u64):
//! - `D`: created;
//! - `F`: a font added: its five metrics (f64), a glyph count (u32), then (codepoint u32, advance f64) per glyph,
//!   then a kerning pair count (u32) and (left u32, right u32, adjustment f64) per pair;
//! - `A`: a committed batch: an operation count (u32) and the raw operations, then a text length (u32) and its
//!   bytes;
//! - `R`: a font removed: its number (u32);
//! - `P`: a font replaced: its number (u32), then the replacement as in `F`;
//! - `X`: destroyed.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};

use super::RawOperation;
use crate::text::Font;

fn file() -> Option<&'static Mutex<File>> {
    static FILE: OnceLock<Option<Mutex<File>>> = OnceLock::new();
    FILE.get_or_init(|| {
        let path = std::env::var_os("LILYFRAME_RECORD")?;
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()?;
        Some(Mutex::new(file))
    })
    .as_ref()
}

fn write(record: &[u8]) {
    if let Some(file) = file()
        && let Ok(mut file) = file.lock()
    {
        let _ = file.write_all(record);
    }
}

fn header(tag: u8, document: usize) -> Vec<u8> {
    let mut record = vec![tag];
    record.extend_from_slice(&(document as u64).to_le_bytes());
    record
}

pub(super) fn created(document: usize) {
    if file().is_some() {
        write(&header(b'D', document));
    }
}

pub(super) fn destroyed(document: usize) {
    if file().is_some() {
        write(&header(b'X', document));
    }
}

pub(super) fn font(document: usize, font: &Font) {
    if file().is_none() {
        return;
    }
    let mut record = header(b'F', document);
    font_bytes(&mut record, font);
    write(&record);
}

pub(super) fn font_removed(document: usize, number: u32) {
    if file().is_none() {
        return;
    }
    let mut record = header(b'R', document);
    record.extend_from_slice(&number.to_le_bytes());
    write(&record);
}

pub(super) fn font_replaced(document: usize, number: u32, font: &Font) {
    if file().is_none() {
        return;
    }
    let mut record = header(b'P', document);
    record.extend_from_slice(&number.to_le_bytes());
    font_bytes(&mut record, font);
    write(&record);
}

/// A font's metrics, glyphs and kerning pairs, as `F` and `P` hold them.
fn font_bytes(record: &mut Vec<u8>, font: &Font) {
    let metrics = font.metrics();
    for value in [
        metrics.pixel_size,
        metrics.ascent,
        metrics.descent,
        metrics.line_gap,
        metrics.missing_advance,
    ] {
        record.extend_from_slice(&value.to_le_bytes());
    }
    let glyphs = font.glyphs();
    record.extend_from_slice(&(glyphs.len() as u32).to_le_bytes());
    for (codepoint, advance) in glyphs {
        record.extend_from_slice(&codepoint.to_le_bytes());
        record.extend_from_slice(&advance.to_le_bytes());
    }
    let pairs = font.kerning();
    record.extend_from_slice(&(pairs.len() as u32).to_le_bytes());
    for (left, right, adjustment) in pairs {
        record.extend_from_slice(&left.to_le_bytes());
        record.extend_from_slice(&right.to_le_bytes());
        record.extend_from_slice(&adjustment.to_le_bytes());
    }
}

pub(super) fn applied(document: usize, operations: &[RawOperation], text: &str) {
    if file().is_none() {
        return;
    }
    let mut record = header(b'A', document);
    record.extend_from_slice(&(operations.len() as u32).to_le_bytes());
    // SAFETY: plain-data `repr(C)` records, read as the bytes the host wrote (padding included, which hosts zero).
    let bytes = unsafe {
        std::slice::from_raw_parts(operations.as_ptr().cast::<u8>(), size_of_val(operations))
    };
    record.extend_from_slice(bytes);
    record.extend_from_slice(&(text.len() as u32).to_le_bytes());
    record.extend_from_slice(text.as_bytes());
    write(&record);
}
