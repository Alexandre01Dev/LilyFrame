//! Windows: the frames a windowless browser's FrogLight draws (`--frames-out <name>`, FrogLight's frames_out.rs), read
//! from the shared section this library makes for it.
//!
//! The section: `magic` "UBF1" at 0, `capacity` (bytes of a slot) at 4, `published` at 8, `slot` (the last frame
//! written whole) at 12; each slot's `width`, `height`, `frame` and `kind` at 16 and 32; this library's flags at 48
//! (bit 0: it takes frames in a texture); the slots' pixels from 64, BGRA premultiplied, the top row first. FrogLight
//! sets the event `<name>-frame` after each frame.
//!
//! A slot's kind: 0, its pixels with the page's alpha; 1, its pixels, opaque; 2, no pixels: the frame is in the
//! Direct3D 11 texture FrogLight's engine shares as `<name>-gpu-<width>x<height>` (a keyed mutex: FrogLight gives it
//! with key 1, this library gives it back with key 0), which only comes when this library said it takes them.
//!
//! The input the app gives the page (input.rs: OBS's "Interact" window) goes the other way, through the section
//! `<name>-input`: `magic` "UBI1" at 0, `written` (how many records were written) at 4; record `n` at
//! 64 + (n % INPUT_RECORDS) * INPUT_RECORD, its length (u32) then that many bytes of JSON, one of lilyframe-host's
//! `view_link::Input`. FrogLight reads what came since it last looked, at each turn of its loop (this library posts its
//! window a message to wake it); more than INPUT_RECORDS behind, it loses the oldest.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

pub const MAGIC: u32 = u32::from_le_bytes(*b"UBF1");
const HEADER: usize = 64;
const SLOT_HEADER: [usize; 2] = [16, 32];
/// This library's flags, read by FrogLight when it starts.
const HOST: usize = 48;
const HOST_TAKES_TEXTURES: u32 = 1;
/// A slot's kinds (see above).
pub const KIND_OPAQUE_PIXELS: u32 = 1;
pub const KIND_TEXTURE: u32 = 2;

/// The texture FrogLight shares a frame of `width` x `height` in, for the section `name` (FrogLight's frames_out.rs).
pub fn texture_name(name: &str, width: u32, height: u32) -> String {
    format!("{name}-gpu-{width}x{height}")
}
/// A slot holds a 3840 x 2160 frame (the pages are mapped as they are written).
pub const CAPACITY: usize = 3840 * 2160 * 4;
/// The longest side of a frame: Direct3D 11's largest texture.
const LONGEST: u32 = 16_384;

/// How many bytes a frame of these sides takes. The page's process writes them: `None` for sides no frame has, whose product
/// could come round to a length that fits while the app is told the sides.
fn frame_len(width: u32, height: u32) -> Option<usize> {
    let side = 1..=LONGEST;
    (side.contains(&width) && side.contains(&height)).then(|| width as usize * height as usize * 4)
}
pub const INPUT_MAGIC: u32 = u32::from_le_bytes(*b"UBI1");
/// The input records the section holds, and the bytes of each (its length's 4, then its JSON).
pub const INPUT_RECORDS: usize = 256;
pub const INPUT_RECORD: usize = 128;

const PAGE_READWRITE: u32 = 4;
const FILE_MAP_ALL_ACCESS: u32 = 0x000F_001F;
const WAIT_OBJECT_0: u32 = 0;

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileMappingW(file: isize, attrs: *const c_void, protect: u32, high: u32, low: u32, name: *const u16) -> isize;
    fn MapViewOfFile(mapping: isize, access: u32, high: u32, low: u32, bytes: usize) -> *mut c_void;
    fn UnmapViewOfFile(at: *const c_void) -> i32;
    fn CreateEventW(attrs: *const c_void, manual: i32, initial: i32, name: *const u16) -> isize;
    fn WaitForSingleObject(h: isize, ms: u32) -> u32;
    fn CloseHandle(h: isize) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// One frame, copied out of the section.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Its slot's kind: pixels (0, 1) or a texture (2).
    pub kind: u32,
    /// The count FrogLight wrote it as.
    pub number: u32,
    /// Its pixels; none for a frame in a texture.
    pub pixels: Vec<u8>,
    /// The texture it is in (kind 2).
    pub texture: Option<String>,
}

impl Frame {
    /// Whether its alpha is not the page's.
    pub fn opaque(&self) -> bool {
        self.kind == KIND_OPAQUE_PIXELS
    }
}

pub struct Section {
    pub name: String,
    mapping: isize,
    event: isize,
    view: *mut u8,
    /// The input section (`<name>-input`) and its view.
    input_mapping: isize,
    input: *mut u8,
}

// The view is shared memory read through atomics and copies; the handles are the process's.
unsafe impl Send for Section {}
unsafe impl Sync for Section {}

impl Section {
    /// A section and its event, named after this process and `id`; `textures`: the app takes its frames as a shared
    /// texture, so FrogLight may hand them in one of its own.
    pub fn new(id: i32, textures: bool) -> Result<Section, String> {
        let name = format!("Local\\unbound-cef-{}-{id}", std::process::id());
        let bytes = HEADER + 2 * CAPACITY;
        unsafe {
            let mapping = CreateFileMappingW(-1, std::ptr::null(), PAGE_READWRITE, (bytes >> 32) as u32, bytes as u32, wide(&name).as_ptr());
            if mapping == 0 {
                return Err(format!("the shared section {name} was not made"));
            }
            let view = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, 0) as *mut u8;
            if view.is_null() {
                CloseHandle(mapping);
                return Err(format!("the shared section {name} was not mapped"));
            }
            let event = CreateEventW(std::ptr::null(), 0, 0, wide(&format!("{name}-frame")).as_ptr());
            if event == 0 {
                UnmapViewOfFile(view as *const c_void);
                CloseHandle(mapping);
                return Err(format!("the event {name}-frame was not made"));
            }
            let input_name = format!("{name}-input");
            let input_bytes = HEADER + INPUT_RECORDS * INPUT_RECORD;
            let input_mapping = CreateFileMappingW(-1, std::ptr::null(), PAGE_READWRITE, 0, input_bytes as u32, wide(&input_name).as_ptr());
            let input = if input_mapping == 0 { std::ptr::null_mut() } else { MapViewOfFile(input_mapping, FILE_MAP_ALL_ACCESS, 0, 0, 0) as *mut u8 };
            if input.is_null() {
                if input_mapping != 0 {
                    CloseHandle(input_mapping);
                }
                CloseHandle(event);
                UnmapViewOfFile(view as *const c_void);
                CloseHandle(mapping);
                return Err(format!("the shared section {input_name} was not made"));
            }
            let me = Section { name, mapping, event, view, input_mapping, input };
            me.input_word(0).store(INPUT_MAGIC, Ordering::Release);
            me.word(4).store(CAPACITY as u32, Ordering::Relaxed);
            me.word(HOST).store(if textures { HOST_TAKES_TEXTURES } else { 0 }, Ordering::Relaxed);
            me.word(0).store(MAGIC, Ordering::Release);
            Ok(me)
        }
    }

    fn word(&self, offset: usize) -> &AtomicU32 {
        unsafe { &*(self.view.add(offset) as *const AtomicU32) }
    }

    fn input_word(&self, offset: usize) -> &AtomicU32 {
        unsafe { &*(self.input.add(offset) as *const AtomicU32) }
    }

    /// One input for the page (JSON of at most INPUT_RECORD - 4 bytes; a longer one is dropped): written, then
    /// counted, so that FrogLight reads it whole. Called from one thread at a time (the app's UI thread).
    pub fn send_input(&self, json: &str) -> bool {
        let bytes = json.as_bytes();
        if bytes.len() > INPUT_RECORD - 4 {
            return false;
        }
        let written = self.input_word(4).load(Ordering::Relaxed);
        let at = HEADER + (written as usize % INPUT_RECORDS) * INPUT_RECORD;
        unsafe {
            (self.input.add(at) as *mut u32).write_volatile(bytes.len() as u32);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.input.add(at + 4), bytes.len());
        }
        self.input_word(4).store(written.wrapping_add(1), Ordering::Release);
        true
    }

    /// Waits up to `ms` for FrogLight's next frame: whether one came.
    pub fn wait(&self, ms: u32) -> bool {
        unsafe { WaitForSingleObject(self.event, ms) == WAIT_OBJECT_0 }
    }

    /// How many frames FrogLight wrote.
    pub fn published(&self) -> u32 {
        self.word(8).load(Ordering::Acquire)
    }

    /// The last frame written whole, copied (`into` reused), or None if none is yet or it changed under every read.
    pub fn latest(&self, mut into: Vec<u8>) -> Option<Frame> {
        for _ in 0..4 {
            if self.published() == 0 {
                return None;
            }
            let slot = (self.word(12).load(Ordering::Acquire) as usize).min(1);
            let at = SLOT_HEADER[slot];
            let number = self.word(at + 8).load(Ordering::Acquire);
            let (width, height) = (self.word(at).load(Ordering::Relaxed), self.word(at + 4).load(Ordering::Relaxed));
            let kind = self.word(at + 12).load(Ordering::Relaxed);
            let len = frame_len(width, height)?;
            if kind == KIND_TEXTURE {
                into.clear();
                let texture = Some(texture_name(&self.name, width, height));
                return Some(Frame { width, height, kind, number, pixels: into, texture });
            }
            if len > CAPACITY {
                return None;
            }
            into.resize(len, 0);
            unsafe { std::ptr::copy_nonoverlapping(self.view.add(HEADER + slot * CAPACITY), into.as_mut_ptr(), len) };
            // Written again meanwhile (FrogLight two frames ahead): read again.
            if self.word(at + 8).load(Ordering::Acquire) == number {
                return Some(Frame { width, height, kind, number, pixels: into, texture: None });
            }
        }
        None
    }
}

impl Drop for Section {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.view as *const c_void);
            CloseHandle(self.mapping);
            CloseHandle(self.event);
            UnmapViewOfFile(self.input as *const c_void);
            CloseHandle(self.input_mapping);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_s_sides_are_checked_before_they_are_multiplied() {
        assert_eq!(frame_len(1920, 1080), Some(1920 * 1080 * 4));
        assert_eq!(frame_len(LONGEST, LONGEST), Some(1 << 30));
        // The product of the first two comes round to 5,171,456 bytes, which fits.
        for (width, height) in [(1_110_164_256, 4_154_057_378), (u32::MAX, u32::MAX), (LONGEST + 1, 1), (0, 1080), (1920, 0)] {
            assert_eq!(frame_len(width, height), None, "{width} x {height}");
        }
    }

    /// A frame written as FrogLight's frames_out.rs writes one (slot 1, its header, then `slot` and `published`) is
    /// read back whole.
    #[test]
    fn a_frame_is_read_from_its_slot() {
        let s = Section::new(-7, false).unwrap();
        assert_eq!(s.word(48).load(Ordering::Relaxed), 0);
        assert!(s.latest(Vec::new()).is_none());
        assert!(!s.wait(0));
        let pixels: Vec<u8> = (0..2 * 3 * 4).map(|i| i as u8).collect();
        unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), s.view.add(HEADER + CAPACITY), pixels.len()) };
        s.word(32).store(2, Ordering::Relaxed);
        s.word(36).store(3, Ordering::Relaxed);
        s.word(44).store(0, Ordering::Relaxed);
        s.word(40).store(1, Ordering::Release);
        s.word(12).store(1, Ordering::Release);
        s.word(8).store(1, Ordering::Release);
        let f = s.latest(Vec::new()).unwrap();
        assert_eq!((f.width, f.height, f.opaque(), f.number), (2, 3, false, 1));
        assert_eq!(f.pixels, pixels);
        assert!(f.texture.is_none());
        assert!(s.name.starts_with("Local\\unbound-cef-"));
    }

    /// A frame FrogLight left in its texture (kind 2): no pixels, the texture's name, which FrogLight's frames_out.rs
    /// gives it; and the section says FrogLight may do so only when the app takes textures.
    #[test]
    fn a_frame_in_a_texture_names_it() {
        let s = Section::new(-8, true).unwrap();
        assert_eq!(s.word(48).load(Ordering::Relaxed), HOST_TAKES_TEXTURES);
        s.word(16).store(800, Ordering::Relaxed);
        s.word(20).store(600, Ordering::Relaxed);
        s.word(28).store(KIND_TEXTURE, Ordering::Relaxed);
        s.word(24).store(1, Ordering::Release);
        s.word(12).store(0, Ordering::Release);
        s.word(8).store(1, Ordering::Release);
        let f = s.latest(vec![1, 2, 3]).unwrap();
        assert_eq!((f.width, f.height, f.kind, f.opaque()), (800, 600, KIND_TEXTURE, false));
        assert!(f.pixels.is_empty());
        assert_eq!(f.texture.unwrap(), format!("{}-gpu-800x600", s.name));
    }

    /// Inputs are written where FrogLight's frames_out.rs reads them: their records in turn, then their count; the
    /// ring wraps; a record too long for its place is refused.
    #[test]
    fn inputs_are_counted_after_their_records() {
        let s = Section::new(-9, false).unwrap();
        assert_eq!(s.input_word(0).load(Ordering::Acquire), INPUT_MAGIC);
        let record = |n: usize| unsafe {
            let at = s.input.add(HEADER + (n % INPUT_RECORDS) * INPUT_RECORD);
            let len = (at as *const u32).read_volatile() as usize;
            String::from_utf8(std::slice::from_raw_parts(at.add(4), len).to_vec()).unwrap()
        };
        for n in 0..INPUT_RECORDS + 3 {
            assert!(s.send_input(&format!("{{\"e\":\"move\",\"x\":{n},\"y\":0}}")));
        }
        assert_eq!(s.input_word(4).load(Ordering::Acquire) as usize, INPUT_RECORDS + 3);
        assert_eq!(record(INPUT_RECORDS + 2), format!("{{\"e\":\"move\",\"x\":{},\"y\":0}}", INPUT_RECORDS + 2));
        assert_eq!(record(3), "{\"e\":\"move\",\"x\":3,\"y\":0}");
        assert!(!s.send_input(&"x".repeat(INPUT_RECORD)));
        assert_eq!(s.input_word(4).load(Ordering::Acquire) as usize, INPUT_RECORDS + 3);
    }
}
