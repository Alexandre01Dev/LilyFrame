//! The pictures a view gives: the last whole one, what changed between any two of them, and those the application holds.
//!
//! A page on a thread of the library's draws on a canvas of its own (`paint`); `Gallery::publish` copies what changed into
//! the front picture, under the view's lock, for as long as that copy takes: the application never waits for a drawing. A
//! page the application runs draws in the front picture itself (`lend`, `take_back`): nothing is copied, and a second
//! picture, 33 MB for a screen of 3840 by 2160, is not there. A picture held by the application is an `Arc`: the front
//! picture is copied on the first write after, so a held one never changes.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The longest side of a picture and the most pixels in one (256 MB).
pub const MAX_SIDE: u32 = 16_384;
pub const MAX_PIXELS: u64 = 1 << 26;
/// The most rectangles a frame says (LFE_MAX_DIRTY).
pub const MAX_DIRTY: usize = 8;
/// The changes remembered: an application further behind gets the whole picture.
const HISTORY: usize = 64;
/// The most pictures the application may hold at once, for one view.
pub const MAX_HELD: usize = 4;

/// A rectangle of a picture's pixels, not empty.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn whole(width: u32, height: u32) -> Rect {
        Rect { x: 0, y: 0, width, height }
    }

    fn area(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    fn with(&self, other: &Rect) -> Rect {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Rect { x, y, width: right - x, height: bottom - y }
    }

    fn holds(&self, other: &Rect) -> bool {
        self.with(other) == *self
    }
}

/// `rects` said with `most` at most: those inside another left out, then the two whose union wastes the least joined.
pub fn fewer(mut rects: Vec<Rect>, most: usize) -> Vec<Rect> {
    rects.sort_by_key(|r| std::cmp::Reverse(r.area()));
    let mut kept: Vec<Rect> = Vec::with_capacity(rects.len().min(256));
    for r in rects {
        if kept.iter().any(|k| k.holds(&r)) {
            continue;
        }
        // (A page that changes everywhere at once: pairs are tried among a bounded number of rectangles.)
        if kept.len() == 256 {
            let last = kept.last_mut().expect("256 rectangles");
            *last = last.with(&r);
        } else {
            kept.push(r);
        }
    }
    while kept.len() > most.max(1) {
        let mut best = (u64::MAX, 0, 1);
        for i in 0..kept.len() {
            for j in i + 1..kept.len() {
                let waste = kept[i].with(&kept[j]).area().saturating_sub(kept[i].area() + kept[j].area());
                if waste < best.0 {
                    best = (waste, i, j);
                }
            }
        }
        let joined = kept[best.1].with(&kept[best.2]);
        kept.swap_remove(best.2);
        kept.swap_remove(best.1);
        kept.retain(|r| !joined.holds(r));
        kept.push(joined);
    }
    kept
}

/// The pixels of a picture. A large one's memory is asked of the system itself, and goes back when it is dropped: macOS's
/// allocator keeps the blocks it is given back, and a window whose edge is dragged is a picture of a new size at each step
/// (600 sizes left 900 MB in a program that had closed its view).
pub struct Pixels(Memory);

enum Memory {
    Own(Vec<u32>),
    /// Where it starts, and how many pixels: never none.
    #[cfg(target_os = "macos")]
    Mapped(std::ptr::NonNull<u32>, usize),
}

// SAFETY: memory of its own, read and written through a reference to it, like a `Vec`'s.
unsafe impl Send for Pixels {}
// SAFETY: as above.
unsafe impl Sync for Pixels {}

impl Pixels {
    /// `count` pixels of one value.
    pub fn new(count: usize, value: u32) -> Pixels {
        #[cfg(target_os = "macos")]
        if let Some((at, used)) = mapped::take(count) {
            let mut pixels = Pixels(Memory::Mapped(at, count));
            // (New memory is zeros already, and takes no room until it is written.)
            if used || value != 0 {
                pixels.fill(value);
            }
            return pixels;
        }
        Pixels(Memory::Own(vec![value; count]))
    }

    /// `count` pixels to write, every one: what they are until then is of no use, perhaps an earlier picture's.
    pub fn room(count: usize) -> Pixels {
        #[cfg(target_os = "macos")]
        if let Some((at, _)) = mapped::take(count) {
            return Pixels(Memory::Mapped(at, count));
        }
        Pixels(Memory::Own(vec![0; count]))
    }
}

impl Drop for Pixels {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        if let Memory::Mapped(at, count) = self.0 {
            // SAFETY: what `take` gave, given back once; nothing refers to it any more.
            unsafe { mapped::give_back(at, count) };
        }
    }
}

/// The memory of large pictures, from the system. An application that holds each picture until it has the next makes the page
/// draw in a copy each time: one picture more is kept of a size that is in use, or each of those copies would wait for new
/// memory (some 4 ms for 3200 by 2000 pixels). With the last picture of its size, it goes too.
#[cfg(target_os = "macos")]
mod mapped {
    use std::ffi::{c_int, c_void};
    use std::ptr::{NonNull, null_mut};
    use std::sync::{Mutex, MutexGuard, PoisonError};

    unsafe extern "C" {
        fn mmap(at: *mut c_void, length: usize, protection: c_int, flags: c_int, file: c_int, offset: i64) -> *mut c_void;
        fn munmap(at: *mut c_void, length: usize) -> c_int;
    }

    const READ_WRITE: c_int = 3;
    const PRIVATE_ANONYMOUS: c_int = 0x1002;
    /// Fewer pixels than this (128 KB) are the allocator's.
    pub const LEAST: usize = 32 << 10;

    struct Size {
        count: usize,
        /// The pictures there are of this size: at least one.
        used: usize,
        spare: Option<NonNull<u32>>,
    }

    // SAFETY: a spare is memory of nobody's, of no thread.
    unsafe impl Send for Size {}

    static SIZES: Mutex<Vec<Size>> = Mutex::new(Vec::new());

    fn sizes() -> MutexGuard<'static, Vec<Size>> {
        SIZES.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Room for `count` pixels, and whether it was used before (it is zeros if not). None: few enough for the allocator, or
    /// the system gives none (the allocator then says so its way).
    pub fn take(count: usize) -> Option<(NonNull<u32>, bool)> {
        let bytes = count.checked_mul(4).filter(|_| count >= LEAST)?;
        if let Some(size) = sizes().iter_mut().find(|s| s.count == count)
            && let Some(spare) = size.spare.take()
        {
            size.used += 1;
            return Some((spare, true));
        }
        // SAFETY: new memory, of nobody's; what it answers is looked at.
        let at = unsafe { mmap(null_mut(), bytes, READ_WRITE, PRIVATE_ANONYMOUS, -1, 0) };
        // (MAP_FAILED is -1.)
        let at = NonNull::new(at).filter(|at| at.as_ptr().addr() != usize::MAX)?.cast();
        let mut sizes = sizes();
        match sizes.iter_mut().find(|s| s.count == count) {
            Some(size) => size.used += 1,
            None => sizes.push(Size { count, used: 1, spare: None }),
        }
        Some((at, false))
    }

    /// # Safety
    /// `at` is what `take(count)` gave, given back once, and nothing refers to it any more.
    pub unsafe fn give_back(at: NonNull<u32>, count: usize) {
        let mut gone = [Some(at), None];
        {
            let mut sizes = sizes();
            if let Some(i) = sizes.iter().position(|s| s.count == count) {
                sizes[i].used -= 1;
                if sizes[i].used == 0 {
                    gone[1] = sizes.swap_remove(i).spare;
                } else if sizes[i].spare.is_none() {
                    (sizes[i].spare, gone[0]) = (Some(at), None);
                }
            }
        }
        // (Out of the lock: it takes time.)
        for at in gone.into_iter().flatten() {
            // SAFETY: whole mappings of this many bytes, that nobody has any more.
            unsafe { munmap(at.as_ptr().cast(), count * 4) };
        }
    }
}

impl std::ops::Deref for Pixels {
    type Target = [u32];

    fn deref(&self) -> &[u32] {
        match &self.0 {
            Memory::Own(pixels) => pixels,
            // SAFETY: `count` pixels are there, set, for as long as this is.
            #[cfg(target_os = "macos")]
            Memory::Mapped(at, count) => unsafe { std::slice::from_raw_parts(at.as_ptr(), *count) },
        }
    }
}

impl std::ops::DerefMut for Pixels {
    fn deref_mut(&mut self) -> &mut [u32] {
        match &mut self.0 {
            Memory::Own(pixels) => pixels,
            // SAFETY: as above, and nobody else has them.
            #[cfg(target_os = "macos")]
            Memory::Mapped(at, count) => unsafe { std::slice::from_raw_parts_mut(at.as_ptr(), *count) },
        }
    }
}

impl Default for Pixels {
    fn default() -> Pixels {
        Pixels(Memory::Own(Vec::new()))
    }
}

impl Clone for Pixels {
    fn clone(&self) -> Pixels {
        let mut copy = Pixels::room(self.len());
        copy.copy_from_slice(self);
        copy
    }
}

/// How a picture's bytes are laid out, as the header's LFE_FORMAT_*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Format {
    Bgra = 0,
    Rgba = 1,
}

/// What an application is told of a picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub number: u64,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub dirty: Vec<Rect>,
}

pub struct Gallery {
    pub format: Format,
    width: u32,
    height: u32,
    scale: f32,
    /// The front picture's number; 0 before the first.
    number: u64,
    /// Its pixels, their bytes in the format's order.
    front: Arc<Pixels>,
    /// The page draws in the front picture, which is not here.
    lent: bool,
    /// What each of the last pictures changed, the oldest first.
    history: VecDeque<(u64, Vec<Rect>)>,
    /// The first picture that can be told as changes from: an earlier `since` gets the whole.
    told_from: u64,
    #[cfg(target_os = "macos")]
    surfaces: crate::surface::Pool,
}

impl Gallery {
    pub fn new(format: Format) -> Gallery {
        Gallery {
            format,
            width: 0,
            height: 0,
            scale: 1.0,
            number: 0,
            front: Arc::default(),
            lent: false,
            history: VecDeque::new(),
            told_from: u64::MAX,
            #[cfg(target_os = "macos")]
            surfaces: crate::surface::Pool::default(),
        }
    }

    pub fn number(&self) -> u64 {
        self.number
    }

    /// The canvas, `width` by `height` pixels as 0xAARRGGBB (premultiplied), is a whole picture now: `dirty` is where it
    /// is not the last one published.
    pub fn publish(&mut self, canvas: &[u32], (width, height): (u32, u32), scale: f32, dirty: &[Rect]) {
        let pixels = width as usize * height as usize;
        assert!(canvas.len() >= pixels && pixels > 0, "a canvas smaller than its picture");
        let whole = [Rect::whole(width, height)];
        let dirty: &[Rect] = match self.count((width, height), scale, dirty) {
            Change::Nothing => return,
            Change::Whole => {
                self.front = Arc::new(Pixels::room(pixels));
                &whole
            }
            Change::Parts => dirty,
        };
        let front = Arc::make_mut(&mut self.front);
        for r in dirty {
            for y in r.y..(r.y + r.height).min(height) {
                let at = y as usize * width as usize + r.x as usize;
                let wide = (r.width as usize).min(width as usize - r.x as usize);
                write_row(&canvas[at..at + wide], &mut front[at..at + wide], self.format);
            }
        }
    }

    /// Counts a picture in: its number, its size, what it changed.
    fn count(&mut self, (width, height): (u32, u32), scale: f32, dirty: &[Rect]) -> Change {
        let resized = (width, height) != (self.width, self.height) || scale.to_bits() != self.scale.to_bits();
        let whole = resized || self.number == 0;
        if dirty.is_empty() && !whole {
            return Change::Nothing;
        }
        self.number += 1;
        if whole {
            (self.width, self.height, self.scale) = (width, height, scale);
            self.history.clear();
            self.told_from = self.number;
            return Change::Whole;
        }
        self.history.push_back((self.number, fewer(dirty.to_vec(), 32)));
        if self.history.len() > HISTORY {
            self.told_from = self.history.pop_front().map_or(self.number, |(n, _)| n);
        }
        Change::Parts
    }

    /// Whether a canvas has the bytes of a picture of this format: it can be the front picture.
    pub fn takes_canvas(&self) -> bool {
        self.format == Format::Bgra && cfg!(target_endian = "little")
    }

    /// The front picture is let go: the canvas it is, if it is one, is the page's alone to draw in. Nobody reads a picture
    /// until `take_back` or `lose` (`Shared::pictures` waits).
    pub fn lend(&mut self) {
        self.front = Arc::default();
        self.lent = true;
    }

    pub fn is_lent(&self) -> bool {
        self.lent
    }

    /// The canvas lent is the front picture again, as `publish` says it: `dirty` is where it changed.
    pub fn take_back(&mut self, canvas: Arc<Pixels>, size: (u32, u32), scale: f32, dirty: &[Rect]) {
        assert!(self.takes_canvas() && self.lent, "a canvas that was not lent");
        if !dirty.is_empty() {
            self.count(size, scale, dirty);
        }
        self.lent = false;
        if canvas.len() == self.width as usize * self.height as usize {
            self.front = canvas;
        } else {
            self.lose();
        }
    }

    /// The canvas lent does not come back whole (its page ended while it drew): there is no picture any more.
    pub fn lose(&mut self) {
        *self = Gallery::new(self.format);
    }

    /// The front picture against the one the caller has; None when it has it.
    pub fn told(&self, since: u64) -> Option<Told> {
        if self.number == 0 || since == self.number {
            return None;
        }
        // (A number from another view, or made up: the whole picture.)
        let dirty = if since < self.told_from || since > self.number {
            vec![Rect::whole(self.width, self.height)]
        } else {
            let after = self.history.iter().filter(|(n, _)| *n > since).flat_map(|(_, r)| r.iter().copied()).collect();
            fewer(after, MAX_DIRTY)
        };
        Some(Told { number: self.number, width: self.width, height: self.height, scale: self.scale, dirty })
    }

    pub fn front(&self) -> &Arc<Pixels> {
        &self.front
    }

    /// The front picture in a surface the graphics card reads; None when the system makes none.
    #[cfg(target_os = "macos")]
    pub fn surface(&mut self) -> Option<Arc<crate::surface::Slot>> {
        let mut pool = std::mem::take(&mut self.surfaces);
        let changed = |n| self.told(n).map(|t| t.dirty).unwrap_or_default();
        let slot = pool.take(bytes(&self.front), (self.width, self.height), self.number, self.format == Format::Rgba, changed);
        self.surfaces = pool;
        slot
    }

    /// The opacity of the picture at a point in CSS pixels, 0 outside.
    pub fn alpha_at(&self, x: f32, y: f32) -> u8 {
        let (px, py) = ((x * self.scale).floor(), (y * self.scale).floor());
        if self.number == 0 || !(px >= 0.0 && py >= 0.0 && px < self.width as f32 && py < self.height as f32) {
            return 0;
        }
        self.front[py as usize * self.width as usize + px as usize].to_ne_bytes()[3]
    }
}

/// What a picture is beside the one before it.
enum Change {
    Nothing,
    Parts,
    Whole,
}

/// A row of 0xAARRGGBB pixels as pixels whose bytes are in a format's order.
fn write_row(from: &[u32], to: &mut [u32], format: Format) {
    for (&argb, out) in from.iter().zip(to) {
        *out = match format {
            Format::Bgra => argb.to_le(),
            Format::Rgba => ((argb & 0xFF00_FF00) | ((argb >> 16) & 0xFF) | ((argb & 0xFF) << 16)).to_le(),
        };
    }
}

/// The bytes of pixels, four for each.
pub fn bytes(pixels: &[u32]) -> &[u8] {
    // SAFETY: the same memory, for as long; any byte of a u32 is a byte.
    unsafe { std::slice::from_raw_parts(pixels.as_ptr().cast(), size_of_val(pixels)) }
}

/// Copies `rects` of a picture whose rows are `width * 4` bytes to memory whose rows are `stride` bytes.
///
/// # Safety
/// `to` is writable for `height` rows of `stride` bytes (the last one `width * 4`), `from` a whole picture apart from it,
/// and every rectangle is within the picture.
pub unsafe fn copy_rects(from: &[u8], (width, height): (u32, u32), to: *mut u8, stride: usize, rects: &[Rect], swap: bool) {
    let row = width as usize * 4;
    debug_assert!(from.len() >= row * height as usize && stride >= row);
    for r in rects {
        let (x, wide) = (r.x as usize * 4, r.width as usize * 4);
        for y in r.y as usize..(r.y + r.height) as usize {
            let source = &from[y * row + x..y * row + x + wide];
            // SAFETY: within the rows the caller vouches for.
            let target = unsafe { to.add(y * stride + x) };
            if swap {
                // SAFETY: as above; four bytes a pixel, wherever they are aligned.
                let target = unsafe { std::slice::from_raw_parts_mut(target, wide) };
                for (s, t) in source.as_chunks::<4>().0.iter().zip(target.as_chunks_mut::<4>().0) {
                    *t = [s[2], s[1], s[0], s[3]];
                }
            } else {
                // SAFETY: as above.
                unsafe { std::ptr::copy_nonoverlapping(source.as_ptr(), target, wide) };
            }
        }
    }
}

// ---- The pictures held by the application, by token. ----

/// Kept only to keep it: a picture's bytes, or its surface, alive and unchanged.
#[allow(dead_code)]
pub enum Held {
    Pixels(Arc<Pixels>),
    #[cfg(target_os = "macos")]
    Surface(Arc<crate::surface::Slot>),
}

/// Kept apart from the views: a picture outlives its view until it is given back.
static HELD: Mutex<Option<HashMap<u64, (u64, Held)>>> = Mutex::new(None);
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

fn held<R>(f: impl FnOnce(&mut HashMap<u64, (u64, Held)>) -> R) -> R {
    f(HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert_default())
}

/// How many pictures of a view the application holds.
pub fn held_of(view: u64) -> usize {
    held(|h| h.values().filter(|(v, _)| *v == view).count())
}

pub fn hold(view: u64, picture: Held) -> u64 {
    let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
    held(|h| h.insert(token, (view, picture)));
    token
}

/// False for a token given back already, or never given.
pub fn give_back(token: u64) -> bool {
    // (Dropped out of the lock: freeing a picture takes time.)
    let picture = held(|h| h.remove(&token));
    picture.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect { x, y, width, height }
    }

    #[test]
    fn a_picture_is_told_once_then_by_its_changes() {
        let mut g = Gallery::new(Format::Bgra);
        assert_eq!(g.told(0), None);
        let mut canvas = vec![0xFF10_2030u32; 100 * 50];
        g.publish(&canvas, (100, 50), 1.0, &[]);
        let first = g.told(0).expect("a first picture");
        assert_eq!((first.number, first.dirty), (1, vec![Rect::whole(100, 50)]));
        assert_eq!(g.told(1), None);
        assert_eq!(&bytes(g.front())[..4], &[0x30, 0x20, 0x10, 0xFF]);

        canvas[5 * 100 + 7] = 0xFFFF_FFFF;
        g.publish(&canvas, (100, 50), 1.0, &[rect(7, 5, 1, 1)]);
        assert_eq!(g.told(1).expect("newer").dirty, vec![rect(7, 5, 1, 1)]);
        assert_eq!(g.told(0).expect("newer").dirty, vec![Rect::whole(100, 50)]);
        assert_eq!(g.told(99).expect("a made up number").dirty, vec![Rect::whole(100, 50)]);
        // Nothing changed: no new picture.
        g.publish(&canvas, (100, 50), 1.0, &[]);
        assert_eq!(g.number(), 2);
        // Another size: the whole.
        g.publish(&canvas, (50, 100), 1.0, &[]);
        assert_eq!(g.told(2).expect("resized").dirty, vec![Rect::whole(50, 100)]);
    }

    #[test]
    fn a_held_picture_does_not_change() {
        let mut g = Gallery::new(Format::Rgba);
        g.publish(&[0xFF00_00FF; 4], (2, 2), 1.0, &[]);
        let held = g.front().clone();
        g.publish(&[0xFFFF_0000; 4], (2, 2), 1.0, &[Rect::whole(2, 2)]);
        assert_eq!(&bytes(&held)[..4], &[0x00, 0x00, 0xFF, 0xFF]);
        assert_eq!(&bytes(g.front())[..4], &[0xFF, 0x00, 0x00, 0xFF]);
    }

    #[test]
    #[cfg(target_endian = "little")]
    fn a_page_draws_in_the_front_picture_itself() {
        let mut g = Gallery::new(Format::Bgra);
        let mut canvas = Arc::new(Pixels::new(4, 0xFF10_2030));
        g.lend();
        g.take_back(canvas.clone(), (2, 2), 1.0, &[Rect::whole(2, 2)]);
        assert_eq!((g.number(), &bytes(g.front())[..4]), (1, &[0x30, 0x20, 0x10, 0xFF][..]));
        // Lent, it is drawn in where it is; nothing changed: the same picture.
        let at = canvas.as_ptr();
        g.lend();
        assert!(g.is_lent());
        g.take_back(canvas.clone(), (2, 2), 1.0, &[]);
        assert_eq!((g.number(), g.is_lent()), (1, false));
        g.lend();
        Arc::make_mut(&mut canvas)[3] = 0;
        g.take_back(canvas.clone(), (2, 2), 1.0, &[rect(1, 1, 1, 1)]);
        assert_eq!((g.told(1).expect("newer").dirty, canvas.as_ptr()), (vec![rect(1, 1, 1, 1)], at));
        // Held by the application, it does not change: the page draws in a copy.
        let held = g.front().clone();
        g.lend();
        Arc::make_mut(&mut canvas)[0] = 7;
        g.take_back(canvas.clone(), (2, 2), 1.0, &[rect(0, 0, 1, 1)]);
        assert_eq!((held[0], g.front()[0], held.as_ptr()), (0xFF10_2030, 7, at));
        // Another size; then a canvas that is not the picture's, and one that never comes back.
        g.lend();
        g.take_back(Arc::new(Pixels::new(6, 1)), (3, 2), 1.0, &[Rect::whole(3, 2)]);
        assert_eq!(g.told(3).expect("resized").dirty, vec![Rect::whole(3, 2)]);
        g.lend();
        g.take_back(Arc::default(), (3, 2), 1.0, &[]);
        assert_eq!((g.told(0), g.alpha_at(0.0, 0.0)), (None, 0));
        g.lend();
        g.lose();
        assert_eq!((g.told(0), g.is_lent()), (None, false));
        assert!(!Gallery::new(Format::Rgba).takes_canvas());
    }

    #[test]
    fn the_memory_of_a_picture_is_its_own() {
        assert!(Pixels::default().is_empty() && Pixels::new(0, 7).is_empty());
        for count in [1, (32 << 10) - 1, 32 << 10, 1_000_001] {
            let mut one = Pixels::new(count, 0xFF10_2030);
            assert!(one.len() == count && one.iter().all(|p| *p == 0xFF10_2030));
            let two = one.clone();
            one[count - 1] = 5;
            assert_eq!((one[count - 1], two[count - 1], two.len()), (5, 0xFF10_2030, count));
            // (Also in memory that was a picture's.)
            drop(one);
            assert!(Pixels::new(count, 0).iter().all(|p| *p == 0));
            assert_eq!(Pixels::room(count).len(), count);
        }
    }

    /// What is dropped is not the program's any more: no address of it is mapped.
    #[test]
    #[cfg(target_os = "macos")]
    fn a_picture_that_goes_gives_its_memory_back() {
        unsafe extern "C" {
            fn mach_vm_region_recurse(
                task: u32,
                at: *mut u64,
                size: *mut u64,
                depth: *mut u32,
                info: *mut u32,
                n: *mut u32,
            ) -> i32;
            static mach_task_self_: u32;
        }
        // (Large enough that no other test puts something as large in its place meanwhile.)
        let picture = Pixels::room(100 << 20);
        // One more of its size is kept for the next to use, no more, and goes with the last.
        let (second, third) = (Pixels::room(100 << 20), Pixels::room(100 << 20));
        let (at, last) = (second.as_ptr(), third.as_ptr());
        drop(second);
        drop(third);
        let again = Pixels::room(100 << 20);
        assert!(again.as_ptr() == at && again.as_ptr() != last);
        drop(again);
        let place = picture.as_ptr().addr() as u64 + (200 << 20);
        let there = || {
            let (mut at, mut size, mut depth, mut info, mut n) = (place, 0u64, 0u32, [0u32; 19], 19u32);
            // SAFETY: every pointer is to a variable here; `n` is the room in `info`, in numbers of 32 bits.
            let said =
                unsafe { mach_vm_region_recurse(mach_task_self_, &mut at, &mut size, &mut depth, info.as_mut_ptr(), &mut n) };
            said == 0 && at <= place && size >= 100 << 20
        };
        assert!(there());
        drop(picture);
        assert!(!there());
    }

    #[test]
    fn too_far_behind_is_the_whole_picture() {
        let mut g = Gallery::new(Format::Bgra);
        let canvas = [0u32; 16];
        g.publish(&canvas, (4, 4), 1.0, &[]);
        for _ in 0..HISTORY + 5 {
            g.publish(&canvas, (4, 4), 1.0, &[rect(1, 1, 1, 1)]);
        }
        assert_eq!(g.told(1).expect("newer").dirty, vec![Rect::whole(4, 4)]);
        assert_eq!(g.told(g.number() - 1).expect("newer").dirty, vec![rect(1, 1, 1, 1)]);
        assert_eq!(g.told(g.number() - HISTORY as u64).expect("newer").dirty, vec![rect(1, 1, 1, 1)]);
    }

    #[test]
    fn rectangles_are_joined_and_cover_what_they_were() {
        let many: Vec<Rect> = (0..400).map(|i| rect((i * 37) % 500, (i * 91) % 700, 1 + i % 9, 1 + i % 5)).collect();
        let few = fewer(many.clone(), MAX_DIRTY);
        assert!(!few.is_empty() && few.len() <= MAX_DIRTY);
        for r in &many {
            for (x, y) in [(r.x, r.y), (r.x + r.width - 1, r.y + r.height - 1)] {
                assert!(few.iter().any(|f| x >= f.x && x < f.x + f.width && y >= f.y && y < f.y + f.height), "{r:?} lost");
            }
        }
        assert_eq!(fewer(vec![rect(0, 0, 10, 10), rect(2, 2, 3, 3)], 8), vec![rect(0, 0, 10, 10)]);
        assert_eq!(fewer(vec![rect(3, 3, 2, 2), rect(3, 3, 2, 2)], 1), vec![rect(3, 3, 2, 2)]);
    }

    #[test]
    fn the_opacity_at_a_point() {
        let mut g = Gallery::new(Format::Bgra);
        assert_eq!(g.alpha_at(0.0, 0.0), 0);
        g.publish(&[0x8000_0000, 0, 0, 0xFF00_0000], (2, 2), 2.0, &[]);
        assert_eq!((g.alpha_at(0.0, 0.0), g.alpha_at(0.5, 0.0), g.alpha_at(0.9, 0.9)), (0x80, 0, 0xFF));
        assert_eq!((g.alpha_at(-0.1, 0.0), g.alpha_at(1.0, 0.0), g.alpha_at(f32::NAN, 0.0)), (0, 0, 0));
    }
}
