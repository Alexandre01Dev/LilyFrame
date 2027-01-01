//! A canvas's pixels as an image file, for toDataURL, toBlob and OffscreenCanvas.convertToBlob: PNG (png.rs over
//! deflate.rs) and JPEG (jpeg.rs), written here without a crate. The surface (src/dom/js/03-html.js) asks through
//! `__dom.image(kind, pixels, width, height, quality, base64)`: dombind.c for QuickJS, v8world.rs for V8. The pixels
//! are the bridge's own bitmap (a canvas's pixels live in the bridge; the host only shows them).
//!
//! And the other way, an image file's pixels for a canvas to draw (drawImage, createPattern and createImageBitmap of an
//! img or a Blob): `__dom.imageInfo(source)` and `__dom.imageDecode(source, out)`, by the host's own decoder (`decode`);
//! an SVG's, by the hosts' own SVG engine (svg.rs).

pub mod deflate;
pub mod jpeg;
pub mod png;
pub mod svg;

/// The host's decoder (lilyframe-host/src/decode.rs), compiled here as well: one decoder and one statement of its rules
/// (the formats known by their signature only, the bombs' bounds, the system's codecs, EXIF orientation, alpha rounded
/// as Chromium keeps it) for what pages show and what canvases draw; every host has it (the bridge decodes, not the
/// host), and these tests run it without one. (FrogLight takes src/private_dir.rs from here the same way.)
#[allow(dead_code)]
#[path = "../../../lilyframe-host/src/decode.rs"]
pub mod decode;

/// The largest side and area a canvas's bitmap may have (Chrome's: 32767 and 2^28 pixels); the surface gives a larger
/// canvas no bitmap (it draws nothing, serializes as "data:,"), and `encode` refuses one.
pub const MAX_SIDE: u32 = 32767;
pub const MAX_AREA: u64 = 1 << 28;

/// The longest base64 a data: URL is given (past it, toDataURL gives "data:,").
pub const MAX_DATA_URL: usize = 500_000_000;

pub const PNG: u32 = 0;
pub const JPEG: u32 = 1;

/// `width` x `height` RGBA pixels (straight alpha) as a PNG, or a JPEG of `quality` (0..=1; outside, 0.92, Chrome's
/// default). Errors are "Name:message" for the DOMException the surface throws.
pub fn encode(kind: u32, rgba: &[u8], width: u32, height: u32, quality: f64) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE || width as u64 * height as u64 > MAX_AREA {
        return Err(format!("IndexSizeError:A bitmap of {width} x {height} cannot be encoded."));
    }
    if rgba.len() as u64 != width as u64 * height as u64 * 4 {
        return Err("InvalidStateError:The pixels are not the bitmap's.".into());
    }
    Ok(match kind {
        JPEG => {
            let q = if (0.0..=1.0).contains(&quality) { quality } else { 0.92 };
            jpeg::encode(rgba, width, height, ((q * 100.0).round() as u32).max(1))
        }
        _ => png::encode(rgba, width, height),
    })
}

pub fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(A[(n >> 18) as usize & 63] as char);
        out.push(A[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { A[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { A[n as usize & 63] as char } else { '=' });
    }
    out
}

/// The file `encode` made (or its error), in base64 when asked: what `__dom.image` gives back.
pub fn run(kind: u32, rgba: &[u8], width: u32, height: u32, quality: f64, in_base64: bool) -> Result<Vec<u8>, String> {
    run_capped(kind, rgba, width, height, quality, in_base64, MAX_DATA_URL)
}

/// `run` with the longest data: URL given (a string longer than either engine makes: V8's are at most 2^29 - 24
/// characters).
fn run_capped(kind: u32, rgba: &[u8], width: u32, height: u32, quality: f64, in_base64: bool, max_data_url: usize) -> Result<Vec<u8>, String> {
    let file = encode(kind, rgba, width, height, quality)?;
    if in_base64 && file.len().div_ceil(3) * 4 > max_data_url {
        return Err("IndexSizeError:The image is too large for a data: URL.".into());
    }
    Ok(if in_base64 { base64(&file).into_bytes() } else { file })
}

thread_local! {
    static OUTPUT: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// dombind.c's side: 0 and the file (or its base64) in `lfimage_output`, else 1 and "Name:message" there.
///
/// # Safety
/// `rgba` has `length` bytes (or is null with 0), not changed during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfimage_encode(kind: u32, rgba: *const u8, length: usize, width: u32, height: u32, quality: f64, in_base64: u32) -> u32 {
    let pixels = if rgba.is_null() || length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(rgba, length) } };
    let mut made = Err(String::new());
    crate::panics::kept("lfimage_encode", || made = run(kind, pixels, width, height, quality, in_base64 != 0), || {});
    let (status, out) = match made {
        Ok(v) => (0, v),
        Err(e) => (1, e.into_bytes()),
    };
    OUTPUT.with(|o| *o.borrow_mut() = out);
    status
}

/// # Safety
/// `length` is writable; the bytes stay valid until `lfimage_done` or the next `lfimage_encode` on this thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfimage_output(length: *mut usize) -> *const u8 {
    OUTPUT.with(|o| {
        let o = o.borrow();
        unsafe { *length = o.len() };
        o.as_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lfimage_done() {
    OUTPUT.with(|o| *o.borrow_mut() = Vec::new());
}

// ---- An image file's pixels, for a canvas. ----

/// What each character of base64 stands for; 0xFF for any other.
const SIXTETS: [u8; 256] = {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut table, mut i) = ([0xFF; 256], 0);
    while i < 64 {
        table[alphabet[i] as usize] = i as u8;
        i += 1;
    }
    table
};

/// How many of `text`'s characters from its start are base64 alone, four at a time, their bytes added to `out`: the rest
/// (its padding, its white space and what follows it) is read one by one.
fn plain_base64(text: &[u8], out: &mut Vec<u8>) -> usize {
    let mut read = 0;
    for four in text.chunks_exact(4) {
        let v = [SIXTETS[four[0] as usize], SIXTETS[four[1] as usize], SIXTETS[four[2] as usize], SIXTETS[four[3] as usize]];
        if (v[0] | v[1] | v[2] | v[3]) > 63 {
            break;
        }
        out.extend_from_slice(&[v[0] << 2 | v[1] >> 4, v[1] << 4 | v[2] >> 2, v[2] << 6 | v[3]]);
        read += 4;
    }
    read
}

/// The bytes of base64 (the forgiving base64 of atob and of a data: URL: ASCII whitespace passed, the padding
/// optional); None for any other character, or a length no base64 has.
pub fn unbase64(text: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 3);
    let (mut acc, mut bits, mut seen, mut pad) = (0u32, 0u32, 0usize, 0usize);
    let mut rest = text;
    loop {
        // (Between two groups of four: as many whole ones as follow.)
        if bits == 0 && pad == 0 {
            let read = plain_base64(rest, &mut out);
            seen += read;
            rest = &rest[read..];
        }
        let Some((&c, after)) = rest.split_first() else { break };
        rest = after;
        let v = match c {
            b'=' => {
                pad += 1;
                continue;
            }
            b' ' | b'\t' | b'\n' | b'\x0C' | b'\r' => continue,
            _ => SIXTETS[c as usize],
        };
        if v > 63 {
            return None;
        }
        if pad > 0 {
            return None;
        }
        acc = acc << 6 | u32::from(v);
        bits += 6;
        seen += 1;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    if seen % 4 == 1 || pad > 2 || (pad > 0 && (seen + pad) % 4 != 0) {
        return None;
    }
    Some(out)
}

/// The image's bytes: `source` itself, or decoded from base64.
fn bytes_of(source: &[u8], in_base64: bool) -> Option<std::borrow::Cow<'_, [u8]>> {
    if in_base64 { unbase64(source).map(std::borrow::Cow::Owned) } else { Some(std::borrow::Cow::Borrowed(source)) }
}

/// What `__dom.imageInfo` answers of an image's bytes before they are decoded: its width and height as it shows
/// (turned by its EXIF orientation: an img's naturalWidth and naturalHeight), that orientation, and its format (0 PNG,
/// 1 JPEG, 2 GIF, 3 BMP, 4 WebP, 5 ICO, 6 AVIF); None for bytes that are none of those (an SVG's, a TIFF's, a broken header).
pub fn info(source: &[u8], in_base64: bool) -> Option<[u32; 4]> {
    let i = decode::info(&bytes_of(source, in_base64)?)?;
    let format = match i.format {
        decode::Format::Png => 0,
        decode::Format::Jpeg => 1,
        decode::Format::Gif => 2,
        decode::Format::Bmp => 3,
        decode::Format::WebP => 4,
        decode::Format::Ico => 5,
        decode::Format::Avif => 6,
    };
    Some([i.width, i.height, u32::from(i.orientation), format])
}

/// What `__dom.imageDecode` does: the image's pixels as they show (turned by its EXIF orientation), straight RGBA as
/// Chromium gives them back (`decode::canonical`), into `out`, which the surface made of their size (`info`'s width x
/// height x 4, in the world's memory, where its limit counts it); false, `out` left as it is, when they are not
/// decoded (no decoder on this system, a broken file, past `decode::MAX_TIME`, a frame of another size than its header
/// says). What the decoder made is freed before it returns.
pub fn decode_into(source: &[u8], in_base64: bool, out: &mut [u8]) -> bool {
    let Some(bytes) = bytes_of(source, in_base64) else { return false };
    let Some(i) = decode::info(&bytes) else { return false };
    if out.len() as u64 != u64::from(i.width) * u64::from(i.height) * 4 {
        return false;
    }
    let Some((w, h, mut rgba)) = decode::decode(&bytes) else { return false };
    drop(bytes);
    if decode::turned((w, h), i.orientation) != (i.width, i.height) {
        return false;
    }
    decode::canonical(&mut rgba);
    decode::orient_into(&rgba, w, h, i.orientation, out)
}

/// dombind.c's `imageInfo`: 1 and `info` in `out` (four numbers), else 0.
///
/// # Safety
/// `source` has `length` bytes (or is null with 0); `out` has room for four; neither changes during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfimage_info(source: *const u8, length: usize, in_base64: u32, out: *mut u32) -> u32 {
    let source = if source.is_null() || length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(source, length) } };
    let mut read = None;
    crate::panics::kept("lfimage_info", || read = info(source, in_base64 != 0), || {});
    match read {
        Some(found) => {
            unsafe { std::ptr::copy_nonoverlapping(found.as_ptr(), out, 4) };
            1
        }
        None => 0,
    }
}

/// dombind.c's `imageDecode`: 1 and the pixels in `out`, else 0 (`decode_into`).
///
/// # Safety
/// `source` has `length` bytes and `out` `out_length` (or each is null with 0), not overlapping, neither changed by
/// anything else during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfimage_decode(source: *const u8, length: usize, in_base64: u32, out: *mut u8, out_length: usize) -> u32 {
    let source = if source.is_null() || length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(source, length) } };
    let out = if out.is_null() || out_length == 0 { &mut [][..] } else { unsafe { std::slice::from_raw_parts_mut(out, out_length) } };
    crate::panics::kept("lfimage_decode", || decode_into(source, in_base64 != 0, out) as u32, || {})
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    /// An image of one of the kinds canvases hold: noise, flat, gradients, runs, mixed alpha, text-like strokes.
    fn picture(rng: &mut Rng, w: usize, h: usize) -> Vec<u8> {
        let kind = rng.next() % 6;
        let mut px = vec![0u8; w * h * 4];
        let base = [rng.next() as u8, rng.next() as u8, rng.next() as u8, rng.next() as u8];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let v: [u8; 4] = match kind {
                    0 => [rng.next() as u8, rng.next() as u8, rng.next() as u8, rng.next() as u8],
                    1 => [base[0], base[1], base[2], 255],
                    2 => [(x * 255 / w.max(1)) as u8, (y * 255 / h.max(1)) as u8, ((x + y) % 256) as u8, 255],
                    3 => if (x / 7 + y / 3) % 2 == 0 { base } else { [0, 0, 0, 0] },
                    4 => [base[0], (x % 256) as u8, base[2], (y * 17 % 256) as u8],
                    _ => if rng.next() % 9 == 0 { [20, 20, 20, 255] } else { [250, 250, 250, 255] },
                };
                px[i..i + 4].copy_from_slice(&v);
            }
        }
        px
    }

    #[test]
    fn deflate_round_trips_through_an_inflater_of_its_own_seeded() {
        let mut rng = Rng(0xDEF1_A7E5_EED5);
        for round in 0..400 {
            let n = match round % 4 {
                0 => (rng.next() % 64) as usize,
                1 => (rng.next() % 4000) as usize,
                2 => (rng.next() % 70000) as usize,
                _ => 200_000 + (rng.next() % 100_000) as usize,
            };
            let alphabet = 1 + rng.next() % 256;
            let mut data: Vec<u8> = Vec::with_capacity(n);
            while data.len() < n {
                match rng.next() % 4 {
                    // a run, a copy of something earlier, or fresh bytes
                    0 => data.extend(std::iter::repeat_n(rng.next() as u8, (rng.next() % 300) as usize)),
                    1 if !data.is_empty() => {
                        let from = (rng.next() as usize) % data.len();
                        let len = ((rng.next() % 300) as usize).min(data.len() - from);
                        let copy = data[from..from + len].to_vec();
                        data.extend(copy);
                    }
                    _ => data.extend((0..rng.next() % 50).map(|_| (rng.next() % alphabet) as u8)),
                }
            }
            data.truncate(n);
            let z = deflate::zlib(&data);
            assert_eq!(deflate::inflate::unzlib(&z).unwrap_or_else(|e| panic!("round {round} ({n} bytes): {e}")), data, "round {round}");
        }
    }

    #[test]
    fn png_round_trips_through_a_decoder_of_its_own_seeded() {
        let mut rng = Rng(0x0000_9A9E_C0DE);
        for round in 0..300 {
            let (w, h) = (1 + (rng.next() % 70) as usize, 1 + (rng.next() % 70) as usize);
            let px = picture(&mut rng, w, h);
            let file = encode(PNG, &px, w as u32, h as u32, 0.0).unwrap();
            let (dw, dh, back) = png::decode(&file).unwrap_or_else(|e| panic!("round {round}: {e}"));
            assert_eq!((dw as usize, dh as usize), (w, h));
            assert_eq!(back, px, "round {round}: {w}x{h}");
        }
        // A large flat canvas compresses to almost nothing and quickly.
        let px = vec![0u8; 2000 * 1000 * 4];
        // (The time this thread had, not the clock on the wall: beside another build, what it waits for is not its own.)
        let t = crate::cputime::now();
        let file = encode(PNG, &px, 2000, 1000, 0.0).unwrap();
        let had = (crate::cputime::now() - t).as_secs_f64();
        assert!(file.len() < 20_000, "{} bytes", file.len());
        assert!(had < 5.0, "{had:.1} s");
        assert_eq!(png::decode(&file).unwrap().2, px);
    }

    #[test]
    fn jpeg_decodes_close_to_the_picture_through_a_decoder_of_its_own() {
        let mut rng = Rng(0x0000_5EED_0FE6);
        for &(w, h) in &[(1usize, 1usize), (7, 5), (16, 16), (17, 33), (64, 48), (101, 3)] {
            // a smooth picture, opaque
            let mut px = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let i = (y * w + x) * 4;
                    px[i] = (20 + x * 2) as u8;
                    px[i + 1] = (20 + y * 3) as u8;
                    px[i + 2] = 128;
                    px[i + 3] = 255;
                }
            }
            for &(q, min_psnr) in &[(1.0, 38.0), (0.92, 32.0), (0.5, 28.0)] {
                let file = encode(JPEG, &px, w as u32, h as u32, q).unwrap();
                let (dw, dh, rgb) = jpeg::decode(&file).unwrap_or_else(|e| panic!("{w}x{h} q{q}: {e}"));
                assert_eq!((dw, dh), (w, h));
                let mse: f64 = (0..w * h)
                    .flat_map(|p| (0..3).map(move |c| (p, c)))
                    .map(|(p, c)| (px[p * 4 + c] as f64 - rgb[p * 3 + c] as f64).powi(2))
                    .sum::<f64>()
                    / (w * h * 3) as f64;
                let psnr = if mse == 0.0 { 99.0 } else { 10.0 * (255.0f64 * 255.0 / mse).log10() };
                assert!(psnr >= min_psnr, "{w}x{h} quality {q}: PSNR {psnr:.1}");
            }
        }
        // Noise and transparency decode too (alpha onto black).
        for _ in 0..20 {
            let (w, h) = (1 + (rng.next() % 40) as usize, 1 + (rng.next() % 40) as usize);
            let px = picture(&mut rng, w, h);
            let file = encode(JPEG, &px, w as u32, h as u32, rng.next() as f64 / u64::MAX as f64).unwrap();
            jpeg::decode(&file).unwrap();
        }
    }

    #[test]
    fn sizes_are_bounded_and_the_pixels_must_be_the_bitmaps() {
        assert!(encode(PNG, &[], 0, 10, 0.0).unwrap_err().starts_with("IndexSizeError:"));
        assert!(encode(PNG, &[], 32000, 32000, 0.0).unwrap_err().starts_with("IndexSizeError:"));
        assert!(encode(PNG, &[0; 15], 2, 2, 0.0).unwrap_err().starts_with("InvalidStateError:"));
        assert!(encode(JPEG, &[0; 17], 2, 2, 0.5).unwrap_err().starts_with("InvalidStateError:"));
        // A data: URL past its bound is refused (the bytes of a blob are not); the bound is 500,000,000 characters.
        let px = vec![7u8; 16 * 16 * 4];
        let file = encode(PNG, &px, 16, 16, 0.0).unwrap();
        let url = file.len().div_ceil(3) * 4;
        assert!(run_capped(PNG, &px, 16, 16, 0.0, true, url - 1).unwrap_err().starts_with("IndexSizeError:"));
        assert_eq!(run_capped(PNG, &px, 16, 16, 0.0, true, url).unwrap().len(), url);
        assert_eq!(run_capped(PNG, &px, 16, 16, 0.0, false, 1).unwrap(), file);
        assert_eq!(MAX_DATA_URL, 500_000_000);
        assert_eq!(base64(b"abcde"), "YWJjZGU=");
        assert_eq!(base64(b""), "");
    }

    /// The forgiving base64 of atob and of data: URLs: ASCII whitespace passed, the padding optional, anything else
    /// (a character past the padding, a length no base64 has) refused.
    #[test]
    fn base64_is_read_as_atob_reads_it() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for n in 0..40 {
            let data: Vec<u8> = (0..n).map(|_| rng.next() as u8).collect();
            let text = base64(&data);
            assert_eq!(unbase64(text.as_bytes()).as_deref(), Some(&data[..]), "{text}");
            assert_eq!(unbase64(text.trim_end_matches('=').as_bytes()).as_deref(), Some(&data[..]), "{text}");
        }
        assert_eq!(unbase64(b" YW Jj\nZGU\t=\r").as_deref(), Some(&b"abcde"[..]));
        assert_eq!(unbase64(b"YWJjZGVm\nZ2hp amts").as_deref(), Some(&b"abcdefghijkl"[..]), "groups of four, then white space, then others");
        assert_eq!(unbase64(b"YQ==").as_deref(), Some(&b"a"[..]));
        for bad in [&b"YWJjZGU=a"[..], b"Y", b"YWJjZ", b"YW===", b"YW=", b"=", b"Y-Jj", b"YWJj\0", b"YQ==YQ=="] {
            assert_eq!(unbase64(bad), None, "{}", String::from_utf8_lossy(bad));
        }
    }

    /// A file of the bridge's own PNG encoder with an eXIf chunk before its pixels (big-endian TIFF, its first
    /// directory's only entry), saying `orientation`. (Also the canvas tests' images: tests_media.rs.)
    pub(crate) fn png_oriented(rgba: &[u8], width: u32, height: u32, orientation: u16) -> Vec<u8> {
        let file = png::encode(rgba, width, height);
        let mut tiff = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".to_vec();
        tiff.extend_from_slice(&orientation.to_be_bytes());
        tiff.extend_from_slice(&[0; 6]);
        let mut chunk = (tiff.len() as u32).to_be_bytes().to_vec();
        chunk.extend_from_slice(b"eXIf");
        chunk.extend_from_slice(&tiff);
        chunk.extend_from_slice(&png::crc32(&[&b"eXIf"[..], &tiff[..]]).to_be_bytes());
        let at = 8 + 12 + 13; // past the signature and IHDR
        [&file[..at], &chunk[..], &file[at..]].concat()
    }

    /// A file of the bridge's own JPEG encoder with an Exif APP1 segment after its SOI (little-endian TIFF).
    pub(crate) fn jpeg_oriented(rgba: &[u8], width: u32, height: u32, orientation: u16) -> Vec<u8> {
        let file = jpeg::encode(rgba, width, height, 95);
        let mut body = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        body.extend_from_slice(&orientation.to_le_bytes());
        body.extend_from_slice(&[0; 6]);
        let mut segment = vec![0xFF, 0xE1];
        segment.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
        segment.extend_from_slice(&body);
        [&file[..2], &segment[..], &file[2..]].concat()
    }

    /// `info` (what an img's naturalWidth and naturalHeight are made of): the size as it shows, turned by the
    /// orientation; the same from the bytes and from their base64; nothing for what is no image file.
    #[test]
    fn an_images_info_is_its_size_as_it_shows() {
        let px = vec![9u8; 3 * 2 * 4];
        let file = png_oriented(&px, 3, 2, 6);
        assert_eq!(info(&file, false), Some([2, 3, 6, 0]));
        assert_eq!(info(base64(&file).as_bytes(), true), Some([2, 3, 6, 0]));
        assert_eq!(info(&png_oriented(&px, 3, 2, 3), false), Some([3, 2, 3, 0]));
        assert_eq!(info(&png::encode(&px, 3, 2), false), Some([3, 2, 1, 0]));
        let jpeg = jpeg_oriented(&vec![9u8; 16 * 8 * 4], 16, 8, 8);
        assert_eq!(info(&jpeg, false), Some([8, 16, 8, 1]));
        assert_eq!(info(b"<svg xmlns='http://www.w3.org/2000/svg'/>", false), None);
        assert_eq!(info(b"", false), None);
        assert_eq!(info(b"not base64!", true), None);
        assert_eq!(info(&file[..20], false), None);
    }

    /// `decode_into` (what drawImage and createImageBitmap draw): the pixels turned by the EXIF orientation and their
    /// alpha rounded as Chromium keeps it, from the bytes or their base64; `out` untouched when it is not the image's
    /// size or the file is not decoded.
    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn an_image_file_is_decoded_turned_and_rounded_as_chromium_draws_it() {
        // 3 x 2: red green blue / white black half-transparent orange; orientation 6 shows it 2 x 3, turned clockwise.
        #[rustfmt::skip]
        let px = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255, 200, 100, 50, 128];
        let file = png_oriented(&px, 3, 2, 6);
        #[rustfmt::skip]
        let shown = [255, 255, 255, 255, 255, 0, 0, 255, 0, 0, 0, 255, 0, 255, 0, 255, 199, 100, 50, 128, 0, 0, 255, 255];
        let mut out = vec![0u8; 2 * 3 * 4];
        assert!(decode_into(&file, false, &mut out));
        assert_eq!(out, shown);
        let mut out = vec![0u8; 2 * 3 * 4];
        assert!(decode_into(base64(&file).as_bytes(), true, &mut out));
        assert_eq!(out, shown);
        // Upright, the orange is still Chromium's (199, not 200).
        let mut out = vec![0u8; 3 * 2 * 4];
        assert!(decode_into(&png::encode(&px, 3, 2), false, &mut out));
        assert_eq!(out[20..], [199, 100, 50, 128]);
        // Not the image's size, not base64: false, nothing written.
        let mut out = vec![7u8; 3 * 3 * 4];
        assert!(!decode_into(&file, false, &mut out));
        assert!(!decode_into(b"#not base64#", true, &mut out));
        assert!(out.iter().all(|&b| b == 7));
        // A JPEG, 16 x 8, red on its left and blue on its right, orientation 8 (turned counter-clockwise): blue on top.
        let mut px = vec![0u8; 16 * 8 * 4];
        for (i, p) in px.chunks_mut(4).enumerate() {
            p.copy_from_slice(if i % 16 < 8 { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] });
        }
        let jpeg = jpeg_oriented(&px, 16, 8, 8);
        let mut out = vec![0u8; 8 * 16 * 4];
        assert!(decode_into(&jpeg, false, &mut out));
        let at = |x: usize, y: usize| &out[(y * 8 + x) * 4..(y * 8 + x) * 4 + 4];
        let near = |p: &[u8], q: [u8; 4]| p.iter().zip(q).all(|(&a, b)| a.abs_diff(b) <= 24);
        assert!(near(at(4, 3), [0, 0, 255, 255]), "{:?}", at(4, 3));
        assert!(near(at(4, 12), [255, 0, 0, 255]), "{:?}", at(4, 12));
    }
}
