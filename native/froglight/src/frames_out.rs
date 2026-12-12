//! Windows: `--frames-out <name>`, the frames of a hidden window handed to another process (unbound-cef's windowless
//! browsers: OBS's browser source). The host makes a shared memory section named `<name>` and an event named
//! `<name>-frame`; each frame drawn is read back from the engine, written into the section, and the event set.
//!
//! The section (little endian), as unbound-cef's frames.rs reads it:
//! - 0 `magic` "UBF1", 4 `capacity` (bytes of one slot), 8 `published` (frames written, counted), 12 `slot` (0 or 1,
//!   the last frame written whole);
//! - 16 and 32: each slot's header, `width`, `height`, `frame` (the count it was written as), `kind` (0: its pixels,
//!   with the page's alpha; 1: its pixels, opaque; 2: no pixels, the frame is in the shared texture
//!   `<name>-gpu-<width>x<height>`);
//! - 48 `host` (the host's flags, set before FrogLight starts): bit 0, it takes frames of kind 2;
//! - 64: slot 0's pixels, then slot 1's at 64 + capacity: BGRA, premultiplied, the top row first, `width * 4` a row.
//!
//! The next frame goes into the other slot, so the host reads one while the next is written; it checks the slot's
//! `frame` again after its copy, and reads again when it changed.
//!
//! A frame goes, first choice, through the GPU: the engine's `engine_share_framebuffer` copies it into a texture the
//! host opens by its name (Direct3D 11: an NT handle with a keyed mutex, 0 for FrogLight to write, 1 for the host to
//! read), when the host takes them and the engine's backend can. Nothing comes back to the CPU, and a frame the host
//! has not taken yet is not waited for: the next one is skipped. Else its pixels come from the engine's
//! `engine_read_framebuffer` (RGBA with the page's alpha, the bottom row first, as glReadPixels), or, from an engine
//! without it, from `engine_debug_capture_framebuffer` through a file (24 bits: opaque, and slower).

use crate::engine::{c, Engine};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

pub const MAGIC: u32 = u32::from_le_bytes(*b"UBF1");
pub const HEADER: usize = 64;
const SLOT_HEADER: [usize; 2] = [16, 32];
/// The host's flags.
const HOST: usize = 48;
/// The host takes frames of kind 2 (in the shared texture).
pub const HOST_TAKES_TEXTURES: u32 = 1;
/// A slot's kinds.
pub const KIND_PIXELS: u32 = 0;
pub const KIND_OPAQUE_PIXELS: u32 = 1;
pub const KIND_TEXTURE: u32 = 2;
/// The host's input section (`<name>-input`, unbound-cef's frames.rs): "UBI1", how many records were written at 4,
/// the records from HEADER, each its length (u32) then that many bytes of JSON.
const INPUT_MAGIC: u32 = u32::from_le_bytes(*b"UBI1");
const INPUT_RECORDS: usize = 256;
const INPUT_RECORD: usize = 128;

/// The shared texture a frame of `width` x `height` goes through, for the section `name`.
pub fn texture_name(name: &str, width: i32, height: i32) -> String {
    format!("{name}-gpu-{width}x{height}")
}

#[allow(non_snake_case)]
mod win {
    use std::ffi::c_void;
    pub const FILE_MAP_ALL_ACCESS: u32 = 0x000F_001F;
    pub const EVENT_MODIFY_STATE: u32 = 0x0002;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn OpenFileMappingW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
        pub fn MapViewOfFile(mapping: *mut c_void, access: u32, high: u32, low: u32, bytes: usize) -> *mut c_void;
        pub fn UnmapViewOfFile(at: *const c_void) -> i32;
        pub fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
        pub fn SetEvent(event: *mut c_void) -> i32;
        pub fn CloseHandle(h: *mut c_void) -> i32;
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Frames in a row the engine may refuse to share before the frames are read back for good: a second's worth, more than
/// a change of size takes.
const GPU_REFUSED_MOST: u32 = 30;

pub struct FramesOut {
    name: String,
    /// The frames go through the GPU (`engine_share_framebuffer`): the host takes them, and the engine could so far.
    through_gpu: bool,
    /// Frames the engine refused to share in a row (`GPU_REFUSED_MOST` and they are read back from then on).
    gpu_refused: u32,
    mapping: *mut c_void,
    event: *mut c_void,
    view: *mut u8,
    capacity: usize,
    published: u32,
    rgba: Vec<u8>,
    /// The file the capture goes through, for an engine without `engine_read_framebuffer`.
    through: std::path::PathBuf,
    said_too_big: bool,
    /// The host's frame rate (`--frames-rate`): a frame no sooner than `pace` after the last one, which paces the
    /// whole loop (the page's animations then step at that rate).
    pace: Option<std::time::Duration>,
    due: std::time::Instant,
    /// The host's input section (`<name>-input`), when it made one, and how many of its records were read.
    input_mapping: *mut c_void,
    input: *mut u8,
    input_read: u32,
}

impl FramesOut {
    /// The host's section and event, opened.
    pub fn open(name: &str, rate: Option<f64>) -> Result<FramesOut, String> {
        unsafe {
            let mapping = win::OpenFileMappingW(win::FILE_MAP_ALL_ACCESS, 0, wide(name).as_ptr());
            if mapping.is_null() {
                return Err(format!("no shared section {name}"));
            }
            let view = win::MapViewOfFile(mapping, win::FILE_MAP_ALL_ACCESS, 0, 0, 0) as *mut u8;
            if view.is_null() {
                win::CloseHandle(mapping);
                return Err(format!("the section {name} could not be mapped"));
            }
            let event = win::OpenEventW(win::EVENT_MODIFY_STATE, 0, wide(&format!("{name}-frame")).as_ptr());
            let magic = (view as *const u32).read_volatile();
            let capacity = (view.add(4) as *const u32).read_volatile() as usize;
            if magic != MAGIC || event.is_null() {
                win::UnmapViewOfFile(view as *const c_void);
                win::CloseHandle(mapping);
                if !event.is_null() {
                    win::CloseHandle(event);
                }
                return Err(format!("{name} is not a frames section (or has no event)"));
            }
            let through = std::env::temp_dir().join(format!("froglight-frames-out-{}.bmp", std::process::id()));
            let pace = rate.filter(|r| *r > 0.0).map(|r| std::time::Duration::from_secs_f64(1.0 / r));
            let through_gpu = (view.add(HOST) as *const u32).read_volatile() & HOST_TAKES_TEXTURES != 0;
            // (An older host makes no input section: the page then gets no input.)
            let input_mapping = win::OpenFileMappingW(win::FILE_MAP_ALL_ACCESS, 0, wide(&format!("{name}-input")).as_ptr());
            let mut input = if input_mapping.is_null() { std::ptr::null_mut() } else { win::MapViewOfFile(input_mapping, win::FILE_MAP_ALL_ACCESS, 0, 0, 0) as *mut u8 };
            if !input.is_null() && (input as *const u32).read_volatile() != INPUT_MAGIC {
                win::UnmapViewOfFile(input as *const c_void);
                input = std::ptr::null_mut();
            }
            if input.is_null() && !input_mapping.is_null() {
                win::CloseHandle(input_mapping);
            }
            let input_read = if input.is_null() { 0 } else { (*(input.add(4) as *const AtomicU32)).load(Ordering::Acquire) };
            Ok(FramesOut {
                name: name.to_string(),
                through_gpu,
                gpu_refused: 0,
                mapping,
                event,
                view,
                capacity,
                published: 0,
                rgba: Vec::new(),
                through,
                said_too_big: false,
                pace,
                due: std::time::Instant::now(),
                input_mapping: if input.is_null() { std::ptr::null_mut() } else { input_mapping },
                input,
                input_read,
            })
        }
    }

    /// What the host gave the page since the last call (OBS's "Interact" window): JSON of lilyframe-host's
    /// `view_link::Input`, oldest first. More than INPUT_RECORDS behind, the oldest are lost; a record the host wrote
    /// over while it was read is dropped.
    pub fn inputs(&mut self) -> Vec<String> {
        if self.input.is_null() {
            return Vec::new();
        }
        // SAFETY: the host made the section HEADER + INPUT_RECORDS * INPUT_RECORD bytes, its count at 4, aligned.
        let count = unsafe { &*(self.input.add(4) as *const AtomicU32) };
        let written = count.load(Ordering::Acquire);
        let mut from = self.input_read;
        if written.wrapping_sub(from) as usize > INPUT_RECORDS {
            from = written.wrapping_sub(INPUT_RECORDS as u32);
        }
        let mut out = Vec::new();
        let mut n = from;
        while n != written {
            let at = HEADER + (n as usize % INPUT_RECORDS) * INPUT_RECORD;
            // SAFETY: inside the section (above); the record's length is bounded before its bytes are read.
            let text = unsafe {
                let len = ((self.input.add(at) as *const u32).read_volatile() as usize).min(INPUT_RECORD - 4);
                std::slice::from_raw_parts(self.input.add(at + 4), len).to_vec()
            };
            out.push((n, text));
            n = n.wrapping_add(1);
        }
        self.input_read = written;
        // (Written over meanwhile: the host went round the ring past it.)
        let now = count.load(Ordering::Acquire);
        out.into_iter()
            .filter(|(n, _)| (now.wrapping_sub(*n) as usize) <= INPUT_RECORDS)
            .filter_map(|(_, text)| String::from_utf8(text).ok())
            .collect()
    }

    fn word(&self, offset: usize) -> &AtomicU32 {
        // SAFETY: the view is at least HEADER bytes (the host made it so), aligned; shared with the host's process.
        unsafe { &*(self.view.add(offset) as *const AtomicU32) }
    }

    /// The frame bound now (the window's back buffer, before it is presented) read back and handed to the host.
    pub fn publish(&mut self, e: &Engine, width: i32, height: i32) {
        if width <= 0 || height <= 0 {
            return;
        }
        if let Some(pace) = self.pace {
            let now = std::time::Instant::now();
            if now < self.due {
                std::thread::sleep(self.due - now);
            }
            self.due = self.due.max(now) + pace;
        }
        if self.through_gpu {
            match e.optional.engine_share_framebuffer {
                Some(share) => match unsafe { share(c(&texture_name(&self.name, width, height)).as_ptr(), width, height) } {
                    0 => {
                        self.gpu_refused = 0;
                        self.publish_slot(width, height, KIND_TEXTURE);
                        return;
                    }
                    // The host has not taken the last frame: this one is dropped, not waited for.
                    1 => return,
                    // Not shared: this frame read back. A frame drawn while the window changes size can be refused
                    // (larger than the window's buffer); a backend that shares none refuses every frame, and its frames
                    // are read back from then on.
                    _ => {
                        self.gpu_refused += 1;
                        if self.gpu_refused >= GPU_REFUSED_MOST {
                            eprintln!("froglight: --frames-out: the engine's backend shares no texture: its frames are read back");
                            self.through_gpu = false;
                        }
                    }
                },
                None => self.through_gpu = false,
            }
        }
        let (w, h) = (width as usize, height as usize);
        if w * h * 4 > self.capacity {
            if !self.said_too_big {
                eprintln!("froglight: --frames-out: a {w}x{h} frame is more than the section holds ({} bytes)", self.capacity);
                self.said_too_big = true;
            }
            return;
        }
        let opaque = match e.optional.engine_read_framebuffer {
            Some(read) => {
                self.rgba.resize(w * h * 4, 0);
                if unsafe { read(self.rgba.as_mut_ptr(), width, height) } != 0 {
                    return;
                }
                false
            }
            None => {
                if !self.read_through_file(e, width, height) {
                    return;
                }
                true
            }
        };
        let slot = self.next_slot();
        // SAFETY: the slot's pixels lie within the section: HEADER + 2 * capacity bytes, checked above for w * h * 4.
        let out = unsafe { std::slice::from_raw_parts_mut(self.view.add(HEADER + slot * self.capacity), w * h * 4) };
        if opaque {
            // (read_through_file left BGRA, top row first, in rgba.)
            out.copy_from_slice(&self.rgba[..w * h * 4]);
        } else {
            for y in 0..h {
                let src = &self.rgba[(h - 1 - y) * w * 4..(h - y) * w * 4];
                let dst = &mut out[y * w * 4..(y + 1) * w * 4];
                for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                    // RGBA as the engine drew it, premultiplied: BGRA.
                    d[0] = s[2];
                    d[1] = s[1];
                    d[2] = s[0];
                    d[3] = s[3];
                }
            }
        }
        self.write_slot(slot, width, height, if opaque { KIND_OPAQUE_PIXELS } else { KIND_PIXELS });
    }

    /// The slot after the last one written.
    fn next_slot(&self) -> usize {
        let current = self.word(12).load(Ordering::Acquire) as usize;
        if self.published == 0 { 0 } else { 1 - current.min(1) }
    }

    /// A frame without pixels (kind 2) published in the next slot.
    fn publish_slot(&mut self, width: i32, height: i32, kind: u32) {
        let slot = self.next_slot();
        self.write_slot(slot, width, height, kind);
    }

    /// `slot`'s header written, the slot published and the host told.
    fn write_slot(&mut self, slot: usize, width: i32, height: i32, kind: u32) {
        self.published += 1;
        let at = SLOT_HEADER[slot];
        self.word(at).store(width as u32, Ordering::Relaxed);
        self.word(at + 4).store(height as u32, Ordering::Relaxed);
        self.word(at + 12).store(kind, Ordering::Relaxed);
        self.word(at + 8).store(self.published, Ordering::Release);
        self.word(12).store(slot as u32, Ordering::Release);
        self.word(8).store(self.published, Ordering::Release);
        unsafe { win::SetEvent(self.event) };
    }

    /// The frame through the engine's 24-bit BMP capture: rgba holds BGRA, top row first, alpha 255.
    fn read_through_file(&mut self, e: &Engine, width: i32, height: i32) -> bool {
        let path = self.through.to_string_lossy().into_owned();
        if unsafe { (e.engine_debug_capture_framebuffer)(c(&path).as_ptr(), width, height) } != 0 {
            return false;
        }
        let Ok(bmp) = std::fs::read(&self.through) else { return false };
        bgra_of_bmp24(&bmp, width as usize, height as usize, &mut self.rgba)
    }
}

impl Drop for FramesOut {
    fn drop(&mut self) {
        unsafe {
            win::UnmapViewOfFile(self.view as *const c_void);
            if !self.input.is_null() {
                win::UnmapViewOfFile(self.input as *const c_void);
                win::CloseHandle(self.input_mapping);
            }
            win::CloseHandle(self.mapping);
            win::CloseHandle(self.event);
        }
        let _ = std::fs::remove_file(&self.through);
    }
}

/// A 24-bit bottom-up BMP (the engine's capture: 54 bytes of header, rows padded to 4 bytes) as BGRA, top row first.
pub fn bgra_of_bmp24(bmp: &[u8], w: usize, h: usize, out: &mut Vec<u8>) -> bool {
    let row = (w * 3 + 3) & !3;
    if bmp.len() < 54 + row * h {
        return false;
    }
    out.resize(w * h * 4, 0);
    for y in 0..h {
        let src = &bmp[54 + (h - 1 - y) * row..54 + (h - 1 - y) * row + w * 3];
        let dst = &mut out[y * w * 4..(y + 1) * w * 4];
        for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(3)) {
            d[..3].copy_from_slice(s);
            d[3] = 255;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bmp_is_read_top_row_first() {
        // 2x2: bottom row blue, red; top row green, white (BGR), each row padded to 8 bytes.
        let mut bmp = vec![0u8; 54];
        bmp.extend_from_slice(&[255, 0, 0, 0, 0, 255, 0, 0]);
        bmp.extend_from_slice(&[0, 255, 0, 255, 255, 255, 0, 0]);
        let mut out = Vec::new();
        assert!(bgra_of_bmp24(&bmp, 2, 2, &mut out));
        assert_eq!(out, [0, 255, 0, 255, 255, 255, 255, 255, 255, 0, 0, 255, 0, 0, 255, 255]);
        assert!(!bgra_of_bmp24(&bmp[..60], 2, 2, &mut out));
    }

    #[test]
    fn a_frames_texture_is_named_after_its_section_and_size() {
        // unbound-cef's frames.rs opens it under this name: a new size, a new texture.
        assert_eq!(texture_name("Local\\unbound-cef-12-1", 800, 600), "Local\\unbound-cef-12-1-gpu-800x600");
    }
}
