//! Windows: the frames a windowless browser's FrogLight draws (`--frames-out <name>`, FrogLight's frames_out.rs), read
//! from the shared section this library makes for it.
//!
//! The section: `magic` "UBF1" at 0, `capacity` (bytes of a slot) at 4, `published` at 8, `slot` (the last frame
//! written whole) at 12; each slot's `width`, `height`, `frame` and `opaque` at 16 and 32; the slots' pixels from 64,
//! BGRA premultiplied, the top row first. FrogLight sets the event `<name>-frame` after each frame.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

pub const MAGIC: u32 = u32::from_le_bytes(*b"UBF1");
const HEADER: usize = 64;
const SLOT_HEADER: [usize; 2] = [16, 32];
/// A slot holds a 3840 x 2160 frame (the pages are mapped as they are written).
pub const CAPACITY: usize = 3840 * 2160 * 4;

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
    pub opaque: bool,
    /// The count FrogLight wrote it as.
    pub number: u32,
    pub pixels: Vec<u8>,
}

pub struct Section {
    pub name: String,
    mapping: isize,
    event: isize,
    view: *mut u8,
}

// The view is shared memory read through atomics and copies; the handles are the process's.
unsafe impl Send for Section {}
unsafe impl Sync for Section {}

impl Section {
    /// A section and its event, named after this process and `id`.
    pub fn new(id: i32) -> Result<Section, String> {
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
            let me = Section { name, mapping, event, view };
            me.word(4).store(CAPACITY as u32, Ordering::Relaxed);
            me.word(0).store(MAGIC, Ordering::Release);
            Ok(me)
        }
    }

    fn word(&self, offset: usize) -> &AtomicU32 {
        unsafe { &*(self.view.add(offset) as *const AtomicU32) }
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
            let opaque = self.word(at + 12).load(Ordering::Relaxed) != 0;
            let len = width as usize * height as usize * 4;
            if len == 0 || len > CAPACITY {
                return None;
            }
            into.resize(len, 0);
            unsafe { std::ptr::copy_nonoverlapping(self.view.add(HEADER + slot * CAPACITY), into.as_mut_ptr(), len) };
            // Written again meanwhile (FrogLight two frames ahead): read again.
            if self.word(at + 8).load(Ordering::Acquire) == number {
                return Some(Frame { width, height, opaque, number, pixels: into });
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame written as FrogLight's frames_out.rs writes one (slot 1, its header, then `slot` and `published`) is
    /// read back whole.
    #[test]
    fn a_frame_is_read_from_its_slot() {
        let s = Section::new(-7).unwrap();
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
        assert_eq!((f.width, f.height, f.opaque, f.number), (2, 3, false, 1));
        assert_eq!(f.pixels, pixels);
        assert!(s.name.starts_with("Local\\unbound-cef-"));
    }
}
