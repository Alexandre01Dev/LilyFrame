//! What the web page calls, and what is asked of it. Texts are UTF-8, a place and a length in the module's memory.

use std::cell::RefCell;

use lilyframe_host::record::{Record, from_json_list};

use crate::page::Page;
use crate::pieces::Piece;
use crate::world::Outside;

#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn log(text: *const u8, length: usize);
    /// The scripts' side called: the length of its answer, then copied by `take`.
    fn call(name: *const u8, name_length: usize, arg: *const u8, arg_length: usize) -> usize;
    fn take(into: *mut u8);
    /// Whether the DOM changed outside.
    safe fn changed() -> i32;
    /// The changes since the last time, in JSON: their length, then copied by `take`.
    safe fn changes() -> usize;
}

thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
    static TEXT: RefCell<String> = const { RefCell::new(String::new()) };
    static SHOWN: RefCell<Vec<Shown>> = const { RefCell::new(Vec::new()) };
}

/// A picture of the page's (`pieces::Piece`): twenty numbers of four bytes.
#[repr(C)]
struct Shown {
    id: u32,
    width: u32,
    height: u32,
    pixels: *const u32,
    /// The rectangles painted this time: x, y, width, height.
    changed: *const [u32; 4],
    count: usize,
    map: [f32; 9],
    shows: [f32; 4],
    alpha: f32,
}

struct Browser;

fn taken(length: usize) -> String {
    let mut bytes = vec![0u8; length];
    // SAFETY: room for all of the answer.
    unsafe { take(bytes.as_mut_ptr()) };
    String::from_utf8_lossy(&bytes).into_owned()
}

impl Outside for Browser {
    fn call(&mut self, name: &str, arg: &str) -> String {
        // SAFETY: two texts, read before the call returns.
        let length = unsafe { call(name.as_ptr(), name.len(), arg.as_ptr(), arg.len()) };
        if length == 0 { String::new() } else { taken(length) }
    }

    fn changed(&self) -> bool {
        changed() != 0
    }

    fn changes(&mut self) -> Vec<Record> {
        match changes() {
            0 => Vec::new(),
            length => from_json_list(&taken(length)).unwrap_or_default(),
        }
    }
}

pub fn say(text: &str) {
    // SAFETY: a text, read before the call returns.
    unsafe { log(text.as_ptr(), text.len()) };
}

/// # Safety
/// `length` bytes from `at`, given by `lf_room` and written since.
unsafe fn given(at: *mut u8, length: usize) -> Vec<u8> {
    // SAFETY: as this function's.
    unsafe { Vec::from_raw_parts(at, length, length) }
}

/// # Safety
/// As `given`.
unsafe fn given_text(at: *mut u8, length: usize) -> String {
    // SAFETY: as this function's.
    String::from_utf8(unsafe { given(at, length) }).unwrap_or_default()
}

fn on_page<R>(f: impl FnOnce(&mut Page) -> R) -> Option<R> {
    PAGE.with(|p| p.borrow_mut().as_mut().map(f))
}

/// Room for `length` bytes, which the next call that takes it gives back.
#[unsafe(no_mangle)]
pub extern "C" fn lf_room(length: usize) -> *mut u8 {
    let mut room = Vec::<u8>::with_capacity(length);
    let at = room.as_mut_ptr();
    std::mem::forget(room);
    at
}

/// A file of the site, before the page that asks for it is opened.
///
/// # Safety
/// Two rooms of `lf_room`'s.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_put(path: *mut u8, path_length: usize, bytes: *mut u8, length: usize) {
    // SAFETY: as this function's.
    let (path, bytes) = unsafe { (given_text(path, path_length), given(bytes, length)) };
    std::fs::put(&path, bytes);
}

/// A font of the machine's, before any page is opened: what a text is drawn in when its page has none for it (a page of the
/// web's has its system's; there is none here). A `.woff2` is unpacked. 1 when it is one.
///
/// # Safety
/// A room of `lf_room`'s.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_font(bytes: *mut u8, length: usize) -> u32 {
    // SAFETY: as this function's.
    let bytes = unsafe { given(bytes, length) };
    use lilyframe_compiler::{woff, woff2};
    let font = if woff2::is_woff2(&bytes) {
        woff2::to_sfnt(&bytes).ok()
    } else if woff::is_woff(&bytes) {
        woff::to_sfnt(&bytes).ok()
    } else {
        Some(bytes)
    };
    let Some(font) = font else { return 0 };
    std::fs::put(&format!("/usr/share/fonts/{:x}.ttf", woff::fnv1a(&font)), font);
    1
}

/// Opens a page of the site `/site`: 1 when it is there, 0 with why in `lf_text`.
///
/// # Safety
/// A room of `lf_room`'s.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_open(page: *mut u8, length: usize, width: u32, height: u32, scale: f32, clear: u32, scripts: u32) -> u32 {
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| std::panic::set_hook(Box::new(|why| say(&why.to_string()))));
    // SAFETY: as this function's.
    let page = unsafe { given_text(page, length) };
    match Page::open("/site", &page, (width, height), scale, clear, (scripts != 0).then_some(Browser)) {
        Ok(page) => {
            PAGE.with(|p| *p.borrow_mut() = Some(page));
            1
        }
        Err(why) => {
            TEXT.with(|t| *t.borrow_mut() = why);
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn lf_resize(width: u32, height: u32, scale: f32) {
    on_page(|p| p.resize((width, height), scale));
}

/// Lays the page out: 0 when it is, 1 with why in `lf_text`.
#[unsafe(no_mangle)]
pub extern "C" fn lf_lay_out() -> u32 {
    match on_page(Page::lay_out) {
        Some(Err(why)) => {
            TEXT.with(|t| *t.borrow_mut() = why);
            1
        }
        _ => 0,
    }
}

/// Paints what changed: how many pictures the page is in, from the bottom, which `lf_pictures` has until the next call.
#[unsafe(no_mangle)]
pub extern "C" fn lf_draw() -> usize {
    let shown = |p: &Piece| Shown {
        id: p.id,
        width: p.size.0,
        height: p.size.1,
        pixels: p.pixels().as_ptr(),
        changed: p.changed.as_ptr(),
        count: p.changed.len(),
        map: p.map,
        shows: p.shows,
        alpha: p.alpha,
    };
    let all: Vec<Shown> = on_page(|p| p.draw().iter().map(shown).collect()).unwrap_or_default();
    SHOWN.with(|s| *s.borrow_mut() = all);
    SHOWN.with(|s| s.borrow().len())
}

#[unsafe(no_mangle)]
pub extern "C" fn lf_pictures() -> *const u8 {
    SHOWN.with(|s| s.borrow().as_ptr().cast())
}

/// Whether the page is painted in one picture, as it is seen, its tilted parts too (to compare).
#[unsafe(no_mangle)]
pub extern "C" fn lf_whole(whole: u32) {
    on_page(|p| p.whole = whole != 0);
}

/// In how many milliseconds the page wants its next frame; -1 when it waits for nothing.
#[unsafe(no_mangle)]
pub extern "C" fn lf_wait() -> f64 {
    on_page(|p| p.wait()).flatten().unwrap_or(-1.0)
}

#[unsafe(no_mangle)]
pub extern "C" fn lf_pointer(kind: u32, x: f32, y: f32, button: u32, notches: f32, mods: i32) {
    on_page(|p| p.pointer(kind, (x, y), button, notches, mods));
}

/// A key (GLFW's number and action), the character it types or 0: 1 when the page took it.
#[unsafe(no_mangle)]
pub extern "C" fn lf_key(key: i32, action: i32, mods: i32, typed: u32) -> u32 {
    on_page(|p| p.key(key, action, mods, char::from_u32(typed).filter(|&c| c != '\0'))).unwrap_or(false).into()
}

/// The nodes of a piece of HTML read in an element of that name, in `lf_text` (`parts`).
///
/// # Safety
/// Two rooms of `lf_room`'s.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_read(html: *mut u8, length: usize, within: *mut u8, within_length: usize) {
    // SAFETY: as this function's.
    let (html, within) = unsafe { (given_text(html, length), given_text(within, within_length)) };
    TEXT.with(|t| *t.borrow_mut() = crate::parts::read(&html, &within));
}

/// The last text said: its place, its length in `lf_text_length`.
#[unsafe(no_mangle)]
pub extern "C" fn lf_text() -> *const u8 {
    TEXT.with(|t| t.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn lf_text_length() -> usize {
    TEXT.with(|t| t.borrow().len())
}
