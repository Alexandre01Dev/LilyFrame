//! PNG and JPEG on Linux. Keep the system codec optional for hosts that only display bundles.
use super::Format;
use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::OnceLock;

type Object = *mut c_void;
type ErrorOut = *mut Object;
type Property = unsafe extern "C" fn(Object) -> c_int;

#[link(name = "dl")]
unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> Object;
    fn dlsym(handle: Object, name: *const c_char) -> Object;
}

struct Api {
    new: unsafe extern "C" fn(*const c_char, ErrorOut) -> Object,
    write: unsafe extern "C" fn(Object, *const u8, usize, ErrorOut) -> c_int,
    close: unsafe extern "C" fn(Object, ErrorOut) -> c_int,
    image: unsafe extern "C" fn(Object) -> Object,
    width: Property,
    height: Property,
    channels: Property,
    bits: Property,
    stride: Property,
    pixels: unsafe extern "C" fn(Object, *mut u32) -> *const u8,
    unref: unsafe extern "C" fn(Object),
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        // SAFETY: NUL-terminated static names, GdkPixbuf 2 ABI. The library stays loaded.
        unsafe {
            let lib = dlopen(c"libgdk_pixbuf-2.0.so.0".as_ptr(), 2);
            if lib.is_null() { return None; }
            macro_rules! function {
                ($name:literal) => {{
                    let symbol = dlsym(lib, $name.as_ptr());
                    if symbol.is_null() { return None; }
                    std::mem::transmute::<Object, _>(symbol)
                }};
            }
            Some(Api {
                new: function!(c"gdk_pixbuf_loader_new_with_type"),
                write: function!(c"gdk_pixbuf_loader_write"),
                close: function!(c"gdk_pixbuf_loader_close"),
                image: function!(c"gdk_pixbuf_loader_get_pixbuf"),
                width: function!(c"gdk_pixbuf_get_width"),
                height: function!(c"gdk_pixbuf_get_height"),
                channels: function!(c"gdk_pixbuf_get_n_channels"),
                bits: function!(c"gdk_pixbuf_get_bits_per_sample"),
                stride: function!(c"gdk_pixbuf_get_rowstride"),
                pixels: function!(c"gdk_pixbuf_get_pixels_with_length"),
                unref: function!(c"g_object_unref"),
            })
        }
    }).as_ref()
}

struct Loader(&'static Api, Object);
impl Drop for Loader {
    fn drop(&mut self) {
        // SAFETY: the loader owns one reference and the pixels have already been copied.
        unsafe { (self.0.unref)(self.1) }
    }
}

fn loader(format: Format) -> Option<Loader> {
    let name = match format {
        Format::Png => c"png",
        Format::Jpeg => c"jpeg",
        _ => return None,
    };
    let api = api()?;
    // SAFETY: an explicit format, no type detection or caller-owned error.
    let p = unsafe { (api.new)(name.as_ptr(), null_mut()) };
    if p.is_null() { None } else { Some(Loader(api, p)) }
}

#[cfg(test)]
pub fn has_decoder(format: Format) -> bool {
    let Some(ld) = loader(format) else { return false };
    unsafe { (ld.0.close)(ld.1, null_mut()); }
    true
}

#[allow(dead_code)]
pub fn decode(bytes: &[u8], format: Format) -> Option<(u32, u32, Vec<u8>)> {
    let bytes = bytes.to_vec();
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new().name("lilyframe-image-decode".into()).spawn(move || {
        let _ = send.send(decode_here(&bytes, format));
    }).ok()?;
    receive.recv_timeout(super::MAX_TIME).ok()?
}

pub fn decode_here(bytes: &[u8], format: Format) -> Option<(u32, u32, Vec<u8>)> {
    let (w, h) = super::size(bytes)?;
    if super::format(bytes)? != format { return None; }
    let ld = loader(format)?;
    let api = ld.0;
    // SAFETY: one synchronous write, then close even on failure. The loader keeps its
    // pixbuf alive throughout the copy. The last row need not have trailing padding.
    unsafe {
        let wrote = (api.write)(ld.1, bytes.as_ptr(), bytes.len(), null_mut());
        if (api.close)(ld.1, null_mut()) == 0 || wrote == 0 { return None; }
        let image = (api.image)(ld.1);
        if image.is_null() || (api.width)(image) != w as i32 || (api.height)(image) != h as i32 || (api.bits)(image) != 8 {
            return None;
        }
        let channels = (api.channels)(image) as usize;
        if !matches!(channels, 3 | 4) { return None; }
        let stride = usize::try_from((api.stride)(image)).ok()?;
        let row = w as usize * channels;
        let length = stride.checked_mul(h as usize - 1)?.checked_add(row)?;
        let mut available = 0;
        let pixels = (api.pixels)(image, &mut available);
        if pixels.is_null() || stride < row || length > available as usize || length > isize::MAX as usize { return None; }
        let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
        for y in 0..h as usize {
            let bytes = std::slice::from_raw_parts(pixels.add(y * stride), row);
            if channels == 4 { rgba.extend_from_slice(bytes); }
            else {
                for pixel in bytes.chunks_exact(3) {
                    rgba.extend_from_slice(pixel);
                    rgba.push(255);
                }
            }
        }
        Some((w, h, rgba))
    }
}
