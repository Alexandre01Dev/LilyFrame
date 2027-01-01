//! zune-jpeg (SPEC.md, 2027-01-01) behind two functions that are not generic. Its own are, over where the bytes come from and over
//! the channels asked for: rustc compiles such a function in the crate that calls it, and as that crate is. Called from
//! lilyframe_host, which is built for size, a photograph took several times the processor's time, whatever the profile said of
//! zune-jpeg itself. So they are called from here, and this crate is built for speed: the profile `package.lilyframe_jpeg` of
//! each program that holds it.
#![forbid(unsafe_code)]

use std::panic::AssertUnwindSafe;
use zune_jpeg::ScanlineReadStatus::{Complete, NeedMoreInput, RowsProcessed};
use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};

/// The most scans of a progressive one: an encoder makes ten.
const SCANS: usize = 64;

fn options((width, height): (u32, u32), colours: ColorSpace) -> DecoderOptions {
    // (Strict: a fault ends it. Loose, it fills what is missing with grey, which is the system's codec's to do.)
    DecoderOptions::default()
        .set_strict_mode(true)
        .set_max_width(width as usize)
        .set_max_height(height as usize)
        .jpeg_set_max_scans(SCANS)
        .jpeg_set_out_colorspace(colours)
}

/// A JPEG of this size read into `out`, red, green, blue and alpha, four bytes for each of its pixels and no more. False when the
/// reader finds a fault in it, or another size, `out` then half written.
#[inline(never)]
pub fn read(jpeg: &[u8], (width, height): (u32, u32), out: &mut [u8]) -> bool {
    // (A file of the web that finds a fault in the reader is an image the system's codec opens, not a page ended.)
    std::panic::catch_unwind(AssertUnwindSafe(|| {
        let mut reader = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(jpeg), options((width, height), ColorSpace::RGBA));
        reader.decode_headers().is_ok()
            && reader.dimensions() == Some((width as usize, height as usize))
            && reader.output_buffer_size() == Some(out.len())
            && reader.decode_into(out).is_ok()
    }))
    .unwrap_or(false)
}

/// The same straight into memory the graphics card reads it from: blue, green, red and alpha, `height` rows in `out`, each `row`
/// bytes after the one before. False as `read`'s.
#[inline(never)]
pub fn read_rows(jpeg: &[u8], (width, height): (u32, u32), out: &mut [u8], row: usize) -> bool {
    if row < width as usize * 4 || row.checked_mul(height as usize).is_none_or(|all| all > out.len()) {
        return false;
    }
    std::panic::catch_unwind(AssertUnwindSafe(|| {
        let mut reader = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(jpeg), options((width, height), ColorSpace::BGRA));
        if reader.decode_headers().is_err() || reader.dimensions() != Some((width as usize, height as usize)) {
            return false;
        }
        let (mut rows, mut at) = (reader.scanline_output(), 0);
        while at < height as usize {
            match rows.read_scanlines(&mut out[at * row..height as usize * row], row) {
                Ok(RowsProcessed { rows }) if rows > 0 => at += rows,
                Ok(RowsProcessed { .. } | NeedMoreInput | Complete) | Err(_) => return false,
            }
        }
        rows.finish().is_ok()
    }))
    .unwrap_or(false)
}
