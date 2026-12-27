//! The first picture of a page from the web, kept for its next visit (`--keep-compiled` with `"pictures": true`).
//! The same HTML, style sheets and fonts in a view of the same size, scale, zoom and theme give the same first frame: it
//! is shown as soon as they are known to be the same, while the page itself is compiled, and the page takes its place.
//! No script hears of it, and what the user does over it waits for the page.
//!
//! One file for each address, beside what the compilation left (kept_pages.rs: its folder, its checksum, its size and
//! what is removed first are that file's too): the pixels, the addresses of the page's sheets and fonts, and hashes of
//! what they held. The files are asked of the main process as the page itself asks for them, so a sheet the server
//! changed is a picture not shown.

use std::path::Path;

use lilyframe_host::electron;
use lilyframe_host::view::ViewOptions;
use lilyframe_host::view_link::Layout;

use crate::kept_pages::Page;
use crate::view_out::ViewOut;
use crate::view_surface::Shot;

/// The system's own fast packing: each gives how many bytes it wrote into `to`, 0 when it could not.
#[cfg(target_os = "macos")]
mod packing {
    #[link(name = "compression")]
    unsafe extern "C" {
        fn compression_encode_buffer(to: *mut u8, room: usize, from: *const u8, size: usize, scratch: *mut u8, how: u32) -> usize;
        fn compression_decode_buffer(to: *mut u8, room: usize, from: *const u8, size: usize, scratch: *mut u8, how: u32) -> usize;
    }
    /// COMPRESSION_LZ4.
    const LZ4: u32 = 0x100;

    pub fn pack(from: &[u8], to: &mut [u8]) -> usize {
        // SAFETY: both slices live through the call, with their lengths; no scratch buffer: it makes its own.
        unsafe { compression_encode_buffer(to.as_mut_ptr(), to.len(), from.as_ptr(), from.len(), std::ptr::null_mut(), LZ4) }
    }

    pub fn unpack(from: &[u8], to: &mut [u8]) -> usize {
        // SAFETY: both slices live through the call, with their lengths: nothing is written past `to`.
        unsafe { compression_decode_buffer(to.as_mut_ptr(), to.len(), from.as_ptr(), from.len(), std::ptr::null_mut(), LZ4) }
    }
}

/// Windows's (Compression API, Windows 8 and later).
#[cfg(windows)]
mod packing {
    use std::ffi::c_void;

    #[link(name = "cabinet")]
    unsafe extern "system" {
        fn CreateCompressor(algorithm: u32, allocate: *const c_void, handle: *mut *mut c_void) -> i32;
        fn Compress(handle: *mut c_void, from: *const c_void, size: usize, to: *mut c_void, room: usize, written: *mut usize) -> i32;
        fn CloseCompressor(handle: *mut c_void) -> i32;
        fn CreateDecompressor(algorithm: u32, allocate: *const c_void, handle: *mut *mut c_void) -> i32;
        fn Decompress(handle: *mut c_void, from: *const c_void, size: usize, to: *mut c_void, room: usize, written: *mut usize) -> i32;
        fn CloseDecompressor(handle: *mut c_void) -> i32;
    }
    const COMPRESS_ALGORITHM_XPRESS: u32 = 3;

    pub fn pack(from: &[u8], to: &mut [u8]) -> usize {
        let (mut handle, mut written) = (std::ptr::null_mut(), 0usize);
        // SAFETY: a compressor of this call's, closed once; both slices live through it, with their lengths.
        unsafe {
            if from.is_empty() || CreateCompressor(COMPRESS_ALGORITHM_XPRESS, std::ptr::null(), &mut handle) == 0 {
                return 0;
            }
            let done = Compress(handle, from.as_ptr().cast(), from.len(), to.as_mut_ptr().cast(), to.len(), &mut written);
            CloseCompressor(handle);
            if done == 0 { 0 } else { written }
        }
    }

    pub fn unpack(from: &[u8], to: &mut [u8]) -> usize {
        let (mut handle, mut written) = (std::ptr::null_mut(), 0usize);
        // SAFETY: as `pack`: nothing is written past `to`.
        unsafe {
            if from.is_empty() || CreateDecompressor(COMPRESS_ALGORITHM_XPRESS, std::ptr::null(), &mut handle) == 0 {
                return 0;
            }
            let done = Decompress(handle, from.as_ptr().cast(), from.len(), to.as_mut_ptr().cast(), to.len(), &mut written);
            CloseDecompressor(handle);
            if done == 0 { 0 } else { written }
        }
    }
}

/// The picture is packed, and unpacked, in as many parts, each on its own.
const BANDS: usize = 8;
/// A page made of more files keeps no picture: asking for them all again would take the time it saves.
const MAX_FILES: usize = 256;
/// Packed, the first frame of a page is some hundreds of kilobytes. One larger than this is mostly photographs.
const MAX_PACKED: usize = 12 << 20;

fn hash(parts: &[&[u8]]) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut hash = DefaultHasher::new();
    for part in parts {
        hash.write_usize(part.len());
        hash.write(part);
    }
    hash.finish()
}

/// What a file held; 0 for one there is not.
fn held(file: Option<&str>) -> u64 {
    file.and_then(|f| lilyframe_host::held_files::read(f).ok()).map_or(0, |bytes| hash(&[&bytes]))
}

/// The page being opened: what its first picture depends on besides its files.
pub struct Opening {
    page: Page,
    html: u64,
    options: String,
    /// The files its compilation read (`opened`).
    files: Vec<(String, Option<String>)>,
    /// The picture kept is this very page's: nothing to write again.
    same: bool,
}

/// What a picture is of.
#[derive(Debug, PartialEq)]
struct Of {
    look: u64,
    width: u32,
    height: u32,
    /// The files read by the page's compilation, and a hash of each.
    files: Vec<(String, u64)>,
}

impl Opening {
    /// `html`: the page's file. None when it cannot be read.
    pub fn new(page: Page, html: &Path, options: &ViewOptions) -> Option<Opening> {
        let html = hash(&[&lilyframe_host::held_files::read(html.to_str()?).ok()?]);
        Some(Opening { page, html, options: format!("{options:?}"), files: Vec::new(), same: false })
    }

    fn look(&self, layout: &Layout, zoom: f32) -> u64 {
        let numbers = [layout.width.to_bits(), layout.height.to_bits(), layout.scale.to_bits(), zoom.to_bits(), layout.background];
        let numbers: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
        let dark = [u8::from(lilyframe_host::platform_dark()) | u8::from(lilyframe_host::reduced_motion()) << 1];
        hash(&[&self.html.to_le_bytes(), &numbers, self.options.as_bytes(), &dark, electron::page_language().as_bytes()])
    }

    /// Whether a picture is kept at this address, whatever it is of.
    pub fn kept(&self) -> bool {
        self.page.there()
    }

    /// The picture kept of this page shown where the window shows it, `whole` saying that the page itself is ready,
    /// which ends it. Whether it was shown. `put` shows a picture of a size in pixels, which it has filled (each pixel four
    /// bytes, premultiplied, the bottom row first).
    pub fn show(&mut self, out: &mut ViewOut, zoom: f32, whole: impl Fn() -> bool, put: impl FnOnce(&mut ViewOut, i32, i32, &dyn Fn(&mut [u8]) -> bool) -> bool) -> bool {
        let Some(bytes) = self.page.read() else { return false };
        let Some((of, packed)) = read(&bytes) else { return false };
        let Some(layout) = out.wait_shown(&whole) else { return false };
        let (w, h) = layout.pixels();
        if of.look != self.look(&layout, zoom) || (of.width, of.height) != (w as u32, h as u32) {
            return false;
        }
        for (url, was) in &of.files {
            if held(electron::scheme_file(url).as_deref()) != *was || whole() {
                return false;
            }
        }
        self.same = true;
        put(out, w, h, &|pixels| unpack(&packed, pixels, h as usize))
    }

    /// The page is compiled: the files read until now are what its first frame depends on.
    pub fn opened(&mut self) {
        self.files = electron::files_read();
    }

    /// The page's first frame, drawn: kept, by a thread of its own once the GPU is done with it, unless it is there.
    pub fn keep(self, out: &mut ViewOut, zoom: f32) {
        let Some(layout) = out.showing() else { return };
        let (w, h) = layout.pixels();
        if self.same {
            if std::env::var_os("FROGLIGHT_VERIFY_PICTURE").is_some() {
                out.with_last(Box::new(move |shot| verify(&self.page, &shot)));
                return;
            }
            return self.page.touch();
        }
        let look = self.look(&layout, zoom);
        if self.files.len() > MAX_FILES {
            return;
        }
        out.with_last(Box::new(move |shot| {
            let _ = std::thread::Builder::new().name("kept picture".into()).spawn(move || {
                // (The surface given back soon, then the rest once nothing the user waits for is left to do.)
                let Some(packed) = shot.io.read(|pixels, _| pack(pixels, h as usize)).flatten() else { return };
                drop(shot);
                crate::sys::in_background();
                let files = self.files.iter().map(|(url, file)| (url.clone(), held(file.as_deref()))).collect();
                let of = Of { look, width: w as u32, height: h as u32, files };
                if packed.iter().map(Vec::len).sum::<usize>() <= MAX_PACKED {
                    self.page.write(&write(&of, &packed));
                }
            });
        }));
    }
}

/// FROGLIGHT_VERIFY_PICTURE: how the page's own first frame differs from the picture shown before it.
fn verify(page: &Page, shot: &Shot) {
    let Some(bytes) = page.read() else { return };
    let Some((of, packed)) = read(&bytes) else { return };
    let differ = shot.io.read(|pixels, stride| {
        let mut was = vec![0u8; pixels.len()];
        unpack(&packed, &mut was, of.height as usize).then(|| {
            let differ = |(i, (a, b)): (usize, (&[u8], &[u8]))| (a != b).then_some((i * 4 % stride / 4, i * 4 / stride));
            let at: Vec<_> = pixels.chunks_exact(4).zip(was.chunks_exact(4)).enumerate().filter_map(differ).collect();
            (at.len(), at.iter().map(|p| p.0).min(), at.iter().map(|p| p.1).min(), at.iter().map(|p| p.0).max(), at.iter().map(|p| p.1).max())
        })
    });
    if let (Some(Some((1.., ..))), Some(folder)) = (&differ, std::env::var_os("FROGLIGHT_VERIFY_PICTURE").filter(|f| f.len() > 1)) {
        let mut was = vec![0u8; of.width as usize * of.height as usize * 4];
        unpack(&packed, &mut was, of.height as usize);
        let name = |what: &str| Path::new(&folder).join(format!("{}-{what}-{}x{}.bgra", std::process::id(), of.width, of.height));
        let _ = std::fs::write(name("was"), &was);
        shot.io.read(|pixels, _| std::fs::write(name("is"), pixels));
    }
    eprintln!("kept picture: {}x{}, {} files, {} bytes; pixels that differ from the page's first frame, and where: {differ:?}", of.width, of.height, of.files.len(), bytes.len());
}

/// The rows of each part of `rows` of them.
fn bands(rows: usize) -> impl Iterator<Item = std::ops::Range<usize>> {
    (0..BANDS).map(move |i| rows * i / BANDS..rows * (i + 1) / BANDS)
}

fn pack(pixels: &[u8], rows: usize) -> Option<Vec<Vec<u8>>> {
    let stride = pixels.len() / rows.max(1);
    bands(rows)
        .map(|band| {
            let from = &pixels[band.start * stride..band.end * stride];
            let mut to = vec![0u8; from.len() + from.len() / 64 + 256];
            let size = packing::pack(from, &mut to);
            to.truncate(size);
            to.shrink_to_fit();
            (size > 0 || from.is_empty()).then_some(to)
        })
        .collect()
}

/// The `rows` of `pixels` from the parts `pack` made of as many. False when they are not that.
fn unpack(packed: &[&[u8]], pixels: &mut [u8], rows: usize) -> bool {
    if packed.len() != BANDS || rows == 0 || pixels.len() % rows != 0 {
        return false;
    }
    let stride = pixels.len() / rows;
    std::thread::scope(|scope| {
        let (mut rest, mut parts) = (pixels, Vec::new());
        for (from, band) in packed.iter().zip(bands(rows)) {
            let to;
            (to, rest) = rest.split_at_mut(band.len() * stride);
            parts.push(scope.spawn(move || {
                packing::unpack(from, to) == to.len()
            }));
        }
        // (Every part waited for, whatever the first says.)
        parts.into_iter().map(|part| part.join().unwrap_or(false)).fold(true, |all, part| all && part)
    })
}

/// The picture's file, all numbers little-endian: its look, its size, its files (the length of the address, the address,
/// the hash), its parts (their lengths, then what they hold).
fn write(of: &Of, packed: &[Vec<u8>]) -> Vec<u8> {
    let mut to = Vec::with_capacity(64 + of.files.iter().map(|(url, _)| url.len() + 12).sum::<usize>() + packed.iter().map(|p| p.len() + 4).sum::<usize>());
    to.extend(of.look.to_le_bytes());
    for n in [of.width, of.height, of.files.len() as u32] {
        to.extend(n.to_le_bytes());
    }
    for (url, held) in &of.files {
        to.extend((url.len() as u32).to_le_bytes());
        to.extend(url.as_bytes());
        to.extend(held.to_le_bytes());
    }
    to.extend((packed.len() as u32).to_le_bytes());
    for part in packed {
        to.extend((part.len() as u32).to_le_bytes());
    }
    for part in packed {
        to.extend(part);
    }
    to
}

/// `write`'s; None when the bytes are not that.
fn read(bytes: &[u8]) -> Option<(Of, Vec<&[u8]>)> {
    let mut from = bytes;
    fn take<'a>(from: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (taken, rest) = from.split_at_checked(n)?;
        *from = rest;
        Some(taken)
    }
    fn number(from: &mut &[u8]) -> Option<usize> {
        Some(u32::from_le_bytes(take(from, 4)?.try_into().ok()?) as usize)
    }
    let look = u64::from_le_bytes(take(&mut from, 8)?.try_into().ok()?);
    let (width, height, count) = (number(&mut from)? as u32, number(&mut from)? as u32, number(&mut from)?);
    if count > MAX_FILES {
        return None;
    }
    let mut files = Vec::with_capacity(count);
    for _ in 0..count {
        let length = number(&mut from)?;
        let url = std::str::from_utf8(take(&mut from, length)?).ok()?.to_owned();
        files.push((url, u64::from_le_bytes(take(&mut from, 8)?.try_into().ok()?)));
    }
    if number(&mut from)? != BANDS {
        return None;
    }
    let lengths = (0..BANDS).map(|_| number(&mut from)).collect::<Option<Vec<_>>>()?;
    let packed = lengths.into_iter().map(|n| take(&mut from, n)).collect::<Option<Vec<_>>>()?;
    from.is_empty().then_some((Of { look, width, height, files }, packed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_comes_back_as_it_was_and_nothing_else_does() {
        let (stride, rows) = (4 * 33, 101);
        let pixels: Vec<u8> = (0..stride * rows).map(|i| if i % 700 < 500 { 255 } else { (i * 31 % 251) as u8 }).collect();
        let packed = pack(&pixels, rows).unwrap();
        let of = Of { look: 7, width: 33, height: 101, files: vec![("https://page.test/a.css".into(), 9), (String::new(), 0)] };
        let file = write(&of, &packed);
        let (read_of, read_packed) = read(&file).unwrap();
        assert_eq!(read_of, of);
        let mut back = vec![0u8; pixels.len()];
        assert!(unpack(&read_packed, &mut back, rows));
        assert!(back == pixels, "the same pixels");
        // (A surface of other rows: refused, nothing written past it.)
        assert!(!unpack(&read_packed, &mut vec![0u8; stride * (rows - 1)], rows - 1));
        assert!(!unpack(&read_packed, &mut vec![0u8; stride * (rows + 1)], rows + 1));
        assert!(!unpack(&read_packed[1..], &mut back, rows));
        assert!(!unpack(&read_packed, &mut [], 0));
        for cut in 0..file.len() {
            assert!(read(&file[..cut]).is_none(), "cut at {cut}");
        }
        assert!(read(&[file.as_slice(), b"x"].concat()).is_none(), "something after it");
        for at in 0..of.files.len() * 40 {
            let mut bytes = file.clone();
            bytes[at] ^= 0x80;
            // (Whatever it says then: read within its bounds.)
            if let Some((_, packed)) = read(&bytes) {
                unpack(&packed, &mut back, rows);
            }
        }
    }

    #[test]
    fn the_parts_are_all_the_rows() {
        for rows in [0, 1, 7, 8, 9, 1552] {
            let mut next = 0;
            for band in bands(rows) {
                assert_eq!(band.start, next);
                next = band.end;
            }
            assert_eq!(next, rows);
        }
    }

    #[test]
    fn a_file_is_known_by_what_it_holds() {
        let file = std::env::temp_dir().join(format!("froglight-held-{}", std::process::id()));
        std::fs::write(&file, "a{}").unwrap();
        let was = held(file.to_str());
        assert_eq!(was, held(file.to_str()));
        std::fs::write(&file, "b{}").unwrap();
        assert_ne!(was, held(file.to_str()));
        // (One whose name went once the page had it, a sheet sent no-store: known by its bytes still.)
        let is = held(file.to_str());
        lilyframe_host::held_files::hold(file.to_str().unwrap(), std::sync::Arc::new(std::fs::read(&file).unwrap()), std::time::SystemTime::now());
        std::fs::remove_file(&file).unwrap();
        assert_eq!(is, held(file.to_str()));
        assert_eq!((held(Some("/nowhere/froglight")), held(None)), (0, 0));
    }
}
