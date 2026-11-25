//! Raster images a page compiled in the process names (`open_site`: PNG, JPEG, GIF, BMP, WebP, ICO), decoded by the
//! system's codecs into straight RGBA, top row first, as a bundle carries them decoded by its writer (the C# host's
//! StbImageSharp). Windows: the Windows Imaging Component (WIC), its COM by hand, on a thread of its own in the
//! multithreaded apartment (the window's thread enters no apartment, as FrogLight's video keeps it). Elsewhere: none yet
//! (a bundle's images are decoded already).

/// The largest image decoded (Chromium's limit of a decoded image's pixels, about 16K by 16K): past it, not shown.
pub const MAX_PIXELS: u64 = 1 << 28;

/// An image's pixels: width, height and straight RGBA (top row first); None for what the system cannot decode, an
/// empty file or one past `MAX_PIXELS`.
pub fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.is_empty() || bytes.len() > 64 << 20 {
        return None;
    }
    platform::decode(bytes)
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
        // On a thread of its own in the multithreaded apartment: the caller's apartment (none, or a window's) untouched.
        let bytes = bytes.to_vec();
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
                pixels
            })
            .ok()?
            .join()
            .ok()?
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
            // IWICBitmapDecoder::GetFrame (13): the first frame (a GIF's, an icon's first).
            let mut frame = std::ptr::null_mut();
            if method::<GetFrame>(decoder.0, 13)(decoder.0, 0, &mut frame) < 0 {
                return None;
            }
            let frame = Com(frame);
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
            if method::<GetSize>(converter.0, 3)(converter.0, &mut w, &mut h) < 0 || w == 0 || h == 0 {
                return None;
            }
            if u64::from(w) * u64::from(h) > super::MAX_PIXELS {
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
        assert!(decode(&png()[..20]).is_none(), "a truncated file");
    }
}
