//! The C interface (include/lilyframe_embed.h): each function checks every pointer, length and number it is given, keeps
//! every panic inside, and leaves the work to the other modules.

use std::ffi::{CStr, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lilyframe_host::keys;

use crate::bound::{AppFn, Reply};
use crate::error::{self, Answer, Failure, Status, panic_text, said};
use crate::guest::Way;
use crate::json;
use crate::library::{self, Settings};
use crate::own::{Kind, Own};
use crate::picture::{self, Format, Held, MAX_DIRTY, MAX_HELD, MAX_PIXELS, MAX_SIDE, Rect, Told};
use crate::view::{self, Command, GRANTS, Options, PointerAt, Shared, Source, WakeFn};
use crate::{fill, page, web};

pub const ABI_VERSION: u32 = 1;

/// The longest path or name, and texts.
const MAX_NAME: usize = 32 << 10;
/// A list of names: 1024 of them, of 256 bytes each, and what is between them.
const MAX_NAMES: usize = 1024 * 257;
const MAX_TYPED: usize = 1 << 20;
const MAX_POST: usize = 8 << 20;
const MAX_TEXT: usize = 64 << 20;

const MAX_SOURCES: u32 = 1024;

const SURFACE_PIXELS: u32 = 0;
const SURFACE_IOSURFACE: u32 = 1;
const SURFACE_METAL_TEXTURE: u32 = 2;
const TARGET_OPENGL: u32 = 1;
const TARGET_METAL: u32 = 2;
const TARGET_D3D11: u32 = 4;

// ---- The header's structures. ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LibraryOptions {
    size: u32,
    flags: u32,
    scripts_library: *const c_char,
    data_folder: *const c_char,
    frog: *const c_char,
    page_host: *const c_char,
    reserved: [*const c_void; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Machine {
    size: u32,
    abi: u32,
    surfaces: u32,
    targets: u32,
    scripts: u32,
    max_side: u32,
    max_pixels: u64,
    max_views: u32,
    web: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ViewOptions {
    size: u32,
    flags: u32,
    width: u32,
    height: u32,
    scale: f32,
    format: u32,
    grants: u32,
    color_scheme: u32,
    max_fps: u32,
    draw_threads: u32,
    wake: Option<WakeFn>,
    context: *mut c_void,
    reserved: [*const c_void; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Frame {
    size: u32,
    kind: u32,
    since: u64,
    device: *mut c_void,
    number: u64,
    width: u32,
    height: u32,
    stride: u32,
    format: u32,
    scale: f32,
    dirty_count: u32,
    dirty: [Rect; MAX_DIRTY],
    pixels: *const u8,
    surface: *mut c_void,
    token: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Target {
    size: u32,
    kind: u32,
    width: u32,
    height: u32,
    texture: u64,
    context: *mut c_void,
    gl: Option<fill::GetProc>,
    reserved: [*const c_void; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Event {
    size: u32,
    kind: u32,
    value: i32,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    text_length: u32,
}

const FLAG_TRANSPARENT: u32 = 1;
const FLAG_NO_SCRIPTS: u32 = 2;
const FLAG_THREADED: u32 = 4;
const FLAG_WATCH: u32 = 8;

/// A file given as text.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SourceText {
    name: *const c_char,
    text: *const c_char,
    length: u32,
    reserved: u32,
}

// ---- What comes in, checked. ----

/// Runs a call: a panic is a status.
fn call(f: impl FnOnce() -> Answer) -> u32 {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(answer) => said(answer),
        Err(payload) => said(Err(Failure::new(Status::Panic, format!("a fault inside the library: {}", panic_text(&*payload))))),
    }
}

/// A structure whose first field is its size, as the caller has it.
///
/// # Safety
/// `at`, when it is not null, points to `size` readable bytes, `size` being the u32 there.
unsafe fn structure<T: Copy>(at: *const T, name: &str) -> Answer<T> {
    if at.is_null() || !at.is_aligned() {
        return Err(Failure::argument(format!("{name} is null, or not aligned")));
    }
    // SAFETY: not null and aligned; the size is the first field of each of these structures.
    let size = unsafe { at.cast::<u32>().read() } as usize;
    if size < size_of::<T>() || size > 4096 {
        return Err(Failure::argument(format!("{name}.size is {size}, not sizeof({name}): {}", size_of::<T>())));
    }
    // SAFETY: as long as the caller says.
    Ok(unsafe { at.read() })
}

/// A text that ends with a NUL; None for a null pointer.
///
/// # Safety
/// `at`, when it is not null, is such a text, and stays through the call.
unsafe fn name<'a>(at: *const c_char, what: &str) -> Answer<Option<&'a str>> {
    // SAFETY: as the caller says.
    unsafe { ended(at, MAX_NAME, what) }
}

/// # Safety
/// As `name`.
unsafe fn ended<'a>(at: *const c_char, most: usize, what: &str) -> Answer<Option<&'a str>> {
    if at.is_null() {
        return Ok(None);
    }
    // SAFETY: as the caller says.
    let bytes = unsafe { CStr::from_ptr(at) }.to_bytes();
    if bytes.len() > most {
        return Err(Failure::argument(format!("{what} is longer than {most} bytes")));
    }
    std::str::from_utf8(bytes).map(Some).map_err(|_| Failure::argument(format!("{what} is not UTF-8")))
}

/// # Safety
/// As `name`.
unsafe fn given<'a>(at: *const c_char, what: &str) -> Answer<&'a str> {
    // SAFETY: as the caller says.
    let text = unsafe { name(at, what)? }.ok_or_else(|| Failure::argument(format!("{what} is null")))?;
    if text.is_empty() { Err(Failure::argument(format!("{what} is empty"))) } else { Ok(text) }
}

/// A text by its length in bytes.
///
/// # Safety
/// `length` bytes are readable at `at`, unless it is null, and stay through the call.
unsafe fn text<'a>(at: *const c_char, length: u32, most: usize, what: &str) -> Answer<&'a str> {
    if length == 0 {
        return Ok("");
    }
    if at.is_null() {
        return Err(Failure::argument(format!("{what} is null, its length {length}")));
    }
    if length as usize > most {
        return Err(Failure::new(Status::TooMany, format!("{what} is longer than {most} bytes")));
    }
    // SAFETY: as the caller says.
    let bytes = unsafe { std::slice::from_raw_parts(at.cast::<u8>(), length as usize) };
    std::str::from_utf8(bytes).map_err(|_| Failure::argument(format!("{what} is not UTF-8")))
}

fn absolute(path: &str, what: &str) -> Answer<PathBuf> {
    let p = Path::new(path);
    if p.is_absolute() { Ok(p.to_owned()) } else { Err(Failure::argument(format!("{what} is not an absolute path: {path}"))) }
}

/// The picture's scale, and its size within what the library draws.
fn size(width: u32, height: u32, scale: f32) -> Answer<f32> {
    let scale = if scale == 0.0 { 1.0 } else { scale };
    if !(0.25..=8.0).contains(&scale) {
        return Err(Failure::argument(format!("scale {scale} is not from 0.25 to 8")));
    }
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(Failure::argument(format!("{width} by {height}: a view is from 1 to {MAX_SIDE} pixels a side")));
    }
    let (w, h) = page::pixels(width, height, scale);
    if w > MAX_SIDE || h > MAX_SIDE || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(Failure::argument(format!(
            "a picture of {w} by {h} pixels: at most {MAX_SIDE} a side and {MAX_PIXELS} in all"
        )));
    }
    Ok(scale)
}

/// A place in the view: a number far out is kept near (the pointer dragged off a screen), what is no number is refused.
fn place(x: f32, y: f32) -> Answer<(f32, f32)> {
    if !(x.is_finite() && y.is_finite()) {
        return Err(Failure::argument("the place is not a number"));
    }
    Ok((x.clamp(-1e6, 1e6), y.clamp(-1e6, 1e6)))
}

fn mods(bits: u32) -> Answer<i32> {
    // (Caps Lock and Num Lock, which GLFW may add, are let through and left out.)
    if bits > 0x3F { Err(Failure::argument(format!("modifiers {bits:#x}: LFE_MOD_* bits"))) } else { Ok((bits & 0xF) as i32) }
}

fn switch(v: u32, what: &str) -> Answer<bool> {
    if v > 1 { Err(Failure::argument(format!("{what} is 0 or 1, not {v}"))) } else { Ok(v == 1) }
}

fn on(view: u64, f: impl FnOnce(&Arc<Shared>) -> Answer) -> u32 {
    call(|| f(&view::find(view)?))
}

// ---- The library. ----

#[unsafe(no_mangle)]
pub extern "C" fn lfe_abi_version() -> u32 {
    ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn lfe_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

#[unsafe(no_mangle)]
pub extern "C" fn lfe_status_text(status: u32) -> *const c_char {
    error::status_text(status).as_ptr()
}

/// # Safety
/// `capacity` bytes are writable at `buffer`, and a u32 at `length`, unless they are null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_last_error(buffer: *mut c_char, capacity: u32, length: *mut u32) -> u32 {
    // (Not through `call`, which would change what it reads.)
    let answer = catch_unwind(AssertUnwindSafe(|| {
        error::last(|last| {
            if !length.is_null() {
                // SAFETY: as the caller says.
                unsafe { length.write_unaligned(last.len() as u32) };
            }
            if buffer.is_null() || capacity == 0 {
                return if capacity == 0 { Status::Ok } else { Status::InvalidArgument };
            }
            let end = last.floor_char_boundary(last.len().min(capacity as usize - 1));
            // SAFETY: `end` bytes and a NUL within the capacity.
            unsafe {
                std::ptr::copy_nonoverlapping(last.as_ptr(), buffer.cast::<u8>(), end);
                buffer.add(end).write(0);
            }
            Status::Ok
        })
    }));
    answer.unwrap_or(Status::Panic) as u32
}

fn abi(given: u32) -> Answer {
    if given == ABI_VERSION {
        return Ok(());
    }
    Err(Failure::new(Status::AbiMismatch, format!("the program was made for ABI {given}, this library is ABI {ABI_VERSION}")))
}

/// # Safety
/// `options` is null or an lfe_library_options.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_init(abi_version: u32, options: *const LibraryOptions) -> u32 {
    call(|| {
        abi(abi_version)?;
        if options.is_null() {
            return library::set(Settings::default());
        }
        // SAFETY: as the caller says.
        let o = unsafe { structure(options, "lfe_library_options")? };
        if o.flags != 0 || o.reserved.iter().any(|r| !r.is_null()) {
            return Err(Failure::argument("lfe_library_options: flags and reserved are 0"));
        }
        // SAFETY: texts that end with a NUL, or null.
        let (scripts, data, frog, web) = unsafe {
            (
                name(o.scripts_library, "scripts_library")?,
                name(o.data_folder, "data_folder")?,
                name(o.frog, "frog")?,
                name(o.page_host, "page_host")?,
            )
        };
        library::set(Settings {
            scripts_library: scripts.map(|p| absolute(p, "scripts_library")).transpose()?,
            data_folder: data.map(|p| absolute(p, "data_folder")).transpose()?,
            frog: frog.map(|p| if p.is_empty() { Ok(PathBuf::new()) } else { absolute(p, "frog") }).transpose()?,
            page_host: web.map(|p| absolute(p, "page_host")).transpose()?,
        })
    })
}

/// # Safety
/// `out` is an lfe_machine whose size is set.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_machine_info(out: *mut Machine) -> u32 {
    call(|| {
        // SAFETY: as the caller says.
        let given = unsafe { structure(out, "lfe_machine")? };
        let mac = cfg!(target_os = "macos");
        let machine = Machine {
            size: given.size,
            abi: ABI_VERSION,
            surfaces: if mac { SURFACE_IOSURFACE | SURFACE_METAL_TEXTURE } else { 0 },
            targets: TARGET_OPENGL | if mac { TARGET_METAL } else { 0 } | if cfg!(windows) { TARGET_D3D11 } else { 0 },
            scripts: u32::from(library::has_bridge()),
            max_side: MAX_SIDE,
            max_pixels: MAX_PIXELS,
            max_views: view::MAX_VIEWS as u32,
            web: u32::from(web::there().is_ok()),
        };
        // SAFETY: checked above; as large as ours at least.
        unsafe { out.write(machine) };
        Ok(())
    })
}

// ---- A view. ----

/// # Safety
/// `options` is an lfe_view_options, `out` writable; `wake` and its context stay good until the view is destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_create(abi_version: u32, options: *const ViewOptions, out: *mut u64) -> u32 {
    call(|| {
        abi(abi_version)?;
        if out.is_null() || !out.is_aligned() {
            return Err(Failure::argument("out is null, or not aligned"));
        }
        // SAFETY: as the caller says.
        let o = unsafe {
            out.write(0);
            structure(options, "lfe_view_options")?
        };
        if o.flags & !(FLAG_TRANSPARENT | FLAG_NO_SCRIPTS | FLAG_THREADED | FLAG_WATCH) != 0
            || o.reserved.iter().any(|r| !r.is_null())
        {
            return Err(Failure::argument("lfe_view_options: an unknown flag, or a reserved field that is not NULL"));
        }
        if o.grants & !GRANTS != 0 {
            return Err(Failure::argument(format!("lfe_view_options.grants: unknown bits {:#x}", o.grants & !GRANTS)));
        }
        if o.max_fps > 1000 || o.draw_threads > 64 {
            return Err(Failure::argument("lfe_view_options: max_fps is at most 1000, draw_threads 64"));
        }
        let threaded = o.flags & FLAG_THREADED != 0;
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let options = Options {
            threaded,
            transparent: o.flags & FLAG_TRANSPARENT != 0,
            scripts: o.flags & FLAG_NO_SCRIPTS == 0,
            dark: switch(o.color_scheme, "color_scheme")?,
            format: match o.format {
                0 => Format::Bgra,
                1 => Format::Rgba,
                other => return Err(Failure::argument(format!("lfe_view_options.format: {other}"))),
            },
            grants: o.grants,
            max_fps: if o.max_fps == 0 { 60 } else { o.max_fps },
            draw_threads: match o.draw_threads {
                0 if threaded => (cores / 2).clamp(1, 4),
                0 => 1,
                n => n as usize,
            },
            watch: o.flags & FLAG_WATCH != 0,
            width: o.width,
            height: o.height,
            scale: size(o.width, o.height, o.scale)?,
        };
        let id = view::create(options, o.wake, o.context)?;
        // SAFETY: checked above.
        unsafe { out.write(id) };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lfe_view_destroy(view: u64) -> u32 {
    call(|| view::destroy(view))
}

/// # Safety
/// `folder` and `page` are texts that end with a NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_load_folder(view: u64, folder: *const c_char, page: *const c_char) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let (folder, page) = unsafe { (given(folder, "folder")?, given(page, "page")?) };
        absolute(folder, "folder")?;
        v.load(Source::Folder { folder: folder.to_owned(), page: page.to_owned() }, None)
    })
}

/// # Safety
/// `path` is a text that ends with a NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_load_file(view: u64, path: *const c_char) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let path = absolute(unsafe { given(path, "path")? }, "path")?;
        let (Some(folder), Some(page)) = (path.parent().and_then(Path::to_str), path.file_name().and_then(|n| n.to_str())) else {
            return Err(Failure::argument(format!("{} names no file", path.display())));
        };
        if page.contains(['?', '#']) {
            return Err(Failure::argument(format!("{page}: a page's file name has no ? and no #")));
        }
        v.load(Source::Folder { folder: folder.to_owned(), page: page.to_owned() }, None)
    })
}

/// # Safety
/// `length` bytes are readable at `html`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_load_html(view: u64, html: *const c_char, length: u32) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let html = unsafe { text(html, length, MAX_TEXT, "html")? };
        v.load(Source::Html(html.to_owned()), None)
    })
}

/// # Safety
/// `wake` is null or a writable double.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_update(view: u64, wake: *mut f64) -> u32 {
    on(view, |v| {
        let updated = v.update()?;
        if !wake.is_null() {
            // SAFETY: as the caller says.
            unsafe { wake.write_unaligned(updated.wait.map_or(-1.0, |w| w.as_secs_f64())) };
        }
        if updated.drawn { Ok(()) } else { Err(Failure::nothing()) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lfe_view_resize(view: u64, width: u32, height: u32, scale: f32) -> u32 {
    on(view, |v| v.send(Command::Resize { width, height, scale: size(width, height, scale)? }))
}

#[unsafe(no_mangle)]
pub extern "C" fn lfe_view_focus(view: u64, focused: u32) -> u32 {
    on(view, |v| v.send(Command::Focus(switch(focused, "focused")?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn lfe_view_visible(view: u64, visible: u32) -> u32 {
    on(view, |v| v.send(Command::Visible(switch(visible, "visible")?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn lfe_view_color_scheme(view: u64, scheme: u32) -> u32 {
    on(view, |v| v.send(Command::Dark(switch(scheme, "scheme")?)))
}

// ---- Pictures. ----

/// The caller's frame, what is told of the picture written in it.
fn tell(f: &mut Frame, told: &Told, stride: usize, format: Format) {
    f.number = told.number;
    (f.width, f.height, f.stride) = (told.width, told.height, stride as u32);
    (f.format, f.scale) = (format as u32, told.scale);
    f.dirty = [Rect::default(); MAX_DIRTY];
    f.dirty_count = told.dirty.len() as u32;
    for (to, from) in f.dirty.iter_mut().zip(&told.dirty) {
        *to = *from;
    }
    (f.pixels, f.surface, f.token) = (std::ptr::null(), std::ptr::null_mut(), 0);
}

/// # Safety
/// `frame` is an lfe_frame whose size is set; `capacity` bytes are writable at `pixels`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_copy_pixels(view: u64, frame: *mut Frame, pixels: *mut u8, capacity: u64) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let mut f = unsafe { structure(frame, "lfe_frame")? };
        v.heard();
        let (told, front) = {
            let s = v.pictures();
            (s.gallery.told(f.since).ok_or_else(Failure::nothing)?, s.gallery.front().clone())
        };
        let row = told.width as usize * 4;
        let stride = if f.stride == 0 { row } else { f.stride as usize };
        let short = stride < row;
        let stride = stride.max(row);
        tell(&mut f, &told, stride, v.options.format);
        let needed = stride as u64 * u64::from(told.height - 1) + row as u64;
        if short || pixels.is_null() || capacity < needed {
            // SAFETY: checked by `structure`. (Its number stays the caller's own: it has not got this picture.)
            unsafe { frame.write(Frame { number: 0, dirty_count: 0, ..f }) };
            let why =
                format!("a picture of {} by {} pixels: rows of {row} bytes at least, {needed} in all", told.width, told.height);
            return Err(Failure::new(Status::BufferTooSmall, why));
        }
        // SAFETY: as many bytes as needed, by the caller's word; the rectangles are within the picture.
        unsafe {
            picture::copy_rects(picture::bytes(&front), (told.width, told.height), pixels, stride, &told.dirty, false);
            frame.write(f);
        }
        Ok(())
    })
}

/// # Safety
/// `frame` is an lfe_frame whose size is set; `frame->device` is an id<MTLDevice> for LFE_SURFACE_METAL_TEXTURE.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_acquire(view: u64, frame: *mut Frame) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let mut f = unsafe { structure(frame, "lfe_frame")? };
        let mac = cfg!(target_os = "macos");
        match f.kind {
            SURFACE_PIXELS => {}
            SURFACE_IOSURFACE | SURFACE_METAL_TEXTURE if mac => {}
            other => {
                return Err(Failure::new(Status::Unsupported, format!("no surface of kind {other} here (lfe_machine_info)")));
            }
        }
        if f.kind == SURFACE_METAL_TEXTURE && f.device.is_null() {
            return Err(Failure::argument("lfe_frame.device is null: the engine's id<MTLDevice>"));
        }
        v.heard();
        let mut s = v.pictures();
        let told = s.gallery.told(f.since).ok_or_else(Failure::nothing)?;
        if picture::held_of(v.id) >= MAX_HELD {
            return Err(Failure::new(Status::TooMany, format!("{MAX_HELD} pictures are held already: lfe_view_release")));
        }
        if f.kind == SURFACE_PIXELS {
            let front = s.gallery.front().clone();
            tell(&mut f, &told, told.width as usize * 4, v.options.format);
            f.pixels = front.as_ptr().cast();
            f.token = picture::hold(v.id, Held::Pixels(front));
        } else {
            #[cfg(target_os = "macos")]
            {
                let slot = s.gallery.surface().ok_or_else(|| Failure::new(Status::Unsupported, "no IOSurface could be made"))?;
                tell(&mut f, &told, slot.stride(), Format::Bgra);
                f.surface = if f.kind == SURFACE_IOSURFACE {
                    slot.raw()
                } else {
                    slot.metal_texture(f.device)
                        .ok_or_else(|| Failure::new(Status::Unsupported, "the Metal device made no texture of the surface"))?
                };
                f.token = picture::hold(v.id, Held::Surface(slot));
            }
        }
        drop(s);
        // SAFETY: checked by `structure`.
        unsafe { frame.write(f) };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lfe_view_release(token: u64) -> u32 {
    call(|| if picture::give_back(token) { Ok(()) } else { Err(Failure::argument("no picture is held under this token")) })
}

/// # Safety
/// `target` is an lfe_target whose texture, context and finder are the engine's own and live, `frame` an lfe_frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_fill(view: u64, target: *const Target, frame: *mut Frame) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let (t, mut f) = unsafe { (structure(target, "lfe_target")?, structure(frame, "lfe_frame")?) };
        if t.reserved.iter().any(|r| !r.is_null()) {
            return Err(Failure::argument("lfe_target: a reserved field is not NULL"));
        }
        if t.texture == 0 {
            return Err(Failure::argument("lfe_target.texture is 0"));
        }
        v.heard();
        let (told, front) = {
            let s = v.pictures();
            (s.gallery.told(f.since).ok_or_else(Failure::nothing)?, s.gallery.front().clone())
        };
        tell(&mut f, &told, told.width as usize * 4, v.options.format);
        if (t.width, t.height) != (told.width, told.height) {
            // SAFETY: checked by `structure`.
            unsafe { frame.write(Frame { number: 0, dirty_count: 0, ..f }) };
            let why = format!("the picture is {} by {} pixels, the texture {} by {}", told.width, told.height, t.width, t.height);
            return Err(Failure::new(Status::BufferTooSmall, why));
        }
        let picture = fill::Picture {
            pixels: picture::bytes(&front),
            size: (told.width, told.height),
            format: v.options.format,
            dirty: &told.dirty,
        };
        // SAFETY: the engine's own objects, by the caller's word.
        unsafe {
            match t.kind {
                TARGET_OPENGL => {
                    let gl =
                        t.gl.or_else(fill::system_gl)
                            .ok_or_else(|| Failure::argument("lfe_target.gl is null, or no OpenGL context is current"))?;
                    fill::opengl(
                        gl,
                        u32::try_from(t.texture).map_err(|_| Failure::argument("no OpenGL texture has this name"))?,
                        &picture,
                    )?;
                }
                #[cfg(target_os = "macos")]
                TARGET_METAL => fill::metal::fill(t.texture as usize as *mut c_void, &picture)?,
                #[cfg(windows)]
                TARGET_D3D11 => {
                    if t.context.is_null() {
                        return Err(Failure::argument("lfe_target.context is null: the immediate ID3D11DeviceContext"));
                    }
                    fill::d3d11::fill(t.context, t.texture as usize as *mut c_void, &picture)?;
                }
                other => {
                    return Err(Failure::new(Status::Unsupported, format!("no target of kind {other} here (lfe_machine_info)")));
                }
            }
            frame.write(f);
        }
        Ok(())
    })
}

/// # Safety
/// `alpha` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_alpha_at(view: u64, x: f32, y: f32, alpha: *mut u32) -> u32 {
    on(view, |v| {
        if alpha.is_null() {
            return Err(Failure::argument("alpha is null"));
        }
        let at = v.pictures().gallery.alpha_at(x, y);
        // SAFETY: as the caller says.
        unsafe { alpha.write_unaligned(u32::from(at)) };
        Ok(())
    })
}

// ---- What the page says. ----

/// # Safety
/// `event` is an lfe_event whose size is set; `capacity` bytes are writable at `buffer`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_poll(view: u64, event: *mut Event, buffer: *mut c_char, capacity: u32) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let size = unsafe { structure(event, "lfe_event")? }.size;
        v.poll(|e| {
            let length = e.text.len();
            let [x, y, width, height] = e.place;
            // (Without a buffer, an event without a text is taken all the same.)
            let fits = if buffer.is_null() { length == 0 } else { length < capacity as usize || (length == 0 && capacity == 0) };
            // SAFETY: an lfe_event; the text and its NUL within the capacity.
            unsafe {
                event.write(Event { size, kind: e.kind as u32, value: e.value, x, y, width, height, text_length: length as u32 });
                if fits && !buffer.is_null() && capacity > 0 {
                    std::ptr::copy_nonoverlapping(e.text.as_ptr(), buffer.cast::<u8>(), length);
                    buffer.add(length).write(0);
                }
            }
            let answer = if fits {
                Ok(())
            } else {
                Err(Failure::new(Status::BufferTooSmall, format!("the event's text takes {} bytes", length + 1)))
            };
            (answer, fits)
        })?
    })
}

const WAIT_LOADED: u32 = 1;
const WAIT_IDLE: u32 = 2;

#[unsafe(no_mangle)]
pub extern "C" fn lfe_view_wait(view: u64, what: u32, milliseconds: u32) -> u32 {
    on(view, |v| match what {
        WAIT_LOADED | WAIT_IDLE => v.wait(what == WAIT_IDLE, Duration::from_millis(u64::from(milliseconds))),
        other => Err(Failure::argument(format!("LFE_WAIT_LOADED or LFE_WAIT_IDLE, not {other}"))),
    })
}

// ---- Input. ----

#[unsafe(no_mangle)]
pub extern "C" fn lfe_view_pointer(view: u64, kind: u32, x: f32, y: f32, button: u32, modifiers: u32) -> u32 {
    on(view, |v| {
        let at = match kind {
            1 => PointerAt::Move,
            2 => PointerAt::Down,
            3 => PointerAt::Up,
            4 => PointerAt::Leave,
            other => return Err(Failure::argument(format!("LFE_POINTER_*, not {other}"))),
        };
        if button > 7 {
            return Err(Failure::argument(format!("LFE_BUTTON_*, not {button}")));
        }
        let (x, y) = place(x, y)?;
        v.send(Command::Pointer { at, x, y, button, mods: mods(modifiers)? })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lfe_view_wheel(view: u64, x: f32, y: f32, dx: f32, dy: f32, unit: u32, modifiers: u32) -> u32 {
    on(view, |v| {
        let (x, y) = place(x, y)?;
        if !(dx.is_finite() && dy.is_finite()) {
            return Err(Failure::argument("the wheel's turn is not a number"));
        }
        let pixels = switch(unit, "unit")?;
        let most = if pixels { 1e6 } else { 1e4 };
        v.send(Command::Wheel { x, y, dx: dx.clamp(-most, most), dy: dy.clamp(-most, most), pixels, mods: mods(modifiers)? })
    })
}

/// # Safety
/// `typed` is null or a text that ends with a NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_key(view: u64, action: u32, key: u32, modifiers: u32, typed: *const c_char) -> u32 {
    on(view, |v| {
        if action > keys::REPEAT as u32 {
            return Err(Failure::argument(format!("LFE_KEY_*, not {action}")));
        }
        if !crate::keys::known(key) {
            return Err(Failure::argument(format!("no key has the number {key} (lfe_key_from_name)")));
        }
        // SAFETY: as the caller says.
        let text = unsafe { name(typed, "text")? }.unwrap_or("").to_owned();
        let (action, key, mods) = (action as i32, key as i32, mods(modifiers)?);
        let place = crate::keys::shortcut(key, &text, mods);
        v.send(Command::Key { action, key, mods, text, place })
    })
}

/// # Safety
/// `length` bytes are readable at `typed`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_text(view: u64, typed: *const c_char, length: u32) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let typed = unsafe { text(typed, length, MAX_TYPED, "text")? };
        if typed.is_empty() { Ok(()) } else { v.send(Command::Text(typed.replace('\0', ""))) }
    })
}

/// # Safety
/// `length` bytes are readable at `composed`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_compose(view: u64, composed: *const c_char, length: u32, start: u32, end: u32) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let composed = unsafe { text(composed, length, MAX_TYPED, "text")? };
        let (start, end) = (start as usize, end as usize);
        if start > end || !composed.is_char_boundary(start) || !composed.is_char_boundary(end) {
            return Err(Failure::argument(format!(
                "the selection {start}..{end} is not of characters of the text, {length} bytes"
            )));
        }
        let units = |t: &str| t.encode_utf16().count() as u32;
        v.send(Command::Compose {
            text: composed.to_owned(),
            from: units(&composed[..start]),
            count: units(&composed[start..end]),
        })
    })
}

/// # Safety
/// `length` bytes are readable at `held`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_clipboard(view: u64, held: *const c_char, length: u32) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let held = unsafe { text(held, length, MAX_TEXT, "text")? };
        v.send(Command::Clipboard(held.to_owned()))
    })
}

/// # Safety
/// `key` is null or a text that ends with a NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_key_from_name(key: *const c_char) -> u32 {
    // SAFETY: as the caller says.
    catch_unwind(AssertUnwindSafe(|| unsafe { name(key, "name") }.ok().flatten().map_or(0, crate::keys::from_name))).unwrap_or(0)
}

/// # Safety
/// `length` bytes are readable at `json`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_post(view: u64, json: *const c_char, length: u32) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let json = unsafe { text(json, length, MAX_POST, "json")? };
        let json =
            json::compact(json).ok_or_else(|| Failure::argument("the message is not JSON, or is nested past 128 levels"))?;
        if !v.options.scripts {
            return Err(Failure::new(Status::Unsupported, "this view runs no scripts (LFE_VIEW_NO_SCRIPTS)"));
        }
        if v.options.grants & view::GRANT_NATIVE_LOGIC == 0 {
            library::bridge().map_err(|why| Failure::new(Status::Unsupported, format!("no page runs scripts here: {why}")))?;
        }
        v.post(json)
    })
}

// ---- A page or a script of the application's own, and what they share. ----

fn open(v: &Shared, own: Own) -> Answer {
    if own.kind != Kind::Html && !v.options.scripts {
        return Err(Failure::new(
            Status::Unsupported,
            "this view runs no scripts (LFE_VIEW_NO_SCRIPTS): a .fletx page and a .flet script are ones",
        ));
    }
    let description = own.ready();
    v.load(Source::Own(Arc::new(own)), description)
}

/// Whether this view shows pages of the web here.
fn shows_the_web(v: &Shared) -> Answer {
    if !v.options.scripts {
        // (The script that shuts the page host's own doors to the page would not run either.)
        return Err(Failure::new(
            Status::Unsupported,
            "this view runs no scripts (LFE_VIEW_NO_SCRIPTS): a page of the web needs them",
        ));
    }
    if v.options.grants & view::GRANT_NATIVE_LOGIC != 0 {
        return Err(Failure::argument(
            "LFE_GRANT_NATIVE_LOGIC is for the application's own pages: a view that has it opens no address",
        ));
    }
    web::there().map_err(|why| Failure::new(Status::Unsupported, why))
}

/// # Safety
/// `origin` is a text that ends with a NUL; `functions` and `values` are null or such texts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_allow(
    view: u64,
    origin: *const c_char,
    functions: *const c_char,
    values: *const c_char,
) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let (origin, functions, values) =
            unsafe { (given(origin, "origin")?, ended(functions, MAX_NAMES, "functions")?, ended(values, MAX_NAMES, "values")?) };
        shows_the_web(v)?;
        v.allow(origin, functions, values.unwrap_or_default())
    })
}

/// # Safety
/// `origin` is null or a text that ends with a NUL, `length` bytes are readable at `script`, `out` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_run(
    view: u64,
    origin: *const c_char,
    script: *const c_char,
    length: u32,
    out: *mut u32,
) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let (origin, script) = unsafe { (name(origin, "origin")?, text(script, length, MAX_POST, "script")?) };
        let number = v.run(origin, script, !out.is_null())?;
        if !out.is_null() {
            // SAFETY: as the caller says.
            unsafe { out.write_unaligned(number) };
        }
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lfe_view_go(view: u64, way: u32) -> u32 {
    on(view, |v| {
        v.go(match way {
            1 => Way::Back,
            2 => Way::Forward,
            3 => Way::Reload,
            4 => Way::Stop,
            other => return Err(Failure::argument(format!("LFE_GO_BACK, _FORWARD, _RELOAD or _STOP, not {other}"))),
        })
    })
}

/// # Safety
/// `path` is a text that ends with a NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_open(view: u64, path: *const c_char) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let path = unsafe { given(path, "path")? };
        if web::is_address(path) {
            shows_the_web(v)?;
            return v.load(Source::Web(path.to_owned()), None);
        }
        if !Path::new(path).is_absolute() {
            let said = format!("not an absolute path, nor an address (https://example.com): {path}");
            return Err(Failure::argument(said));
        }
        open(v, Own::find(Path::new(path))?)
    })
}

/// # Safety
/// `count` lfe_source are readable at `sources`, their texts as they say.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_open_sources(view: u64, sources: *const SourceText, count: u32) -> u32 {
    on(view, |v| {
        if sources.is_null() || !sources.is_aligned() || count == 0 || count > MAX_SOURCES {
            return Err(Failure::argument(format!("sources is null, or not 1 to {MAX_SOURCES} of them")));
        }
        // SAFETY: as the caller says.
        let sources = unsafe { std::slice::from_raw_parts(sources, count as usize) };
        // SAFETY: as the caller says.
        let files = sources
            .iter()
            .map(|s| unsafe { Ok((given(s.name, "a source's name")?, text(s.text, s.length, MAX_TEXT, "a source's text")?)) });
        open(v, Own::written(v.id, &files.collect::<Answer<Vec<_>>>()?)?)
    })
}

/// # Safety
/// `value` is a text that ends with a NUL, `length` bytes are readable at `json`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_set(view: u64, value: *const c_char, json: *const c_char, length: u32) -> u32 {
    // SAFETY: as the caller says.
    on(view, |v| unsafe { v.set(given(value, "name")?, text(json, length, MAX_POST, "json")?) })
}

/// # Safety
/// `value` is a text that ends with a NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_set_int(view: u64, value: *const c_char, number: i64) -> u32 {
    // SAFETY: as the caller says.
    on(view, |v| unsafe { v.set(given(value, "name")?, &number.to_string()) })
}

/// # Safety
/// As `lfe_view_set_int`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_set_number(view: u64, value: *const c_char, number: f64) -> u32 {
    on(view, |v| {
        if !number.is_finite() {
            return Err(Failure::argument("the value is not a number, or is infinite: JSON has none"));
        }
        // SAFETY: as the caller says.
        unsafe { v.set(given(value, "name")?, &format!("{number:?}")) }
    })
}

/// # Safety
/// As `lfe_view_set_int`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_set_bool(view: u64, value: *const c_char, truth: u32) -> u32 {
    // SAFETY: as the caller says.
    on(view, |v| unsafe { v.set(given(value, "name")?, if truth != 0 { "true" } else { "false" }) })
}

/// # Safety
/// As `lfe_view_set`; `length` bytes are readable at `held`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_set_text(view: u64, value: *const c_char, held: *const c_char, length: u32) -> u32 {
    // SAFETY: as the caller says.
    on(view, |v| unsafe { v.set(given(value, "name")?, &json::quote(text(held, length, MAX_POST, "text")?)) })
}

/// Writes a text and its NUL in the caller's buffer, and its length.
///
/// # Safety
/// `capacity` bytes are writable at `buffer`, and a u32 at `length`, unless they are null.
unsafe fn give(value: &str, buffer: *mut c_char, capacity: u32, length: *mut u32) -> Answer {
    // SAFETY: as the caller says; the text and its NUL are within the capacity.
    unsafe {
        if !length.is_null() {
            length.write_unaligned(value.len() as u32);
        }
        if buffer.is_null() || value.len() >= capacity as usize {
            return Err(Failure::new(Status::BufferTooSmall, format!("the text takes {} bytes", value.len() + 1)));
        }
        std::ptr::copy_nonoverlapping(value.as_ptr(), buffer.cast::<u8>(), value.len());
        buffer.add(value.len()).write(0);
    }
    Ok(())
}

/// # Safety
/// `value` is a text that ends with a NUL; the rest as `give`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_get(
    view: u64,
    value: *const c_char,
    buffer: *mut c_char,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    // SAFETY: as the caller says.
    on(view, |v| unsafe { v.get(given(value, "name")?, |json| give(json, buffer, capacity, length)) })
}

/// # Safety
/// `value` is a text that ends with a NUL, `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_get_int(view: u64, value: *const c_char, out: *mut i64) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let value = unsafe { given(value, "name")? };
        let number = v.get(value, |json| match json {
            "true" => Ok(1),
            "false" => Ok(0),
            _ => json.parse::<i64>().map_err(|_| Failure::argument(format!("{value} is no Int: {:.60}", json))),
        })?;
        // SAFETY: as the caller says.
        if out.is_null() { Err(Failure::argument("out is null")) } else { Ok(unsafe { out.write_unaligned(number) }) }
    })
}

/// # Safety
/// As `lfe_view_get_int`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_get_number(view: u64, value: *const c_char, out: *mut f64) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let value = unsafe { given(value, "name")? };
        let number = v.get(value, |json| {
            json.parse::<f64>().map_err(|_| Failure::argument(format!("{value} is no number: {:.60}", json)))
        })?;
        // SAFETY: as the caller says.
        if out.is_null() { Err(Failure::argument("out is null")) } else { Ok(unsafe { out.write_unaligned(number) }) }
    })
}

/// # Safety
/// As `lfe_view_get`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_get_text(
    view: u64,
    value: *const c_char,
    buffer: *mut c_char,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let value = unsafe { given(value, "name")? };
        v.get(value, |json| {
            let held = json::string(json).ok_or_else(|| Failure::argument(format!("{value} is no text: {:.60}", json)))?;
            // SAFETY: as the caller says.
            unsafe { give(&held, buffer, capacity, length) }
        })
    })
}

/// # Safety
/// `function` is a text that ends with a NUL, `length` bytes are readable at `arguments`, `out` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_call(
    view: u64,
    function: *const c_char,
    arguments: *const c_char,
    length: u32,
    out: *mut u32,
) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let (function, arguments) = unsafe { (given(function, "function")?, text(arguments, length, MAX_POST, "arguments")?) };
        let number = v.call(function, if arguments.is_empty() { "[]" } else { arguments }, !out.is_null())?;
        if !out.is_null() {
            // SAFETY: as the caller says.
            unsafe { out.write_unaligned(number) };
        }
        Ok(())
    })
}

/// # Safety
/// As `give`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_result(
    view: u64,
    number: u32,
    milliseconds: u32,
    buffer: *mut c_char,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    // SAFETY: as the caller says.
    on(view, |v| {
        v.result(number, Duration::from_millis(u64::from(milliseconds)), |json| unsafe { give(json, buffer, capacity, length) })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lfe_view_abandon(view: u64, number: u32) -> u32 {
    on(view, |v| {
        v.abandon_result(number);
        Ok(())
    })
}

/// # Safety
/// `function` is a text that ends with a NUL; `f` and its context stay good until it is taken back or the view destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_define(view: u64, function: *const c_char, f: Option<AppFn>, context: *mut c_void) -> u32 {
    // SAFETY: as the caller says.
    on(view, |v| v.define(unsafe { given(function, "function")? }, f.map(|f| (f, context as usize))))
}

/// # Safety
/// `at` is the reply a function of the application's was given, which has not returned.
unsafe fn reply<'a>(at: *mut c_void) -> Answer<&'a mut Reply<'a>> {
    // SAFETY: as the caller says.
    if at.is_null() { Err(Failure::argument("reply is null")) } else { Ok(unsafe { &mut *at.cast::<Reply>() }) }
}

/// # Safety
/// As `reply`; `length` bytes are readable at `json`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_reply_json(to: *mut c_void, json: *const c_char, length: u32) -> u32 {
    // SAFETY: as the caller says.
    call(|| unsafe { reply(to)?.give(Ok(text(json, length, MAX_POST, "json")?)) })
}

/// # Safety
/// As `reply`; `why` is a text that ends with a NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_reply_error(to: *mut c_void, why: *const c_char) -> u32 {
    // SAFETY: as the caller says.
    call(|| unsafe { reply(to)?.give(Err(name(why, "why")?.unwrap_or("the application failed"))) })
}

/// # Safety
/// As `reply`; `ask` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_reply_later(to: *mut c_void, ask: *mut u32) -> u32 {
    call(|| {
        if ask.is_null() {
            return Err(Failure::argument("ask is null"));
        }
        // SAFETY: as the caller says.
        unsafe { ask.write_unaligned(reply(to)?.later()?) };
        Ok(())
    })
}

/// # Safety
/// `length` bytes are readable at `json`; `error` is null or a text that ends with a NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_answer(view: u64, ask: u32, json: *const c_char, length: u32, error: *const c_char) -> u32 {
    on(view, |v| {
        // SAFETY: as the caller says.
        let (json, error) = unsafe { (text(json, length, MAX_POST, "json")?, name(error, "error")?) };
        v.answer(ask, error.map_or(Ok(if json.is_empty() { "null" } else { json }), Err))
    })
}

/// # Safety
/// Two texts that end with a NUL; `value` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_style(view: u64, style: *const c_char, value: *const c_char) -> u32 {
    // SAFETY: as the caller says.
    on(view, |v| unsafe { v.style(given(style, "name")?, name(value, "value")?.unwrap_or("")) })
}

/// # Safety
/// As `give`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfe_view_describe(view: u64, buffer: *mut c_char, capacity: u32, length: *mut u32) -> u32 {
    // SAFETY: as the caller says.
    on(view, |v| v.describe(|json| unsafe { give(json, buffer, capacity, length) }))
}

const _: () = {
    assert!(size_of::<Rect>() == 16 && size_of::<Event>() == 32);
    #[cfg(target_pointer_width = "64")]
    assert!(
        size_of::<LibraryOptions>() == 64
            && size_of::<SourceText>() == 24
            && size_of::<Machine>() == 40
            && size_of::<ViewOptions>() == 88
            && size_of::<Frame>() == 208
            && size_of::<Target>() == 64
            && std::mem::offset_of!(Frame, pixels) == 184
            && std::mem::offset_of!(ViewOptions, wake) == 40
            && std::mem::offset_of!(Target, gl) == 32
    );
};
