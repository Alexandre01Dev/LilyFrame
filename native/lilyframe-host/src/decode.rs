//! Raster images a page compiled in the process names (`open_site`: PNG, JPEG, GIF, BMP, WebP, ICO, AVIF), decoded by the
//! system's codecs into straight RGBA, top row first, as a bundle carries them decoded by its writer (the C# host's
//! StbImageSharp). Windows: the Windows Imaging Component (WIC), its COM by hand (a WebP where it has no decoder of one:
//! decode/webp.rs), on a thread of its own in the
//! multithreaded apartment (the window's thread enters no apartment, as FrogLight's video keeps it). macOS: ImageIO.
//! Android: AImageDecoder (API 30). Linux: GdkPixbuf 2 (static PNG and JPEG).

/// The most pixels an image decoded may have (2^26: 256 MB of RGBA while it is decoded, an 8,192 px square): past it,
/// not shown. (It was a canvas's 2^28: a file of 383 bytes then cost 1 GB, 2 GB with the codec's own copy: E1 of
/// site-images' audit.)

// (The compiler's own reader, which sizes a page's pictures; by its file, since the JavaScript bridge has this one so too.)
#[path = "../../lilyframe-compiler/src/avif.rs"]
mod avif;
#[path = "../../lilyframe-compiler/src/exif.rs"]
mod exif;
pub const MAX_PIXELS: u64 = 1 << 26;
/// The longest side an image decoded may have (a canvas's: 32,767 px).
pub const MAX_SIDE: u32 = 32_767;
/// The largest file decoded (`site::read_image` reads 32 MB at most).
pub const MAX_BYTES: usize = 32 << 20;
/// How long a decode may take: past it, the image is not shown (its thread left to end on its own).
pub const MAX_TIME: std::time::Duration = std::time::Duration::from_secs(5);

/// Buffers of pictures decoded and given to the graphics card, kept for the next ones of a film (`keep_buffers`): the system clears
/// each new one, and takes it back, page by page.
static BUFFERS: std::sync::Mutex<Vec<Vec<u8>>> = std::sync::Mutex::new(Vec::new());
static KEPT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// How many buffers are kept from now on (0, as it starts: none).
pub fn keep_buffers(most: usize) {
    KEPT.store(most, std::sync::atomic::Ordering::Relaxed);
}

/// A picture's pixels, not needed any more.
pub(crate) fn done_with(buffer: Vec<u8>) {
    let most = KEPT.load(std::sync::atomic::Ordering::Relaxed);
    if most > 0 && let Ok(mut kept) = BUFFERS.lock() && kept.len() < most {
        kept.push(buffer);
    }
}

/// `length` bytes for a picture's pixels: zeros, or, when every one of them is about to be written (`covered`), what a buffer
/// used before had. None when there is no memory for them.
#[allow(dead_code)]
pub(crate) fn buffer(length: usize, covered: bool) -> Option<Vec<u8>> {
    if covered && KEPT.load(std::sync::atomic::Ordering::Relaxed) > 0 && let Ok(mut kept) = BUFFERS.lock()
        && let Some(at) = kept.iter().position(|b| b.len() == length)
    {
        return Some(kept.swap_remove(at));
    }
    let layout = std::alloc::Layout::array::<u8>(length).ok().filter(|l| l.size() > 0)?;
    // SAFETY: a layout of some bytes; zeros, each a valid `u8`, in an allocation of exactly `length` bytes made as a Vec's is.
    unsafe {
        let at = std::alloc::alloc_zeroed(layout);
        (!at.is_null()).then(|| Vec::from_raw_parts(at, length, length))
    }
}

/// Whether a size may be decoded: within `MAX_SIDE` a side and `MAX_PIXELS` in all, not empty.
pub fn allowed(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && width <= MAX_SIDE && height <= MAX_SIDE && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// The formats decoded, each known by its file's first bytes and by nothing else (not its name, not what the system's
/// codecs would make of it): the system's decoder of that very format is the only one given the file (M1 of
/// site-images' audit: found by content, every codec installed could be reached, a TIFF named t.png was decoded).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Gif,
    Bmp,
    WebP,
    Ico,
    Avif,
}

/// The format a file's signature says, None for any other.
pub fn format(d: &[u8]) -> Option<Format> {
    if d.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Format::Png)
    } else if d.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Format::Jpeg)
    } else if d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a") {
        Some(Format::Gif)
    } else if d.len() >= 12 && &d[..4] == b"RIFF" && &d[8..12] == b"WEBP" {
        Some(Format::WebP)
    } else if d.len() >= 26 && &d[..2] == b"BM" && matches!(le32(d, 14), Some(12 | 40 | 52 | 56 | 64 | 108 | 124)) {
        Some(Format::Bmp)
    } else if d.len() >= 22 && d[..4] == [0, 0, 1, 0] && le16(d, 4).is_some_and(|n| n >= 1) {
        Some(Format::Ico)
    } else if avif::named(d) {
        Some(Format::Avif)
    } else {
        None
    }
}

/// An image's natural size, read from its header: nothing is decoded. None for a file that is none of the formats, or
/// whose header says no size or one past `allowed`.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return None;
    }
    format(bytes)?;
    declared(bytes).filter(|&(w, h)| allowed(w, h))
}

/// How much of a file is read to find its size (`size_of_head`).
pub const HEAD_BYTES: usize = 64 << 10;

/// `size` from the head of a file (its first `HEAD_BYTES`, or all of it when it is shorter) and its whole `length`:
/// the file is not read to say how large its picture is (the check of 61935a0, N3: twenty files of 31 MB, read whole by
/// the thread that paints, held the first frame 0.6 s). `read(at, count)` gives another part of it, asked only for an
/// icon whose first image lies past the head (its header: 32 bytes) and for a JPEG whose frame header does (after
/// metadata longer than the head: the whole file then, `MAX_BYTES` at most).
pub fn size_of_head(head: &[u8], length: u64, read: &mut dyn FnMut(u64, usize) -> Option<Vec<u8>>) -> Option<(u32, u32)> {
    if head.is_empty() || length > MAX_BYTES as u64 {
        return None;
    }
    let whole = head.len() as u64 >= length;
    let found = match format(head)? {
        Format::Ico => {
            let at = le32(head, 18)? as usize;
            if whole || at.checked_add(32)? <= head.len() {
                declared(head)
            } else if (at as u64) < length {
                let image = read(at as u64, 32)?;
                if image.starts_with(b"\x89PNG\r\n\x1a\n") { declared(&image) } else { dib(&image, 0, true) }
            } else {
                None
            }
        }
        Format::Jpeg if !whole => declared(head).or_else(|| read(0, length as usize).and_then(|all| declared(&all))),
        _ => declared(head),
    };
    found.filter(|&(w, h)| allowed(w, h) && (!whole || begun(head)))
}

/// Whether a file goes as far as its picture's data. Blink's decoders give a picture no size before (a PNG's first IDAT, a
/// JPEG's scan, a GIF's first image, a WebP's first frame): an answer cut there is no picture, its img's `error`; one cut
/// after is a picture, drawn as far as it goes. (tests/images/cut.txt: the first length Chromium 152 has a size for.)
fn begun(d: &[u8]) -> bool {
    match format(d) {
        Some(Format::Png) => {
            let mut at = 8;
            while let (Some(length), Some(kind)) = (be32(d, at), d.get(at + 4..at + 8)) {
                if kind == b"IDAT" {
                    return true;
                }
                at = at.saturating_add(12).saturating_add(length as usize).min(d.len());
            }
            false
        }
        Some(Format::Jpeg) => {
            let mut at = 2;
            while let (Some(&[0xFF, marker]), Some(length)) = (d.get(at..at + 2), be16(d, at + 2)) {
                if marker == 0xFF {
                    at += 1;
                    continue;
                }
                at += 2 + length as usize;
                if marker == 0xDA || length < 2 {
                    return marker == 0xDA && at <= d.len();
                }
            }
            false
        }
        Some(Format::Gif) => {
            let table = |flags: u8| if flags & 0x80 != 0 { 6 << (flags & 7) } else { 0 };
            let mut at = 13 + d.get(10).map_or(0, |&flags| table(flags));
            while d.get(at) == Some(&0x21) {
                // An extension: its label, then blocks until an empty one.
                at += 2;
                while let Some(&length) = d.get(at).filter(|&&n| n > 0) {
                    at += 1 + length as usize;
                }
                at += 1;
            }
            d.get(at) == Some(&0x2C) && at + 9 <= d.len()
        }
        Some(Format::WebP) => {
            let mut at = 12;
            while let (Some(kind), Some(length)) = (d.get(at..at + 4), le32(d, at + 4)) {
                if matches!(kind, b"VP8 " | b"VP8L" | b"ALPH" | b"ANMF") {
                    return true;
                }
                at = at.saturating_add(8).saturating_add(length as usize).saturating_add(length as usize & 1).min(d.len());
            }
            false
        }
        Some(Format::Bmp) => le32(d, 14).is_some_and(|header| 14 + u64::from(header) <= d.len() as u64),
        _ => true,
    }
}

/// An image's pixels: width, height and straight RGBA (top row first); None for a file that is none of the formats
/// (`format`), an empty or truncated file, a file past `MAX_BYTES`, a size past `allowed` (refused by its header before
/// anything is allocated: a decompression bomb's tiny file declaring 65,535 by 65,535; a header that says no size is
/// refused too), what the system's decoder of that format cannot decode, or a decode past `MAX_TIME`. Only the first
/// frame of an animated GIF, of an icon's images. On a thread of its own, waited for `MAX_TIME`: for a caller that
/// may be in an apartment (the image store decodes on its workers with `decode_here`; FrogLight's window icons with
/// this).
pub fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    size(bytes)?;
    platform::decode(bytes, format(bytes)?)
}

/// `decode` on the calling thread, however long it takes: for a worker made to decode (the image store's, which
/// counts its workers until each ends: a slow decode keeps its place, so that they cannot pile up). The thread must be
/// in no apartment of its own (a new thread).
pub fn decode_here(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    size(bytes)?;
    platform::decode_here(bytes, format(bytes)?)
}

// ---- Animated GIF, WebP and PNG: every frame composed onto the image's canvas, as Chromium plays them (Blink's
// BitmapImage over its ImageDecoder: each frame's delay, disposal and blending, its loop count). ----

/// The most pixels the composed frames of one animated image may hold together (2^24: 64 MB of RGBA, a 400 px square's
/// 104 frames, Discord's splash being 64). Past it, the frames decoded so far are played and the rest left out (Blink
/// decodes lazily within a cache; a host that keeps every frame for its loop keeps a bounded number instead). A canvas
/// larger than the bound is shown still (its first frame).
pub const MAX_ANIMATION_PIXELS: u64 = 1 << 24;
/// How long an animation's frames are decoded for: those decoded by then are played (the image's decode is waited
/// for `MAX_TIME` only, past which nothing at all would show).
pub const MAX_ANIMATION_TIME: std::time::Duration = std::time::Duration::from_secs(2);

/// An image's frames, each a full canvas (`width` by `height`, straight RGBA, top row first) with how long it shows.
/// A still image is one frame. `plays`: how many times the frames run (None: for ever), the last frame kept after.
/// `F`: a frame as its caller keeps it (`decode_frames_to`), its pixels unless told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Animation<F = Vec<u8>> {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<F>,
    /// Each frame's delay in ms, Blink's clamp applied (`frame_delay`).
    pub delays: Vec<u32>,
    pub plays: Option<u32>,
}

impl<F> Animation<F> {
    /// Whether it has more than one frame to show.
    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    /// The frame shown `elapsed` ms after the animation started, and when the next frame comes (ms after its start;
    /// None once the last play has ended: its last frame stays).
    pub fn frame_at(&self, elapsed: f64) -> (usize, Option<f64>) {
        let total: f64 = self.delays.iter().map(|&d| f64::from(d)).sum();
        // (By its delays, one a frame: its frames may be kept elsewhere, `images::Animated`.)
        let count = self.delays.len();
        if count < 2 || total <= 0.0 {
            return (0, None);
        }
        let elapsed = elapsed.max(0.0);
        let cycle = (elapsed / total).floor();
        if let Some(plays) = self.plays
            && cycle >= f64::from(plays)
        {
            return (count - 1, None);
        }
        let mut at = cycle * total;
        for (i, &d) in self.delays.iter().enumerate() {
            at += f64::from(d);
            if elapsed < at {
                return (i, Some(at));
            }
        }
        (count - 1, Some(at))
    }
}

/// A frame's delay as Blink keeps it: one of 10 ms or less shows 100 ms (`ImageDecoder::FrameDurationAtIndex`, after
/// Firefox: "annoying ads" asking for frames as fast as they can); any other as the file says.
pub fn frame_delay(ms: u32) -> u32 {
    if ms <= 10 { 100 } else { ms }
}

/// An image's frames: `decode_here` for a still one (its only frame); every frame of an animated GIF, WebP or PNG
/// composed (within `MAX_ANIMATION_PIXELS`). None as `decode_here`. On the calling thread (a worker made to decode).
pub fn decode_frames_here(bytes: &[u8]) -> Option<Animation> {
    decode_frames_to(bytes, &|_, _, rgba| rgba)
}

/// `decode_frames_here`, each frame given to `keep` with its size as soon as it is composed: made smaller or put out of
/// memory before the next one is made, where all of them together would be tens of megabytes at once.
pub fn decode_frames_to<F>(bytes: &[u8], keep: &dyn Fn(u32, u32, Vec<u8>) -> F) -> Option<Animation<F>> {
    size(bytes)?;
    let format = format(bytes)?;
    let several = |l: &Layout| l.frames.len() > 1;
    let animated = match format {
        Format::Gif => gif_layout(bytes).filter(several).and_then(|l| gif_animation(bytes, &l, keep)),
        Format::WebP => webp_layout(bytes).filter(several).and_then(|l| webp_animation(bytes, &l, keep)),
        Format::Png => png_layout(bytes).filter(several).and_then(|l| png_animation(bytes, &l, keep)),
        _ => None,
    };
    if let Some(animation) = animated {
        return Some(animation);
    }
    // (A photograph by a reader made for them, where there is one; what it is not given, or refuses, by the system's codec.)
    #[cfg(target_os = "macos")]
    let read = if format == Format::Jpeg { jpeg::open(bytes) } else { None };
    #[cfg(not(target_os = "macos"))]
    let read = None;
    let (width, height, rgba) = read.or_else(|| platform::decode_here(bytes, format))?;
    Some(Animation { width, height, frames: vec![keep(width, height, rgba)], delays: vec![0], plays: Some(1) })
}

/// What is done with a frame's area once its time is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposal {
    /// Left as it is: the next frame drawn over it.
    Keep,
    /// Cleared to transparent (a GIF's "restore to background", which browsers draw transparent; WebP's dispose bit).
    Background,
    /// The canvas put back as it was before the frame (a GIF's "restore to previous").
    Previous,
}

/// One frame of an animated file, as its container places it on the canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
    /// As the file says (ms), before `frame_delay`.
    pub delay: u32,
    pub disposal: Disposal,
    /// Drawn over what is there (its alpha blended); else its pixels replace the area's (WebP's "do not blend", a PNG's
    /// "source").
    pub blend: bool,
    /// The palette's colour that draws nothing (a GIF's).
    pub transparent: Option<u8>,
    /// A WebP frame's bitstream (its ALPH, VP8 or VP8L chunks); a GIF's from its image descriptor to its data's end; the
    /// chunks between a PNG frame's control chunk and the next.
    pub data: std::ops::Range<usize>,
}

/// An animated file's layout: its canvas, its frames, how many times they play (None: for ever).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Placement>,
    pub plays: Option<u32>,
}

/// Frames composed onto a canvas one after another, each kept whole.
struct Composer<'a, F> {
    keep: &'a dyn Fn(u32, u32, Vec<u8>) -> F,
    width: u32,
    height: u32,
    canvas: Vec<u8>,
    animation: Animation<F>,
    started: std::time::Instant,
}

impl<'a, F> Composer<'a, F> {
    fn new(layout: &Layout, keep: &'a dyn Fn(u32, u32, Vec<u8>) -> F) -> Option<Self> {
        let Layout { width, height, plays, .. } = *layout;
        if !allowed(width, height) || u64::from(width) * u64::from(height) * 2 > MAX_ANIMATION_PIXELS {
            return None;
        }
        let length = width as usize * height as usize * 4;
        let mut canvas = Vec::new();
        canvas.try_reserve_exact(length).ok()?;
        canvas.resize(length, 0);
        let animation = Animation { width, height, frames: Vec::new(), delays: Vec::new(), plays };
        Some(Composer { keep, width, height, canvas, animation, started: std::time::Instant::now() })
    }

    /// Whether one more frame stays within `MAX_ANIMATION_PIXELS` and `MAX_ANIMATION_TIME`.
    fn has_room(&self) -> bool {
        (self.animation.frames.len() as u64 + 1) * u64::from(self.width) * u64::from(self.height) <= MAX_ANIMATION_PIXELS
            && self.started.elapsed() < MAX_ANIMATION_TIME
    }

    /// A frame's pixels (`w` by `h`) drawn where `place` says (cut to the canvas), the canvas kept as a frame, then its
    /// area disposed of.
    fn add(&mut self, place: &Placement, w: u32, h: u32, rgba: &[u8]) -> Option<()> {
        if rgba.len() != w as usize * h as usize * 4 {
            return None;
        }
        let before = (place.disposal == Disposal::Previous).then(|| self.canvas.clone());
        let (cw, ch) = (self.width as usize, self.height as usize);
        let (left, top) = (place.left as usize, place.top as usize);
        let right = (left + w as usize).min(cw);
        let bottom = (top + h as usize).min(ch);
        for y in top..bottom {
            for x in left..right {
                let s = ((y - top) * w as usize + (x - left)) * 4;
                let d = (y * cw + x) * 4;
                let src = &rgba[s..s + 4];
                let dst = &mut self.canvas[d..d + 4];
                if !place.blend || src[3] == 255 {
                    dst.copy_from_slice(src);
                } else if src[3] != 0 {
                    over(src, dst);
                }
            }
        }
        let mut frame = Vec::new();
        frame.try_reserve_exact(self.canvas.len()).ok()?;
        frame.extend_from_slice(&self.canvas);
        self.animation.frames.push((self.keep)(self.width, self.height, frame));
        self.animation.delays.push(frame_delay(place.delay));
        match (place.disposal, before) {
            (Disposal::Previous, Some(before)) => self.canvas = before,
            (Disposal::Background, _) => {
                let right = (place.left as usize + place.width as usize).min(cw);
                let bottom = (place.top as usize + place.height as usize).min(ch);
                for y in top.min(ch)..bottom {
                    self.canvas[(y * cw + left.min(cw)) * 4..(y * cw + right) * 4].fill(0);
                }
            }
            _ => {}
        }
        Some(())
    }

    fn finish(self) -> Option<Animation<F>> {
        (self.animation.frames.len() > 1).then_some(self.animation)
    }
}

/// `src` drawn over `dst`, both straight RGBA (Porter-Duff source-over).
fn over(src: &[u8], dst: &mut [u8]) {
    let sa = f32::from(src[3]) / 255.0;
    let da = f32::from(dst[3]) / 255.0 * (1.0 - sa);
    let a = sa + da;
    if a <= 0.0 {
        dst.fill(0);
        return;
    }
    for c in 0..3 {
        dst[c] = ((f32::from(src[c]) * sa + f32::from(dst[c]) * da) / a).round().clamp(0.0, 255.0) as u8;
    }
    dst[3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
}

/// A sequence of GIF data sub-blocks from `at`: where it ends (past its terminator).
fn gif_sub_blocks(d: &[u8], mut at: usize) -> Option<usize> {
    loop {
        let n = *d.get(at)? as usize;
        at += 1 + n;
        if n == 0 {
            return Some(at);
        }
    }
}

/// A GIF's frames read from its blocks (nothing decoded): each image descriptor's place and the graphic control
/// extension before it (delay, disposal), the NETSCAPE2.0 loop count (absent: played once; 0: for ever; n: n more
/// times, Blink's repetition count). A file cut short keeps the frames whose data it holds.
pub fn gif_layout(d: &[u8]) -> Option<Layout> {
    if !(d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a")) {
        return None;
    }
    let (width, height) = (le16(d, 6)?, le16(d, 8)?);
    let flags = *d.get(10)?;
    let mut at = 13 + if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    let mut frames = Vec::new();
    let mut plays = Some(1);
    let mut control: Option<(u32, Disposal, Option<u8>)> = None;
    while let Some(&block) = d.get(at) {
        match block {
            0x21 => {
                let label = *d.get(at + 1)?;
                if label == 0xF9 && *d.get(at + 2)? >= 4 {
                    let packed = *d.get(at + 3)?;
                    let delay = le16(d, at + 4)? * 10;
                    let disposal = match (packed >> 2) & 7 {
                        2 => Disposal::Background,
                        3 => Disposal::Previous,
                        _ => Disposal::Keep,
                    };
                    let transparent = if packed & 1 != 0 { Some(*d.get(at + 6)?) } else { None };
                    control = Some((delay, disposal, transparent));
                } else if label == 0xFF
                    && *d.get(at + 2)? == 11
                    && matches!(d.get(at + 3..at + 14), Some(b"NETSCAPE2.0" | b"ANIMEXTS1.0"))
                    && *d.get(at + 14)? >= 3
                    && *d.get(at + 15)? == 1
                {
                    let loops = le16(d, at + 16)?;
                    plays = if loops == 0 { None } else { Some(loops + 1) };
                }
                at = gif_sub_blocks(d, at + 2)?;
            }
            0x2C => {
                let (left, top, w, h) = (le16(d, at + 1)?, le16(d, at + 3)?, le16(d, at + 5)?, le16(d, at + 7)?);
                let packed = *d.get(at + 9)?;
                let local = if packed & 0x80 != 0 { 3 << ((packed & 7) + 1) } else { 0 };
                // (The LZW minimum code size, then the image's data.)
                let Some(end) = gif_sub_blocks(d, at + 10 + local + 1) else { break };
                let (delay, disposal, transparent) = control.take().unwrap_or((0, Disposal::Keep, None));
                frames.push(Placement { left, top, width: w, height: h, delay, disposal, blend: true, transparent, data: at..end });
                at = end;
            }
            _ => break,
        }
    }
    Some(Layout { width, height, frames, plays })
}

/// A GIF frame's pixels: its own area, transparent where its control extension says and where its data stops short.
/// None for an area past what an animation may hold. (ImageIO gives a file's frames already composed, by rules of its
/// own, and the other systems none at all: read here, as the layout is.)
#[cfg(any(not(windows), test))]
fn gif_frame(d: &[u8], place: &Placement) -> Option<Vec<u8>> {
    let (w, h) = (place.width as usize, place.height as usize);
    if !allowed(place.width, place.height) || (w * h) as u64 > MAX_ANIMATION_PIXELS {
        return None;
    }
    let palette = |flags: u8, from: usize| if flags & 0x80 != 0 { d.get(from..from + (3 << ((flags & 7) + 1))) } else { Some(&[][..]) };
    let descriptor = place.data.start;
    let flags = *d.get(descriptor + 9)?;
    let own = palette(flags, descriptor + 10)?;
    let colours = if own.is_empty() { palette(*d.get(10)?, 13)? } else { own };
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(w * h * 4).ok()?;
    rgba.resize(w * h * 4, 0);
    // Its rows in order, or every eighth, then those between, in four passes.
    let passes: &[(usize, usize)] = if flags & 0x40 != 0 { &[(0, 8), (4, 8), (2, 4), (1, 2)] } else { &[(0, 1)] };
    let mut rows = passes.iter().flat_map(|&(from, step)| (from..h).step_by(step));
    let mut row = rows.next()?;
    let mut x = 0;
    gif_indices(d, descriptor + 10 + own.len(), &mut |index| {
        if x == w {
            let Some(next) = rows.next() else { return false };
            (row, x) = (next, 0);
        }
        if place.transparent != Some(index)
            && let Some(c) = colours.get(usize::from(index) * 3..usize::from(index) * 3 + 3)
        {
            let at = (row * w + x) * 4;
            rgba[at..at + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
        x += 1;
        true
    });
    Some(rgba)
}

/// The palette indices of a GIF's image data (its LZW code size at `at`, then its sub-blocks) given to `put`, until it
/// wants no more, the data ends, or a code means nothing.
#[cfg(any(not(windows), test))]
fn gif_indices(d: &[u8], at: usize, put: &mut dyn FnMut(u8) -> bool) {
    const CODES: usize = 1 << 12;
    let Some(least) = d.get(at).copied().map(u32::from).filter(|n| (1..=8).contains(n)) else { return };
    let clear = 1usize << least;
    let (mut before, mut last) = (vec![0u16; CODES], vec![0u8; CODES]);
    let (mut next, mut width) = (clear + 2, least + 1);
    let mut previous: Option<usize> = None;
    let mut text = Vec::with_capacity(CODES);
    let (mut held, mut bits) = (0u32, 0u32);
    let mut block = at + 1;
    while let Some(&n) = d.get(block).filter(|n| **n > 0) {
        let end = (block + 1 + usize::from(n)).min(d.len());
        for &byte in &d[block + 1..end] {
            held |= u32::from(byte) << bits;
            bits += 8;
            while bits >= width {
                let code = (held & ((1 << width) - 1)) as usize;
                held >>= width;
                bits -= width;
                if code == clear {
                    (next, width, previous) = (clear + 2, least + 1, None);
                    continue;
                }
                // (The end's code; one not made yet, but for the next one to be: a file that is wrong.)
                if code == clear + 1 || code > next || (previous.is_none() || next == CODES) && code >= next {
                    return;
                }
                // The code's text from its end: one being made is the text before it, then that text's first index.
                text.clear();
                let mut c = code;
                if code == next {
                    text.push(0);
                    let Some(p) = previous else { return };
                    c = p;
                }
                while c >= clear {
                    text.push(last[c]);
                    c = usize::from(before[c]);
                }
                let first = c as u8;
                text.push(first);
                if code == next {
                    text[0] = first;
                }
                if let Some(p) = previous
                    && next < CODES
                {
                    (before[next], last[next]) = (p as u16, first);
                    next += 1;
                    if next == 1 << width && width < 12 {
                        width += 1;
                    }
                }
                previous = Some(code);
                if !text.iter().rev().all(|&index| put(index)) {
                    return;
                }
            }
        }
        block = end;
    }
}

/// An animated GIF composed: each frame's pixels (its own area, transparent where its palette says) drawn over the
/// canvas. None when no frame could be read (the caller shows the first as a still image's).
#[cfg(not(windows))]
fn gif_animation<F>(bytes: &[u8], layout: &Layout, keep: &dyn Fn(u32, u32, Vec<u8>) -> F) -> Option<Animation<F>> {
    let mut composer = Composer::new(layout, keep)?;
    for place in &layout.frames {
        if !composer.has_room() {
            break;
        }
        let Some(rgba) = gif_frame(bytes, place) else { break };
        composer.add(place, place.width, place.height, &rgba)?;
    }
    composer.finish()
}

/// The same by Windows' decoder.
#[cfg(windows)]
fn gif_animation<F>(bytes: &[u8], layout: &Layout, keep: &dyn Fn(u32, u32, Vec<u8>) -> F) -> Option<Animation<F>> {
    let mut composer = Composer::new(layout, keep)?;
    let mut failed = false;
    let decoded = platform::frames_here(bytes, Format::Gif, layout.frames.len(), &mut |i, w, h, rgba| {
        if !composer.has_room() {
            return false;
        }
        let place = &layout.frames[i];
        if composer.add(place, w, h, &rgba).is_none() {
            failed = true;
            return false;
        }
        true
    });
    if !decoded || (failed && composer.animation.frames.is_empty()) {
        return None;
    }
    composer.finish()
}

/// A WebP's frames read from its chunks (nothing decoded): VP8X's canvas, ANIM's loop count (0: for ever; n: played n
/// times, Skia's repetition count n - 1), each ANMF's place, duration, blending and disposal and its bitstream. None
/// for a WebP that is not animated (VP8X's animation flag).
pub fn webp_layout(d: &[u8]) -> Option<Layout> {
    if d.len() < 30 || &d[..4] != b"RIFF" || &d[8..12] != b"WEBP" || &d[12..16] != b"VP8X" || d[20] & 0x02 == 0 {
        return None;
    }
    let (width, height) = (le24(d, 24)? + 1, le24(d, 27)? + 1);
    let end = d.len().min((le32(d, 4)? as usize).saturating_add(8));
    let mut at = 12;
    let mut frames = Vec::new();
    let mut plays = None;
    while at + 8 <= end {
        let size = le32(d, at + 4)? as usize;
        let body = at + 8;
        let Some(next) = body.checked_add(size).filter(|&n| n <= end) else { break };
        match &d[at..at + 4] {
            b"ANIM" if size >= 6 => {
                let loops = le16(d, body + 4)?;
                plays = (loops != 0).then_some(loops);
            }
            b"ANMF" if size >= 16 => {
                let flags = d[body + 15];
                frames.push(Placement {
                    left: le24(d, body)? * 2,
                    top: le24(d, body + 3)? * 2,
                    width: le24(d, body + 6)? + 1,
                    height: le24(d, body + 9)? + 1,
                    delay: le24(d, body + 12)?,
                    disposal: if flags & 1 != 0 { Disposal::Background } else { Disposal::Keep },
                    blend: flags & 2 == 0,
                    transparent: None,
                    data: body + 16..next,
                });
            }
            _ => {}
        }
        at = next + (size & 1);
    }
    Some(Layout { width, height, frames, plays })
}

/// A WebP frame's bitstream as a still WebP of its own (a VP8X header first when it has an ALPH chunk, whose alpha a
/// lone VP8 chunk cannot say).
pub fn webp_still(data: &[u8], width: u32, height: u32) -> Vec<u8> {
    let alpha = data.starts_with(b"ALPH");
    let mut body = Vec::with_capacity(data.len() + 32);
    body.extend_from_slice(b"WEBP");
    if alpha {
        body.extend_from_slice(b"VP8X");
        body.extend_from_slice(&10u32.to_le_bytes());
        body.extend_from_slice(&[0x10, 0, 0, 0]);
        body.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
        body.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
    }
    body.extend_from_slice(data);
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

/// An animated WebP composed: each frame's bitstream decoded as a still WebP by the system's decoder (Windows' WebP
/// codec gives an animated file's frames already composed, by rules of its own: each is decoded here instead, and
/// composed by the format's), then drawn by its blending and disposed of by its disposal.
fn webp_animation<F>(bytes: &[u8], layout: &Layout, keep: &dyn Fn(u32, u32, Vec<u8>) -> F) -> Option<Animation<F>> {
    let mut composer = Composer::new(layout, keep)?;
    for place in &layout.frames {
        if !composer.has_room() {
            break;
        }
        let still = webp_still(bytes.get(place.data.clone())?, place.width, place.height);
        let Some((w, h, rgba)) = platform::decode_here(&still, Format::WebP) else { break };
        if (w, h) != (place.width, place.height) || composer.add(place, w, h, &rgba).is_none() {
            break;
        }
    }
    composer.finish()
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// A PNG's chunks from `at`, each its name and its data's place; until one is cut short.
fn png_chunks(d: &[u8], mut at: usize) -> impl Iterator<Item = ([u8; 4], std::ops::Range<usize>)> + '_ {
    std::iter::from_fn(move || {
        let from = at + 8;
        let to = from.checked_add(be32(d, at)? as usize)?;
        let name = d.get(at + 4..from)?.try_into().ok()?;
        // (Its checksum after it.)
        at = to.checked_add(4)?;
        (at <= d.len()).then_some((name, from..to))
    })
}

/// An animated PNG's frames read from its chunks (nothing decoded): acTL's plays (0: for ever), each fcTL's place,
/// delay, disposal and blending. The picture before the first fcTL is for readers that play none: not a frame.
pub fn png_layout(d: &[u8]) -> Option<Layout> {
    if !d.starts_with(PNG) {
        return None;
    }
    let mut chunks = png_chunks(d, PNG.len());
    let (_, header) = chunks.next().filter(|(name, data)| name == b"IHDR" && data.len() == 13)?;
    let (width, height) = (be32(d, header.start)?, be32(d, header.start + 4)?);
    let mut plays = None;
    let mut animated = false;
    let mut frames: Vec<Placement> = Vec::new();
    for (name, data) in chunks {
        let at = data.start;
        match &name {
            b"acTL" if data.len() == 8 && frames.is_empty() => {
                animated = true;
                plays = be32(d, at + 4).filter(|&n| n > 0);
            }
            // (A still one is left at its picture, however large it is.)
            b"IDAT" if !animated => return None,
            b"fcTL" if data.len() == 26 => {
                let word = |from: usize| u32::from(d[at + from]) << 8 | u32::from(d[at + from + 1]);
                let (w, h, left, top) = (be32(d, at + 4)?, be32(d, at + 8)?, be32(d, at + 12)?, be32(d, at + 16)?);
                if left.checked_add(w)? > width || top.checked_add(h)? > height {
                    break;
                }
                let parts = if word(22) == 0 { 100 } else { word(22) };
                let disposal = match d[at + 24] {
                    1 => Disposal::Background,
                    2 => Disposal::Previous,
                    _ => Disposal::Keep,
                };
                let data = data.end + 4..data.end + 4;
                let blend = d[at + 25] == 1;
                frames.push(Placement { left, top, width: w, height: h, delay: word(20) * 1000 / parts, disposal, blend, transparent: None, data });
            }
            b"IDAT" | b"fdAT" => {
                if let Some(frame) = frames.last_mut() {
                    frame.data.end = data.end + 4;
                }
            }
            _ => {}
        }
    }
    // (One whose data never came.)
    frames.retain(|f| !f.data.is_empty());
    animated.then_some(Layout { width, height, frames, plays })
}

/// One frame of an animated PNG as a still PNG of its own: the file's header at the frame's size, what the file says of
/// its colours, the frame's data.
fn png_still(d: &[u8], place: &Placement) -> Option<Vec<u8>> {
    const CRC: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let (mut c, mut bit) = (i as u32, 0);
            while bit < 8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                bit += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    let mut out = Vec::with_capacity(place.data.len() + 1024);
    out.extend_from_slice(PNG);
    let mut chunk = |name: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let from = out.len();
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        let crc = !out[from..].iter().fold(!0u32, |c, &b| CRC[((c ^ u32::from(b)) & 255) as usize] ^ (c >> 8));
        out.extend_from_slice(&crc.to_be_bytes());
    };
    for (name, data) in png_chunks(d, PNG.len()) {
        match &name {
            b"IHDR" => {
                let mut header = d[data].to_vec();
                header.get_mut(..4)?.copy_from_slice(&place.width.to_be_bytes());
                header.get_mut(4..8)?.copy_from_slice(&place.height.to_be_bytes());
                chunk(&name, &header);
            }
            b"PLTE" | b"tRNS" | b"gAMA" | b"cHRM" | b"sRGB" | b"iCCP" | b"sBIT" | b"cICP" => chunk(&name, &d[data]),
            b"IDAT" => break,
            _ => {}
        }
    }
    for (name, data) in png_chunks(d.get(..place.data.end)?, place.data.start) {
        match &name {
            b"IDAT" => chunk(&name, &d[data]),
            // (Its place among the frames' chunks first.)
            b"fdAT" => chunk(b"IDAT", d[data].get(4..)?),
            _ => {}
        }
    }
    chunk(b"IEND", &[]);
    Some(out)
}

/// An animated PNG composed: each frame decoded as a still PNG by the system's decoder, as an animated WebP's.
fn png_animation<F>(bytes: &[u8], layout: &Layout, keep: &dyn Fn(u32, u32, Vec<u8>) -> F) -> Option<Animation<F>> {
    let mut composer = Composer::new(layout, keep)?;
    for place in &layout.frames {
        if !composer.has_room() || !allowed(place.width, place.height) {
            break;
        }
        let Some((w, h, rgba)) = platform::decode_here(&png_still(bytes, place)?, Format::Png) else { break };
        if (w, h) != (place.width, place.height) || composer.add(place, w, h, &rgba).is_none() {
            break;
        }
    }
    composer.finish()
}

// ---- As Chromium shows an image: turned by its EXIF orientation, its alpha rounded as Blink keeps it. (The JS bridge
// compiles this file too, `#[path]` in its src/image/mod.rs: canvases draw images by these same rules.) ----

/// What an image's bytes say before it is decoded: its format, its size as it shows (its header's, the sides swapped
/// for an orientation of 5 to 8: Blink's naturalWidth, `DensityCorrectedNaturalSize` and `Image::Size` respecting
/// orientation) and its EXIF orientation (1 to 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub orientation: u8,
}

/// `Info` of a whole file; None as `size`.
pub fn info(bytes: &[u8]) -> Option<Info> {
    let (w, h) = size(bytes)?;
    let orientation = orientation(bytes);
    let (width, height) = turned((w, h), orientation);
    Some(Info { format: format(bytes)?, width, height, orientation })
}

/// A size as it shows with an EXIF orientation: its sides swapped for 5 to 8 (those turn it a quarter).
pub fn turned((width, height): (u32, u32), orientation: u8) -> (u32, u32) {
    if (5..=8).contains(&orientation) { (height, width) } else { (width, height) }
}

/// The EXIF orientation an image carries, 1 to 8 (`exif::orientation`); a file's head tells it as the whole file does.
pub fn orientation(bytes: &[u8]) -> u8 {
    exif::orientation(bytes)
}

/// A decoded picture (`decode`) as it shows with an EXIF `orientation`: two copies of it only while it is turned.
pub fn as_shown((width, height, rgba): (u32, u32, Vec<u8>), orientation: u8) -> (u32, u32, Vec<u8>) {
    if orientation == 1 {
        return (width, height, rgba);
    }
    let mut shown = vec![0; rgba.len()];
    if !orient_into(&rgba, width, height, orientation, &mut shown) {
        return (width, height, rgba);
    }
    let (width, height) = turned((width, height), orientation);
    (width, height, shown)
}

/// `src`, `width` x `height` RGBA pixels, as they show with an EXIF `orientation`, into `dst` (of the turned size:
/// `turned`); false, and nothing written, when the lengths are not those. The pixel of `dst` at (x, y) is the source's
/// at: 1 (x, y), 2 (W-1-x, y), 3 (W-1-x, H-1-y), 4 (x, H-1-y), 5 (y, x), 6 (y, H-1-x), 7 (W-1-y, H-1-x), 8 (W-1-y, x),
/// W and H the source's sides (the EXIF table's; 6 and 8 as ImageIO turns a thumbnail made with its transform).
pub fn orient_into(src: &[u8], width: u32, height: u32, orientation: u8, dst: &mut [u8]) -> bool {
    let (w, h) = (width as usize, height as usize);
    let Some(n) = w.checked_mul(h).and_then(|n| n.checked_mul(4)) else { return false };
    if src.len() != n || dst.len() != n {
        return false;
    }
    if !(2..=8).contains(&orientation) {
        dst.copy_from_slice(src);
        return true;
    }
    let (dw, dh) = turned((width, height), orientation);
    let (dw, dh) = (dw as usize, dh as usize);
    // By blocks: turned a quarter, a row is a column of the source, whose pixels are a whole row apart.
    const BLOCK: usize = 32;
    for (top, left) in (0..dh).step_by(BLOCK).flat_map(|top| (0..dw).step_by(BLOCK).map(move |left| (top, left))) {
        for y in top..(top + BLOCK).min(dh) {
            for x in left..(left + BLOCK).min(dw) {
                let (sx, sy) = match orientation {
                    2 => (w - 1 - x, y),
                    3 => (w - 1 - x, h - 1 - y),
                    4 => (x, h - 1 - y),
                    5 => (y, x),
                    6 => (y, h - 1 - x),
                    7 => (w - 1 - y, h - 1 - x),
                    _ => (w - 1 - y, x),
                };
                let (from, to) = ((sy * w + sx) * 4, (y * dw + x) * 4);
                dst[to..to + 4].copy_from_slice(&src[from..from + 4]);
            }
        }
    }
    true
}

/// Straight RGBA made what Chromium gives back of it: Blink keeps an image premultiplied (ImageFrame's
/// SetRGBAPremultiply: c·a·257 + 257·128, shifted 16), and getImageData unpremultiplies it (round(p·255/a)); a
/// transparent pixel is 0, 0, 0, 0. What macOS's decoder gives already (it decodes premultiplied, `decode`), and the
/// same once more (it changes nothing then); Windows' straight colours made the same.
pub fn canonical(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = u32::from(px[3]);
        if a == 255 {
            continue;
        }
        for c in &mut px[..3] {
            *c = if a == 0 {
                0
            } else {
                let premultiplied = (u32::from(*c) * a * 257 + 257 * 128) >> 16;
                ((premultiplied * 255 + a / 2) / a).min(255) as u8
            };
        }
    }
}

fn be16(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?])))
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*d.get(at)?, *d.get(at + 1)?, *d.get(at + 2)?, *d.get(at + 3)?]))
}

fn le16(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes([*d.get(at)?, *d.get(at + 1)?])))
}

fn le32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*d.get(at)?, *d.get(at + 1)?, *d.get(at + 2)?, *d.get(at + 3)?]))
}

fn le24(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*d.get(at)?, *d.get(at + 1)?, *d.get(at + 2)?, 0]))
}

/// The size a BMP's information header says, from where it starts (a BITMAPCOREHEADER's 16 bits, else 32, the height
/// negative for a top-down one); `halved`: an icon's, whose height counts its mask's rows too.
fn dib(d: &[u8], at: usize, halved: bool) -> Option<(u32, u32)> {
    if le32(d, at)? == 12 {
        return Some((le16(d, at + 4)?, le16(d, at + 6)?));
    }
    let (w, h) = (le32(d, at + 4)? as i32, le32(d, at + 8)? as i32);
    let h = h.unsigned_abs();
    Some((u32::try_from(w).ok()?, if halved { h / 2 } else { h }))
}

/// The size a file's header declares (read before the system's decoder is given the file): a PNG's IHDR, a GIF's
/// screen, a JPEG's first frame, a BMP's information header, a WebP's first chunk (VP8X's canvas, VP8's or VP8L's
/// picture), an icon's first image (a PNG's or a BMP's header where its directory says it is). None for another format
/// or a header that says none. (The system's frame is checked again once it has read it.)
fn declared(d: &[u8]) -> Option<(u32, u32)> {
    if d.starts_with(b"\x89PNG\r\n\x1a\n") {
        // Its first chunk is the header, 13 bytes long.
        if d.get(8..16)? != b"\0\0\0\x0dIHDR" {
            return None;
        }
        return Some((be32(d, 16)?, be32(d, 20)?));
    }
    if d.starts_with(b"BM") {
        return dib(d, 14, false);
    }
    if d.len() >= 12 && &d[..4] == b"RIFF" && &d[8..12] == b"WEBP" {
        return match d.get(12..16)? {
            b"VP8X" => Some((le24(d, 24)? + 1, le24(d, 27)? + 1)),
            b"VP8 " if d.get(23..26)? == [0x9D, 0x01, 0x2A] => Some((le16(d, 26)? & 0x3FFF, le16(d, 28)? & 0x3FFF)),
            b"VP8L" if *d.get(20)? == 0x2F => {
                let bits = le32(d, 21)?;
                Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1))
            }
            _ => None,
        };
    }
    if d.len() >= 22 && d[..4] == [0, 0, 1, 0] {
        // The first image of its directory: where its bytes are, a PNG file or a BMP's information header.
        let at = le32(d, 18)? as usize;
        let image = d.get(at..)?;
        if image.starts_with(b"\x89PNG\r\n\x1a\n") {
            return declared(image);
        }
        return dib(image, 0, true);
    }
    if d.starts_with(b"GIF8") {
        return Some((le16(d, 6)?, le16(d, 8)?));
    }
    if avif::named(d) {
        return avif::size(d);
    }
    if d.starts_with(&[0xFF, 0xD8]) {
        // The first frame header (SOF0 to SOF15 but DHT, JPG and DAC), segment by segment.
        let mut i = 2;
        while i + 4 <= d.len() {
            if d[i] != 0xFF {
                return None;
            }
            let marker = d[i + 1];
            if marker == 0xFF {
                i += 1;
                continue;
            }
            let length = be16(d, i + 2)? as usize;
            if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
                return Some((be16(d, i + 7)?, be16(d, i + 5)?));
            }
            if length < 2 {
                return None;
            }
            i += 2 + length;
        }
    }
    None
}

#[cfg(target_os = "macos")]
#[path = "decode/jpeg.rs"]
pub(crate) mod jpeg;

#[cfg(windows)]
#[path = "decode/webp.rs"]
mod webp;

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);

    const CLSID_WIC_IMAGING_FACTORY: Guid = Guid(0xcacaf262, 0x9370, 0x4615, [0xa1, 0x3b, 0x9f, 0x55, 0x39, 0xda, 0x4c, 0x0a]);
    const IID_IWIC_IMAGING_FACTORY: Guid = Guid(0xec5ec8a9, 0xc395, 0x4314, [0x9c, 0x77, 0x54, 0xd7, 0xa9, 0x35, 0xff, 0x70]);
    /// GUID_WICPixelFormat32bppRGBA: straight (not premultiplied) R, G, B, A bytes.
    const PIXEL_FORMAT_32BPP_RGBA: Guid = Guid(0xf5c7ad2d, 0x6a8d, 0x43dd, [0xa7, 0xa8, 0xa2, 0x99, 0x35, 0x26, 0x1a, 0xe9]);
    /// GUID_ContainerFormat*: the system's decoder of one format (wincodec.h).
    fn container(format: super::Format) -> Guid {
        use super::Format::*;
        match format {
            Png => Guid(0x1b7cfaf4, 0x713f, 0x473c, [0xbb, 0xcd, 0x61, 0x37, 0x42, 0x5f, 0xae, 0xaf]),
            Jpeg => Guid(0x19e4a5aa, 0x5662, 0x4fc5, [0xa0, 0xc0, 0x17, 0x58, 0x02, 0x8e, 0x10, 0x57]),
            Gif => Guid(0x1f8a5601, 0x7d4d, 0x4cbd, [0x9c, 0x82, 0x1b, 0xc8, 0xd4, 0xee, 0xb9, 0xa5]),
            Bmp => Guid(0x0af1d87e, 0xfcfe, 0x4188, [0xbd, 0xeb, 0xa7, 0x90, 0x64, 0x71, 0xcb, 0xe3]),
            WebP => Guid(0xe094b0e2, 0x67f2, 0x45b3, [0xb0, 0xea, 0x11, 0x53, 0x37, 0xca, 0x7c, 0xf3]),
            Ico => Guid(0xa3a860c4, 0x338f, 0x4c17, [0x91, 0x9a, 0xfb, 0xa4, 0xb5, 0x62, 0x8f, 0x21]),
            // (The HEIF container's, which reads an AVIF where the system's AV1 extension is installed.)
            Avif => Guid(0xe1e62521, 0x6787, 0x405b, [0xa3, 0x39, 0x50, 0x07, 0x15, 0xb5, 0x76, 0x3f]),
        }
    }
    const COINIT_MULTITHREADED: u32 = 0;
    const CLSCTX_INPROC_SERVER: u32 = 1;
    const RPC_E_CHANGED_MODE: i32 = 0x8001_0106_u32 as i32;

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, model: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(clsid: *const Guid, outer: *mut c_void, context: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
    }

    #[link(name = "shlwapi")]
    unsafe extern "system" {
        /// A read-only IStream over a copy of the bytes.
        fn SHCreateMemStream(init: *const u8, size: u32) -> *mut c_void;
    }

    /// A COM object's function at `index` of its table (IUnknown's three first).
    unsafe fn method<F: Copy>(object: *mut c_void, index: usize) -> F {
        // SAFETY: a live COM object's first field is its table of functions; the caller names the right slot and type.
        unsafe {
            let table = *(object as *const *const *const c_void);
            std::mem::transmute_copy(&*table.add(index))
        }
    }

    /// Releases a COM object (IUnknown::Release) when dropped.
    struct Com(*mut c_void);

    impl Drop for Com {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: a live object this owns one reference of.
                unsafe { method::<unsafe extern "system" fn(*mut c_void) -> u32>(self.0, 2)(self.0) };
            }
        }
    }

    #[allow(dead_code)]
    pub fn decode(bytes: &[u8], format: super::Format) -> Option<(u32, u32, Vec<u8>)> {
        // On a thread of its own in the multithreaded apartment: the caller's apartment (none, or a window's) untouched;
        // waited for MAX_TIME at most (a decode past it is not shown, its thread left to end and its result dropped).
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

    /// Whether the system has a decoder of that format (found by its container's name).
    #[cfg(test)]
    pub fn has_decoder(format: super::Format) -> bool {
        std::thread::spawn(move || makes(format)).join().unwrap_or(false)
    }

    /// `has_decoder` on the calling thread, which is in no apartment of its own (`decode_here`'s rule).
    fn makes(format: super::Format) -> bool {
        type CreateDecoder = unsafe extern "system" fn(*mut c_void, *const Guid, *const Guid, *mut *mut c_void) -> i32;
        // SAFETY: COM entered and left on this thread; WIC's documented calls on objects this owns.
        unsafe {
            let entered = CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED);
            if entered < 0 && entered != RPC_E_CHANGED_MODE {
                return false;
            }
            let found = {
                let mut factory = std::ptr::null_mut();
                if CoCreateInstance(&CLSID_WIC_IMAGING_FACTORY, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_IWIC_IMAGING_FACTORY, &mut factory) < 0 {
                    false
                } else {
                    let factory = Com(factory);
                    let mut decoder = std::ptr::null_mut();
                    let made = method::<CreateDecoder>(factory.0, 7)(factory.0, &container(format), std::ptr::null(), &mut decoder) >= 0;
                    let _decoder = Com(decoder);
                    made
                }
            };
            if entered >= 0 {
                CoUninitialize();
            }
            found
        }
    }

    /// Whether a WebP is given to Windows' decoder: it has one (asked once), and `LILYFRAME_WEBP=own` does not ask for ours.
    fn system_webp() -> bool {
        static HAS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *HAS.get_or_init(|| std::env::var_os("LILYFRAME_WEBP").is_none_or(|v| v != "own") && makes(super::Format::WebP))
    }

    pub fn decode_here(bytes: &[u8], format: super::Format) -> Option<(u32, u32, Vec<u8>)> {
        if format == super::Format::WebP && !system_webp() {
            return super::webp::decode(bytes);
        }
        // SAFETY: COM entered and left on this thread only.
        let entered = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) };
        let pixels = if entered >= 0 || entered == RPC_E_CHANGED_MODE { wic(bytes, format) } else { None };
        if entered >= 0 {
            // SAFETY: balances the CoInitializeEx above.
            unsafe { CoUninitialize() };
        }
        pixels
    }

    /// The frames of a file in order, from the first, `count` at most (fewer when the decoder has fewer), each given to
    /// `keep(index, width, height, rgba)` until it says no more; false when the decoder could not be made (nothing
    /// given). Each frame bounded as `wic`'s first (within the size its header says).
    pub fn frames_here(bytes: &[u8], format: super::Format, count: usize, keep: &mut dyn FnMut(usize, u32, u32, Vec<u8>) -> bool) -> bool {
        type GetFrameCount = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
        // SAFETY: COM entered and left on this thread only.
        let entered = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) };
        let opened = if entered >= 0 || entered == RPC_E_CHANGED_MODE {
            (|| {
                let bound = super::declared(bytes)?;
                let wic = Wic::open(bytes, format)?;
                // IWICBitmapDecoder::GetFrameCount (12).
                let mut frames = 0u32;
                // SAFETY: a live decoder, a valid output.
                if unsafe { method::<GetFrameCount>(wic.decoder.0, 12)(wic.decoder.0, &mut frames) } < 0 {
                    return None;
                }
                for index in 0..count.min(frames as usize) {
                    let Some((w, h, rgba)) = wic.frame(index as u32, bound) else { break };
                    if !keep(index, w, h, rgba) {
                        break;
                    }
                }
                Some(())
            })()
            .is_some()
        } else {
            false
        };
        if entered >= 0 {
            // SAFETY: balances the CoInitializeEx above.
            unsafe { CoUninitialize() };
        }
        opened
    }

    /// A file's decoder, made by its format's name and given the bytes (its stream and factory held with it).
    struct Wic {
        decoder: Com,
        _stream: Com,
        factory: Com,
    }

    impl Wic {
        fn open(bytes: &[u8], format: super::Format) -> Option<Wic> {
            type CreateDecoder = unsafe extern "system" fn(*mut c_void, *const Guid, *const Guid, *mut *mut c_void) -> i32;
            type InitializeDecoder = unsafe extern "system" fn(*mut c_void, *mut c_void, u32) -> i32;
            let size = u32::try_from(bytes.len()).ok()?;
            // SAFETY: each call is WIC's documented one (wincodec.h's table order), on objects this owns, with valid
            // outputs.
            unsafe {
                let mut factory = std::ptr::null_mut();
                if CoCreateInstance(&CLSID_WIC_IMAGING_FACTORY, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_IWIC_IMAGING_FACTORY, &mut factory) < 0 {
                    return None;
                }
                let factory = Com(factory);
                let stream = Com(SHCreateMemStream(bytes.as_ptr(), size));
                if stream.0.is_null() {
                    return None;
                }
                // IWICImagingFactory: CreateDecoder (7). The decoder of the format the file's signature says, made by
                // its container's name and then given the stream (IWICBitmapDecoder::Initialize, 4; metadata read on
                // demand): never CreateDecoderFromStream, which asks every codec installed whose file this is.
                let mut decoder = std::ptr::null_mut();
                if method::<CreateDecoder>(factory.0, 7)(factory.0, &container(format), std::ptr::null(), &mut decoder) < 0 {
                    return None;
                }
                let decoder = Com(decoder);
                if method::<InitializeDecoder>(decoder.0, 4)(decoder.0, stream.0, 0) < 0 {
                    return None;
                }
                Some(Wic { decoder, _stream: stream, factory })
            }
        }

        /// The pixels of one frame (an animated GIF's own area, an icon's image), refused past `bound`.
        fn frame(&self, index: u32, (dw, dh): (u32, u32)) -> Option<(u32, u32, Vec<u8>)> {
            type CreateFormatConverter = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
            type GetFrame = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
            type Initialize = unsafe extern "system" fn(*mut c_void, *mut c_void, *const Guid, u32, *mut c_void, f64, u32) -> i32;
            type GetSize = unsafe extern "system" fn(*mut c_void, *mut u32, *mut u32) -> i32;
            type CopyPixels = unsafe extern "system" fn(*mut c_void, *const c_void, u32, u32, *mut u8) -> i32;
            let (factory, decoder) = (&self.factory, &self.decoder);
            // SAFETY: each call is WIC's documented one (wincodec.h's table order), on objects this owns, with valid
            // outputs.
            unsafe {
                // IWICBitmapDecoder::GetFrame (13).
                let mut frame = std::ptr::null_mut();
                if method::<GetFrame>(decoder.0, 13)(decoder.0, index, &mut frame) < 0 {
                    return None;
                }
                let frame = Com(frame);
                // Its size as the decoder read it, refused past the bounds before anything is converted or allocated (a
                // format whose header this did not read: BMP, WebP, ICO).
                // And never larger than the header said: the page's budgets and the size it is uploaded at were worked
                // out from the header (the check of 61935a0, N1: a GIF of 46 KB, its screen 1 by 1 and its frame 8,192
                // by 8,192, was counted one pixel, decoded to 257 MB and uploaded whole for a 10 px drawing). A codec
                // may give less (an icon's other image, a GIF's frame smaller than its screen).
                let (mut fw, mut fh) = (0u32, 0u32);
                if method::<GetSize>(frame.0, 3)(frame.0, &mut fw, &mut fh) < 0 || !super::allowed(fw, fh) || fw > dw || fh > dh {
                    return None;
                }
                let mut converter = std::ptr::null_mut();
                // IWICImagingFactory::CreateFormatConverter (10).
                if method::<CreateFormatConverter>(factory.0, 10)(factory.0, &mut converter) < 0 {
                    return None;
                }
                let converter = Com(converter);
                // IWICFormatConverter::Initialize (8): to straight RGBA, no dithering, no palette.
                if method::<Initialize>(converter.0, 8)(converter.0, frame.0, &PIXEL_FORMAT_32BPP_RGBA, 0, std::ptr::null_mut(), 0.0, 0) < 0 {
                    return None;
                }
                // IWICBitmapSource::GetSize (3), CopyPixels (7).
                let (mut w, mut h) = (0u32, 0u32);
                if method::<GetSize>(converter.0, 3)(converter.0, &mut w, &mut h) < 0 || (w, h) != (fw, fh) {
                    return None;
                }
                let stride = w.checked_mul(4)?;
                let length = stride.checked_mul(h)?;
                // (An allocation the machine cannot make is an image not shown, not the process ended.)
                let mut rgba = Vec::new();
                rgba.try_reserve_exact(length as usize).ok()?;
                rgba.resize(length as usize, 0u8);
                if method::<CopyPixels>(converter.0, 7)(converter.0, std::ptr::null(), stride, length, rgba.as_mut_ptr()) < 0 {
                    return None;
                }
                Some((w, h, rgba))
            }
        }
    }

    /// The first frame only (an animated GIF's, an icon's first image).
    fn wic(bytes: &[u8], format: super::Format) -> Option<(u32, u32, Vec<u8>)> {
        let bound = super::declared(bytes)?;
        Wic::open(bytes, format)?.frame(0, bound)
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    // kCGImageAlphaPremultipliedLast (1) | kCGBitmapByteOrder32Big (4 << 12): [R, G, B, A] in memory, top row first.
    const BITMAP_RGBA_PREMUL: u32 = 1 | (4 << 12);

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
        fn CFDataCreate(allocator: *const c_void, bytes: *const u8, length: isize) -> *const c_void;
        fn CFStringGetCString(the_string: *const c_void, buffer: *mut u8, buffer_size: isize, encoding: u32) -> bool;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        /// 0, 5, 6: no alpha (none, or a byte of it that says nothing).
        fn CGImageGetAlphaInfo(image: *const c_void) -> u32;
        fn CGImageGetWidth(image: *const c_void) -> usize;
        fn CGImageGetHeight(image: *const c_void) -> usize;
        fn CGColorSpaceCreateDeviceRGB() -> *const c_void;
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            space: *const c_void,
            bitmap_info: u32,
        ) -> *mut c_void;
        fn CGContextDrawImage(c: *mut c_void, rect: CGRect, image: *const c_void);
        fn CGContextRelease(c: *mut c_void);
    }

    #[link(name = "ImageIO", kind = "framework")]
    unsafe extern "C" {
        fn CGImageSourceCreateWithData(data: *const c_void, options: *const c_void) -> *const c_void;
        fn CGImageSourceGetType(isrc: *const c_void) -> *const c_void;
        fn CGImageSourceGetCount(isrc: *const c_void) -> usize;
        fn CGImageSourceCreateImageAtIndex(isrc: *const c_void, index: usize, options: *const c_void) -> *const c_void;
    }

    struct Cf(*const c_void);

    impl Drop for Cf {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: owned CoreFoundation / CGImage / CGColorSpace reference.
                unsafe { CFRelease(self.0) };
            }
        }
    }

    struct Ctx(*mut c_void);

    impl Drop for Ctx {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: owned CGContext reference.
                unsafe { CGContextRelease(self.0) };
            }
        }
    }

    fn matches_uti(uti: &str, format: super::Format) -> bool {
        match format {
            super::Format::Png => uti.eq_ignore_ascii_case("public.png"),
            super::Format::Jpeg => uti.eq_ignore_ascii_case("public.jpeg"),
            super::Format::Gif => uti.eq_ignore_ascii_case("com.compuserve.gif"),
            super::Format::Bmp => uti.eq_ignore_ascii_case("com.microsoft.bmp"),
            super::Format::WebP => uti.eq_ignore_ascii_case("org.webmproject.webp") || uti.eq_ignore_ascii_case("public.webp"),
            super::Format::Ico => uti.eq_ignore_ascii_case("com.microsoft.ico"),
            super::Format::Avif => uti.eq_ignore_ascii_case("public.avif") || uti.eq_ignore_ascii_case("public.avis"),
        }
    }

    fn cfstring_ascii(cf: *const c_void) -> Option<String> {
        if cf.is_null() {
            return None;
        }
        let mut buf = [0u8; 128];
        // SAFETY: cf is a valid CFStringRef from CGImageSourceGetType; buf has space for NUL-terminated UTF-8.
        if !unsafe { CFStringGetCString(cf, buf.as_mut_ptr(), buf.len() as isize, K_CF_STRING_ENCODING_UTF8) } {
            return None;
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        std::str::from_utf8(&buf[..end]).ok().map(str::to_owned)
    }

    #[allow(dead_code)]
    pub fn decode(bytes: &[u8], format: super::Format) -> Option<(u32, u32, Vec<u8>)> {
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

    #[cfg(test)]
    pub fn has_decoder(format: super::Format) -> bool {
        match format {
            super::Format::Png | super::Format::Jpeg | super::Format::Gif | super::Format::Bmp | super::Format::Ico | super::Format::WebP | super::Format::Avif => true,
        }
    }

    /// A GIF's frames one by one: not read yet on macOS (ImageIO's frames would be; the GIF shows its first).
    pub fn decode_here(bytes: &[u8], format: super::Format) -> Option<(u32, u32, Vec<u8>)> {
        let (dw, dh) = super::declared(bytes)?;
        if !super::allowed(dw, dh) {
            return None;
        }
        if format == super::Format::Ico
            && let (Some(entry_len), Some(at)) = (super::le32(bytes, 14), super::le32(bytes, 18))
            && let Some(end) = (at as usize).checked_add(entry_len as usize)
            && let Some(sub) = bytes.get(at as usize..end)
            && sub.starts_with(b"\x89PNG\r\n\x1a\n")
        {
            return decode_here(sub, super::Format::Png);
        }
        let len = isize::try_from(bytes.len()).ok()?;
        // SAFETY: ImageIO and CoreGraphics calls operate on owned objects checked for null at every step.
        unsafe {
            let data = Cf(CFDataCreate(std::ptr::null(), bytes.as_ptr(), len));
            if data.0.is_null() {
                return None;
            }
            let src = Cf(CGImageSourceCreateWithData(data.0, std::ptr::null()));
            if src.0.is_null() {
                return None;
            }
            let uti = cfstring_ascii(CGImageSourceGetType(src.0))?;
            if !matches_uti(&uti, format) {
                return None;
            }
            if CGImageSourceGetCount(src.0) == 0 {
                return None;
            }
            let img = Cf(CGImageSourceCreateImageAtIndex(src.0, 0, std::ptr::null()));
            if img.0.is_null() {
                return None;
            }
            let fw = u32::try_from(CGImageGetWidth(img.0)).ok()?;
            let fh = u32::try_from(CGImageGetHeight(img.0)).ok()?;
            if !super::allowed(fw, fh) || fw > dw || fh > dh {
                return None;
            }
            let stride = (fw as usize).checked_mul(4)?;
            let total = stride.checked_mul(fh as usize)?;
            let opaque = matches!(CGImageGetAlphaInfo(img.0), 0 | 5 | 6);
            let mut rgba = super::buffer(total, opaque)?;

            let space = Cf(CGColorSpaceCreateDeviceRGB());
            if space.0.is_null() {
                return None;
            }
            let ctx = Ctx(CGBitmapContextCreate(
                rgba.as_mut_ptr().cast::<c_void>(),
                fw as usize,
                fh as usize,
                8,
                stride,
                space.0,
                BITMAP_RGBA_PREMUL,
            ));
            if ctx.0.is_null() {
                return None;
            }
            let rect = CGRect {
                origin: CGPoint { x: 0.0, y: 0.0 },
                size: CGSize { width: fw as f64, height: fh as f64 },
            };
            CGContextDrawImage(ctx.0, rect, img.0);
            drop(ctx);

            // Convert premultiplied RGBA back to straight RGBA, as LilyFrame's ImageStore expects. (Nothing to do for a picture
            // without alpha, a JPEG.)
            for px in rgba.chunks_exact_mut(4).take(if opaque { 0 } else { usize::MAX }) {
                let a = px[3];
                if a == 0 {
                    px[0] = 0;
                    px[1] = 0;
                    px[2] = 0;
                } else if a < 255 {
                    let a32 = u32::from(a);
                    px[0] = ((u32::from(px[0]) * 255 + a32 / 2) / a32).min(255) as u8;
                    px[1] = ((u32::from(px[1]) * 255 + a32 / 2) / a32).min(255) as u8;
                    px[2] = ((u32::from(px[2]) * 255 + a32 / 2) / a32).min(255) as u8;
                }
            }
            Some((fw, fh, rgba))
        }
    }
}

#[cfg(target_os = "android")]
#[path = "decode/android.rs"]
mod platform;

#[cfg(target_os = "linux")]
#[path = "decode/linux.rs"]
mod platform;

#[cfg(not(any(windows, target_os = "macos", target_os = "android", target_os = "linux")))]
mod platform {
    #[allow(dead_code)]
    pub fn decode(_: &[u8], _: super::Format) -> Option<(u32, u32, Vec<u8>)> {
        None
    }

    pub fn decode_here(_: &[u8], _: super::Format) -> Option<(u32, u32, Vec<u8>)> {
        None
    }

    #[cfg(test)]
    pub fn has_decoder(_: super::Format) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2 by 1 PNG (red, then half-transparent blue), written by hand: stored zlib blocks, no compression.
    fn png() -> Vec<u8> {
        fn crc(data: &[u8]) -> u32 {
            let mut c = 0xFFFF_FFFFu32;
            for &b in data {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        }
        fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let mut body = kind.to_vec();
            body.extend_from_slice(data);
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc(&body).to_be_bytes());
        }
        let raw = [0u8, 255, 0, 0, 255, 0, 0, 255, 128];
        let (mut a, mut b) = (1u32, 0u32);
        for &x in &raw {
            a = (a + u32::from(x)) % 65521;
            b = (b + a) % 65521;
        }
        let mut z = vec![0x78, 0x01, 1, raw.len() as u8, 0, !(raw.len() as u8), 0xFF];
        z.extend_from_slice(&raw);
        z.extend_from_slice(&((b << 16) | a).to_be_bytes());
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&2u32.to_be_bytes());
        ihdr.extend_from_slice(&1u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &z);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_reads_a_gray_jpeg_and_keeps_the_format_boundary() {
        // Baseline 1x1 gray, one quantization table, DC zero and AC end-of-block.
        let mut data = vec![255, 216, 255, 219, 0, 67, 0];
        data.extend([1; 64]);
        data.extend([255, 192, 0, 11, 8, 0, 1, 0, 1, 1, 1, 17, 0]);
        for table in [0, 16] {
            data.extend([255, 196, 0, 20, table, 1]);
            data.extend([0; 16]);
        }
        data.extend([255, 218, 0, 8, 1, 1, 0, 0, 63, 0, 63, 255, 217]);
        assert_eq!(decode(&data), Some((1, 1, vec![128, 128, 128, 255])));
        assert!(platform::decode_here(&data, Format::Png).is_none());
    }

    #[test]
    fn a_png_is_decoded_to_straight_rgba() {
        if !cfg!(any(windows, target_os = "macos", target_os = "android", target_os = "linux")) {
            return;
        }
        let (w, h, rgba) = decode(&png()).expect("decoded");
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgba, [255, 0, 0, 255, 0, 0, 255, 128], "straight, not premultiplied");
    }

    #[test]
    fn what_is_not_an_image_is_not_decoded() {
        assert!(decode(&[]).is_none());
        assert!(decode(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_none());
        // Truncated: in its header, then in its pixels.
        assert!(decode(&png()[..20]).is_none(), "a truncated header");
        // Cut inside its pixels' data (and a JPEG with no scan at all): nothing, or no more than it declares; never a
        // read past the file nor a wait.
        let whole = png();
        for cut in [whole[..33 + 8 + 10].to_vec(), jpeg_declaring(4, 4)] {
            if let Some((w, h, rgba)) = decode(&cut) {
                assert!(allowed(w, h) && w <= 4 && h <= 4 && rgba.len() == w as usize * h as usize * 4, "{w}x{h}");
            }
        }
    }

    /// The same 2 by 1 PNG declaring another size in its header (its CRC made again: a file a decoder takes).
    fn png_declaring(width: u32, height: u32) -> Vec<u8> {
        let mut d = png();
        d[16..20].copy_from_slice(&width.to_be_bytes());
        d[20..24].copy_from_slice(&height.to_be_bytes());
        let crc = {
            let mut c = 0xFFFF_FFFFu32;
            for &b in &d[12..29] {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        };
        d[29..33].copy_from_slice(&crc.to_be_bytes());
        d
    }

    /// A JPEG's first segments: its frame header (SOF0) declaring a size, nothing after.
    fn jpeg_declaring(width: u16, height: u16) -> Vec<u8> {
        let mut d = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0];
        d.extend_from_slice(&[0xFF, 0xC0, 0, 11, 8]);
        d.extend_from_slice(&height.to_be_bytes());
        d.extend_from_slice(&width.to_be_bytes());
        d.extend_from_slice(&[1, 1, 0x11, 0, 0xFF, 0xD9]);
        d
    }

    /// Decompression bombs: tiny files declaring 65,535 by 65,535 (17 GB of pixels) refused by their header before
    /// anything is allocated, at once; past a side or the pixels in all too; within them, read.
    #[test]
    fn a_decompression_bomb_is_refused_before_anything_is_allocated() {
        assert_eq!(declared(&png_declaring(65_535, 65_535)), Some((65_535, 65_535)));
        assert_eq!(declared(&jpeg_declaring(65_535, 65_535)), Some((65_535, 65_535)));
        let started = std::time::Instant::now();
        assert!(decode(&png_declaring(65_535, 65_535)).is_none());
        assert!(decode(&jpeg_declaring(65_535, 65_535)).is_none());
        assert!(decode(&png_declaring(32_768, 1)).is_none(), "a side past 32,767");
        assert!(decode(&png_declaring(20_000, 20_000)).is_none(), "past 2^26 pixels");
        // The audit's bombs: 16,384 by 16,384 (1 GB of RGBA from a file of 6.6 MB, or of 383 bytes in an icon).
        assert!(decode(&png_declaring(16_384, 16_384)).is_none(), "2^28 pixels");
        assert!(decode(&ico(&png_declaring(16_384, 16_384))).is_none(), "an icon of a PNG declaring 2^28 pixels");
        assert!(decode(&bmp(32_767, 8_192, &[])).is_none(), "a BMP declaring 2^28 pixels");
        assert!(decode(&png_declaring(8_192, 8_193)).is_none(), "just past 2^26 pixels");
        assert!(started.elapsed() < std::time::Duration::from_millis(500), "{:?}", started.elapsed());
        assert!(allowed(8_192, 8_192) && !allowed(8_192, 8_193) && allowed(32_767, 2_048) && !allowed(32_768, 1) && !allowed(0, 5));
        // No size read from the header: not given to the system's decoder to find one.
        assert!(size(&png_declaring(8_192, 8_192)).is_some());
        let mut headless = png();
        headless[12..16].copy_from_slice(b"tEXt");
        assert!(size(&headless).is_none() && decode(&headless).is_none(), "a PNG whose first chunk is not its header");
        // A file past 32 MB is not looked at.
        let mut huge = png();
        huge.resize(MAX_BYTES + 1, 0);
        assert!(size(&huge).is_none() && decode(&huge).is_none(), "past MAX_BYTES");
    }

    /// A bottom-up 24-bit BMP of `width` by `height` with these pixel bytes (rows padded to 4 bytes by the caller).
    fn bmp(width: i32, height: i32, pixels: &[u8]) -> Vec<u8> {
        let mut d = b"BM".to_vec();
        d.extend_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
        d.extend_from_slice(&[0; 4]);
        d.extend_from_slice(&54u32.to_le_bytes());
        d.extend_from_slice(&40u32.to_le_bytes());
        d.extend_from_slice(&width.to_le_bytes());
        d.extend_from_slice(&height.to_le_bytes());
        d.extend_from_slice(&[1, 0, 24, 0]);
        d.extend_from_slice(&[0; 4]);
        d.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
        d.extend_from_slice(&[0; 16]);
        d.extend_from_slice(pixels);
        d
    }

    /// An icon of one image: a PNG file (as Windows Vista's icons carry one).
    fn ico(image: &[u8]) -> Vec<u8> {
        let mut d = vec![0, 0, 1, 0, 1, 0];
        d.extend_from_slice(&[2, 1, 0, 0, 1, 0, 32, 0]);
        d.extend_from_slice(&(image.len() as u32).to_le_bytes());
        d.extend_from_slice(&22u32.to_le_bytes());
        d.extend_from_slice(image);
        d
    }

    /// A TIFF of one white pixel (little-endian, uncompressed): a format the system decodes and this does not take.
    fn tiff() -> Vec<u8> {
        let mut d = b"II*\0".to_vec();
        d.extend_from_slice(&8u32.to_le_bytes());
        let entries: [(u16, u16, u32, u32); 8] =
            [(256, 3, 1, 1), (257, 3, 1, 1), (258, 3, 1, 8), (259, 3, 1, 1), (262, 3, 1, 1), (273, 4, 1, 110), (278, 3, 1, 1), (279, 4, 1, 1)];
        d.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        for (tag, kind, count, value) in entries {
            d.extend_from_slice(&tag.to_le_bytes());
            d.extend_from_slice(&kind.to_le_bytes());
            d.extend_from_slice(&count.to_le_bytes());
            d.extend_from_slice(&value.to_le_bytes());
        }
        d.extend_from_slice(&0u32.to_le_bytes());
        d.push(255);
        d
    }

    /// M1 of site-images' audit: a file is one of the seven formats by its first bytes, or it is not decoded: a TIFF
    /// (whatever its name: the store never looks at one), a DDS, a JPEG XR, an HEIF, a camera's raw file are not given
    /// to the system, which has a codec for each on some machines.
    #[test]
    fn only_the_seven_formats_are_decoded_each_known_by_its_signature() {
        assert_eq!(tiff().len(), 111);
        assert_eq!(format(&tiff()), None);
        assert!(decode(&tiff()).is_none() && size(&tiff()).is_none(), "a TIFF");
        let others: [&[u8]; 7] = [
            b"MM\0*\0\0\0\x08 a big-endian TIFF",
            b"DDS |\0\0\0 a DirectDraw surface",
            b"II\xbc\x01 a JPEG XR picture file",
            b"\0\0\0\x18ftypheic\0\0\0\0mif1heic an HEIF",
            b"\0\0\0\x40ftypavif\0\0\0\0avif an AVIF cut in its brands",
            b"\0\0\x02\0\x01\0 a cursor, not an icon file",
            b"GIF8 but neither version 87a nor 89a",
        ];
        for other in others {
            assert_eq!(format(other), None, "{:?}", String::from_utf8_lossy(other));
            assert!(decode(other).is_none() && size(other).is_none());
        }
        assert_eq!(format(&png()), Some(Format::Png));
        assert_eq!(format(&jpeg_declaring(4, 4)), Some(Format::Jpeg));
        assert_eq!(format(b"GIF89a\x01\0\x01\0"), Some(Format::Gif));
        assert_eq!(format(&bmp(2, 1, &[0; 8])), Some(Format::Bmp));
        assert_eq!(format(b"RIFF\x1a\0\0\0WEBPVP8L"), Some(Format::WebP));
        assert_eq!(format(&ico(&png())), Some(Format::Ico));
        // A BMP is its two letters and an information header of a known length: text that starts with them is none.
        assert_eq!(format(b"BM is how this plain text begins, nothing more"), None);
        let mut odd = bmp(2, 1, &[0; 8]);
        odd[14..18].copy_from_slice(&41u32.to_le_bytes());
        assert_eq!(format(&odd), None, "an information header of 41 bytes");
        assert!(decode(&odd).is_none() && size(&odd).is_none());
        // A file of one format's signature is given to that format's decoder only: a BMP's bytes after a PNG's
        // signature are no PNG, whatever another codec would make of what follows.
        let mut masked = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x02\0\0\0\x01".to_vec();
        masked.extend_from_slice(&tiff());
        assert!(decode(&masked).is_none(), "a PNG's first bytes over a TIFF");
    }

    /// An AVIF of 64 by 32 pixels, its left half red and its right half blue (sips, from a PNG).
    const AVIF: &[u8] = include_bytes!("../tests/images/halves.avif");

    #[test]
    fn an_avif_says_its_size_and_its_pixels() {
        assert_eq!(format(AVIF), Some(Format::Avif));
        assert_eq!(size(AVIF), Some((64, 32)));
        // Its size is found in the file's head; one whose head was cut before it says none.
        assert_eq!(size_of_head(&AVIF[..AVIF.len() - 8], AVIF.len() as u64, &mut |_, _| None), Some((64, 32)));
        assert_eq!(size(&AVIF[..60]), None);
        // Whatever a box's length says, the walk ends.
        for at in 0..AVIF.len().min(400) {
            for value in [0, 1, 0x7F, 0xFF] {
                let mut odd = AVIF.to_vec();
                odd[at] = value;
                let _ = size(&odd);
            }
        }
        if !cfg!(target_os = "macos") {
            return;
        }
        let (w, h, rgba) = decode(AVIF).expect("an AVIF decoded");
        assert_eq!((w, h), (64, 32));
        let near = |i: usize, wanted: [u8; 3]| rgba[4 * i..][..3].iter().zip(wanted).all(|(&a, b)| a.abs_diff(b) <= 24) && rgba[4 * i + 3] == 255;
        assert!(near(0, [255, 0, 0]) && near(60, [0, 0, 255]), "{:?} {:?}", &rgba[..4], &rgba[240..244]);
    }

    /// The sizes read from the headers of the formats the system's frame alone bounded before (BMP, WebP, ICO).
    #[test]
    fn a_bmps_a_webps_and_an_icons_header_say_their_size() {
        assert_eq!(declared(&bmp(300, 200, &[])), Some((300, 200)));
        assert_eq!(declared(&bmp(300, -200, &[])), Some((300, 200)), "a top-down one");
        assert_eq!(declared(&bmp(-300, 200, &[])), None, "a negative width");
        assert_eq!(declared(&ico(&png())), Some((2, 1)), "an icon's PNG");
        let mut dib = bmp(16, 32, &[])[14..].to_vec();
        dib.extend_from_slice(&[0; 8]);
        assert_eq!(declared(&ico(&dib)), Some((16, 16)), "an icon's BMP: its height counts the mask's rows");
        let mut far = ico(&png());
        far[18..22].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        assert_eq!(declared(&far), None, "an image past the file's end");
        let webp = |chunk: &[u8]| [b"RIFF\0\0\0\0WEBP".as_slice(), chunk].concat();
        assert_eq!(declared(&webp(b"VP8X\x0a\0\0\0\0\0\0\0\x2b\x01\0\xc7\0\0")), Some((300, 200)));
        assert_eq!(declared(&webp(b"VP8 \x10\0\0\0\0\0\0\x9d\x01\x2a\x2c\x01\xc8\0")), Some((300, 200)));
        assert_eq!(declared(&webp(b"VP8L\x10\0\0\0\x2f\x2b\xc1\x31\0")), Some((300, 200)));
        assert_eq!(declared(&webp(b"ALPH\x10\0\0\0")), None);
        assert!(!allowed(16_384, 16_384));
        assert!(size(&webp(b"VP8X\x0a\0\0\0\0\0\0\0\xff\x3f\0\xff\x3f\0")).is_none(), "a WebP canvas of 16,384 by 16,384");
    }

    /// A size is read from a file's head (`size_of_head`): an icon's first image past the head asked where it is, a
    /// JPEG's frame header past it found in the whole file, nothing else asked for; a length past MAX_BYTES refused.
    #[test]
    fn a_size_is_read_from_a_files_head() {
        let mut asked: Vec<(u64, usize)> = Vec::new();
        let whole = png();
        let mut none = |at: u64, count: usize| -> Option<Vec<u8>> {
            asked.push((at, count));
            None
        };
        assert_eq!(size_of_head(&whole[..40], 31 << 20, &mut none), Some((2, 1)), "a PNG's first 40 bytes of 31 MB");
        assert_eq!(size_of_head(&whole[..40], MAX_BYTES as u64 + 1, &mut none), None, "a file past MAX_BYTES");
        assert_eq!(size_of_head(&[], 0, &mut none), None);
        assert_eq!(size_of_head(&tiff(), 111, &mut none), None);
        assert!(asked.is_empty(), "nothing more asked of the file: {asked:?}");
        // An icon whose image is at 100,000: its header asked there, 32 bytes.
        let image = png_declaring(300, 200);
        let mut far = ico(&image)[..22].to_vec();
        far[18..22].copy_from_slice(&100_000u32.to_le_bytes());
        let mut parts: Vec<(u64, usize)> = Vec::new();
        let size = size_of_head(&far, 100_000 + image.len() as u64, &mut |at, count| {
            parts.push((at, count));
            Some(image[..count.min(image.len())].to_vec())
        });
        assert_eq!((size, parts), (Some((300, 200)), vec![(100_000, 32)]));
        assert_eq!(size_of_head(&far, 50_000, &mut |_, _| panic!("an image past the file's end is not read")), None);
        // A JPEG whose frame header comes after metadata longer than the head: the whole file asked, once.
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1, 0xFF, 0xFF];
        jpeg.resize(6 + 0xFFFD, 0);
        jpeg.extend_from_slice(&jpeg_declaring(640, 480)[2..]);
        let mut reads = 0;
        let size = size_of_head(&jpeg[..HEAD_BYTES], jpeg.len() as u64, &mut |at, count| {
            reads += 1;
            assert_eq!((at, count), (0, jpeg.len()));
            Some(jpeg.clone())
        });
        assert_eq!((size, reads), (Some((640, 480)), 1));
        // A size past the bounds is refused from the head as from the file.
        assert_eq!(size_of_head(&png_declaring(16_384, 16_384), 100, &mut |_, _| None), None);
    }

    /// An answer cut before its picture's data is no picture, one cut after has its size: at every length, as Chromium 152.
    #[test]
    fn a_picture_cut_short_has_a_size_once_its_data_begin() {
        for line in include_str!("../tests/images/cut.txt").lines() {
            let [name, first, size, bytes] = line.split(" | ").collect::<Vec<_>>().try_into().unwrap();
            let bytes: Vec<u8> = (0..bytes.len() / 2).map(|i| u8::from_str_radix(&bytes[2 * i..2 * i + 2], 16).unwrap()).collect();
            let first = first.parse::<usize>().unwrap();
            for length in 1..=bytes.len() {
                let found = size_of_head(&bytes[..length], length as u64, &mut |_, _| None).map(|(w, h)| format!("{w}x{h}"));
                assert_eq!(found.as_deref(), (length >= first).then_some(size), "{name}'s first {length} bytes");
            }
            // Whatever a length in it says, the walk ends.
            for at in 0..bytes.len() {
                for value in [0, 1, 0x7F, 0xFF] {
                    let mut odd = bytes.clone();
                    odd[at] = value;
                    let _ = begun(&odd);
                }
            }
        }
        // One of which the head alone is read is taken at its word.
        assert_eq!(size_of_head(&png()[..40], 31 << 20, &mut |_, _| None), Some((2, 1)));
    }

    /// A BMP and an icon are decoded, each by the system's decoder of its own format (found by the container's name).
    #[test]
    fn a_bmp_and_an_icon_are_decoded_by_their_own_decoders() {
        if !cfg!(any(windows, target_os = "macos", target_os = "android")) {
            return;
        }
        // Two pixels, blue then red (BGR), the row padded to 8 bytes.
        let (w, h, rgba) = decode(&bmp(2, 1, &[255, 0, 0, 0, 0, 255, 0, 0])).expect("a BMP decoded");
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgba, [0, 0, 255, 255, 255, 0, 0, 255]);
        let (w, h, rgba) = decode(&ico(&png())).expect("an icon decoded");
        assert_eq!((w, h), (2, 1));
        assert_eq!(&rgba[..4], [255, 0, 0, 255]);
        // A BMP's bytes are no icon to the icon's decoder, nor a PNG's to the BMP's: each format's own or nothing.
        assert!(platform::decode(&png(), Format::Bmp).is_none());
        assert!(platform::decode(&bmp(2, 1, &[255, 0, 0, 0, 0, 255, 0, 0]), Format::Png).is_none());
        for format in [Format::Png, Format::Jpeg, Format::Gif, Format::Bmp, Format::Ico] {
            assert!(platform::has_decoder(format), "{format:?}: the system's decoder by its container's name");
        }
        eprintln!("WebP decoder on this machine: {}", platform::has_decoder(Format::WebP));
    }

    /// An animated GIF: its first frame only (white), not the second (black).
    #[test]
    fn an_animated_gifs_first_frame_only() {
        if !cfg!(any(windows, target_os = "macos", target_os = "android")) {
            return;
        }
        let frame = |index_data: u8| -> Vec<u8> {
            let mut f = vec![0x21, 0xF9, 4, 0, 10, 0, 0, 0];
            f.extend_from_slice(&[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, index_data, 1, 0]);
            f
        };
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&[1, 0, 1, 0, 0x80, 0, 0, 0xFF, 0xFF, 0xFF, 0, 0, 0]);
        gif.extend_from_slice(&frame(0x44));
        gif.extend_from_slice(&frame(0x4C));
        gif.push(0x3B);
        let (w, h, rgba) = decode(&gif).expect("decoded");
        assert_eq!((w, h), (1, 1));
        assert_eq!(rgba, [255, 255, 255, 255], "the first frame (white), not the second (black)");
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in data {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }

    /// A TIFF header whose first directory says an orientation, after another entry (big-endian, or little).
    fn tiff_orienting(orientation: u16, big: bool) -> Vec<u8> {
        let w16 = |v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() };
        let w32 = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
        let mut t = if big { b"MM\0*".to_vec() } else { b"II*\0".to_vec() };
        t.extend_from_slice(&w32(8));
        t.extend_from_slice(&w16(2));
        for (tag, value) in [(0x0100u16, 7u16), (0x0112, orientation)] {
            t.extend_from_slice(&w16(tag));
            t.extend_from_slice(&w16(3));
            t.extend_from_slice(&w32(1));
            t.extend_from_slice(&w16(value));
            t.extend_from_slice(&[0, 0]);
        }
        t.extend_from_slice(&w32(0));
        t
    }

    fn exif(tiff: &[u8]) -> Vec<u8> {
        let mut body = b"Exif\0\0".to_vec();
        body.extend_from_slice(tiff);
        body
    }

    /// A JPEG with an APP1 segment of this body right after its SOI.
    fn jpeg_with_app1(jpeg: &[u8], body: &[u8]) -> Vec<u8> {
        let mut d = jpeg[..2].to_vec();
        d.extend_from_slice(&[0xFF, 0xE1]);
        d.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
        d.extend_from_slice(body);
        d.extend_from_slice(&jpeg[2..]);
        d
    }

    /// A PNG with a chunk put in at a byte (33: right after its header; its length less 12: before its end).
    fn png_with_chunk(png: &[u8], at: usize, kind: &[u8], data: &[u8]) -> Vec<u8> {
        let mut d = png[..at].to_vec();
        d.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        d.extend_from_slice(&body);
        d.extend_from_slice(&crc32(&body).to_be_bytes());
        d.extend_from_slice(&png[at..]);
        d
    }

    /// A JPEG's orientation, from its first Exif APP1 segment, in either byte order (Blink's JPEGImageDecoder): one
    /// that is not Exif (XMP) is passed, one after the scan is not read; its size as it shows turned for 5 to 8.
    #[test]
    fn a_jpegs_orientation_is_read_from_its_exif_in_both_byte_orders() {
        let plain = jpeg_declaring(4, 2);
        assert_eq!(orientation(&plain), 1);
        for o in 1..=8u16 {
            for big in [false, true] {
                let d = jpeg_with_app1(&plain, &exif(&tiff_orienting(o, big)));
                assert_eq!(orientation(&d), o as u8, "{o} big-endian {big}");
                let i = info(&d).expect("an image");
                assert_eq!((i.format, i.width, i.height, i.orientation), (Format::Jpeg, if o >= 5 { 2 } else { 4 }, if o >= 5 { 4 } else { 2 }, o as u8));
            }
        }
        let xmp_first = jpeg_with_app1(&jpeg_with_app1(&plain, &exif(&tiff_orienting(6, false))), b"http://ns.adobe.com/xap/1.0/\0<x/>");
        assert_eq!(orientation(&xmp_first), 6, "an XMP segment before it is passed");
        let mut after_scan = plain[..plain.len() - 2].to_vec();
        after_scan.extend_from_slice(&[0xFF, 0xDA, 0, 2]);
        let late = jpeg_with_app1(&[0xFF, 0xD8], &exif(&tiff_orienting(6, false)));
        after_scan.extend_from_slice(&late[2..]);
        assert_eq!(orientation(&after_scan), 1, "nothing read after the scan");
        assert_eq!(turned((4, 2), 6), (2, 4));
        assert_eq!(turned((4, 2), 3), (4, 2));
    }

    /// A PNG's orientation, from its eXIf chunk before its pixels (Skia's PNG codec, its origin); one after them, none.
    #[test]
    fn a_pngs_orientation_is_read_from_its_exif_chunk_before_its_pixels() {
        let plain = png();
        assert_eq!(orientation(&plain), 1);
        for o in 1..=8u16 {
            let d = png_with_chunk(&plain, 33, b"eXIf", &tiff_orienting(o, true));
            assert_eq!(orientation(&d), o as u8, "{o}");
            assert_eq!(info(&d).map(|i| (i.width, i.height)), Some(if o >= 5 { (1, 2) } else { (2, 1) }));
        }
        assert_eq!(orientation(&png_with_chunk(&plain, 33, b"eXIf", &exif(&tiff_orienting(8, false)))), 8, "an Exif prefix tolerated");
        let after = png_with_chunk(&plain, plain.len() - 12, b"eXIf", &tiff_orienting(6, true));
        assert_eq!(orientation(&after), 1, "after the pixels: not read");
        // Its pixels are decoded as they are: the orientation is the canvas's to apply (orient_into).
        if cfg!(any(windows, target_os = "macos", target_os = "android")) {
            let d = png_with_chunk(&plain, 33, b"eXIf", &tiff_orienting(6, true));
            let (w, h, pixels) = decode(&d).unwrap();
            assert_eq!((w, h), (2, 1));
            // As a page shows it (`as_shown`): one over the other, the first on top.
            assert_ne!(pixels[..4], pixels[4..], "two pixels to tell apart");
            assert_eq!(as_shown((w, h, pixels.clone()), orientation(&d)), (1, 2, pixels));
        }
    }

    /// No orientation in the formats Blink reads none of, nor from a directory that says it wrongly: never a read past
    /// the bytes.
    #[test]
    fn no_orientation_from_other_formats_nor_from_a_malformed_directory() {
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X".to_vec();
        webp.extend_from_slice(&[10, 0, 0, 0, 0x08, 0, 0, 0, 1, 0, 0, 1, 0, 0]);
        webp.extend_from_slice(b"EXIF");
        webp.extend_from_slice(&exif(&tiff_orienting(6, false)));
        assert_eq!(orientation(&webp), 1, "a WebP's Exif: not read (Blink's WEBPImageDecoder)");
        assert_eq!(orientation(&bmp(1, 1, &[0, 0, 0, 0])), 1);
        assert_eq!(orientation(b"GIF89a"), 1);
        let plain = jpeg_declaring(4, 2);
        let good = tiff_orienting(6, false);
        let mut cases: Vec<Vec<u8>> = Vec::new();
        for o in [0u16, 9, 0xFFFF] {
            cases.push(tiff_orienting(o, false));
        }
        let mut long = good.clone();
        long[10 + 12 + 2] = 4;
        cases.push(long);
        let mut two = good.clone();
        two[10 + 12 + 4] = 2;
        cases.push(two);
        let mut far = good.clone();
        far[4] = 0xF0;
        cases.push(far);
        // (65,535 entries said, the orientation's tag not among those there: the walk stops at the bytes' end.)
        let mut many = good.clone();
        many[8] = 0xFF;
        many[9] = 0xFF;
        many[22] = 0x13;
        cases.push(many);
        cases.push(b"XX*\0".to_vec());
        // (Cut anywhere before the orientation's value ends, at 32: none; from there, read.)
        for cut in 0..32 {
            cases.push(good[..cut].to_vec());
        }
        assert_eq!(orientation(&jpeg_with_app1(&plain, &exif(&good[..32]))), 6);
        for (k, tiff) in cases.iter().enumerate() {
            assert_eq!(orientation(&jpeg_with_app1(&plain, &exif(tiff))), 1, "case {k}");
            assert_eq!(orientation(&png_with_chunk(&png(), 33, b"eXIf", tiff)), 1, "case {k}");
        }
        // A segment longer than the file (a head cut short): none.
        let mut cut = jpeg_with_app1(&plain, &exif(&good));
        cut.truncate(12);
        assert_eq!(orientation(&cut), 1);
    }

    /// Pixels turned as each orientation shows them: a 3 by 2 picture [R G B / W K Y] (6 and 8 as ImageIO turns it
    /// with its transform, measured on this Mac).
    #[test]
    fn pixels_are_turned_as_each_orientation_shows_them() {
        let [r, g, b, w, k, y]: [[u8; 4]; 6] =
            [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255, 255, 255, 255], [0, 0, 0, 255], [255, 255, 0, 128]];
        let src: Vec<u8> = [r, g, b, w, k, y].concat();
        let expected: [(u8, Vec<[u8; 4]>); 8] = [
            (1, vec![r, g, b, w, k, y]),
            (2, vec![b, g, r, y, k, w]),
            (3, vec![y, k, w, b, g, r]),
            (4, vec![w, k, y, r, g, b]),
            (5, vec![r, w, g, k, b, y]),
            (6, vec![w, r, k, g, y, b]),
            (7, vec![y, b, k, g, w, r]),
            (8, vec![b, y, g, k, r, w]),
        ];
        for (o, want) in expected {
            let mut dst = vec![0u8; src.len()];
            assert!(orient_into(&src, 3, 2, o, &mut dst));
            assert_eq!(dst, want.concat(), "orientation {o}");
        }
        let mut short = vec![0u8; 20];
        assert!(!orient_into(&src, 3, 2, 6, &mut short) && short.iter().all(|&v| v == 0), "a destination of another length");
        assert!(!orient_into(&src[..20], 3, 2, 1, &mut vec![0u8; 24]));
    }

    /// Alpha as Chromium gives it back: premultiplied as Blink keeps it (SetRGBAPremultiply), unpremultiplied as
    /// getImageData does; transparent pixels 0, 0, 0, 0; twice the same as once, for every colour and alpha.
    #[test]
    fn alpha_is_rounded_as_chromium_keeps_it() {
        let mut px = vec![200, 100, 50, 128, 9, 8, 7, 0, 1, 2, 3, 255, 255, 255, 255, 1];
        canonical(&mut px);
        assert_eq!(px, [199, 100, 50, 128, 0, 0, 0, 0, 1, 2, 3, 255, 255, 255, 255, 1]);
        for a in 0..=255u8 {
            let mut once: Vec<u8> = (0..=255u8).flat_map(|c| [c, c, c, a]).collect();
            canonical(&mut once);
            let mut twice = once.clone();
            canonical(&mut twice);
            assert_eq!(once, twice, "alpha {a}");
        }
        // What macOS's decoder gives is so already.
        if cfg!(target_os = "macos") {
            let (_, _, rgba) = decode(&png()).expect("decoded");
            let mut again = rgba.clone();
            canonical(&mut again);
            assert_eq!(again, rgba);
        }
    }

    /// An animated GIF of a 2 by 2 screen and four frames, its data stored with LZW clear codes every two pixels (codes
    /// three bits wide throughout): its palette red, green, blue, black.
    fn animated_gif() -> Vec<u8> {
        fn lzw(indices: &[u8]) -> Vec<u8> {
            let mut codes = Vec::new();
            for pair in indices.chunks(2) {
                codes.push(4u32);
                codes.extend(pair.iter().map(|&i| u32::from(i)));
            }
            codes.push(5);
            let (mut bytes, mut acc, mut bits) = (Vec::new(), 0u32, 0);
            for c in codes {
                acc |= c << bits;
                bits += 3;
                while bits >= 8 {
                    bytes.push(acc as u8);
                    acc >>= 8;
                    bits -= 8;
                }
            }
            if bits > 0 {
                bytes.push(acc as u8);
            }
            let mut out = vec![2, bytes.len() as u8];
            out.extend_from_slice(&bytes);
            out.push(0);
            out
        }
        let frame = |gif: &mut Vec<u8>, (x, y, w, h): (u8, u8, u8, u8), delay: u8, disposal: u8, transparent: Option<u8>, indices: &[u8]| {
            let packed = (disposal << 2) | u8::from(transparent.is_some());
            gif.extend_from_slice(&[0x21, 0xF9, 4, packed, delay, 0, transparent.unwrap_or(0), 0]);
            gif.extend_from_slice(&[0x2C, x, 0, y, 0, w, 0, h, 0, 0]);
            gif.extend_from_slice(&lzw(indices));
        };
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&[2, 0, 2, 0, 0x81, 0, 0]);
        gif.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0]);
        // Played three times (two more after the first).
        gif.extend_from_slice(&[0x21, 0xFF, 11]);
        gif.extend_from_slice(b"NETSCAPE2.0");
        gif.extend_from_slice(&[3, 1, 2, 0, 0]);
        // All red, no delay (Blink's 100 ms), kept.
        frame(&mut gif, (0, 0, 2, 2), 0, 1, None, &[0, 0, 0, 0]);
        // Green at the top right for 200 ms, then cleared to the background (transparent).
        frame(&mut gif, (1, 0, 1, 1), 20, 2, None, &[1]);
        // The bottom row: transparent (index 3) then blue, for 30 ms, then the canvas put back as it was.
        frame(&mut gif, (0, 1, 2, 1), 3, 3, Some(3), &[3, 2]);
        // Green at the top left for 40 ms.
        frame(&mut gif, (0, 0, 1, 1), 4, 1, None, &[1]);
        gif.push(0x3B);
        gif
    }

    const R: [u8; 4] = [255, 0, 0, 255];
    const G: [u8; 4] = [0, 255, 0, 255];
    const B: [u8; 4] = [0, 0, 255, 255];
    const T: [u8; 4] = [0, 0, 0, 0];

    fn pixels(p: &[[u8; 4]]) -> Vec<u8> {
        p.concat()
    }

    /// Transparent pixels' colours made 0 (a codec may keep any colour under alpha 0).
    fn cleared(mut rgba: Vec<u8>) -> Vec<u8> {
        for p in rgba.chunks_exact_mut(4) {
            if p[3] == 0 {
                p.fill(0);
            }
        }
        rgba
    }

    #[test]
    fn a_gifs_blocks_say_its_frames_places_delays_disposals_and_loops() {
        let layout = gif_layout(&animated_gif()).expect("a GIF");
        assert_eq!((layout.width, layout.height, layout.plays), (2, 2, Some(3)));
        let places: Vec<_> = layout.frames.iter().map(|f| (f.left, f.top, f.width, f.height, f.delay, f.disposal)).collect();
        assert_eq!(
            places,
            [
                (0, 0, 2, 2, 0, Disposal::Keep),
                (1, 0, 1, 1, 200, Disposal::Background),
                (0, 1, 2, 1, 30, Disposal::Previous),
                (0, 0, 1, 1, 40, Disposal::Keep)
            ]
        );
    }

    #[test]
    fn an_animated_gif_is_composed_frame_by_frame_as_chromium_plays_it() {
        let a = decode_frames_here(&animated_gif()).expect("decoded");
        assert_eq!((a.width, a.height, a.plays), (2, 2, Some(3)));
        assert_eq!(a.delays, [100, 200, 30, 40], "no delay is Blink's 100 ms");
        let frames: Vec<Vec<u8>> = a.frames.into_iter().map(cleared).collect();
        assert_eq!(
            frames,
            [
                pixels(&[R, R, R, R]),
                pixels(&[R, G, R, R]),
                // The green area cleared; the transparent pixel keeps the red under it.
                pixels(&[R, T, R, B]),
                // The blue row put back as it was before it (red).
                pixels(&[G, T, R, R]),
            ]
        );
        // The still path still gives the first frame.
        let (_, _, first) = decode_here(&animated_gif()).expect("decoded");
        assert_eq!(first, pixels(&[R, R, R, R]));
    }

    /// `png()`'s own chunks, of `w` by `h` pixels: stored zlib blocks, no compression.
    fn animated_png() -> Vec<u8> {
        let picture = |w: usize, rows: &[&[[u8; 4]]]| {
            let raw: Vec<u8> = rows.iter().flat_map(|r| std::iter::once(0).chain(r.concat())).collect();
            assert_eq!(raw.len(), rows.len() * (1 + w * 4));
            let (mut a, mut b) = (1u32, 0u32);
            for &x in &raw {
                a = (a + u32::from(x)) % 65521;
                b = (b + a) % 65521;
            }
            let mut z = vec![0x78, 0x01, 1];
            z.extend_from_slice(&(raw.len() as u16).to_le_bytes());
            z.extend_from_slice(&(!(raw.len() as u16)).to_le_bytes());
            z.extend_from_slice(&raw);
            z.extend_from_slice(&(b << 16 | a).to_be_bytes());
            z
        };
        let mut out = PNG.to_vec();
        let mut chunk = |name: &[u8; 4], data: &[u8]| {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(name);
            out.extend_from_slice(data);
            // (No reader here asks for it: `png_still` writes its own.)
            out.extend_from_slice(&[0; 4]);
        };
        let control = |n: u32, (x, y, w, h): (u32, u32, u32, u32), delay: (u16, u16), disposal: u8, blend: u8| {
            let mut c: Vec<u8> = [n, w, h, x, y].iter().flat_map(|v| v.to_be_bytes()).collect();
            c.extend_from_slice(&delay.0.to_be_bytes());
            c.extend_from_slice(&delay.1.to_be_bytes());
            c.extend_from_slice(&[disposal, blend]);
            c
        };
        let numbered = |n: u32, data: Vec<u8>| [n.to_be_bytes().to_vec(), data].concat();
        chunk(b"IHDR", &[0, 0, 0, 2, 0, 0, 0, 2, 8, 6, 0, 0, 0]);
        chunk(b"acTL", &[0, 0, 0, 4, 0, 0, 0, 2]);
        // The picture itself is the first frame: all red, half a second.
        chunk(b"fcTL", &control(0, (0, 0, 2, 2), (1, 2), 0, 0));
        chunk(b"IDAT", &picture(2, &[&[R, R], &[R, R]]));
        // Green at the top right for 0.2 s (no parts: hundredths), then cleared.
        chunk(b"fcTL", &control(1, (1, 0, 1, 1), (20, 0), 1, 1));
        chunk(b"fdAT", &numbered(2, picture(1, &[&[G]])));
        // The bottom row, transparent then blue, over what is there; put back after.
        chunk(b"fcTL", &control(3, (0, 1, 2, 1), (30, 1000), 2, 1));
        chunk(b"fdAT", &numbered(4, picture(2, &[&[T, B]])));
        // The left column replaced, its transparent pixel too.
        chunk(b"fcTL", &control(5, (0, 0, 1, 2), (0, 100), 0, 0));
        chunk(b"fdAT", &numbered(6, picture(1, &[&[T], &[G]])));
        chunk(b"IEND", &[]);
        out
    }

    #[test]
    fn an_animated_png_is_composed_frame_by_frame() {
        let png = animated_png();
        let layout = png_layout(&png).expect("animated");
        assert_eq!((layout.width, layout.height, layout.plays, layout.frames.len()), (2, 2, Some(2), 4));
        assert!(png_layout(&super::tests::png()).is_none(), "a still one");
        if !platform::has_decoder(Format::Png) {
            return;
        }
        let a = decode_frames_here(&png).expect("decoded");
        assert_eq!((a.delays, a.plays), (vec![500, 200, 30, 100], Some(2)));
        let frames: Vec<Vec<u8>> = a.frames.into_iter().map(cleared).collect();
        assert_eq!(frames, [pixels(&[R, R, R, R]), pixels(&[R, G, R, R]), pixels(&[R, T, R, B]), pixels(&[T, T, G, R])]);
    }

    #[test]
    fn a_broken_animated_png_is_read_without_harm() {
        let whole = animated_png();
        let mut seed = 5u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize
        };
        for turn in 0..20_000 {
            let mut png = whole.clone();
            for _ in 0..1 + turn % 4 {
                let at = random() % png.len();
                png[at] = [0, 0xFF, 0x7F, random() as u8][random() % 4];
            }
            png.truncate(1 + random() % png.len());
            if let Some(layout) = png_layout(&png) {
                for place in &layout.frames {
                    let _ = png_still(&png, place);
                }
            }
        }
    }

    #[test]
    fn each_frame_is_given_as_it_is_made() {
        let made = std::cell::Cell::new(0);
        let a = decode_frames_to(&animated_gif(), &|w, h, rgba| {
            assert_eq!(rgba.len() as u32, w * h * 4);
            made.set(made.get() + 1);
            made.get()
        });
        assert_eq!(a.map(|a| a.frames), Some(vec![1, 2, 3, 4]));
    }

    /// Indices as a GIF's encoder writes them: codes made as they are read, their width growing with them.
    fn compressed(least: u8, indices: &[u8]) -> Vec<u8> {
        let clear = 1u32 << least;
        let (mut out, mut held, mut bits) = (Vec::new(), 0u64, 0u32);
        let mut write = |code: u32, width: u32, out: &mut Vec<u8>| {
            held |= u64::from(code) << bits;
            bits += width;
            while bits >= 8 {
                out.push(held as u8);
                held >>= 8;
                bits -= 8;
            }
        };
        let mut codes: std::collections::HashMap<Vec<u8>, u32> = Default::default();
        let (mut next, mut width) = (clear + 2, u32::from(least) + 1);
        write(clear, width, &mut out);
        let mut text: Vec<u8> = Vec::new();
        let code_of = |codes: &std::collections::HashMap<Vec<u8>, u32>, t: &[u8]| if t.len() == 1 { u32::from(t[0]) } else { codes[t] };
        for &i in indices {
            let mut longer = text.clone();
            longer.push(i);
            if longer.len() == 1 || codes.contains_key(&longer) {
                text = longer;
                continue;
            }
            write(code_of(&codes, &text), width, &mut out);
            if next < 4096 {
                codes.insert(longer, next);
                // (The reader makes it one code later.)
                if next == 1 << width && width < 12 {
                    width += 1;
                }
                next += 1;
            } else {
                write(clear, width, &mut out);
                codes.clear();
                (next, width) = (clear + 2, u32::from(least) + 1);
            }
            text = vec![i];
        }
        write(code_of(&codes, &text), width, &mut out);
        if next == 1 << width && width < 12 {
            width += 1;
        }
        write(clear + 1, width, &mut out);
        write(0, 7, &mut out);
        let mut data = vec![least];
        for block in out.chunks(255) {
            data.push(block.len() as u8);
            data.extend_from_slice(block);
        }
        data.push(0);
        data
    }

    fn some_indices(n: usize, of: u32) -> Vec<u8> {
        let mut seed = 7u32;
        (0..n)
            .map(|i| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                // (Runs and noise: codes that grow long, and a table that fills.)
                if i % 700 < 400 { (i / 90) as u32 % of } else { (seed >> 16) % of }
            } as u8)
            .collect()
    }

    #[test]
    fn a_gifs_data_is_read_as_it_was_written() {
        for (least, of) in [(2, 4), (4, 16), (7, 128), (8, 256)] {
            for n in [1, 2, 3, 40, 5000, 120_000] {
                let indices = some_indices(n, of);
                let mut read = Vec::new();
                gif_indices(&compressed(least, &indices), 0, &mut |i| {
                    read.push(i);
                    true
                });
                assert!(read == indices, "{least} bits, {n} indices: {} read", read.len());
            }
        }
        // A run: the code being made, read before it is.
        let mut read = Vec::new();
        gif_indices(&compressed(2, &[1; 100]), 0, &mut |i| {
            read.push(i);
            read.len() < 60
        });
        assert_eq!(read, [1; 60], "no more than what is wanted");
    }

    #[test]
    fn an_interlaced_gifs_rows_are_put_in_their_places() {
        // Eleven rows of one pixel, each of its own colour: as written, 0 8, 4, 2 6 10, 1 3 5 7 9.
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&[1, 0, 11, 0, 0x83, 0, 0]);
        gif.extend((0..16u8).flat_map(|i| [i * 10, 0, 0]));
        gif.extend_from_slice(&[0x2C, 0, 0, 0, 0, 1, 0, 11, 0, 0x40]);
        gif.extend_from_slice(&compressed(4, &[0, 8, 4, 2, 6, 10, 1, 3, 5, 7, 9]));
        gif.push(0x3B);
        let layout = gif_layout(&gif).unwrap();
        let rgba = gif_frame(&gif, &layout.frames[0]).unwrap();
        assert_eq!(rgba.chunks_exact(4).map(|p| p[0]).collect::<Vec<_>>(), (0..11).map(|i| i * 10).collect::<Vec<u8>>());
    }

    #[test]
    fn a_broken_gif_is_read_without_harm() {
        let whole = animated_gif();
        let mut seed = 99u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize
        };
        for turn in 0..20_000 {
            let mut gif = whole.clone();
            for _ in 0..1 + turn % 4 {
                let at = random() % gif.len();
                gif[at] = [0, 0xFF, 0x80, random() as u8][random() % 4];
            }
            gif.truncate(1 + random() % gif.len());
            if let Some(layout) = gif_layout(&gif) {
                for place in layout.frames.iter().filter(|p| p.width * p.height <= 1 << 16) {
                    let _ = gif_frame(&gif, place);
                }
            }
            // Any bytes for its data.
            let noise: Vec<u8> = std::iter::once((turn % 10) as u8).chain((0..random() % 300).map(|_| random() as u8)).collect();
            let mut n = 0;
            gif_indices(&noise, 0, &mut |_| {
                n += 1;
                n < 100_000
            });
        }
        // An area no canvas could be.
        let place = Placement { left: 0, top: 0, width: 65_535, height: 65_535, delay: 0, disposal: Disposal::Keep, blend: true, transparent: None, data: 0..0 };
        assert!(gif_frame(&whole, &place).is_none());
    }

    #[test]
    fn an_animated_webps_chunks_say_its_frames() {
        let layout = webp_layout(include_bytes!("../tests/images/animated-lossless.webp")).expect("an animated WebP");
        assert_eq!((layout.width, layout.height, layout.plays), (8, 8, Some(3)));
        let places: Vec<_> = layout.frames.iter().map(|f| (f.left, f.top, f.width, f.height, f.delay, f.disposal, f.blend)).collect();
        assert_eq!(
            places,
            [
                (0, 0, 2, 2, 50, Disposal::Background, false),
                (2, 2, 2, 2, 5, Disposal::Background, true),
                (4, 4, 2, 2, 120, Disposal::Keep, true),
                (0, 0, 8, 8, 70, Disposal::Keep, false)
            ]
        );
        // A still WebP has no layout: it is decoded as one frame.
        assert!(webp_layout(&webp_still(&[], 1, 1)).is_none());
    }

    #[test]
    fn an_animated_lossless_webp_is_composed_to_the_frames_it_was_made_of() {
        if !platform::has_decoder(Format::WebP) {
            return;
        }
        let a = decode_frames_here(include_bytes!("../tests/images/animated-lossless.webp")).expect("decoded");
        assert_eq!((a.width, a.height, a.plays), (8, 8, Some(3)));
        assert_eq!(a.delays, [50, 100, 120, 70], "5 ms is Blink's 100 ms");
        // A red 2 px square along the diagonal over transparency, then all blue at half alpha (make-animated-webp.py).
        for (i, frame) in a.frames.iter().take(3).enumerate() {
            let mut want = vec![0u8; 8 * 8 * 4];
            for y in 0..2 {
                for x in 0..2 {
                    let at = ((2 * i + y) * 8 + 2 * i + x) * 4;
                    want[at..at + 4].copy_from_slice(&R);
                }
            }
            assert_eq!(cleared(frame.clone()), want, "frame {i}");
        }
        assert_eq!(a.frames[3], [0, 0, 255, 128].repeat(64));
    }

    #[test]
    fn an_animated_lossy_webps_alpha_is_kept_from_its_alph_chunk() {
        if !platform::has_decoder(Format::WebP) {
            return;
        }
        let a = decode_frames_here(include_bytes!("../tests/images/animated-lossy.webp")).expect("decoded");
        assert_eq!((a.width, a.height, a.plays, a.frames.len()), (16, 16, None, 2));
        let near = |p: &[u8], want: [u8; 4]| p.iter().zip(want).all(|(&a, b)| (i32::from(a) - i32::from(b)).abs() <= 12);
        assert!(a.frames[0].chunks_exact(4).all(|p| near(p, [255, 255, 255, 255])), "all white");
        // The first frame disposed of (cleared), the half transparent green square alone.
        let at = |x: usize, y: usize| &a.frames[1][(y * 16 + x) * 4..(y * 16 + x) * 4 + 4];
        assert!(near(at(8, 8), [0, 200, 0, 128]), "{:?}", at(8, 8));
        assert_eq!(at(0, 0)[3], 0, "transparent outside it");
    }

    /// Without Windows' decoder of WebP (an extension of the Store that not every PC has): the same pictures.
    #[cfg(windows)]
    #[test]
    fn a_webp_is_read_without_the_systems_decoder() {
        let files = [&include_bytes!("../tests/images/animated-lossless.webp")[..], include_bytes!("../tests/images/animated-lossy.webp")];
        for file in files {
            let layout = webp_layout(file).expect("animated");
            for place in &layout.frames {
                let still = webp_still(&file[place.data.clone()], place.width, place.height);
                let ours = webp::decode(&still).expect("read by our decoder");
                assert_eq!((ours.0, ours.1, ours.2.len()), (place.width, place.height, place.width as usize * place.height as usize * 4));
                if platform::has_decoder(Format::WebP) {
                    let theirs = platform::decode(&still, Format::WebP).expect("read by Windows");
                    let far = |(a, b): (&[u8], &[u8])| a[3].abs_diff(b[3]) > 1 || a[3] > 0 && a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 2);
                    assert_eq!(ours.2.chunks(4).zip(theirs.2.chunks(4)).filter(|&pair| far(pair)).count(), 0, "the same pixels, but for rounding");
                }
            }
            // The whole file: its first frame. One cut short, or whose size its header does not say: none, and no panic.
            assert!(webp::decode(file).is_some());
            for cut in 0..file.len() {
                let _ = webp::decode(&file[..cut]);
            }
        }
        // One pixel without alpha: three bytes read, four given.
        let opaque = webp::decode(b"RIFF\x22\x00\x00\x00WEBPVP8 \x16\x00\x00\x000\x01\x00\x9d\x01*\x01\x00\x01\x00\x0e\xc0\xfe%\xa4\x00\x03p\x00\x00\x00\x00").expect("read");
        assert_eq!((opaque.0, opaque.1, opaque.2.len(), opaque.2[3]), (1, 1, 4, 255));
    }

    #[test]
    fn the_frame_shown_follows_the_delays_and_stops_after_the_last_play() {
        let a = Animation { width: 1, height: 1, frames: vec![vec![0; 4]; 3], delays: vec![100, 50, 50], plays: Some(2) };
        assert_eq!(a.frame_at(0.0), (0, Some(100.0)));
        assert_eq!(a.frame_at(99.0), (0, Some(100.0)));
        assert_eq!(a.frame_at(100.0), (1, Some(150.0)));
        assert_eq!(a.frame_at(199.0), (2, Some(200.0)));
        assert_eq!(a.frame_at(210.0), (0, Some(300.0)), "the second play");
        assert_eq!(a.frame_at(400.0), (2, None), "the last frame kept once both plays are over");
        let forever = Animation { plays: None, ..a.clone() };
        assert_eq!(forever.frame_at(100_010.0), (0, Some(100_100.0)));
        assert_eq!(frame_delay(0), 100);
        assert_eq!(frame_delay(10), 100);
        assert_eq!(frame_delay(11), 11);
        assert_eq!(frame_delay(16), 16);
    }

    #[test]
    fn a_still_image_is_one_frame() {
        if !cfg!(any(windows, target_os = "macos", target_os = "android")) {
            return;
        }
        let a = decode_frames_here(&png()).expect("decoded");
        assert!(!a.is_animated());
        assert_eq!(a.frame_at(1000.0), (0, None));
    }
}
