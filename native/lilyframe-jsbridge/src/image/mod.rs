//! A canvas's pixels as an image file, for toDataURL, toBlob and OffscreenCanvas.convertToBlob: PNG (png.rs over
//! deflate.rs) and JPEG (jpeg.rs), written here without a crate. The surface (src/dom/js/03-html.js) asks through
//! `__dom.image(kind, pixels, width, height, quality, base64)`: dombind.c for QuickJS, v8world.rs for V8. The pixels
//! are the bridge's own bitmap (a canvas's pixels live in the bridge; the host only shows them).

pub mod deflate;
pub mod jpeg;
pub mod png;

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
    let (status, out) = match run(kind, pixels, width, height, quality, in_base64 != 0) {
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

#[cfg(test)]
mod tests {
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
        let t = std::time::Instant::now();
        let file = encode(PNG, &px, 2000, 1000, 0.0).unwrap();
        assert!(file.len() < 20_000, "{} bytes", file.len());
        assert!(t.elapsed().as_secs_f64() < 5.0);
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
}
