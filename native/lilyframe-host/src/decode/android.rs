//! NDK android/imagedecoder.h (API 30). Workers need neither a Java VM attachment nor a Bitmap.
use super::Format;
use std::ffi::{CStr, c_char, c_void};

const ANDROID_BITMAP_FORMAT_RGBA_8888: i32 = 1;
const ADATASPACE_SRGB: i32 = 142_671_872;

#[link(name = "jnigraphics")]
unsafe extern "C" {
    fn AImageDecoder_createFromBuffer(data: *const u8, len: usize, out: *mut *mut c_void) -> i32;
    fn AImageDecoder_delete(decoder: *mut c_void);
    fn AImageDecoder_getHeaderInfo(decoder: *const c_void) -> *const c_void;
    fn AImageDecoderHeaderInfo_getWidth(header: *const c_void) -> i32;
    fn AImageDecoderHeaderInfo_getHeight(header: *const c_void) -> i32;
    fn AImageDecoderHeaderInfo_getMimeType(header: *const c_void) -> *const c_char;
    fn AImageDecoder_setAndroidBitmapFormat(decoder: *mut c_void, format: i32) -> i32;
    fn AImageDecoder_setUnpremultipliedRequired(decoder: *mut c_void, required: bool) -> i32;
    fn AImageDecoder_setDataSpace(decoder: *mut c_void, space: i32) -> i32;
    fn AImageDecoder_getMinimumStride(decoder: *mut c_void) -> usize;
    fn AImageDecoder_decodeImage(decoder: *mut c_void, pixels: *mut u8, stride: usize, size: usize) -> i32;
}

struct Decoder(*mut c_void);

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: the unique decoder returned by a successful createFromBuffer.
        unsafe { AImageDecoder_delete(self.0) };
    }
}

fn matches_mime(format: Format, mime: &[u8]) -> bool {
    match format {
        Format::Png => mime == b"image/png",
        Format::Jpeg => mime == b"image/jpeg",
        Format::Gif => mime == b"image/gif",
        Format::Bmp => matches!(mime, b"image/bmp" | b"image/x-ms-bmp"),
        Format::WebP => mime == b"image/webp",
        Format::Ico => matches!(mime, b"image/x-icon" | b"image/vnd.microsoft.icon"),
        Format::Avif => mime == b"image/avif",
    }
}

pub fn decode(bytes: &[u8], format: Format) -> Option<(u32, u32, Vec<u8>)> {
    let bytes = bytes.to_vec();
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("lilyframe-image-decode".into())
        .spawn(move || {
            let _ = send.send(decode_here(&bytes, format));
        })
        .ok()?;
    receive.recv_timeout(super::MAX_TIME).ok()?
}

pub fn decode_here(bytes: &[u8], format: Format) -> Option<(u32, u32, Vec<u8>)> {
    let declared = super::size(bytes)?;
    if super::format(bytes)? != format {
        return None;
    }
    let orientation = super::orientation(bytes);
    // SAFETY: the encoded bytes stay alive until the decoder is dropped. Its header and MIME
    // string are borrowed during that lifetime. The output has exactly stride * height bytes.
    unsafe {
        let mut raw = std::ptr::null_mut();
        if AImageDecoder_createFromBuffer(bytes.as_ptr(), bytes.len(), &mut raw) != 0 || raw.is_null() {
            return None;
        }
        let decoder = Decoder(raw);
        let header = AImageDecoder_getHeaderInfo(decoder.0);
        if header.is_null() {
            return None;
        }
        let mime = AImageDecoderHeaderInfo_getMimeType(header);
        if mime.is_null() || !matches_mime(format, CStr::from_ptr(mime).to_bytes()) {
            return None;
        }
        let w = u32::try_from(AImageDecoderHeaderInfo_getWidth(header)).ok()?;
        let h = u32::try_from(AImageDecoderHeaderInfo_getHeight(header)).ok()?;
        let (max_w, max_h) = super::turned(declared, orientation);
        if !super::allowed(w, h) || w > max_w || h > max_h {
            return None;
        }
        if AImageDecoder_setAndroidBitmapFormat(decoder.0, ANDROID_BITMAP_FORMAT_RGBA_8888) != 0
            || AImageDecoder_setUnpremultipliedRequired(decoder.0, true) != 0
            || AImageDecoder_setDataSpace(decoder.0, ADATASPACE_SRGB) != 0
        {
            return None;
        }
        let stride = AImageDecoder_getMinimumStride(decoder.0);
        if stride != (w as usize).checked_mul(4)? {
            return None;
        }
        let len = stride.checked_mul(h as usize)?;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(len).ok()?;
        pixels.resize(len, 0);
        if AImageDecoder_decodeImage(decoder.0, pixels.as_mut_ptr(), stride, len) != 0 {
            return None;
        }
        // AImageDecoder already applies EXIF. The store and canvas need the file's order so
        // image-orientation can choose whether to turn it. Only quarter turns are not self-inverse.
        let inverse = match orientation {
            6 => 8,
            8 => 6,
            other => other,
        };
        Some(super::as_shown((w, h, pixels), inverse))
    }
}

#[cfg(test)]
pub fn has_decoder(format: Format) -> bool {
    format != Format::Avif
}
