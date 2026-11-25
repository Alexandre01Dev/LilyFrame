//! Raster images a page compiled in the process names (`open_site`: PNG, JPEG, GIF, BMP, WebP, ICO), decoded by the
//! system's codecs into straight RGBA, top row first, as a bundle carries them decoded by its writer (the C# host's
//! StbImageSharp). Windows: the Windows Imaging Component (WIC), its COM by hand, on a thread of its own in the
//! multithreaded apartment (the window's thread enters no apartment, as FrogLight's video keeps it). Elsewhere: none yet
//! (a bundle's images are decoded already).

/// The most pixels an image decoded may have (a canvas's: 2^28): past it, not shown.
pub const MAX_PIXELS: u64 = 1 << 28;
/// The longest side an image decoded may have (a canvas's: 32,767 px).
pub const MAX_SIDE: u32 = 32_767;
/// The largest file decoded (`site::read_image` reads 32 MB at most).
pub const MAX_BYTES: usize = 32 << 20;
/// How long a decode may take: past it, the image is not shown (its thread left to end on its own).
pub const MAX_TIME: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether a size may be decoded: within `MAX_SIDE` a side and `MAX_PIXELS` in all, not empty.
pub fn allowed(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && width <= MAX_SIDE && height <= MAX_SIDE && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// An image's pixels: width, height and straight RGBA (top row first); None for what the system cannot decode, an
/// empty or truncated file, a file past `MAX_BYTES`, a size past `allowed` (refused by its header before anything is
/// allocated: a decompression bomb's tiny file declaring 65,535 by 65,535), or a decode past `MAX_TIME`. Only the
/// first frame of an animated GIF, of an icon's images.
pub fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return None;
    }
    if declared(bytes).is_some_and(|(w, h)| !allowed(w, h)) {
        return None;
    }
    platform::decode(bytes)
}

fn be16(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?])))
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*d.get(at)?, *d.get(at + 1)?, *d.get(at + 2)?, *d.get(at + 3)?]))
}

fn le16(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes([*d.get(at)?, *d.get(at + 1)?])))
}

/// The size a PNG's, a GIF's or a JPEG's header declares (read before the system's decoder is given the file); None
/// for another format or a header that says none (WIC's frame is checked then).
fn declared(d: &[u8]) -> Option<(u32, u32)> {
    if d.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((be32(d, 16)?, be32(d, 20)?));
    }
    if d.starts_with(b"GIF8") {
        return Some((le16(d, 6)?, le16(d, 8)?));
    }
    if d.starts_with(&[0xFF, 0xD8]) {
        // The first frame header (SOF0 to SOF15 but DHT, JPG and DAC), segment by segment.
        let mut i = 2;
        while i + 4 <= d.len() {
            if d[i] != 0xFF {
                return None;
            }
            let marker = d[i + 1];
            if marker == 0xFF {
                i += 1;
                continue;
            }
            let length = be16(d, i + 2)? as usize;
            if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
                return Some((be16(d, i + 7)?, be16(d, i + 5)?));
            }
            if length < 2 {
                return None;
            }
            i += 2 + length;
        }
    }
    None
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);

    const CLSID_WIC_IMAGING_FACTORY: Guid = Guid(0xcacaf262, 0x9370, 0x4615, [0xa1, 0x3b, 0x9f, 0x55, 0x39, 0xda, 0x4c, 0x0a]);
    const IID_IWIC_IMAGING_FACTORY: Guid = Guid(0xec5ec8a9, 0xc395, 0x4314, [0x9c, 0x77, 0x54, 0xd7, 0xa9, 0x35, 0xff, 0x70]);
    /// GUID_WICPixelFormat32bppRGBA: straight (not premultiplied) R, G, B, A bytes.
    const PIXEL_FORMAT_32BPP_RGBA: Guid = Guid(0xf5c7ad2d, 0x6a8d, 0x43dd, [0xa7, 0xa8, 0xa2, 0x99, 0x35, 0x26, 0x1a, 0xe9]);
    const COINIT_MULTITHREADED: u32 = 0;
    const CLSCTX_INPROC_SERVER: u32 = 1;
    const RPC_E_CHANGED_MODE: i32 = 0x8001_0106_u32 as i32;

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, model: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(clsid: *const Guid, outer: *mut c_void, context: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
    }

    #[link(name = "shlwapi")]
    unsafe extern "system" {
        /// A read-only IStream over a copy of the bytes.
        fn SHCreateMemStream(init: *const u8, size: u32) -> *mut c_void;
    }

    /// A COM object's function at `index` of its table (IUnknown's three first).
    unsafe fn method<F: Copy>(object: *mut c_void, index: usize) -> F {
        // SAFETY: a live COM object's first field is its table of functions; the caller names the right slot and type.
        unsafe {
            let table = *(object as *const *const *const c_void);
            std::mem::transmute_copy(&*table.add(index))
        }
    }

    /// Releases a COM object (IUnknown::Release) when dropped.
    struct Com(*mut c_void);

    impl Drop for Com {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: a live object this owns one reference of.
                unsafe { method::<unsafe extern "system" fn(*mut c_void) -> u32>(self.0, 2)(self.0) };
            }
        }
    }

    pub fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
        // On a thread of its own in the multithreaded apartment: the caller's apartment (none, or a window's) untouched;
        // waited for MAX_TIME at most (a decode past it is not shown, its thread left to end and its result dropped).
        let bytes = bytes.to_vec();
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("lilyframe-image-decode".into())
            .spawn(move || {
                // SAFETY: COM entered and left on this thread only.
                let entered = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) };
                let pixels = if entered >= 0 || entered == RPC_E_CHANGED_MODE { wic(&bytes) } else { None };
                if entered >= 0 {
                    // SAFETY: balances the CoInitializeEx above.
                    unsafe { CoUninitialize() };
                }
                let _ = send.send(pixels);
            })
            .ok()?;
        receive.recv_timeout(super::MAX_TIME).ok()?
    }

    fn wic(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
        type CreateDecoderFromStream = unsafe extern "system" fn(*mut c_void, *mut c_void, *const Guid, u32, *mut *mut c_void) -> i32;
        type CreateFormatConverter = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
        type GetFrame = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
        type Initialize = unsafe extern "system" fn(*mut c_void, *mut c_void, *const Guid, u32, *mut c_void, f64, u32) -> i32;
        type GetSize = unsafe extern "system" fn(*mut c_void, *mut u32, *mut u32) -> i32;
        type CopyPixels = unsafe extern "system" fn(*mut c_void, *const c_void, u32, u32, *mut u8) -> i32;
        let size = u32::try_from(bytes.len()).ok()?;
        // SAFETY: each call is WIC's documented one (wincodec.h's table order), on objects this owns, with valid outputs.
        unsafe {
            let mut factory = std::ptr::null_mut();
            if CoCreateInstance(&CLSID_WIC_IMAGING_FACTORY, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_IWIC_IMAGING_FACTORY, &mut factory) < 0 {
                return None;
            }
            let factory = Com(factory);
            let stream = Com(SHCreateMemStream(bytes.as_ptr(), size));
            if stream.0.is_null() {
                return None;
            }
            // IWICImagingFactory: CreateDecoderFromStream (4), CreateFormatConverter (10).
            let mut decoder = std::ptr::null_mut();
            if method::<CreateDecoderFromStream>(factory.0, 4)(factory.0, stream.0, std::ptr::null(), 0, &mut decoder) < 0 {
                return None;
            }
            let decoder = Com(decoder);
            // IWICBitmapDecoder::GetFrame (13): the first frame only (an animated GIF's, an icon's first image).
            let mut frame = std::ptr::null_mut();
            if method::<GetFrame>(decoder.0, 13)(decoder.0, 0, &mut frame) < 0 {
                return None;
            }
            let frame = Com(frame);
            // Its size as the decoder read it, refused past the bounds before anything is converted or allocated (a
            // format whose header this did not read: BMP, WebP, ICO).
            let (mut fw, mut fh) = (0u32, 0u32);
            if method::<GetSize>(frame.0, 3)(frame.0, &mut fw, &mut fh) < 0 || !super::allowed(fw, fh) {
                return None;
            }
            let mut converter = std::ptr::null_mut();
            if method::<CreateFormatConverter>(factory.0, 10)(factory.0, &mut converter) < 0 {
                return None;
            }
            let converter = Com(converter);
            // IWICFormatConverter::Initialize (8): to straight RGBA, no dithering, no palette.
            if method::<Initialize>(converter.0, 8)(converter.0, frame.0, &PIXEL_FORMAT_32BPP_RGBA, 0, std::ptr::null_mut(), 0.0, 0) < 0 {
                return None;
            }
            // IWICBitmapSource::GetSize (3), CopyPixels (7).
            let (mut w, mut h) = (0u32, 0u32);
            if method::<GetSize>(converter.0, 3)(converter.0, &mut w, &mut h) < 0 || !super::allowed(w, h) {
                return None;
            }
            let stride = w.checked_mul(4)?;
            let length = stride.checked_mul(h)?;
            let mut rgba = vec![0u8; length as usize];
            if method::<CopyPixels>(converter.0, 7)(converter.0, std::ptr::null(), stride, length, rgba.as_mut_ptr()) < 0 {
                return None;
            }
            Some((w, h, rgba))
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn decode(_: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2 by 1 PNG (red, then half-transparent blue), written by hand: stored zlib blocks, no compression.
    fn png() -> Vec<u8> {
        fn crc(data: &[u8]) -> u32 {
            let mut c = 0xFFFF_FFFFu32;
            for &b in data {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        }
        fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let mut body = kind.to_vec();
            body.extend_from_slice(data);
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc(&body).to_be_bytes());
        }
        let raw = [0u8, 255, 0, 0, 255, 0, 0, 255, 128];
        let (mut a, mut b) = (1u32, 0u32);
        for &x in &raw {
            a = (a + u32::from(x)) % 65521;
            b = (b + a) % 65521;
        }
        let mut z = vec![0x78, 0x01, 1, raw.len() as u8, 0, !(raw.len() as u8), 0xFF];
        z.extend_from_slice(&raw);
        z.extend_from_slice(&((b << 16) | a).to_be_bytes());
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&2u32.to_be_bytes());
        ihdr.extend_from_slice(&1u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &z);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn a_png_is_decoded_to_straight_rgba() {
        if !cfg!(windows) {
            return;
        }
        let (w, h, rgba) = decode(&png()).expect("decoded");
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgba, [255, 0, 0, 255, 0, 0, 255, 128], "straight, not premultiplied");
    }

    #[test]
    fn what_is_not_an_image_is_not_decoded() {
        assert!(decode(&[]).is_none());
        assert!(decode(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_none());
        // Truncated: in its header, then in its pixels.
        assert!(decode(&png()[..20]).is_none(), "a truncated header");
        // Cut inside its pixels' data (and a JPEG with no scan at all): nothing, or no more than it declares; never a
        // read past the file nor a wait.
        let whole = png();
        for cut in [whole[..33 + 8 + 10].to_vec(), jpeg_declaring(4, 4)] {
            if let Some((w, h, rgba)) = decode(&cut) {
                assert!(allowed(w, h) && w <= 4 && h <= 4 && rgba.len() == w as usize * h as usize * 4, "{w}x{h}");
            }
        }
    }

    /// The same 2 by 1 PNG declaring another size in its header (its CRC made again: a file a decoder takes).
    fn png_declaring(width: u32, height: u32) -> Vec<u8> {
        let mut d = png();
        d[16..20].copy_from_slice(&width.to_be_bytes());
        d[20..24].copy_from_slice(&height.to_be_bytes());
        let crc = {
            let mut c = 0xFFFF_FFFFu32;
            for &b in &d[12..29] {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        };
        d[29..33].copy_from_slice(&crc.to_be_bytes());
        d
    }

    /// A JPEG's first segments: its frame header (SOF0) declaring a size, nothing after.
    fn jpeg_declaring(width: u16, height: u16) -> Vec<u8> {
        let mut d = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0];
        d.extend_from_slice(&[0xFF, 0xC0, 0, 11, 8]);
        d.extend_from_slice(&height.to_be_bytes());
        d.extend_from_slice(&width.to_be_bytes());
        d.extend_from_slice(&[1, 1, 0x11, 0, 0xFF, 0xD9]);
        d
    }

    /// Decompression bombs: tiny files declaring 65,535 by 65,535 (17 GB of pixels) refused by their header before
    /// anything is allocated, at once; past a side or the pixels in all too; within them, read.
    #[test]
    fn a_decompression_bomb_is_refused_before_anything_is_allocated() {
        assert_eq!(declared(&png_declaring(65_535, 65_535)), Some((65_535, 65_535)));
        assert_eq!(declared(&jpeg_declaring(65_535, 65_535)), Some((65_535, 65_535)));
        let started = std::time::Instant::now();
        assert!(decode(&png_declaring(65_535, 65_535)).is_none());
        assert!(decode(&jpeg_declaring(65_535, 65_535)).is_none());
        assert!(decode(&png_declaring(32_768, 1)).is_none(), "a side past 32,767");
        assert!(decode(&png_declaring(20_000, 20_000)).is_none(), "past 2^28 pixels");
        assert!(started.elapsed() < std::time::Duration::from_millis(500), "{:?}", started.elapsed());
        assert!(allowed(32_767, 8_192) && !allowed(32_767, 8_193) && !allowed(0, 5));
    }

    /// An animated GIF: its first frame only (white), not the second (black).
    #[test]
    fn an_animated_gifs_first_frame_only() {
        if !cfg!(windows) {
            return;
        }
        let frame = |index_data: u8| -> Vec<u8> {
            let mut f = vec![0x21, 0xF9, 4, 0, 10, 0, 0, 0];
            f.extend_from_slice(&[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, index_data, 1, 0]);
            f
        };
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&[1, 0, 1, 0, 0x80, 0, 0, 0xFF, 0xFF, 0xFF, 0, 0, 0]);
        gif.extend_from_slice(&frame(0x44));
        gif.extend_from_slice(&frame(0x4C));
        gif.push(0x3B);
        let (w, h, rgba) = decode(&gif).expect("decoded");
        assert_eq!((w, h), (1, 1));
        assert_eq!(rgba, [255, 255, 255, 255], "the first frame (white), not the second (black)");
    }
}
