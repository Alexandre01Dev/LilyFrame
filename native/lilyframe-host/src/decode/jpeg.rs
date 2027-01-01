//! Photographs on the Mac, by a reader made for them: zune-jpeg (Rust; SPEC.md, 2027-01-01), straight into the pixels they are
//! shown from. ImageIO opens the same file in four to five times the processor's time, then draws it into memory; and for a file
//! whose chroma is halved zune's pixels are libjpeg-turbo's, Chrome's library, where ImageIO spreads the chroma in a way of its own.
//!
//! Its code made for the processor's wide registers is left out: it is its unsafe code, and the files are the web's. What is left
//! forbids itself any.
//!
//! It is given the plain ones only (`takes`): a JPEG of 8 bits, of luma and two chromas, in sRGB. Any other, and any it finds a
//! fault in, goes to ImageIO as all did: one in another profile, whose colours the system turns into the screen's; one in grey,
//! or in inks; a file cut short, which ImageIO shows as far as it goes.

use std::panic::AssertUnwindSafe;
use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};

/// The most pixels of a progressive JPEG it is given: each of them is kept in six bytes more until its last scan.
const PROGRESSIVE_PIXELS: u64 = 1 << 24;
/// The most scans of one: an encoder makes ten.
const SCANS: usize = 64;

/// A photograph's size and pixels (RGBA, row after row, its alpha 255), as the file has them: what turns it is its caller's. None
/// for a file the reader is not given, or finds a fault in.
pub fn open(jpeg: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let (width, height) = takes(jpeg)?;
    if !super::allowed(width, height) {
        return None;
    }
    let mut rgba = super::buffer((width as usize).checked_mul(height as usize)?.checked_mul(4)?, true)?;
    read(jpeg, (width, height), &mut rgba).then_some((width, height, rgba))
}

/// The same straight into memory the graphics card reads it from: blue, green, red and alpha, `height` rows in `out`, each `row`
/// bytes after the one before. False as `read`'s.
pub(crate) fn read_rows(jpeg: &[u8], (width, height): (u32, u32), out: &mut [u8], row: usize) -> bool {
    use zune_jpeg::ScanlineReadStatus::{Complete, NeedMoreInput, RowsProcessed};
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

fn options((width, height): (u32, u32), colours: ColorSpace) -> DecoderOptions {
    // (Strict: a fault ends it. Loose, it fills what is missing with grey, which is the system's codec's to do.)
    DecoderOptions::default()
        .set_strict_mode(true)
        .set_max_width(width as usize)
        .set_max_height(height as usize)
        .jpeg_set_max_scans(SCANS)
        .jpeg_set_out_colorspace(colours)
}

/// A JPEG `takes` holds of read into `out`, which has four bytes for each of its pixels. False when the reader finds a fault in
/// it, `out` then half written.
fn read(jpeg: &[u8], (width, height): (u32, u32), out: &mut [u8]) -> bool {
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

/// The size of a JPEG the reader is given, by its segments up to its first scan; None for any other file.
pub(crate) fn takes(d: &[u8]) -> Option<(u32, u32)> {
    let be16 = |i: usize| Some(u16::from_be_bytes([*d.get(i)?, *d.get(i + 1)?]));
    if !d.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let (mut i, mut frame) = (2, None);
    loop {
        if *d.get(i)? != 0xFF {
            return None;
        }
        let marker = *d.get(i + 1)?;
        if marker == 0xFF {
            i += 1;
            continue;
        }
        let end = (i + 2).checked_add(usize::from(be16(i + 2)?))?;
        let body = d.get(i + 4..end)?;
        match marker {
            // Baseline, extended or progressive, each of 8 bits: a luma whole or halved, and two chromas.
            0xC0..=0xC2 if frame.is_none() => {
                let [8, _, _, _, _, 3, a, luma, _, b, blue, _, c, red, _] = *body else { return None };
                // (Across and down, a digit each. ffmpeg's are 1 by 2 for whole chromas: as large as its luma, as 1 by 1 is.
                // Named R, G and B, they are, whatever else is said.)
                let known = matches!((luma, blue), (0x11 | 0x21 | 0x22, 0x11) | (0x12 | 0x22, 0x12));
                if !known || blue != red || [a, b, c] == *b"RGB" {
                    return None;
                }
                let (width, height) = (u32::from(be16(i + 7)?), u32::from(be16(i + 5)?));
                let progressive = marker == 0xC2;
                if progressive && u64::from(width) * u64::from(height) > PROGRESSIVE_PIXELS {
                    return None;
                }
                frame = Some((width, height, progressive));
            }
            // Its tables, its restart interval, a comment, its JFIF segment, and what programs keep for themselves.
            0xC4 | 0xDB | 0xDD | 0xFE | 0xE0 | 0xE3..=0xED | 0xEF => {}
            0xE1 if !(body.starts_with(b"Exif\0") && of_other_colours(body)) => {}
            0xE2 if !body.starts_with(b"ICC_PROFILE\0") || is_srgb(body) => {}
            // Adobe's: 1 says luma and chroma.
            0xEE if !body.starts_with(b"Adobe") || body.get(11) == Some(&1) => {}
            // The first scan: the only one of a baseline JPEG whose components are together.
            0xDA => {
                let (width, height, progressive) = frame?;
                return (width > 0 && height > 0 && (progressive || body.first() == Some(&3))).then_some((width, height));
            }
            _ => return None,
        }
        i = end;
    }
}

/// Whether an Exif segment says its colours are not sRGB's: a `ColorSpace` (0xA001, a short) that is not 1, or the
/// interoperability index of Adobe RGB, `R03`.
fn of_other_colours(exif: &[u8]) -> bool {
    let of = |entry: &[u8]| match entry {
        [0xA0, 0x01, 0, 3, 0, 0, 0, 1, a, b] => u16::from_be_bytes([*a, *b]) != 1,
        [0x01, 0xA0, 3, 0, 1, 0, 0, 0, a, b] => u16::from_le_bytes([*a, *b]) != 1,
        _ => false,
    };
    exif.windows(10).any(of) || exif.windows(3).any(|w| w == b"R03")
}

/// Whether a colour profile's segment, the only one of its profile, is sRGB's own, as the name in it says.
fn is_srgb(segment: &[u8]) -> bool {
    segment.get(12..14) == Some(&[1, 1]) && (segment.windows(4).any(|w| w == b"sRGB") || segment.windows(8).any(|w| w == b"\0s\0R\0G\0B"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::{decode_frames_here, orientation, platform, Format};

    /// The photographs of the repository's pages, by their paths.
    fn photographs() -> Vec<(String, Vec<u8>)> {
        let (mut stack, mut out) = (vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/bench/compare/pages")], Vec::new());
        while let Some(folder) = stack.pop() {
            for path in std::fs::read_dir(&folder).into_iter().flatten().flatten().map(|e| e.path()) {
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "jpg" || e == "jpeg") {
                    out.push((path.display().to_string(), std::fs::read(&path).unwrap()));
                }
            }
        }
        out.sort();
        out
    }

    /// One of them, baseline, of even sides and with no Exif, and where its segments may be added.
    fn plain() -> Vec<u8> {
        let of = |(_, d): &(String, Vec<u8>)| takes(d).is_some_and(|(w, h)| w * h < 2_000_000) && d.ends_with(&[0xFF, 0xD9]);
        photographs().into_iter().find(of).expect("a photograph").1
    }

    fn with(jpeg: &[u8], marker: u8, body: &[u8]) -> Vec<u8> {
        [&jpeg[..2], &[0xFF, marker], &(body.len() as u16 + 2).to_be_bytes()[..], body, &jpeg[2..]].concat()
    }

    fn exif(entry: [u8; 12]) -> Vec<u8> {
        [&b"Exif\0\0MM\0*\0\0\0\x08\0\x01"[..], &entry, &[0; 4]].concat()
    }

    #[test]
    fn a_photograph_is_as_the_system_draws_it() {
        let (mut given, all) = (0, photographs());
        assert!(!all.is_empty());
        for (name, jpeg) in &all {
            let Some((w, h, pixels)) = open(jpeg) else { continue };
            given += 1;
            let (sw, sh, drawn) = platform::decode_here(jpeg, Format::Jpeg).unwrap();
            assert_eq!((w, h), (sw, sh), "{name}");
            // (Its chroma is spread otherwise, at the edges of a colour: near on the whole, not the same.)
            let far: u64 = pixels.iter().zip(&drawn).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
            let mean = far as f64 / pixels.len() as f64;
            assert!(mean < 1.5, "{name}: {mean:.3} of 255 apart");
            assert!(pixels.chunks_exact(4).all(|p| p[3] == 255), "{name}");
        }
        eprintln!("{given} photographs of {} opened by the reader", all.len());
        assert!(given * 2 > all.len(), "{given} of {}", all.len());
    }

    /// The pictures of a film as ffmpeg writes them, which say 1 by 2 for a chroma as large as the luma: a rule that knew 1 by 1
    /// alone sent each of them to ImageIO, and nothing said so.
    #[test]
    fn a_picture_ffmpeg_wrote_is_given_to_the_reader() {
        for jpeg in [&include_bytes!("../../tests/data/ffmpeg-444.jpg")[..], include_bytes!("../../tests/data/ffmpeg-422.jpg")] {
            let (w, h, pixels) = open(jpeg).expect("opened by the reader");
            let (sw, sh, drawn) = platform::decode_here(jpeg, Format::Jpeg).unwrap();
            assert_eq!((w, h), (sw, sh));
            let far: u64 = pixels.iter().zip(&drawn).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
            assert!(far < 3 * pixels.len() as u64, "{:.2} of 255 apart", far as f64 / pixels.len() as f64);
        }
    }

    #[test]
    fn rows_for_the_card_are_the_same_pixels() {
        for (name, jpeg) in photographs().into_iter().chain([("ffmpeg".into(), include_bytes!("../../tests/data/ffmpeg-444.jpg").to_vec())]) {
            let Some((w, h, pixels)) = open(&jpeg) else { continue };
            // (Rows longer than the picture's, as a surface's are: what is between them is left.)
            let row = w as usize * 4 + 20;
            let mut out = vec![7u8; row * h as usize];
            assert!(read_rows(&jpeg, (w, h), &mut out, row), "{name}");
            for (y, line) in out.chunks_exact(row).enumerate() {
                let (shown, beside) = line.split_at(w as usize * 4);
                assert!(beside.iter().all(|&b| b == 7), "{name}");
                let same = shown.chunks_exact(4).zip(pixels[y * w as usize * 4..].chunks_exact(4)).all(|(a, b)| a == [b[2], b[1], b[0], b[3]]);
                assert!(same, "{name}, row {y}");
            }
            assert!(!read_rows(&jpeg[..jpeg.len() / 2], (w, h), &mut out, row), "{name}: cut short");
            assert!(!read_rows(&jpeg, (w, h), &mut out[row..], row), "{name}: no room");
        }
    }

    #[test]
    fn a_turned_photograph_is_given_as_its_file_has_it() {
        let jpeg = plain();
        let as_is = open(&jpeg).unwrap();
        // (What turns it is done after, by what the same Exif says: `orientation`.)
        for turn in 1..=8 {
            let turned = with(&jpeg, 0xE1, &exif([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, turn, 0, 0]));
            assert_eq!(orientation(&turned), turn);
            assert!(open(&turned).unwrap() == as_is, "turned {turn}");
        }
    }

    #[test]
    fn a_photograph_cut_short_or_damaged_is_shown_as_it_was() {
        let jpeg = plain();
        for share in [1, 3, 5, 9] {
            let cut = &jpeg[..jpeg.len() * share / 10];
            assert!(open(cut).is_none(), "cut at {share} tenths");
            let shown = decode_frames_here(cut).map(|a| (a.width, a.height, a.frames.into_iter().next().unwrap()));
            assert!(shown == platform::decode_here(cut, Format::Jpeg), "cut at {share} tenths");
        }
    }

    /// Files no encoder makes, the same at each run: bytes changed in the head or anywhere, a file cut, a part of it said twice.
    /// Each refused, or a picture of the size it says; a million such were read before the reader was taken (SPEC.md,
    /// 2027-01-01).
    #[test]
    fn no_damaged_file_does_more_than_be_refused() {
        let smallest = |progressive: bool| {
            let of = |(_, d): &(String, Vec<u8>)| takes(d).filter(|_| d.windows(2).any(|w| w == [0xFF, 0xC2]) == progressive).map(|(w, h)| w * h);
            photographs().into_iter().filter(|p| of(p).is_some()).min_by_key(|p| of(p)).map(|p| p.1)
        };
        let mut random = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = |below: usize| {
            random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (random >> 33) as usize % below
        };
        let (mut refused, mut opened) = (0, 0);
        for jpeg in [smallest(false), smallest(true)].into_iter().flatten() {
            for kind in 0..1500 {
                let mut bad = jpeg.clone();
                match kind % 4 {
                    0 | 1 => {
                        let within = if kind % 4 == 0 { bad.len().min(700) } else { bad.len() };
                        for _ in 0..=next(5) {
                            bad[next(within)] = next(256) as u8;
                        }
                    }
                    2 => bad.truncate(next(jpeg.len())),
                    _ => {
                        let (at, end) = (next(jpeg.len()), next(jpeg.len()));
                        let part = jpeg[at.min(end)..at.max(end)].to_vec();
                        bad.splice(at..at, part);
                    }
                }
                match open(&bad) {
                    Some((w, h, pixels)) => {
                        assert_eq!(pixels.len(), w as usize * h as usize * 4);
                        opened += 1;
                    }
                    None => refused += 1,
                }
            }
        }
        eprintln!("{refused} refused, {opened} opened");
        assert!(refused > 0 && opened > 0);
    }

    #[test]
    fn a_photograph_of_other_colours_is_the_systems() {
        let jpeg = plain();
        assert!(takes(&jpeg).is_some());
        let colours = |colour: u16| exif([0xA0, 0x01, 0, 3, 0, 0, 0, 1, colour.to_be_bytes()[0], colour.to_be_bytes()[1], 0, 0]);
        for (marker, body, taken) in [
            (0xE2, b"ICC_PROFILE\0\x01\x01 desc sRGB IEC61966-2.1".to_vec(), true),
            (0xE2, b"ICC_PROFILE\0\x01\x01 desc \0s\0R\0G\0B".to_vec(), true),
            (0xE2, b"ICC_PROFILE\0\x01\x01 desc Display P3".to_vec(), false),
            (0xE2, b"ICC_PROFILE\0\x01\x02 desc sRGB".to_vec(), false),
            (0xE2, b"MPF\0II*\0".to_vec(), true),
            (0xE1, colours(1), true),
            (0xE1, colours(0xFFFF), false),
            (0xEE, b"Adobe\0d\0\0\0\0\x01".to_vec(), true),
            (0xEE, b"Adobe\0d\0\0\0\0\0".to_vec(), false),
            (0xEE, b"Adobe\0d\0\0\0\0\x02".to_vec(), false),
        ] {
            assert_eq!(takes(&with(&jpeg, marker, &body)).is_some(), taken, "{marker:x} {:?}", String::from_utf8_lossy(&body));
        }
    }

    #[test]
    fn what_it_is_not_given_is_known_by_its_head() {
        let frame = |kind: u8, bits: u8, w: u16, h: u16, components: &[[u8; 3]]| {
            let mut d = vec![0xFF, 0xD8, 0xFF, kind];
            d.extend((8 + 3 * components.len() as u16).to_be_bytes());
            d.push(bits);
            d.extend(h.to_be_bytes());
            d.extend(w.to_be_bytes());
            d.push(components.len() as u8);
            d.extend(components.concat());
            d.extend([0xFF, 0xDA, 0, 12, 3, 1, 0, 2, 0x11, 3, 0x11, 0, 63, 0, 0xFF, 0xD9]);
            d
        };
        let halved = [[1, 0x22, 0], [2, 0x11, 1], [3, 0x11, 1]];
        assert_eq!(takes(&frame(0xC0, 8, 640, 480, &halved)), Some((640, 480)));
        assert_eq!(takes(&frame(0xC2, 8, 4096, 4096, &halved)), Some((4096, 4096)));
        // (As ffmpeg writes them, whole and halved across: a film's pictures.)
        assert!(takes(&frame(0xC0, 8, 940, 1720, &[[1, 0x12, 0], [2, 0x12, 0], [3, 0x12, 0]])).is_some());
        assert!(takes(&frame(0xC0, 8, 940, 1720, &[[1, 0x22, 0], [2, 0x12, 0], [3, 0x12, 0]])).is_some());
        for (why, d) in [
            ("12 bits", frame(0xC1, 12, 640, 480, &halved)),
            ("lossless", frame(0xC3, 8, 640, 480, &halved)),
            ("grey", frame(0xC0, 8, 640, 480, &halved[..1])),
            ("inks", frame(0xC0, 8, 640, 480, &[halved[0], halved[1], halved[2], [4, 0x11, 0]])),
            ("red, green and blue", frame(0xC0, 8, 640, 480, &[[b'R', 0x11, 0], [b'G', 0x11, 0], [b'B', 0x11, 0]])),
            ("its chroma larger than its luma", frame(0xC0, 8, 640, 480, &[[1, 0x11, 0], [2, 0x22, 1], [3, 0x22, 1]])),
            ("its chromas of two sizes", frame(0xC0, 8, 640, 480, &[[1, 0x22, 0], [2, 0x11, 1], [3, 0x12, 1]])),
            ("no width", frame(0xC0, 8, 0, 480, &halved)),
            ("progressive, of more than it may keep", frame(0xC2, 8, 4097, 4096, &halved)),
        ] {
            assert_eq!(takes(&d), None, "{why}");
        }
        // (Said larger than any picture shown: refused before a byte is asked for.)
        assert!(open(&frame(0xC0, 8, u16::MAX, u16::MAX, &halved)).is_none());
        let whole = plain();
        for end in 0..2000 {
            takes(&whole[..end]);
        }
    }
}
