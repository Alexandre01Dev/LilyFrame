//! The engine's own textures, filled with what changed of a picture (`lfe_view_fill`), through the functions of the
//! context the engine gives: OpenGL's, looked for by name; Metal's and Direct3D 11's, methods of the engine's objects.
//! Nothing here is linked to a graphics library, and nothing of the engine's is kept after the call.

use std::ffi::{CStr, c_char, c_void};

use crate::error::{Answer, Failure, Status};
use crate::picture::{Format, Rect};

/// A whole picture and what of it is new.
pub struct Picture<'a> {
    pub pixels: &'a [u8],
    pub size: (u32, u32),
    pub format: Format,
    pub dirty: &'a [Rect],
}

impl Picture<'_> {
    fn stride(&self) -> usize {
        self.size.0 as usize * 4
    }

    /// The first byte of a rectangle, which is within the picture.
    fn at(&self, r: &Rect) -> *const u8 {
        self.pixels[r.y as usize * self.stride() + r.x as usize * 4..].as_ptr()
    }

    /// The pixels of a rectangle, one row after the other, red and blue changed over.
    fn swapped(&self, r: &Rect) -> Vec<u8> {
        let mut rows = vec![0; r.width as usize * 4 * r.height as usize];
        let from = &self.pixels[r.y as usize * self.stride() + r.x as usize * 4..];
        for (to, row) in rows.chunks_exact_mut(r.width as usize * 4).zip(from.chunks(self.stride())) {
            for (to, p) in to.chunks_exact_mut(4).zip(row.chunks_exact(4)) {
                to.copy_from_slice(&[p[2], p[1], p[0], p[3]]);
            }
        }
        rows
    }
}

fn wrong_size(wanted: (u32, u32), is: (u64, u64)) -> Answer {
    if (u64::from(wanted.0), u64::from(wanted.1)) == is {
        return Ok(());
    }
    Err(Failure::new(
        Status::BufferTooSmall,
        format!("the picture is {} by {} pixels, the texture {} by {}", wanted.0, wanted.1, is.0, is.1),
    ))
}

// ---- OpenGL 3, OpenGL ES 3. ----

pub type GetProc = unsafe extern "C" fn(*const c_char) -> *mut c_void;

#[cfg(windows)]
macro_rules! gl_fn { (($($a:ty),*) $(-> $r:ty)?) => { unsafe extern "system" fn($($a),*) $(-> $r)? }; }
#[cfg(not(windows))]
macro_rules! gl_fn { (($($a:ty),*) $(-> $r:ty)?) => { unsafe extern "C" fn($($a),*) $(-> $r)? }; }

const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_TEXTURE_BINDING_2D: u32 = 0x8069;
const GL_UNPACK_ROW_LENGTH: u32 = 0x0CF2;
const GL_UNPACK_SKIP_ROWS: u32 = 0x0CF3;
const GL_UNPACK_SKIP_PIXELS: u32 = 0x0CF4;
const GL_UNPACK_ALIGNMENT: u32 = 0x0CF5;
const GL_PIXEL_UNPACK_BUFFER: u32 = 0x88EC;
const GL_PIXEL_UNPACK_BUFFER_BINDING: u32 = 0x88EF;
const GL_VERSION: u32 = 0x1F02;
const GL_TEXTURE_WIDTH: u32 = 0x1000;
const GL_TEXTURE_HEIGHT: u32 = 0x1001;
const GL_RGBA: u32 = 0x1908;
const GL_BGRA: u32 = 0x80E1;
const GL_UNSIGNED_BYTE: u32 = 0x1401;

/// # Safety
/// `get` finds the functions of the OpenGL context that is current on this thread, `texture` is one of its textures
/// (GL_TEXTURE_2D, four channels of 8 bits, of the picture's size).
pub unsafe fn opengl(get: GetProc, texture: u32, picture: &Picture) -> Answer {
    macro_rules! find {
        (? $name:literal, $t:ty) => {{
            // SAFETY: the engine's own finder, given a name that ends with a NUL.
            let found = unsafe { get($name.as_ptr()) };
            // SAFETY: OpenGL's own function of that name, whose type this is. (Some finders answer 1, 2, 3 or -1 for none.)
            (!matches!(found as isize, -1..=3)).then(|| unsafe { std::mem::transmute::<*mut c_void, $t>(found) })
        }};
        ($name:literal, $t:ty) => {
            find!(?$name, $t)
                .ok_or_else(|| Failure::new(Status::Unsupported, format!("OpenGL without {}", $name.to_string_lossy())))?
        };
    }
    let get_string = find!(c"glGetString", gl_fn!((u32) -> *const u8));
    let get_integer = find!(c"glGetIntegerv", gl_fn!((u32, *mut i32)));
    let bind_texture = find!(c"glBindTexture", gl_fn!((u32, u32)));
    let bind_buffer = find!(c"glBindBuffer", gl_fn!((u32, u32)));
    let store = find!(c"glPixelStorei", gl_fn!((u32, i32)));
    let upload = find!(c"glTexSubImage2D", gl_fn!((u32, i32, i32, i32, i32, i32, u32, u32, *const c_void)));
    let is_texture = find!(? c"glIsTexture", gl_fn!((u32) -> u8));
    let level = find!(? c"glGetTexLevelParameteriv", gl_fn!((u32, i32, u32, *mut i32)));
    // SAFETY: OpenGL's functions as OpenGL has them, in a context the caller vouches for; the rows uploaded are within the
    // picture, and every setting changed is put back.
    unsafe {
        let version = get_string(GL_VERSION);
        if version.is_null() {
            return Err(Failure::argument("no OpenGL context is current on this thread"));
        }
        // (ES takes no BGRA for a GL_RGBA8 texture, whatever its extensions say, and may name functions it does not have.)
        let es = CStr::from_ptr(version.cast()).to_bytes().starts_with(b"OpenGL ES");
        let (swap, level) = (es && picture.format == Format::Bgra, level.filter(|_| !es));
        if is_texture.is_some_and(|is| is(texture) == 0) {
            return Err(Failure::argument(format!("{texture} is no texture of the current OpenGL context")));
        }
        let read = |name: u32| {
            let mut v = 0i32;
            get_integer(name, &mut v);
            v
        };
        let (bound, buffer) = (read(GL_TEXTURE_BINDING_2D), read(GL_PIXEL_UNPACK_BUFFER_BINDING));
        let wanted = [
            (GL_UNPACK_ALIGNMENT, 4),
            (GL_UNPACK_ROW_LENGTH, picture.size.0 as i32),
            (GL_UNPACK_SKIP_ROWS, 0),
            (GL_UNPACK_SKIP_PIXELS, 0),
        ];
        let before = wanted.map(|(name, _)| read(name));
        bind_buffer(GL_PIXEL_UNPACK_BUFFER, 0);
        bind_texture(GL_TEXTURE_2D, texture);
        for (name, value) in wanted {
            store(name, value);
        }
        // (A name of another kind of texture is not bound: what the engine has bound is not written.)
        let mut fits = if read(GL_TEXTURE_BINDING_2D) as u32 == texture {
            Ok(())
        } else {
            Err(Failure::argument(format!("{texture} is not a GL_TEXTURE_2D")))
        };
        if let (Ok(()), Some(level)) = (&fits, level) {
            let mut is = [0i32; 2];
            level(GL_TEXTURE_2D, 0, GL_TEXTURE_WIDTH, &mut is[0]);
            level(GL_TEXTURE_2D, 0, GL_TEXTURE_HEIGHT, &mut is[1]);
            fits = wrong_size(picture.size, (is[0] as u64, is[1] as u64));
        }
        let format = if picture.format == Format::Bgra && !swap { GL_BGRA } else { GL_RGBA };
        for r in picture.dirty.iter().filter(|_| fits.is_ok()) {
            let (x, y, w, h) = (r.x as i32, r.y as i32, r.width as i32, r.height as i32);
            if swap {
                let rows = picture.swapped(r);
                store(GL_UNPACK_ROW_LENGTH, w);
                upload(GL_TEXTURE_2D, 0, x, y, w, h, format, GL_UNSIGNED_BYTE, rows.as_ptr().cast());
            } else {
                upload(GL_TEXTURE_2D, 0, x, y, w, h, format, GL_UNSIGNED_BYTE, picture.at(r).cast());
            }
        }
        for ((name, _), value) in wanted.into_iter().zip(before) {
            store(name, value);
        }
        bind_texture(GL_TEXTURE_2D, bound as u32);
        bind_buffer(GL_PIXEL_UNPACK_BUFFER, buffer as u32);
        fits
    }
}

/// The system's own OpenGL, for an engine that gives no finder.
#[cfg(target_os = "macos")]
pub fn system_gl() -> Option<GetProc> {
    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    static LIBRARY: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    fn library() -> usize {
        // SAFETY: the system's framework, already loaded in a program that has an OpenGL context (RTLD_NOLOAD, RTLD_LAZY).
        *LIBRARY.get_or_init(|| unsafe {
            dlopen(c"/System/Library/Frameworks/OpenGL.framework/OpenGL".as_ptr(), 0x10 | 0x1) as usize
        })
    }
    unsafe extern "C" fn find(name: *const c_char) -> *mut c_void {
        // SAFETY: a library that stays loaded, a name that ends with a NUL.
        unsafe { dlsym(library() as *mut c_void, name) }
    }
    if library() == 0 {
        return None;
    }
    // (OpenGL's functions crash there without a current context.)
    // SAFETY: a function without arguments, of the library just found.
    let current = unsafe {
        let f = find(c"CGLGetCurrentContext".as_ptr());
        if f.is_null() {
            return None;
        }
        std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> *mut c_void>(f)()
    };
    (!current.is_null()).then_some(find as GetProc)
}

#[cfg(not(target_os = "macos"))]
pub fn system_gl() -> Option<GetProc> {
    None
}

// ---- Metal. ----

#[cfg(target_os = "macos")]
pub mod metal {
    use super::*;

    #[link(name = "objc", kind = "dylib")]
    unsafe extern "C" {
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    /// MTLRegion.
    #[repr(C)]
    struct Region {
        origin: [usize; 3],
        size: [usize; 3],
    }

    const BGRA8_UNORM: usize = 80;
    const RGBA8_UNORM: usize = 70;
    const STORAGE_PRIVATE: usize = 2;

    /// # Safety
    /// `texture` is a live id<MTLTexture> that no command buffer reads now.
    pub unsafe fn fill(texture: *mut c_void, picture: &Picture) -> Answer {
        type Get = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
        type Replace = unsafe extern "C" fn(*mut c_void, *mut c_void, Region, usize, *const c_void, usize);
        let send = objc_msgSend as unsafe extern "C" fn();
        // SAFETY: MTLTexture's own methods with their own signatures; the bytes given are within the picture.
        unsafe {
            let get = |name: &std::ffi::CStr| {
                std::mem::transmute::<unsafe extern "C" fn(), Get>(send)(texture, sel_registerName(name.as_ptr()))
            };
            wrong_size(picture.size, (get(c"width") as u64, get(c"height") as u64))?;
            let wanted = if picture.format == Format::Bgra { BGRA8_UNORM } else { RGBA8_UNORM };
            if get(c"pixelFormat") != wanted {
                return Err(Failure::argument(
                    "the Metal texture is not of the view's format (BGRA8Unorm, or RGBA8Unorm for LFE_FORMAT_RGBA)",
                ));
            }
            if get(c"storageMode") >= STORAGE_PRIVATE {
                return Err(Failure::argument(
                    "the Metal texture is private to the graphics card: make it shared or managed, or use lfe_view_acquire",
                ));
            }
            let replace = std::mem::transmute::<unsafe extern "C" fn(), Replace>(send);
            let selector = sel_registerName(c"replaceRegion:mipmapLevel:withBytes:bytesPerRow:".as_ptr());
            for r in picture.dirty {
                let region = Region { origin: [r.x as usize, r.y as usize, 0], size: [r.width as usize, r.height as usize, 1] };
                replace(texture, selector, region, 0, picture.at(r).cast(), picture.stride());
            }
        }
        Ok(())
    }
}

// ---- Direct3D 11. Its objects are plain tables of functions: written for every system, so that it is tested on each. ----

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub mod d3d11 {
    use super::*;

    /// D3D11_TEXTURE2D_DESC.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct TextureDesc {
        pub width: u32,
        pub height: u32,
        pub mip_levels: u32,
        pub array_size: u32,
        pub format: u32,
        pub sample_count: u32,
        pub sample_quality: u32,
        pub usage: u32,
        pub bind: u32,
        pub cpu_access: u32,
        pub misc: u32,
    }

    /// D3D11_BOX.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Area {
        pub left: u32,
        pub top: u32,
        pub front: u32,
        pub right: u32,
        pub bottom: u32,
        pub back: u32,
    }

    /// ID3D11Texture2D::GetDesc and ID3D11DeviceContext::UpdateSubresource, by their places in their tables (d3d11.h).
    pub const GET_DESC: usize = 10;
    pub const UPDATE_SUBRESOURCE: usize = 48;
    pub type GetDesc = unsafe extern "system" fn(*mut c_void, *mut TextureDesc);
    pub type Update = unsafe extern "system" fn(*mut c_void, *mut c_void, u32, *const Area, *const c_void, u32, u32);

    /// DXGI_FORMAT: R8G8B8A8 typeless to SNORM's end are 27 to 32; B8G8R8A8 87, 90 (typeless), 91 (sRGB).
    const RGBA: [u32; 3] = [28, 27, 29];
    const BGRA: [u32; 3] = [87, 90, 91];
    const USAGE_DEFAULT: u32 = 0;

    /// # Safety
    /// `context` is a live ID3D11DeviceContext, used from the thread that owns it, `texture` a live ID3D11Texture2D of its device.
    pub unsafe fn fill(context: *mut c_void, texture: *mut c_void, picture: &Picture) -> Answer {
        // SAFETY: a COM object starts with the address of its table; the two places are those of the interfaces the caller
        // vouches for; the bytes given are within the picture.
        unsafe {
            let method = |object: *mut c_void, at: usize| *(*object.cast::<*const *const c_void>()).add(at);
            let describe = std::mem::transmute::<*const c_void, GetDesc>(method(texture, GET_DESC));
            let mut desc = TextureDesc::default();
            describe(texture, &mut desc);
            wrong_size(picture.size, (u64::from(desc.width), u64::from(desc.height)))?;
            let formats = if picture.format == Format::Bgra { BGRA } else { RGBA };
            if !formats.contains(&desc.format) || desc.usage != USAGE_DEFAULT || desc.sample_count > 1 {
                return Err(Failure::argument(
                    "the texture is not of the view's format (B8G8R8A8, or R8G8B8A8 for LFE_FORMAT_RGBA), usage DEFAULT, one sample",
                ));
            }
            let update = std::mem::transmute::<*const c_void, Update>(method(context, UPDATE_SUBRESOURCE));
            for r in picture.dirty {
                let area = Area { left: r.x, top: r.y, front: 0, right: r.x + r.width, bottom: r.y + r.height, back: 1 };
                update(context, texture, 0, &area, picture.at(r).cast(), picture.stride() as u32, 0);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// One update as a Direct3D context was given it: its area, its first byte, its row.
    type Update = (d3d11::Area, u8, u32);

    thread_local! {
        static UPDATES: RefCell<Vec<Update>> = const { RefCell::new(Vec::new()) };
        static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static BOUND: Cell<i32> = const { Cell::new(0) };
        static LEVEL: Cell<i32> = const { Cell::new(4) };
        static VERSION: Cell<&'static CStr> = const { Cell::new(c"3.3") };
    }

    #[repr(C)]
    struct Fake {
        table: *const *const c_void,
        desc: d3d11::TextureDesc,
    }

    unsafe extern "system" fn describe(this: *mut c_void, out: *mut d3d11::TextureDesc) {
        // SAFETY: the fake texture below.
        unsafe { *out = (*this.cast::<Fake>()).desc };
    }

    unsafe extern "system" fn update(
        _: *mut c_void,
        _: *mut c_void,
        level: u32,
        area: *const d3d11::Area,
        from: *const c_void,
        row: u32,
        _: u32,
    ) {
        assert_eq!(level, 0);
        // SAFETY: the test's own picture.
        UPDATES.with(|u| u.borrow_mut().push(unsafe { (*area, *from.cast::<u8>(), row) }));
    }

    #[test]
    fn direct3d_is_given_what_changed() {
        let mut table = [std::ptr::null::<c_void>(); 64];
        table[d3d11::GET_DESC] = describe as *const c_void;
        table[d3d11::UPDATE_SUBRESOURCE] = update as *const c_void;
        let desc = d3d11::TextureDesc { width: 4, height: 3, format: 87, sample_count: 1, ..Default::default() };
        let mut texture = Fake { table: table.as_ptr(), desc };
        let mut context = Fake { table: table.as_ptr(), desc };
        let pixels: Vec<u8> = (0..48).collect();
        let dirty = [Rect { x: 1, y: 2, width: 2, height: 1 }];
        let mut picture = Picture { pixels: &pixels, size: (4, 3), format: Format::Bgra, dirty: &dirty };
        let (c, t) = ((&raw mut context).cast(), (&raw mut texture).cast());
        // SAFETY: objects made as Direct3D's are, with the two methods called.
        unsafe { d3d11::fill(c, t, &picture) }.expect("filled");
        let area = d3d11::Area { left: 1, top: 2, front: 0, right: 3, bottom: 3, back: 1 };
        assert_eq!(UPDATES.with(|u| u.take()), vec![(area, 36, 16)]);
        picture.format = Format::Rgba;
        // SAFETY: as above.
        assert_eq!(unsafe { d3d11::fill(c, t, &picture) }.expect_err("another format").status, Status::InvalidArgument);
        // SAFETY: the fake texture above.
        unsafe { (*t.cast::<Fake>()).desc.width = 5 };
        // SAFETY: as above.
        assert_eq!(unsafe { d3d11::fill(c, t, &picture) }.expect_err("another size").status, Status::BufferTooSmall);
        assert!(UPDATES.with(|u| u.borrow().is_empty()));
    }

    // An OpenGL of the test's own, that notes what it is asked and has a state to be put back.
    unsafe extern "C" fn get_string(_: u32) -> *const u8 {
        VERSION.with(Cell::get).as_ptr().cast()
    }
    unsafe extern "C" fn is_texture(t: u32) -> u8 {
        u8::from(t != 9)
    }
    unsafe extern "C" fn level(_: u32, _: i32, name: u32, out: *mut i32) {
        // SAFETY: the library's own variable.
        unsafe { *out = if name == GL_TEXTURE_WIDTH { LEVEL.with(Cell::get) } else { 3 } };
    }
    unsafe extern "C" fn get_integer(name: u32, out: *mut i32) {
        let bound = BOUND.with(Cell::get);
        // SAFETY: the library's own variable.
        unsafe { *out = if name == GL_TEXTURE_BINDING_2D && bound != 0 { bound } else { name as i32 } };
    }
    unsafe extern "C" fn bind_texture(_: u32, t: u32) {
        // (8: a texture of another kind, which is not bound here.)
        if t != 8 {
            BOUND.with(|b| b.set(t as i32));
        }
        CALLS.with(|c| c.borrow_mut().push(format!("texture {t}")));
    }
    unsafe extern "C" fn bind_buffer(_: u32, b: u32) {
        CALLS.with(|c| c.borrow_mut().push(format!("buffer {b}")));
    }
    unsafe extern "C" fn store(name: u32, v: i32) {
        CALLS.with(|c| c.borrow_mut().push(format!("store {name:x} {v}")));
    }
    #[allow(clippy::too_many_arguments)]
    unsafe extern "C" fn upload(_: u32, _: i32, x: i32, y: i32, w: i32, h: i32, format: u32, _: u32, from: *const c_void) {
        // SAFETY: the test's own picture.
        let first = unsafe { *from.cast::<u8>() };
        CALLS.with(|c| c.borrow_mut().push(format!("upload {x} {y} {w} {h} {format:x} {first}")));
    }
    unsafe extern "C" fn find(name: *const c_char) -> *mut c_void {
        // SAFETY: the library's own names.
        match unsafe { std::ffi::CStr::from_ptr(name) }.to_str().expect("ASCII") {
            "glGetString" => get_string as *mut c_void,
            "glGetIntegerv" => get_integer as *mut c_void,
            "glBindTexture" => bind_texture as *mut c_void,
            "glBindBuffer" => bind_buffer as *mut c_void,
            "glPixelStorei" => store as *mut c_void,
            "glTexSubImage2D" => upload as *mut c_void,
            "glIsTexture" => is_texture as *mut c_void,
            "glGetTexLevelParameteriv" => level as *mut c_void,
            _ => std::ptr::null_mut(),
        }
    }
    unsafe extern "C" fn find_nothing(_: *const c_char) -> *mut c_void {
        std::ptr::null_mut()
    }

    #[test]
    #[cfg(not(windows))]
    fn opengl_is_given_what_changed_and_its_state_back() {
        let pixels: Vec<u8> = (0..48).collect();
        let dirty = [Rect { x: 0, y: 1, width: 4, height: 2 }];
        let picture = Picture { pixels: &pixels, size: (4, 3), format: Format::Bgra, dirty: &dirty };
        // SAFETY: the test's own functions.
        unsafe { opengl(find, 7, &picture) }.expect("filled");
        let calls = CALLS.with(|c| c.take());
        assert!(calls.contains(&"upload 0 1 4 2 80e1 16".to_owned()), "{calls:?}");
        assert_eq!(calls.last().map(String::as_str), Some(&*format!("buffer {GL_PIXEL_UNPACK_BUFFER_BINDING}")));
        assert!(
            calls.contains(&format!("texture {GL_TEXTURE_BINDING_2D}"))
                && calls.contains(&format!("store cf2 {GL_UNPACK_ROW_LENGTH}"))
        );
        // One that is gone, one of another kind, one of another size: nothing is written, whatever is bound.
        for (texture, width, status) in
            [(9, 4, Status::InvalidArgument), (8, 4, Status::InvalidArgument), (7, 5, Status::BufferTooSmall)]
        {
            LEVEL.with(|l| l.set(width));
            // SAFETY: as above.
            assert_eq!(unsafe { opengl(find, texture, &picture) }.expect_err("refused").status, status);
            assert!(!CALLS.with(|c| c.take()).iter().any(|c| c.starts_with("upload")));
        }
        // ES takes RGBA alone, and may name a function it does not have.
        VERSION.with(|v| v.set(c"OpenGL ES 3.0"));
        // SAFETY: as above.
        unsafe { opengl(find, 7, &picture) }.expect("filled");
        assert!(CALLS.with(|c| c.take()).contains(&"upload 0 1 4 2 1908 18".to_owned()));
        // SAFETY: as above.
        assert_eq!(unsafe { opengl(find_nothing, 7, &picture) }.expect_err("no OpenGL").status, Status::Unsupported);
    }
}
