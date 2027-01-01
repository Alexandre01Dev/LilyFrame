//! The page's images as a host shows them: read from the bundle (packed until first shown), uploaded once through the
//! host's texture call, their pixels let go once on the GPU, a rounded variant cut per shown size and radius. An SVG
//! image the bundle does not carry (a page compiled in the process, an iframe's page) is read from its file or data:
//! URL the first time it is asked for and drawn at each size it is shown at (`svg::render`, the C# LilySvg). A raster
//! image the bundle does not carry (a PNG, a JPEG… of a page compiled in the process) is read from the site's folder
//! only (`set_site`; or a data: URL) and decoded by the system's codecs (`decode`) when it is first shown.

use crate::cold::Cold;
pub use crate::cold::never_on_disk;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

use crate::bundle::BundleImage;
use crate::view::{ImageTexture, LateSvg};

mod late;
pub mod prepared;
pub mod tiles;

/// Addresses are the keys here, an inline svg's its whole text (thousands of bytes, asked for several times a frame).
type AddressMap<V> = HashMap<String, V, AddressHash>;
type AddressSet = HashSet<String, AddressHash>;
/// The same, the address one text with the other maps that have it (`ImageStore::shared`): each kept its own, some 15 KB
/// an icon.
type SharedMap<V> = HashMap<Rc<str>, V, AddressHash>;
type SharedSet = HashSet<Rc<str>, AddressHash>;

/// How many addresses of svgs are kept at once: an inline svg a script animates is another address at each frame, its whole
/// text.
const SVGS_KEPT: usize = 1024;

/// A hash of long texts, sixteen bytes at a step (wyhash's folded product), seeded by the standard library's: a page
/// cannot choose addresses that meet.
#[derive(Clone)]
struct AddressHash([u64; 2]);

impl Default for AddressHash {
    fn default() -> Self {
        use std::hash::BuildHasher;
        let random = std::collections::hash_map::RandomState::new();
        AddressHash([random.hash_one(0u8), random.hash_one(1u8)])
    }
}

impl std::hash::BuildHasher for AddressHash {
    type Hasher = AddressHasher;
    fn build_hasher(&self) -> AddressHasher {
        AddressHasher { state: self.0[0], seed: self.0[1] }
    }
}

struct AddressHasher {
    state: u64,
    seed: u64,
}

impl std::hash::Hasher for AddressHasher {
    fn write(&mut self, bytes: &[u8]) {
        let (whole, rest) = bytes.as_chunks::<16>();
        let mut last = [0u8; 16];
        last[..rest.len()].copy_from_slice(rest);
        for part in whole.iter().chain([&last]) {
            let part = u128::from_le_bytes(*part);
            let product = u128::from(part as u64 ^ self.state) * u128::from((part >> 64) as u64 ^ self.seed);
            self.state = (product as u64 ^ (product >> 64) as u64).rotate_left(23) ^ self.state.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
        self.state ^= bytes.len() as u64;
    }

    fn finish(&self) -> u64 {
        let product = u128::from(self.state ^ 0xA076_1D64_78BD_642F) * u128::from(self.seed ^ 0xE703_7ED1_A0B4_28DB);
        product as u64 ^ (product >> 64) as u64
    }
}

const MAX_WEB_IMAGE_CACHE_BYTES: usize = 64 * 1024 * 1024;

/// Whether an address is a blob:'s, which its page makes and revokes.
fn is_blob(address: &str) -> bool {
    address.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("blob:"))
}

struct WebImageEntry {
    /// As it shows: turned by its EXIF orientation.
    size: (u32, u32),
    orientation: u8,
    svg: Option<Arc<str>>,
    bytes: Option<Arc<Cold>>,
    byte_len: usize,
    /// Held as well by each store that has a texture of it (`ImageStore::blobs`).
    shown: Arc<()>,
    /// Since when no script can name it (`revoke_web_image`).
    revoked: Option<std::time::Instant>,
}

impl WebImageEntry {
    fn put_away(&self) -> bool {
        self.bytes.as_ref().is_some_and(|b| !b.on_heap())
    }
}

/// A picture an inline svg's `image` names, decoded (`ImageStore::picture`): its address, the web image's bytes it was
/// decoded from, and how many bytes its pixels are.
struct InnerPicture {
    address: String,
    bytes: Option<Arc<Cold>>,
    /// A file's length and time (a web image may be one its loader wrote).
    file: Option<(u64, std::time::SystemTime)>,
    picture: crate::svg::Picture,
    size: usize,
}

/// How many bytes of pixels `InnerPicture`s may hold.
const INNER_PICTURES_AT_MOST: usize = 16 << 20;

#[derive(Default)]
struct WebImages {
    entries: AddressMap<WebImageEntry>,
    /// The answers kept for scripts (`answered_image_key`) by the address the page wrote, which its boxes are drawn by.
    names: AddressMap<String>,
    order: VecDeque<String>,
    total_bytes: usize,
}

impl WebImages {
    /// The image at an address as the page wrote it, or at a key.
    fn get(&self, address: &str) -> Option<&WebImageEntry> {
        self.entries.get(self.names.get(address).map_or(address, String::as_str))
    }
}

static WEB_IMAGES: OnceLock<Mutex<WebImages>> = OnceLock::new();
/// How many times a web image was put in the store (`web_images_changed`).
static WEB_IMAGES_CHANGED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Another number each time the pictures the page's scripts loaded change: an address may then name another picture.
pub(crate) fn web_images_changed() -> u64 {
    WEB_IMAGES_CHANGED.load(std::sync::atomic::Ordering::Relaxed)
}
static GRANTED_IMAGE_ROOTS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn web_images() -> &'static Mutex<WebImages> {
    WEB_IMAGES.get_or_init(|| Mutex::new(WebImages::default()))
}

fn granted_image_roots() -> &'static Mutex<Vec<String>> {
    GRANTED_IMAGE_ROOTS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Registers the folders granted to the live page (`fs` and `fs-read`) so `file:` `<img>` icons inside granted folders
/// (such as installed extensions in `~/.vscompiled/extensions`) may be resolved and decoded safely.
pub fn set_granted_image_roots(roots: &[std::path::PathBuf]) {
    let valid: Vec<String> = roots
        .iter()
        .filter_map(|p| crate::files::site_root(&crate::grants::display(p)))
        .collect();
    if let Ok(mut guard) = granted_image_roots().lock() {
        *guard = valid;
    }
}

pub fn within_granted_image_roots(full: &str) -> bool {
    granted_image_roots()
        .lock()
        .ok()
        .is_some_and(|roots| roots.iter().any(|r| lilyframe_compiler::site::within_root(r, full)))
}

/// Stores a remote (`http:`/`https:` fetched via capability-checked `net`) or `blob:` image's bytes under `url`,
/// returning its natural `(width, height)` when its header or SVG root is valid.
pub fn put_web_image(url: &str, bytes: Vec<u8>) -> Option<(u32, u32)> {
    // (What its server said of storing it is not told: only a page's own bytes may be put away.)
    let own = ["blob:", "data:"].iter().any(|s| url.trim().get(..5).is_some_and(|u| u.eq_ignore_ascii_case(s)));
    let size = store_web_image(url, bytes, !own).ok()?;
    web_images().lock().unwrap_or_else(|e| e.into_inner()).names.remove(url.trim());
    Some(size)
}

/// What the answer to an img's request of another origin is kept under for the scripts of `origin`: its address, resolved,
/// and whether CORS let that origin read it. (Kept by the address as written alone, a picture asked with CORS gave a canvas
/// the bytes of one asked without, once the page's `<base>` had moved between the two.)
pub fn answered_image_key(address: &str, cors: bool, origin: &str) -> String {
    format!("{}\n{} {origin}", address.replace('|', "%7C"), if cors { "cors" } else { "no-cors" })
}

/// How many bytes an image may have to be kept as its answer comes: as much as the bridge gives of one (03-html.js,
/// `MAX_REMOTE_IMAGE_BYTES`).
const MAX_ANSWERED_IMAGE_BYTES: usize = 8 << 20;

/// `put_web_image` of the answer to an img's own request (kept as `key`, drawn as `name`), its script told what `file_image_size` says of a file: "[w,h]"
/// as it shows (turned by its EXIF orientation), "[w,h,1]" for an SVG. The bytes given back when they are no image, or not
/// one kept. (Given to the script in base64, then back in base64 for its size and again to be kept, lemonde.fr's pictures
/// took a third of the time its scripts did.) `opaque`: bytes no script may be given, kept here whatever their length.
/// `no_store`: its server's word, its bytes and its frames never on a disk.
pub fn keep_answered_image(name: Option<&str>, key: &str, bytes: Vec<u8>, opaque: bool, no_store: bool) -> Result<String, Vec<u8>> {
    let drawn = name.map(str::trim).filter(|n| !n.is_empty() && !n.contains('|'));
    if !opaque && (bytes.len() > MAX_ANSWERED_IMAGE_BYTES || drawn.is_none()) {
        return Err(bytes);
    }
    let raster = crate::decode::format(&bytes).is_some();
    let (w, h) = store_web_image(key, bytes, no_store)?;
    let (w, h) = web_image_svg(key).and_then(|(text, _)| svg_told_size(&text)).unwrap_or((w, h));
    if let Some(name) = drawn {
        let mut store = web_images().lock().unwrap_or_else(|e| e.into_inner());
        if store.names.len() >= 4096 {
            let WebImages { names, entries, .. } = &mut *store;
            names.retain(|_, k| entries.contains_key(k));
        }
        store.names.insert(name.to_owned(), key.to_owned());
    }
    Ok(if raster { format!("[{w},{h}]") } else { format!("[{w},{h},1]") })
}

/// `put_web_image`, the bytes given back when they are not kept; `stays`: never written to a disk (`Cold::staying`).
fn store_web_image(url: &str, bytes: Vec<u8>, stays: bool) -> Result<(u32, u32), Vec<u8>> {
    let url = url.trim();
    if url.is_empty() || url.contains('|') || bytes.is_empty() || bytes.len() as u64 > lilyframe_compiler::site::MAX_IMAGE_BYTES {
        return Err(bytes);
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
    let trimmed = head.trim_start_matches(['\u{FEFF}', ' ', '\t', '\r', '\n']);
    let lower_head = trimmed.to_ascii_lowercase();
    let looks_svg = lower_head.starts_with("<svg")
        || ((lower_head.starts_with("<?xml") || lower_head.starts_with("<!doctype")) && lower_head.contains("<svg"));
    let mut entry = if looks_svg {
        let text = lilyframe_compiler::site::decode_text(&bytes);
        let Some(size) = svg_shown_size(&text) else { return Err(bytes) };
        let byte_len = text.len();
        WebImageEntry { size, orientation: 1, svg: Some(Arc::from(text.as_str())), bytes: None, byte_len, shown: Arc::default(), revoked: None }
    } else {
        let total_len = bytes.len() as u64;
        let head_slice = &bytes[..bytes.len().min(crate::decode::HEAD_BYTES)];
        let size = crate::decode::size_of_head(head_slice, total_len, &mut |at, count| {
            let from = usize::try_from(at).ok().filter(|&f| f <= bytes.len())?;
            let end = bytes.len().min(from.saturating_add(count));
            Some(bytes[from..end].to_vec())
        });
        let Some(size) = size.filter(|&(w, h)| w > 0 && h > 0) else { return Err(bytes) };
        let byte_len = bytes.len();
        let orientation = crate::decode::orientation(head_slice);
        WebImageEntry { size: crate::decode::turned(size, orientation), orientation, svg: None, bytes: Some(Cold::staying(bytes, stays)), byte_len, shown: Arc::default(), revoked: None }
    };
    let size = entry.size;
    let mut store = web_images().lock().unwrap_or_else(|e| e.into_inner());
    WEB_IMAGES_CHANGED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Some(prev) = store.entries.remove(url) {
        store.total_bytes = store.total_bytes.saturating_sub(prev.byte_len);
        store.order.retain(|k| k != url);
        entry.shown = prev.shown;
    }
    while store.total_bytes + entry.byte_len > MAX_WEB_IMAGE_CACHE_BYTES {
        let Some(oldest) = store.order.pop_front() else { break };
        if let Some(gone) = store.entries.remove(&oldest) {
            store.total_bytes = store.total_bytes.saturating_sub(gone.byte_len);
        }
    }
    store.total_bytes += entry.byte_len;
    store.order.push_back(url.to_owned());
    store.entries.insert(url.to_owned(), entry);
    Ok(size)
}

/// The page's scripts let go of a blob: address and of every img that had it: its picture stays while a texture is made of it,
/// or may still be, as a style shows it.
pub fn revoke_web_image(url: &str) {
    // (No other address is a page's to let go of: the store is the whole process's, and what it fetched of the web is in it.)
    let Some(url) = Some(url.trim()).filter(|u| is_blob(u)) else { return };
    let mut store = web_images().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = store.entries.get_mut(url) {
        entry.revoked = Some(std::time::Instant::now());
        REVOKED.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Whether a picture of the web's store was revoked and is still in it.
static REVOKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Those revoked `for_` ago or more, that no store shows, go.
fn let_go_of_revoked(for_: std::time::Duration) {
    let mut store = web_images().lock().unwrap_or_else(|e| e.into_inner());
    let WebImages { entries, order, total_bytes, .. } = &mut *store;
    order.retain(|url| {
        let goes = entries.get(url).is_some_and(|e| e.revoked.is_some_and(|at| at.elapsed() >= for_) && Arc::strong_count(&e.shown) == 1);
        if goes && let Some(gone) = entries.remove(url) {
            *total_bytes = total_bytes.saturating_sub(gone.byte_len);
        }
        !goes
    });
    REVOKED.store(entries.values().any(|e| e.revoked.is_some()), std::sync::atomic::Ordering::Relaxed);
}

/// The bytes the fetched images' cache holds (`put_web_image`; at most 64 MB), for the memory budget.
pub fn web_images_bytes() -> u64 {
    web_images().lock().map_or(0, |s| s.entries.values().filter(|e| !e.put_away()).map(|e| e.byte_len as u64).sum())
}

/// At rest: the fetched rasters' files put out of the process's memory (`cold`), read from there when one is decoded
/// again; the bytes given back.
pub fn put_web_images_away() -> usize {
    // (Written without the store's lock, which a frame being drawn may want.)
    let Ok(mut held) = web_images().lock().map(|s| s.entries.values().filter(|e| !e.put_away()).filter_map(|e| e.bytes.clone()).collect::<Vec<_>>()) else { return 0 };
    let freed = crate::cold::put_away(held.iter_mut());
    if freed > 0
        && let Ok(mut store) = web_images().lock()
    {
        let away: HashMap<u64, &Arc<Cold>> = held.iter().map(|b| (b.id(), b)).collect();
        for bytes in store.entries.values_mut().filter_map(|e| e.bytes.as_mut()) {
            if let Some(&b) = away.get(&bytes.id()) {
                *bytes = b.clone();
            }
        }
    }
    freed
}

/// Lets go of the oldest fetched images until about `max` bytes are given back (the memory budget's releaser, pressed
/// only); returns the bytes given back. What is lost, as with the cache's own eviction past its 64 MB: a canvas asks the
/// bridge, which fetches the bytes again (`image.bytes`), but an `<img>` whose page is compiled again no longer resolves
/// its source (`resolve_live_image`) until the bridge puts it again; the textures already drawn stay.
pub fn release_web_images(max: u64) -> u64 {
    let Ok(mut store) = web_images().lock() else { return 0 };
    let mut freed = 0u64;
    let mut at = 0;
    while freed < max && at < store.order.len() {
        // (One put away at rest takes nothing: kept.)
        if store.entries.get(&store.order[at]).is_some_and(WebImageEntry::put_away) {
            at += 1;
            continue;
        }
        let Some(oldest) = store.order.remove(at) else { break };
        if let Some(gone) = store.entries.remove(&oldest) {
            store.total_bytes = store.total_bytes.saturating_sub(gone.byte_len);
            freed += gone.byte_len as u64;
        }
    }
    freed
}

/// The size an SVG image's text shows at: its natural size (300 by 150 with neither size nor ratio, a side of 0 made
/// 32), whole pixels up; None for text that is no SVG.
fn svg_shown_size(text: &str) -> Option<(u32, u32)> {
    if !crate::svg::is_svg_text(text) {
        return None;
    }
    let (w, h) = match crate::svg::natural_size(text) {
        Some(size) => size,
        None if crate::svg::is_svg(text) => (300.0, 150.0),
        None => return None,
    };
    Some(((if w > 0.0 { w } else { 32.0 }).ceil() as u32, (if h > 0.0 { h } else { 32.0 }).ceil() as u32))
}

/// The size an SVG image has for a page's scripts, its img's naturalWidth and naturalHeight: what its root says of it in 300 by
/// 150 (`Sides::size_in`), the nearest whole pixels (Edge 159; 0 for a side of less than half a one).
fn svg_told_size(text: &str) -> Option<(u32, u32)> {
    let (w, h) = crate::svg::sides(text).filter(|_| crate::svg::is_svg_text(text))?.size_in(300.0, 150.0);
    Some((w.round() as u32, h.round() as u32))
}

/// An image file's size as it shows, for the bridge's `image.size` (its img's naturalWidth and naturalHeight before
/// its canvases decode it): "[w,h]" for a raster, its head's size turned by its EXIF orientation (decode.rs, the rules
/// a canvas draws it by); "[w,h,1]" for an SVG (`svg_told_size`); None for no file, or no image.
pub fn file_image_size(path: &std::path::Path) -> Option<String> {
    /// The sizes read last, by the file and its stamp: a page asks for each of its pictures' several times.
    static READ: Mutex<VecDeque<(String, (u64, Option<std::time::SystemTime>), Option<String>)>> = Mutex::new(VecDeque::new());
    const READ_MOST: usize = 256;
    let path = path.to_str()?;
    let stamp = lilyframe_compiler::held::stamp(path)?;
    let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, size)) = read.iter().find(|(p, s, _)| *s == stamp && p == path) {
        return size.clone();
    }
    drop(read);
    let size = read_image_size(path, stamp.0);
    read = READ.lock().unwrap_or_else(|e| e.into_inner());
    read.retain(|(p, _, _)| p != path);
    if read.len() >= READ_MOST {
        read.pop_front();
    }
    read.push_back((path.to_owned(), stamp, size.clone()));
    size
}

fn read_image_size(path: &str, length: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let head = match lilyframe_compiler::site::read_image_head(path, crate::decode::HEAD_BYTES) {
        Some((head, _)) => head,
        None => lilyframe_compiler::site::image_head(&mut lilyframe_compiler::held::open(path).ok()?, crate::decode::HEAD_BYTES).ok()?,
    };
    if crate::decode::format(&head).is_some() {
        let size = crate::decode::size_of_head(&head, length, &mut |at, count| {
            let mut file = lilyframe_compiler::held::open(path).ok()?;
            let mut part = Vec::new();
            file.seek(SeekFrom::Start(at)).ok()?;
            (&mut file).take(count as u64).read_to_end(&mut part).ok()?;
            Some(part)
        })?;
        let (w, h) = crate::decode::turned(size, crate::decode::orientation(&head));
        return Some(format!("[{w},{h}]"));
    }
    if length > lilyframe_compiler::site::MAX_IMAGE_BYTES {
        return None;
    }
    let (w, h) = svg_told_size(&lilyframe_compiler::site::decode_text(&lilyframe_compiler::held::read(path).ok()?))?;
    Some(format!("[{w},{h},1]"))
}

pub fn has_web_image(address: &str) -> bool {
    web_images().lock().ok().is_some_and(|s| s.get(address.trim()).is_some())
}

pub fn web_image_size(address: &str) -> Option<(u32, u32)> {
    web_images().lock().ok()?.get(address.trim()).map(|e| e.size)
}

fn web_image_is_svg(address: &str) -> bool {
    web_images().lock().ok().is_some_and(|s| s.get(address).is_some_and(|e| e.svg.is_some()))
}

fn web_image_svg(address: &str) -> Option<(Arc<str>, (u32, u32))> {
    let store = web_images().lock().ok()?;
    let entry = store.get(address)?;
    Some((entry.svg.as_ref()?.clone(), entry.size))
}

fn web_image_raster_size(address: &str) -> Option<(u32, u32)> {
    let (address, in_file) = as_in_file(address);
    let store = web_images().lock().ok()?;
    let entry = store.get(address)?;
    entry.bytes.is_some().then(|| if in_file { crate::decode::turned(entry.size, entry.orientation) } else { entry.size })
}

/// A raster's address without its mark (`site::AS_IN_FILE`), and whether it had it: its pixels are its file's, not turned.
fn as_in_file(address: &str) -> (&str, bool) {
    address.strip_suffix(lilyframe_compiler::site::AS_IN_FILE).map_or((address, false), |a| (a, true))
}

/// The bytes `put_web_image` keeps for an address (a raster's), while it keeps them.
pub fn web_image_bytes(address: &str) -> Option<Arc<Cold>> {
    let store = web_images().lock().ok()?;
    store.get(address)?.bytes.clone()
}

/// The file of the image kept for an address, in base64, for a canvas of the page to draw it (the bridge's `image.bytes`): a
/// raster's bytes, or an SVG's text, which the bridge draws at the pixels its canvas shows of it. `given`: that a script gave
/// for it (`put_web_image`), its own to have back, unlike an answer drawn by that address.
pub fn kept_image_file(address: &str, given: bool) -> Option<String> {
    let (bytes, svg) = {
        let store = web_images().lock().ok()?;
        let entry = if given { store.entries.get(address) } else { store.get(address) }?;
        (entry.bytes.clone(), entry.svg.clone())
    };
    match svg {
        Some(text) => Some(crate::files::base64_encode(text.as_bytes())),
        None => bytes.map(|bytes| crate::files::base64_encode(&bytes)),
    }
}

/// The name to save an image by: its address's own, else `image`, with what its bytes are.
pub fn file_name(address: &str, bytes: &[u8]) -> String {
    // (On Windows a file of the site's is named with the system's separators.)
    let apart = |c: char| c == '/' || cfg!(windows) && c == '\\';
    let own = address.split(['?', '#']).next().unwrap_or("").rsplit(apart).next().unwrap_or("");
    let own = lilyframe_compiler::site::unescape(own);
    if !address.starts_with("data:") && !address.starts_with("blob:") && own.contains('.') && !own.contains('/') {
        return own;
    }
    let kind = match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, ..] => "jpg",
        [b'G', b'I', b'F', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', ..] => "avif",
        [b'<', ..] => "svg",
        _ => "bin",
    };
    format!("image.{kind}")
}

/// Resolves a live-page image source beyond the site's own folder: a cached remote/blob image (`put_web_image`) or a
/// `file:` URL inside `GRANTED_IMAGE_ROOTS`.
pub fn resolve_live_image(src: &str) -> Option<String> {
    let trimmed = lilyframe_compiler::site::image_asked(src).1.trim();
    if has_web_image(trimmed) {
        return Some(trimmed.to_owned());
    }
    let path = lilyframe_compiler::site::file_url_path(trimmed)?;
    let full = lilyframe_compiler::site::full_path(&path);
    within_granted_image_roots(&full).then_some(full)
}

/// Natural size for a live-page image source resolved via `resolve_live_image`.
pub fn live_image_size(src: &str) -> Option<(f64, f64)> {
    let trimmed = lilyframe_compiler::site::image_asked(src).1.trim();
    if let Some((w, h)) = web_image_size(trimmed) {
        return Some((w as f64, h as f64));
    }
    let path = lilyframe_compiler::site::file_url_path(trimmed)?;
    let full = lilyframe_compiler::site::full_path(&path);
    within_granted_image_roots(&full).then(|| lilyframe_compiler::site::image_size(&full)).flatten()
}

/// The pixels a page's pictures may have together to be read for the shapes of its floats, drawn or decoded where its
/// styles are computed: four SVG images 4,000 pixels a side. A float has none past them, until some are no longer asked for
/// (`ShapePictures::room`).
const PAGE_SHAPE_PIXELS: u64 = 1 << 26;

/// What is kept of a picture in the same pixels: for itself, and for each of its rows (16 MB of rows in all).
const KEPT_PICTURE: u64 = 4096;
const KEPT_ROW: u64 = 32;

/// How long a picture is held to be in use after a style asked for it: what a page asks to be read in that time is bounded.
const SHAPE_IN_USE: std::time::Duration = std::time::Duration::from_secs(1);

/// What a picture covers, as it was read.
struct SeenPicture {
    /// Its file's length and time.
    stamp: Option<(u64, std::time::SystemTime)>,
    rows: Option<lilyframe_compiler::clip_path::ImageRows>,
    /// Of `PAGE_SHAPE_PIXELS`.
    cost: u64,
    asked: std::time::Instant,
    /// When there was no room to read it.
    refused: Option<std::time::Instant>,
}

/// The pictures a page's floats take their shapes from.
#[derive(Default)]
pub struct ShapePictures {
    /// What each covers, by its address (its length and two hashes) and the alpha asked.
    seen: RefCell<HashMap<([u64; 3], u64), SeenPicture>>,
    hashes: [std::collections::hash_map::RandomState; 2],
    /// Of `PAGE_SHAPE_PIXELS`, and when those no longer asked for were last let go.
    spent: std::cell::Cell<u64>,
    swept: std::cell::Cell<Option<std::time::Instant>>,
}

impl ShapePictures {
    /// Takes `pixels` of the page's, those of the pictures no style asked for lately given back when they are needed: no
    /// more often than such a picture may be let go, so that a page has at most `PAGE_SHAPE_PIXELS` read in that time.
    fn room(&self, pixels: u64, now: std::time::Instant) -> Option<()> {
        let fits = || self.spent.get().checked_add(pixels).filter(|&spent| spent <= PAGE_SHAPE_PIXELS);
        if fits().is_none() && !self.swept.get().is_some_and(|last| now.duration_since(last) < SHAPE_IN_USE) {
            self.swept.set(Some(now));
            self.seen.borrow_mut().retain(|_, picture| {
                let used = now.duration_since(picture.asked) < SHAPE_IN_USE;
                if !used {
                    self.spent.set(self.spent.get() - picture.cost);
                }
                used
            });
        }
        fits().map(|spent| self.spent.set(spent))
    }

    /// What a picture covers above an alpha (`shape-image-threshold`), for a float's `shape-outside`: one of the page's own
    /// only, a data: URL or a file of its site's folder `root` (another origin's is kept outside it, a redirect's too: CSS
    /// Shapes 1 §3.2 asks it with CORS, which the store does not know of), its data: URLs alone in an iframe (`frame`), whose
    /// origin is not known here. As the picture shows, turned by its EXIF orientation; at most as many rows as the core reads,
    /// each then all that several of the picture's cover.
    pub fn rows(&self, address: &str, threshold: f64, root: &str, frame: bool) -> Option<lilyframe_compiler::clip_path::ImageRows> {
        self.rows_at(std::time::Instant::now(), address, threshold, root, frame)
    }

    fn rows_at(&self, now: std::time::Instant, address: &str, threshold: f64, root: &str, frame: bool) -> Option<lilyframe_compiler::clip_path::ImageRows> {
        use std::hash::BuildHasher;
        const MOST_ROWS: usize = 4096;
        let data = address.get(..5).is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:"));
        if !data && (frame || !lilyframe_compiler::site::within_root(root, address)) {
            return None;
        }
        let stamp = if data { None } else { lilyframe_compiler::held::stamp(address).and_then(|(length, modified)| Some((length, modified?))) };
        // (By its length and two hashes: a data: URL may be long, and is asked again at each style of its float.)
        let [a, b] = &self.hashes;
        let key = ([address.len() as u64, a.hash_one(address), b.hash_one(address)], threshold.to_bits());
        if let Some(seen) = self.seen.borrow_mut().get_mut(&key) {
            let again = seen.refused.is_some_and(|then| now.duration_since(then) >= SHAPE_IN_USE);
            if seen.stamp == stamp && !again {
                seen.asked = now;
                return seen.rows.clone();
            }
        }
        // (Another picture in its place, or one there was no room for.)
        if let Some(was) = self.seen.borrow_mut().remove(&key) {
            self.spent.set(self.spent.get() - was.cost);
        }
        let (cost, full) = (std::cell::Cell::new(0), std::cell::Cell::new(false));
        let spend = |pixels: u64| {
            let room = self.room(pixels, now);
            full.set(full.get() || room.is_none());
            room.map(|()| cost.set(cost.get() + pixels))
        };
        // (A picture that is none counts as well: what is kept of it.)
        spend(KEPT_PICTURE)?;
        let read = || {
            let bytes = lilyframe_compiler::site::read_image(address)?;
            if let Some((width, height)) = crate::decode::size(&bytes) {
                spend(u64::from(width) * u64::from(height))?;
            }
            let drawn = || svg_of_its_size(&lilyframe_compiler::site::decode_text(&bytes), &spend);
            let picture = match crate::decode::decode(&bytes) {
                Some(picture) => crate::decode::as_shown(picture, crate::decode::orientation(&bytes)),
                None => drawn()?,
            };
            let (width, height, rgba) = picture;
            let (w, h) = (width as usize, height as usize);
            if w == 0 || h == 0 || rgba.len() < w.checked_mul(h)?.checked_mul(4)? {
                return None;
            }
            let count = h.min(MOST_ROWS);
            spend(count as u64 * KEPT_ROW)?;
            let mut rows = vec![[1.0f32, 0.0]; count];
            for (y, pixels) in rgba.chunks_exact(w * 4).take(h).enumerate() {
                let over = |pixel: &[u8]| f64::from(pixel[3]) > (threshold * 255.0).round();
                let Some(first) = pixels.chunks_exact(4).position(over) else { continue };
                let last = pixels.chunks_exact(4).rposition(over).unwrap_or(first) + 1;
                let row = &mut rows[y * count / h];
                let (from, to) = (first as f32 / w as f32, last as f32 / w as f32);
                *row = if row[0] > row[1] { [from, to] } else { [row[0].min(from), row[1].max(to)] };
            }
            Some(lilyframe_compiler::clip_path::ImageRows { size: (f64::from(width), f64::from(height)), rows: rows.into() })
        };
        let rows = read();
        if full.get() {
            self.spent.set(self.spent.get() - (cost.get() - KEPT_PICTURE));
            cost.set(KEPT_PICTURE);
        }
        self.seen.borrow_mut().insert(key, SeenPicture { stamp, rows: rows.clone(), cost: cost.get(), asked: now, refused: full.get().then_some(now) });
        rows
    }
}

/// An SVG image drawn at its own size, a pixel to a unit, once `spend` takes its pixels: None for one without a size, or
/// larger than a picture shown whole on a screen would be.
fn svg_of_its_size(text: &str, spend: &dyn Fn(u64) -> Option<()>) -> Option<(u32, u32, Vec<u8>)> {
    const MOST: f64 = 4096.0;
    let (w, h) = Some(text).filter(|text| crate::svg::is_svg_text(text)).and_then(crate::svg::natural_size)?;
    let side = |size: f64| (size >= 1.0 && size <= MOST).then(|| size.round() as u32);
    let (w, h) = (side(w)?, side(h)?);
    spend(u64::from(w) * u64::from(h))?;
    Some((w, h, crate::svg::render(text, w, h)?))
}

/// An svg this thread drew (`ImageStore::redrawn`).
struct Redrawn {
    /// The drawing it is one state of (`drawing_of`), and its pixels' size.
    of: (u64, u32, u32),
    /// Its picture, when it had been drawn at one of the frames before too.
    picture: Option<crate::svg::Drawn>,
    frame: u64,
}

/// How many frames an svg not drawn again is remembered for, and the fewest pixels it is worth it for.
const REDRAWN_WITHIN: u64 = 12;
const REDRAWN_LEAST: u64 = 64 * 64;
/// How many are remembered at once.
const REDRAWN_MOST: usize = 128;

/// What an svg's key says of the drawing it is one state of: its root element's tag for one of the page's (what a script
/// changes is in it), its address for another.
fn drawing_of(key: &str) -> u64 {
    let address = svg_key(key).0;
    let own = address.strip_prefix("data:image/svg+xml,").and_then(|markup| markup.find("%3E").map(|end| &markup[..end]));
    std::hash::BuildHasher::hash_one(&std::hash::BuildHasherDefault::<std::hash::DefaultHasher>::default(), own.unwrap_or(address))
}

/// A large svg of plain shapes, in what a graphics card draws at once (`ImageStore::svg_parts`): in its own pixels.
pub struct SvgParts {
    /// The texture of `crossed` and its size; 0 when there is none.
    pub texture: u32,
    pub size: (u32, u32),
    /// `[x, y, width, height]` in the picture, all of a colour (RGBA).
    pub flat: Vec<([u32; 4], u32)>,
    /// The same, with where its pixels are in the texture.
    pub crossed: Vec<([u32; 4], [u32; 2])>,
}

struct Parted {
    /// Its key's hash, and the last of the host's frames that drew it.
    key: u64,
    frame: u64,
    parts: Rc<SvgParts>,
}

pub struct ImageStore {
    images: AddressMap<BundleImage>,
    svgs: AddressSet,
    uploaded: AddressMap<ImageTexture>,
    /// Upload a raster no larger than it is drawn (box-filtered down): far less texture memory for a photo shown
    /// smaller than it is, at the price of pixels that differ from a GPU's own minification. Off by default.
    pub displayed: bool,
    /// Textures uploaded, for memory reports.
    pub textures: usize,
    pub texture_bytes: usize,
    /// SVG images read from their address (None: not there, or not SVG this draws), with their natural size (300×150
    /// for one with none).
    svg_texts: RefCell<SharedMap<Option<(Rc<str>, (u32, u32))>>>,
    /// The last pictures decoded for the `image`s of inline svgs (`picture`), the latest last: a gauge's gradient, whose
    /// svg a script changes at each frame, was decoded again each time.
    decoded: RefCell<Vec<InnerPicture>>,
    /// Files whose name does not tell their kind, and whether each is an SVG (`is_svg_file`).
    svg_files: RefCell<AddressMap<bool>>,
    /// The addresses of SVG images found with a width and a height of their own (`size_in`), as `svg_texts` has them.
    sized_svgs: RefCell<SharedSet>,
    /// What an inline svg whose overflow is visible draws past its box, by address, at each size asked (`svg_overflow`).
    svg_overflows: RefCell<SharedMap<Vec<((u32, u32), Option<[f64; 4]>)>>>,
    /// The folder an SVG image named by its address is read from (`set_root`: the site's, or the bundle's): none, no
    /// file is read.
    root: Option<String>,
    /// The large gradient rasters being made on a worker, by key: drawn once made. One gradient has one worker at a time:
    /// a box whose size is animated asks for another size every frame, and a worker's result for a size no longer asked
    /// for is let go (each one kept was a raster of the box's size: 106 MB after twenty pane moves in scalpel's window).
    /// With the frame that last asked for it (`ASKED_WITHIN`).
    rendering: AddressMap<(std::thread::JoinHandle<Vec<u8>>, u64)>,
    /// The sizes of gradients (`SETTLE_PIXELS` or more) asked for while another size of the same gradient is there to draw, by key: when
    /// first and last asked. A worker makes one once it has been asked for `SETTLE` without a gap (`SETTLE_GAP`): a
    /// window resized live asks for another size at every frame, and each was a raster of the box's size made and
    /// uploaded (scalpel's window, 506 sizes: 1.6 GB uploaded, a core busy throughout); the view draws the size it has,
    /// stretched, meanwhile.
    settling: AddressMap<(std::time::Instant, std::time::Instant)>,
    /// The folder of the site a page compiled in the process comes from (`set_site`): its raster images are read from
    /// it, and from nowhere else. None (a bundle's page): none is read.
    site: Option<String>,
    /// The raster images asked for so far, by address: their natural size, read from their header (None: not the
    /// site's, not there, not one of the formats decoded, or past the bounds). Their pixels are decoded when first
    /// drawn, and let go once uploaded.
    rasters: RefCell<AddressMap<Option<(u32, u32)>>>,
    /// The raster images being decoded on a worker, by address (when it started), those waiting for a worker, and those
    /// that failed (not decoded, too slow, past the page's budgets): not asked for again.
    decoding: AddressMap<Decoding>,
    queued: AddressSet,
    refused: AddressSet,
    /// Those decoded once and not shown, for want of room among what the page shows at once: decoded again once there is
    /// (`make_room`). And those of them its page is to be told of (`take_refused`).
    no_room: AddressMap<NoRoom>,
    refused_now: AddressSet,
    /// Upload refused by the host: retry once, then wait for a smaller texture footprint.
    upload_failures: AddressMap<Option<usize>>,
    /// The page's budgets (the audit of site-images, E1): the pixels its raster images' textures hold, and all those
    /// decoded for it so far.
    pub raster_texture_pixels: u64,
    pub raster_decoded_pixels: u64,
    /// `PAGE_TEXTURE_PIXELS` (less, in a test).
    pub most_raster_pixels: u64,
    /// What is asked for is not in the window yet, but about to be (`Host::pictures_ahead`): it is given the room and the
    /// decoders the pictures seen leave, and gives them back as soon as one needs them.
    pub ahead: bool,
    /// The page's frames are given one by one (froglight's give_frames.rs).
    pub frames_given: bool,
    /// The bytes of pictures asked for ahead and not drawn yet that the page may have at once: `AHEAD_BYTES`, or what a film's maker
    /// lets it have.
    pub ahead_bytes: u64,
    /// The pictures asked for ahead by the page's scripts and not come yet (`want`).
    wanted: VecDeque<String>,
    /// Where photographs are opened for the card to read (None: in this process's memory, then copied to the card).
    pub boards: Option<std::sync::Arc<dyn Boards>>,
    /// Those a texture shows, and its name.
    shown_boards: Vec<(u32, Box<dyn Board>)>,
    /// How many textures were made on one.
    pub on_boards: u64,
    /// The large gradients asked for are made at once, by all the cores (`gradients_at_once`); how long a pixel of them takes so, in
    /// nanoseconds, as the last ones did.
    at_once: bool,
    pixel_takes: f64,
    /// Each picture of the page is waited for by who takes it (a capture, a film drawn picture by picture): its gradients are all made
    /// before it is drawn, with all their pixels, however long that is.
    pub waited_for: bool,
    /// Where each address asked so far may be read from (`raster_address`'s answer, None: nowhere), found once: the
    /// file system is asked for an address never seen only, not at every draw (É1 of the check of 61935a0: two
    /// canonicalize a draw, 0.3 ms: a file named 10,000 times took 5.3 s a frame for ever). `address_checks` counts
    /// the times it was asked.
    addresses: RefCell<SharedMap<Option<String>>>,
    pub address_checks: std::cell::Cell<u64>,
    /// The textures of each raster image, by address: one a size and rounding it is drawn at (`Variant`). When another
    /// is uploaded, those not drawn since it was first asked for are let go (N2: a photo in `width: 100%` kept a
    /// texture a window width, 98 of them, then was shown no more). `dropped` holds their textures for the host to
    /// delete (`take_dropped`); `clock` counts the draws of raster images, `frame` the host's frames (`begin_frame`): a
    /// texture drawn in the frame being made is never let go (N5 of the check of 2a70c60).
    variants: AddressMap<Vec<Variant>>,
    asked: AddressMap<u64>,
    clock: u64,
    frame: u64,
    dropped: Vec<u32>,
    /// The svgs drawn before all the pictures their `image`s name were here (`svg_pictures`): drawn again at their next
    /// draw in another frame, their texture let go.
    incomplete: AddressSet,
    /// The svgs this thread drew at the last frames, in their order: one drawn again is drawn from its picture before.
    redrawn: Vec<Redrawn>,
    /// The svgs being drawn on other threads (`svg_late`) and the last frame each was asked for in; the pictures the
    /// `image`s of the last inline svgs name, by their hrefs.
    late: Vec<(Arc<late::Job>, u64)>,
    /// The large pictures of plain shapes drawn in parts (`svg_parts`), by who shows them; the last keys that are none.
    parted: HashMap<usize, Parted>,
    /// Textures of theirs that another took the place of while something else still showed them (a page transition, the page as it was).
    parted_before: Vec<u32>,
    /// The blob: pictures there is a texture of, each held at the process's store (`WebImageEntry::shown`).
    blobs: AddressMap<Arc<()>>,
    whole: std::collections::VecDeque<u64>,
    inner_hrefs: Vec<String>,
    /// Each texture uploaded: its bytes, and the last of the host's frames that drew it (`release_undrawn`).
    held: HashMap<u32, (usize, u64)>,
    /// When each texture uploaded was (`uploads`, another for each), and the raster image it is of: what the view draws
    /// again without asking for it by its key (`again`); and whether the last picture asked stays as it is (`stays`).
    made: HashMap<u32, (u64, Option<Rc<str>>)>,
    uploads: u64,
    steady: Option<u32>,
    /// How long a decode is waited for (`decode::MAX_TIME`; a test sets less).
    pub decode_time: std::time::Duration,
    /// The moment the inline svgs' CSS animations are drawn at (`svg_motion`, ms; `set_motion_time`), the moment each
    /// texture of an animated svg was drawn at, by its key, and the last of the host's frames that drew one of them
    /// still running (`moving`).
    motion_time: f64,
    moments: AddressMap<(f64, bool)>,
    moved_in: Option<u64>,
    /// The animated raster images (GIF, WebP: `decode::decode_frames_here`) by key: their frames at the size last
    /// decoded and the moment (`motion_time`) they started, as Blink starts an image's animation when it is first
    /// shown; their frames' pixels in all (`animation_pixels`, within `PAGE_ANIMATION_PIXELS`).
    animations: AddressMap<Animated>,
    pub animation_pixels: u64,
    /// The frame each texture of an animated image shows (by its key among the uploaded ones) and its size.
    showing: AddressMap<(usize, (u32, u32))>,
    /// The moment the next frame of an animated image drawn in a frame of the host's comes (`next_change`), and that
    /// frame.
    next_frame: Option<(u64, f64)>,
}

/// An animated raster image's frames (at the size decoded) and when it started.
struct Animated {
    motion: Motion,
    start: f64,
}

/// An animated image's size and delays (`timing`, its own `frames` empty) and its frames, out of the process's memory
/// when they are worth a file (`cold`): each is read once a turn of its loop, to be uploaded. On the heap, Discord's
/// animated pictures held some 20 MB for good.
struct Motion {
    timing: crate::decode::Animation<()>,
    frames: Vec<Arc<Cold>>,
}

impl Motion {
    fn new(animation: crate::decode::Animation<Arc<Cold>>) -> Self {
        let crate::decode::Animation { width, height, mut frames, delays, plays } = animation;
        // (The small ones together: a large one was as it was made, `kept`.)
        crate::cold::put_away(frames.iter_mut());
        Motion { timing: crate::decode::Animation { width, height, frames: Vec::new(), delays, plays }, frames }
    }

    /// A frame just composed, out of memory at once when it is worth a file of its own (but the first, which is all a
    /// still image has). `stays`: its image's file does (`Cold::staying`).
    fn kept(rgba: Vec<u8>, first: bool, stays: bool) -> Arc<Cold> {
        let mut frame = Cold::staying(rgba, stays);
        if !first {
            crate::cold::put_away(std::iter::once(&mut frame));
        }
        frame
    }

    /// How many pixels its frames hold in all.
    fn pixels(&self) -> u64 {
        self.frames.len() as u64 * u64::from(self.timing.width) * u64::from(self.timing.height)
    }
}

/// A texture of a raster image: its key among the uploaded ones, its pixels in the page's budget, when it was last
/// drawn (the store's `clock`) and in which of the host's frames (its `frame`).
struct Variant {
    key: String,
    pixels: u64,
    used: u64,
    frame: u64,
    texture: u32,
}

/// How wide the texture kept under `made` is, when it is one of the image `key` made smaller (`raster_image`'s key), with
/// the corners `rounded` and the ending `suffix`.
fn made_width(made: &str, key: &str, rounded: Option<(f32, f32, f32)>, suffix: &str) -> Option<u32> {
    let rest = made.strip_prefix(key)?;
    let rest = match rounded {
        Some((w, h, r)) => rest.strip_prefix(format!("|{w:.0}x{h:.0}|{r:.1}").as_str())?,
        None => rest,
    };
    rest.strip_prefix('@')?.strip_suffix(suffix)?.split_once('x')?.0.parse().ok()
}

/// A raster image a worker is decoding.
struct Decoding {
    pixels: std::sync::mpsc::Receiver<Option<Decoded>>,
    since: std::time::Instant,
    /// The frame that last asked for the image (`UNASKED`).
    asked: u64,
    /// The size its pixels are made for (None: its own), and the frame that last asked for that one: an image drawn at two
    /// sizes has one worker at a time, whose pixels are not the other size's.
    at: Option<(u32, u32)>,
    at_asked: u64,
    /// Asked for by a script before the page draws it (`ImageStore::want`): kept until it is drawn, `UNDRAWN` at the longest.
    ahead: bool,
    /// What came, looked at by who asked for it ahead and not taken by the paint yet.
    came: Option<Option<Decoded>>,
    /// When who asked for it ahead was told that it is there.
    told: Option<std::time::Instant>,
}

impl Decoding {
    /// Whether its worker is done: with its pixels, or without any.
    fn done(&mut self, most: std::time::Duration) -> Option<bool> {
        if self.came.is_none() {
            self.came = match self.pixels.try_recv() {
                Ok(decoded) => Some(decoded),
                Err(std::sync::mpsc::TryRecvError::Empty) if self.since.elapsed() <= most => None,
                Err(_) => Some(None),
            };
        }
        self.came.as_ref().map(Option::is_some)
    }
}

/// The bytes of pictures asked for ahead and not drawn yet that a page may have at once: the next ones wait their turn.
pub const AHEAD_BYTES: u64 = 64 << 20;
/// How long a picture asked for ahead is kept while nothing draws it; and while nothing does and others wait for its room.
const UNDRAWN: std::time::Duration = std::time::Duration::from_secs(20);
const UNDRAWN_BEFORE_OTHERS: std::time::Duration = std::time::Duration::from_secs(1);

/// A raster image decoded by a worker: its natural size, and its pixels at the size they are kept at (its own, or the
/// smaller one it was asked at: `width`, `height`).
struct Decoded {
    natural: (u32, u32),
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    /// An animated image's frames at that size (`rgba` the first), None for a still one.
    motion: Option<Motion>,
    /// Its pixels, in the card's own memory (`Boards`): `rgba` is empty then.
    board: Option<Box<dyn Board>>,
}

/// A photograph opened on a board of its size; None for one the photographs' reader does not take, or without a board.
fn on_a_board(bytes: &[u8], boards: &dyn Boards) -> Option<Decoded> {
    #[cfg(target_os = "macos")]
    {
        let (width, height) = crate::decode::jpeg::takes(bytes).filter(|&(w, h)| crate::decode::allowed(w, h))?;
        let mut board = boards.take(width, height).filter(|b| b.size() == (width, height))?;
        let read = board.write(&mut |rows, row| crate::decode::jpeg::read_rows(bytes, (width, height), rows, row));
        read.then(|| Decoded { natural: (width, height), width, height, rgba: Vec::new(), motion: None, board: Some(board) })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (bytes, boards);
        None
    }
}

/// A board's pixels copied out of it, in the order an upload wants them.
fn off_the_board(board: &mut dyn Board) -> Vec<u8> {
    let (w, h) = (board.size().0 as usize, board.size().1 as usize);
    let mut rgba = Vec::with_capacity(w * h * 4);
    board.write(&mut |rows, row| {
        for line in rows.chunks(row).take(h) {
            rgba.extend(line[..w * 4].as_chunks::<4>().0.iter().flat_map(|&[b, g, r, a]| [r, g, b, a]));
        }
        true
    });
    rgba.resize(w * h * 4, 0);
    rgba
}

/// Memory of the host's that its graphics card draws from as it is, for a photograph to be opened straight into: no copy of it is
/// made (`ImageStore::boards`; FrogLight's are IOSurfaces).
pub trait Boards: Send + Sync {
    /// One of this size, nobody else's until it is dropped; None when there is none to be had.
    fn take(&self, width: u32, height: u32) -> Option<Box<dyn Board>>;
    /// The texture that shows one, made on the thread that draws the first time and kept with it; 0 for none.
    fn texture(&self, board: &mut dyn Board) -> u32;
}

pub trait Board: Send {
    fn size(&self) -> (u32, u32);
    /// What names its memory to `Boards::texture`, and the texture it has since (0: none yet).
    fn handle(&self) -> u64;
    fn texture(&mut self) -> &mut u32;
    /// Its rows, the first the picture's highest, and how many bytes after it the next begins: blue, green, red, alpha. Whether
    /// `write` wrote them.
    fn write(&mut self, write: &mut dyn FnMut(&mut [u8], usize) -> bool) -> bool;
}

/// The most pixels the textures of a page's raster images may hold together (256 MB of RGBA): past it, those off screen
/// give their place, and an image is not shown when none is. (A bundle's images are its writer's: not counted.)
pub const PAGE_TEXTURE_PIXELS: u64 = 1 << 26;
/// The raster images decoded at once: the others wait (each may hold `decode::MAX_PIXELS` of RGBA while it is decoded,
/// and the system's codec as much again). With what the textures hold, it is all that bounds a page's pictures: nothing counts
/// them over its life. (A page had so many pixels to decode in all: a camera, a map, a film drawn picture by picture was still
/// for good once they were spent, after 2,071 pictures of 1080 by 1920, and nothing said so.)
pub const DECODES_AT_ONCE: usize = 2;
/// The same, as it is now: more when the page's frames are given one by one, each waiting for its pictures.
static AT_ONCE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(DECODES_AT_ONCE);
/// The pixels of the decodes running together, and how many there may be when there are more than `DECODES_AT_ONCE` of them.
static DECODING_PIXELS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
const PIXELS_AT_ONCE: u64 = 1 << 25;
/// How many decodes have ended, for whoever waits for one.
static ENDED: (Mutex<u64>, std::sync::Condvar) = (Mutex::new(0), std::sync::Condvar::new());

/// The pictures decoded at once from now on.
pub fn decode_at_once(most: usize) {
    AT_ONCE.store(most.max(1), std::sync::atomic::Ordering::Relaxed);
}

/// How many decodes have ended.
pub fn decodes_ended() -> u64 {
    *ENDED.0.lock().unwrap_or_else(|e| e.into_inner())
}

/// Waits until more than `seen` decodes have ended, `most` at the longest.
pub fn wait_decoded(seen: u64, most: std::time::Duration) {
    let ended = ENDED.0.lock().unwrap_or_else(|e| e.into_inner());
    let _ = ENDED.1.wait_timeout_while(ended, most, |n| *n <= seen);
}
/// A worker's place among the decodes running, given back when it ends.
struct Place(u64);

impl Place {
    fn taken(pixels: u64) -> Place {
        DECODING.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        DECODING_PIXELS.fetch_add(pixels, std::sync::atomic::Ordering::SeqCst);
        Place(pixels)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        DECODING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        DECODING_PIXELS.fetch_sub(self.0, std::sync::atomic::Ordering::SeqCst);
    }
}

fn decode_ended() {
    *ENDED.0.lock().unwrap_or_else(|e| e.into_inner()) += 1;
    ENDED.1.notify_all();
}

/// An image of more pixels than this is uploaded no larger than it is drawn, whatever `displayed` says (a 10 px image
/// of a file declaring 8,000 by 8,000 asked 256 MB of texture).
pub const NATURAL_TEXTURE_PIXELS: u64 = 1 << 22;
/// The step of the widths such an image is uploaded at, in pixels.
pub const SIZE_STEP: f64 = 64.0;
/// How much wider than it is drawn the texture of a large image may be: one there is taken, one that grows is made so.
const ROOM: f64 = 1.5;
/// For how many frames after it was last drawn a smaller texture says that the image grows.
const GROWING: u64 = 30;
/// The most pixels the frames of a page's animated images may hold together (2^25: 128 MB of RGBA, each image within
/// `decode::MAX_ANIMATION_PIXELS`), kept in memory for their loops and uploaded one frame at a time (one texture an
/// image and size, replaced when its frame changes). Past it, a newly decoded animation shows its first frame still.
pub const PAGE_ANIMATION_PIXELS: u64 = 1 << 25;

/// The decodes running in the process, those a store gave up on (`decode::MAX_TIME`) included until they end: no more
/// than `DECODES_AT_ONCE` whatever the stores, so that slow decodes cannot pile up (F1).
static DECODING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A gradient raster this large is made on a worker: a page of large gradients scrolls without waiting for them (the C#
/// host's LilyImagePainter.WorkerPixels).
pub const WORKER_PIXELS: u64 = 65536;

/// How long the large gradients that change at each frame may take of it, all together (`ImageStore::gradients_at_once`).
const GRADIENTS_TIME: std::time::Duration = std::time::Duration::from_millis(3);

/// The most bands of large gradients made at once, each on a worker of its own.
const BANDS_AT_ONCE: usize = 4;

/// How long a large gradient's new size is asked for, frame after frame, before it is made while another size of it is
/// drawn in its place (`ImageStore::settling`).
const SETTLE: std::time::Duration = std::time::Duration::from_millis(120);

/// How many frames a gradient's raster made on a worker waits to be asked for again: no frame that draws it goes by
/// without asking (`pending`), but a page's own motion may take many that draw nothing else.
const ASKED_WITHIN: u64 = 600;
/// In the place of that frame: nothing waits for it any more, it goes as soon as it is made.
const GIVEN_UP: u64 = u64::MAX;

/// How many frames a raster image decoded, or being decoded, waits to be asked for again: one begun ahead of a scroll that
/// turned back, or gone by before it was ready, is asked for by no frame, and its pixels were kept as long as the page.
/// (Looked at as another is begun: what is held is what was begun in that many frames.)
const UNASKED: u64 = 12;

/// How many frames a picture finds no room before its page is told that it is not shown: those of the last frame keep their place
/// until the next, and it is often theirs that it takes.
const REFUSED_AFTER: u64 = 12;

/// A picture that waits for room among the page's textures.
struct NoRoom {
    pixels: u64,
    /// The first frame it found none, and whether its page was told.
    since: u64,
    told: bool,
}

/// The `rows` rows of a picture of `pixels` pixels, made by the cores together, each its part of them.
fn by_cores(rows: usize, pixels: usize, make: &(dyn Fn(std::ops::Range<usize>) -> Option<Vec<u8>> + Sync)) -> Option<Vec<u8>> {
    // (Under that, a thread takes longer to start than it saves.)
    const LEAST: usize = 1 << 15;
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8).min(pixels / LEAST).max(1);
    let each = rows.div_ceil(cores).max(1);
    if each >= rows {
        return make(0..rows);
    }
    std::thread::scope(|scope| {
        let others: Vec<_> = (each..rows).step_by(each).map(|at| scope.spawn(move || make(at..(at + each).min(rows)))).collect();
        let mut all = make(0..each)?;
        all.reserve(pixels * 4 - all.len());
        for other in others {
            all.extend_from_slice(&other.join().ok()??);
        }
        Some(all)
    })
}

/// How many frames before this one a texture made ready ahead counts as drawn: before those of the last frame, which are
/// seen, for it gives its place to them; after those scrolled past, which give theirs first.
const AHEAD_DRAWN: u64 = 2;

/// A size not asked for in this long starts settling again when it is (a window dragged back to a size it had).
const SETTLE_GAP: std::time::Duration = std::time::Duration::from_millis(400);

/// A gradient raster smaller than this is made at every size asked (a strip along an axis, a small box): cheaper than
/// the frames drawn while a size settles.
const SETTLE_PIXELS: u64 = 16384;

/// LILY_GRADIENT_TRACE=1: each gradient raster made (its pixels, how long it took).
fn gradient_trace() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| std::env::var("LILY_GRADIENT_TRACE").as_deref() == Ok("1"))
}

/// LILYFRAME_TRACE_IMAGES=1: what becomes of the pictures a page names, on standard error, for a run whose pictures do
/// not show (the host's side only: nothing of it reaches the page). The file the main process answers for an address
/// of the web (`electron`'s `remember_file`), an image of another origin a script's realm asked of the network and
/// what came (`fetch.later`, `fetch.answers`, `image.put`), and in the store each raster image's file, size, decode
/// and texture, and where it is first drawn. Each line once (a frame asks for the same picture at every draw).
pub fn trace_images() -> bool {
    static TRACE: OnceLock<bool> = OnceLock::new();
    *TRACE.get_or_init(|| std::env::var_os("LILYFRAME_TRACE_IMAGES").is_some_and(|v| !v.is_empty() && v != "0"))
}

/// `trace_image!(kind, address, format, args…)`: when tracing (`trace_images`), writes the line unless one of that
/// kind for that address was written; nothing is formatted when not tracing.
macro_rules! trace_image {
    ($kind:expr, $address:expr, $($line:tt)+) => {
        if $crate::images::trace_images() {
            $crate::images::trace_once(&format!("{} {}", $kind, $address), format_args!($($line)+));
        }
    };
}
pub(crate) use trace_image;

/// Writes `line` unless a line of the same `key` was written: a picture's verdict once, however often it is asked
/// (at most `TRACED_MOST` keys kept, each by its hash: a `data:` URL may be megabytes; then forgotten all at once).
/// True when it was written.
pub fn trace_once(key: &str, line: std::fmt::Arguments) -> bool {
    use std::hash::{Hash, Hasher};
    static SEEN: Mutex<Option<HashSet<u64>>> = Mutex::new(None);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = seen.get_or_insert_with(HashSet::new);
    if seen.len() >= TRACED_MOST {
        seen.clear();
    }
    let fresh = seen.insert(hasher.finish());
    if fresh {
        eprintln!("images: {line}");
    }
    fresh
}

/// The most keys `trace_once` keeps.
const TRACED_MOST: usize = 16384;

/// An address as a trace shows it: a file of an Electron app's main process's spool from the spool's folder on
/// (`<spool>/https/host/a.png`), a `data:` URL's first characters.
pub fn traced(address: &str) -> String {
    let address = address.trim();
    if address.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:")) {
        return format!("{}… ({} characters)", address.chars().take(40).collect::<String>(), address.len());
    }
    match address.find("unbound-electron-schemes-") {
        Some(i) => {
            let rest = &address[i..];
            let after = rest.find(['/', '\\']).map_or("", |j| &rest[j..]);
            format!("<spool>{}", after.replace('\\', "/"))
        }
        None => address.to_owned(),
    }
}

impl ImageStore {
    pub fn new(images: HashMap<String, BundleImage>) -> Self {
        let svgs = images.keys().filter_map(|k| k.split_once('|').map(|(a, _)| a.to_owned())).collect();
        Self {
            images: images.into_iter().collect(),
            svgs,
            uploaded: AddressMap::default(),
            displayed: false,
            textures: 0,
            texture_bytes: 0,
            svg_texts: RefCell::new(SharedMap::default()),
            decoded: RefCell::new(Vec::new()),
            svg_files: RefCell::new(AddressMap::default()),
            sized_svgs: RefCell::new(SharedSet::default()),
            svg_overflows: RefCell::new(SharedMap::default()),
            root: None,
            rendering: AddressMap::default(),
            settling: AddressMap::default(),
            site: None,
            rasters: RefCell::new(AddressMap::default()),
            decoding: AddressMap::default(),
            queued: AddressSet::default(),
            refused: AddressSet::default(),
            no_room: AddressMap::default(),
            refused_now: AddressSet::default(),
            upload_failures: AddressMap::default(),
            raster_texture_pixels: 0,
            most_raster_pixels: PAGE_TEXTURE_PIXELS,
            ahead: false,
            frames_given: false,
            ahead_bytes: AHEAD_BYTES,
            wanted: VecDeque::new(),
            boards: None,
            shown_boards: Vec::new(),
            on_boards: 0,
            at_once: false,
            pixel_takes: 3.0,
            waited_for: false,
            raster_decoded_pixels: 0,
            addresses: RefCell::new(SharedMap::default()),
            address_checks: std::cell::Cell::new(0),
            variants: AddressMap::default(),
            asked: AddressMap::default(),
            clock: 0,
            frame: 0,
            dropped: Vec::new(),
            incomplete: AddressSet::default(),
            redrawn: Vec::new(),
            late: Vec::new(),
            parted: HashMap::new(),
            parted_before: Vec::new(),
            blobs: AddressMap::default(),
            whole: Default::default(),
            inner_hrefs: Vec::new(),
            held: HashMap::new(),
            made: HashMap::new(),
            uploads: 0,
            steady: None,
            decode_time: crate::decode::MAX_TIME,
            motion_time: 0.0,
            moments: AddressMap::default(),
            moved_in: None,
            animations: AddressMap::default(),
            animation_pixels: 0,
            showing: AddressMap::default(),
            next_frame: None,
        }
    }

    /// A texture uploaded: counted, and held as drawn in this frame.
    fn count_upload(&mut self, texture: u32, bytes: usize) {
        // (An id the host gave again is one texture: counted once, at its last size.)
        if let Some((old, _)) = self.held.insert(texture, (bytes, self.frame)) {
            self.textures = self.textures.saturating_sub(1);
            self.texture_bytes = self.texture_bytes.saturating_sub(old);
        }
        self.uploads += 1;
        self.made.insert(texture, (self.uploads, None));
        self.textures += 1;
        self.texture_bytes += bytes;
    }

    /// Whether the picture `image` gave last stays the one its key names until the page's pictures change: when its
    /// texture was uploaded, for `again`. None for one that moves, or that waits for a picture in it.
    pub fn stays(&self) -> Option<u64> {
        self.steady.and_then(|t| self.made.get(&t)).map(|m| m.0)
    }

    /// When a texture was uploaded, for `again`, whatever it is of: for a picture of the page that is kept with the textures it names.
    pub fn made_at(&self, texture: u32) -> Option<u64> {
        self.made.get(&texture).map(|m| m.0)
    }

    /// A texture that stays, drawn in this frame as it is: false when it was let go since it was given (`stays`).
    pub fn again(&mut self, texture: u32, stays: u64) -> bool {
        let Some((made, of)) = self.made.get(&texture) else { return false };
        if *made != stays {
            return false;
        }
        if let Some(held) = self.held.get_mut(&texture) {
            held.1 = self.frame;
        }
        // (A raster image's sizes are let go by when each was drawn last.)
        if let Some(of) = of {
            let (of, drawn) = (of.clone(), self.drawn_now());
            self.clock += 1;
            if let Some(v) = self.variants.get_mut(&*of).and_then(|all| all.iter_mut().find(|v| v.texture == texture)) {
                (v.used, v.frame) = (self.clock, v.frame.max(drawn));
            }
        }
        true
    }

    /// A texture let go: no longer counted.
    fn uncount(&mut self, texture: u32) {
        self.made.remove(&texture);
        if let Some((bytes, _)) = self.held.remove(&texture) {
            self.textures = self.textures.saturating_sub(1);
            self.texture_bytes = self.texture_bytes.saturating_sub(bytes);
        }
    }

    /// Lets go of the textures no frame drew since the last one began (`begin_frame`), the largest first, until about
    /// `max` bytes are given back (the memory budget's releaser): those of the bundle's images, SVG images and
    /// gradients, made again from what the store keeps when drawn again. A raster image's are kept: its pixels were
    /// let go once uploaded, and decoding it again spends the page's budget of decodes. Returns the textures, for the
    /// host to delete, and their bytes.
    pub fn release_undrawn(&mut self, max: u64) -> (Vec<u32>, u64) {
        let rasters: HashSet<&str> = self.variants.values().flatten().map(|v| v.key.as_str()).collect();
        let frame = self.frame;
        // (Nor the rasters made for a size that frame did not ask for.)
        self.rendering.retain(|_, (_, asked)| *asked == frame);
        let mut undrawn: Vec<(String, u32, usize)> = self
            .uploaded
            .iter()
            .filter(|(k, t)| t.texture != 0 && !rasters.contains(k.as_str()))
            .filter_map(|(k, t)| self.held.get(&t.texture).filter(|(_, drawn)| *drawn != frame).map(|&(bytes, _)| (k.clone(), t.texture, bytes)))
            .collect();
        undrawn.sort_by(|a, b| b.2.cmp(&a.2));
        let (mut textures, mut freed) = (Vec::new(), 0u64);
        for (key, texture, bytes) in undrawn {
            if freed >= max {
                break;
            }
            self.uploaded.remove(&key);
            // (A texture two keys shared is given back once: the second finds it no longer held.)
            if self.held.contains_key(&texture) {
                self.uncount(texture);
                textures.push(texture);
                freed += bytes as u64;
            }
        }
        (textures, freed)
    }

    /// `release_undrawn` for a system short of memory: the raster images' textures too (`release_rasters`).
    pub fn release_undrawn_rasters(&mut self, max: u64) -> (Vec<u32>, u64) {
        self.release_rasters(max, self.frame)
    }

    /// The textures of raster images not drawn since the frame `since` began, the one drawn longest ago first, until `max`
    /// bytes. Such an image is decoded again when it is drawn again, on a worker (nothing is shown of it meanwhile), so
    /// only those whose file is still to be read go. An animated one keeps its own.
    fn release_rasters(&mut self, max: u64, since: u64) -> (Vec<u32>, u64) {
        let mut undrawn: Vec<(u64, String, u32)> = self
            .variants
            .iter()
            .filter(|(of, all)| all.iter().any(|v| v.frame < since) && !self.animations.contains_key(*of) && (self.frames_given || self.is_readable(of)))
            .flat_map(|(of, all)| all.iter().filter(|v| v.frame < since).map(|v| (v.used, of.clone(), v.texture)))
            .collect();
        undrawn.sort_unstable();
        let (mut textures, mut freed) = (Vec::new(), 0u64);
        for (_, of, texture) in undrawn {
            if freed >= max {
                break;
            }
            if let Some(bytes) = self.release_raster(&of, texture) {
                textures.push(texture);
                freed += bytes;
            }
        }
        (textures, freed)
    }

    /// One texture of the raster image `of` let go of: its bytes when it is the host's to delete.
    fn release_raster(&mut self, of: &str, texture: u32) -> Option<u64> {
        let all = self.variants.get_mut(of)?;
        let v = all.iter().position(|v| v.texture == texture).map(|at| all.swap_remove(at))?;
        if all.is_empty() {
            self.variants.remove(of);
        }
        self.uploaded.remove(&v.key);
        self.raster_texture_pixels = self.raster_texture_pixels.saturating_sub(v.pixels);
        let &(bytes, _) = self.held.get(&texture)?;
        self.uncount(texture);
        Some(bytes as u64)
    }

    /// There is a texture of the picture at `address`, when it is a blob:'s.
    fn note_blob(&mut self, address: &str) {
        if is_blob(address)
            && !self.blobs.contains_key(address)
            && let Ok(store) = web_images().lock()
            && let Some(entry) = store.entries.get(address)
        {
            self.blobs.insert(address.to_owned(), entry.shown.clone());
        }
    }

    /// The pictures of blob: addresses a page has revoked: their textures go once nothing has drawn them for a second or so,
    /// and with them, of the process's store, what no page shows any more.
    fn let_go_of_blobs(&mut self) {
        // (Its first texture may be on its way when it is revoked.)
        const REVOKED_FOR: std::time::Duration = std::time::Duration::from_millis(if cfg!(test) { 50 } else { 3000 });
        const LOOKED_EVERY: u64 = 60;
        let frame = self.frame;
        if !frame.is_multiple_of(LOOKED_EVERY) || self.blobs.is_empty() && !REVOKED.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let revoked = |of: &str| web_images().lock().is_ok_and(|s| s.entries.get(of).is_none_or(|e| e.revoked.is_some()));
        let left: Vec<(String, u32)> = self
            .variants
            .iter()
            .filter(|(of, all)| self.blobs.contains_key(*of) && !self.animations.contains_key(*of) && all.iter().all(|v| v.frame + LOOKED_EVERY < frame) && revoked(of))
            .flat_map(|(of, all)| all.iter().map(|v| (of.clone(), v.texture)))
            .collect();
        for (of, texture) in left {
            if self.release_raster(&of, texture).is_some() {
                self.dropped.push(texture);
            }
        }
        if !self.blobs.is_empty() {
            // (An svg's textures are the view's to forget: `forget`.)
            let (variants, uploaded) = (&self.variants, &self.uploaded);
            self.blobs.retain(|of, _| variants.contains_key(of) || uploaded.keys().any(|k| svg_key(k).0 == of.as_str()));
        }
        let_go_of_revoked(REVOKED_FOR);
    }

    /// The frame a raster image's texture asked for now counts as drawn in (`AHEAD_DRAWN`).
    fn drawn_now(&self) -> u64 {
        if self.ahead { self.frame.saturating_sub(AHEAD_DRAWN) } else { self.frame }
    }

    /// Whether a picture not seen yet may be decoded: beside those that are, and those on their way, in what the page's
    /// textures may hold once the ones scrolled past have given their place.
    fn room_ahead(&mut self, pixels: u64) -> bool {
        let coming: u64 = self.decoding.keys().filter_map(|k| self.raster_size(k)).map(|(w, h)| u64::from(w) * u64::from(h)).sum();
        let over = (self.raster_texture_pixels + coming + pixels).saturating_sub(self.most_raster_pixels);
        if over > 0 {
            let (gone, _) = self.release_rasters(over * 4, self.frame.saturating_sub(AHEAD_DRAWN + 1));
            self.dropped.extend(gone);
        }
        self.raster_texture_pixels + coming + pixels <= self.most_raster_pixels
    }

    /// Whether a picture of so many pixels finds its place among the page's textures: past what they may hold together, those off
    /// screen go first. (Not one the last frame drew: this one may draw it yet.)
    fn make_room(&mut self, pixels: u64) -> bool {
        let over = (self.raster_texture_pixels + pixels).saturating_sub(self.most_raster_pixels);
        if over > 0 {
            // (One not seen yet takes the place of those scrolled past alone.)
            let since = if self.ahead { AHEAD_DRAWN + 1 } else { 1 };
            let (gone, _) = self.release_rasters(over * 4, self.frame.saturating_sub(since));
            self.dropped.extend(gone);
        }
        self.raster_texture_pixels + pixels <= self.most_raster_pixels
    }

    /// Whether the image under `key` is refused, having found no room for `REFUSED_AFTER` frames: said once, for its page to be told.
    pub fn take_refused(&mut self, key: &str) -> bool {
        !self.refused_now.is_empty() && self.refused_now.remove(split_copies(key.strip_suffix("|mask").unwrap_or(key)).0)
    }

    /// Whether a raster image's file can still be read.
    fn is_readable(&self, address: &str) -> bool {
        self.raster_address(address).is_some_and(|from| {
            has_web_image(&from) || from.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:")) || lilyframe_compiler::held::is_file(&from)
        })
    }

    /// The site's folder (for a bundle opened alone, its own): the only place an SVG image the bundle names by its
    /// address is read from. A root that is no site's folder (`files::site_root`) is none.
    pub fn set_root(&mut self, root: Option<&str>) {
        self.root = root.and_then(crate::files::site_root);
        self.svg_texts.borrow_mut().clear();
        self.svg_files.borrow_mut().clear();
        self.sized_svgs.borrow_mut().clear();
        self.svg_overflows.borrow_mut().clear();
    }

    /// The address as `svg_texts` has it, for another map to keep.
    fn shared(&self, address: &str) -> Rc<str> {
        self.svg_texts.borrow().get_key_value(address).map_or_else(|| Rc::from(address), |(kept, _)| kept.clone())
    }

    /// What the svg at `address`, filling a box of `width`×`height` CSS pixels, draws past that box when its overflow is
    /// visible ([x0, y0, x1, y1] in CSS pixels from its corner: `svg::overflow_area`); None when it draws within it.
    /// Kept by address and size: a page's icons are asked at every frame.
    pub fn svg_overflow(&self, address: &str, width: f32, height: f32) -> Option<[f64; 4]> {
        let size = (width.to_bits(), height.to_bits());
        if let Some(known) = self.svg_overflows.borrow().get(address).and_then(|sizes| sizes.iter().find(|(s, _)| *s == size)) {
            return known.1;
        }
        let (text, _) = self.svg_of(address)?;
        let at = |text: &str| crate::svg::overflow_area(text, f64::from(width), f64::from(height));
        // (One whose parts move: what they reach in all their moments, the same area at each.)
        let area = if crate::svg_motion::is_moving(&text) {
            crate::svg_motion::moments(&text).into_iter().filter_map(|moment| at(&crate::svg_motion::at(&text, moment).0)).reduce(|a, b| {
                [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
            })
        } else {
            at(&text)
        };
        let mut all = self.svg_overflows.borrow_mut();
        // (Bounded: a page resized live asks for a size at each frame.)
        if all.len() >= SVGS_KEPT {
            all.clear();
        }
        let sizes = all.entry(self.shared(address)).or_default();
        if sizes.len() >= 16 {
            sizes.clear();
        }
        sizes.push((size, area));
        area
    }

    /// An SVG image's bytes by its address: a `data:` URL's own; a file's only inside the root (`files::within_site`:
    /// a share or a device path refused before any access, links and junctions resolved), as every file the content
    /// names (`live::read_site_file`). The host-live audit's R2: a bundle's address was read as written, an absolute path
    /// or `\\\\server\\share\\x.svg` included (any local SVG drawn, a connection opened to a server of its choosing).
    fn read_svg(&self, address: &str) -> Option<Vec<u8>> {
        if address.trim_start().get(..5).is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:")) {
            return lilyframe_compiler::site::read_image(address.trim_start());
        }
        let file = crate::files::within_site(self.root.as_deref()?, address).or_else(|| {
            let full = lilyframe_compiler::site::full_path(address);
            (within_granted_image_roots(&full) || lilyframe_compiler::site::scheme_answer(&full)).then_some(full)
        })?;
        let bytes = lilyframe_compiler::held::read(&file).ok()?;
        (bytes.len() <= 32 * 1024 * 1024).then_some(bytes)
    }

    /// The decodes running in the process now (`DECODES_AT_ONCE` at most).
    pub fn decodes_running() -> usize {
        DECODING.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The textures of raster images no longer drawn (another size of the image took their place), for the host to
    /// delete: none of them is in the list being made, as long as the host says when a frame begins (`begin_frame`):
    /// a texture drawn since then is kept. N5 of the check of 2a70c60: "drawn before its successor was first asked
    /// for" was not "at an earlier frame". A size asked for the first time just after another size's decode had ended
    /// got its pixels in the same call, so the image's other sizes drawn earlier in that frame were given back, and
    /// FrogLight deleted a texture of the list it was about to draw (12 items in 9,000 frames of a resize).
    /// The pictures the `image`s of an svg's markup name, by their href, as this store has them now (a page's file, a
    /// web image the page loaded), and whether it has them all. `own`: the svg is the page's (an inline one), whose
    /// `image`s name any picture the page may.
    fn svg_pictures(&self, text: &str, own: bool) -> (HashMap<String, crate::svg::Picture>, bool) {
        let mut pictures = HashMap::new();
        let mut all = true;
        for href in crate::svg::image_hrefs(text) {
            let data = href.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:"));
            // A picture's file reads no other (Chromium's isolated SVG images): its data: ones alone.
            if !data && !own {
                continue;
            }
            match self.picture(&href) {
                Some(p) => {
                    pictures.insert(href, p);
                }
                // (A data: URL that is no picture never is one.)
                None => all &= data,
            }
        }
        (pictures, all)
    }

    /// The picture at `address`: an SVG's text (`svg_of`), or a raster's pixels (`raster_address`: a web image the page
    /// loaded, a data: URL, or a file it may read).
    fn picture(&self, address: &str) -> Option<crate::svg::Picture> {
        if let Some((text, _)) = self.svg_of(address) {
            return Some(crate::svg::Picture::Svg(std::sync::Arc::from(&*text)));
        }
        let found = self.raster_address(address)?;
        let web = web_image_bytes(&found);
        // (A web image's bytes, a data: URL's text or a file's length and time say whether it is the same picture.)
        let data = found.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:"));
        let file = if web.is_some() || data { None } else { lilyframe_compiler::held::stamp(&found).and_then(|(length, modified)| Some((length, modified?))) };
        let kept = web.is_some() || data || file.is_some();
        let same = |d: &InnerPicture| {
            d.address == found
                && d.file == file
                && match (&d.bytes, &web) {
                    (Some(a), Some(b)) => a.same(b),
                    (a, b) => a.is_none() && b.is_none(),
                }
        };
        let mut decoded = self.decoded.borrow_mut();
        if kept && let Some(at) = decoded.iter().position(same) {
            decoded[at..].rotate_left(1);
            return decoded.last().map(|d| d.picture.clone());
        }
        let (w, h, rgba) = match &web {
            Some(bytes) => crate::decode::as_shown(crate::decode::decode_here(bytes)?, crate::decode::orientation(bytes)),
            None => {
                let bytes = lilyframe_compiler::site::read_image(&found)?;
                crate::decode::as_shown(crate::decode::decode_here(&bytes)?, crate::decode::orientation(&bytes))
            }
        };
        let size = rgba.len();
        let picture = crate::svg::Picture::Pixels(w as usize, h as usize, Arc::from(rgba));
        if kept && size <= INNER_PICTURES_AT_MOST {
            decoded.push(InnerPicture { address: found, bytes: web, file, picture: picture.clone(), size });
            while decoded.iter().map(|d| d.size).sum::<usize>() > INNER_PICTURES_AT_MOST {
                decoded.remove(0);
            }
        }
        Some(picture)
    }

    pub fn take_dropped(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.dropped)
    }

    /// What the store keeps of pixels already on the GPU given back: the pictures decoded for svgs' `image`s (decoded
    /// again for the next raster that names one: tens of µs for a face of Discord's), and the small animated images'
    /// frames, put together out of the process's memory. No texture is touched: nothing to draw again.
    pub fn trim(&mut self) {
        self.decoded.borrow_mut().clear();
        crate::cold::put_away(self.animations.values_mut().flat_map(|a| &mut a.motion.frames));
    }

    /// A new frame of the host's (the page's: an iframe's frames happen within it, and do not begin one): what is drawn
    /// from now on is in its list, and no texture drawn in it is let go (`take_dropped`). A host that never calls it
    /// keeps every texture an image is drawn at until the page goes (none is let go: always safe, but N2's bound gone).
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        let frame = self.frame;
        self.late.retain(|(_, asked)| asked + 2 >= frame);
        self.redrawn.retain(|r| r.frame + REDRAWN_WITHIN >= frame);
        // (Drawn by its node, or by what keeps a picture of the page and says so at each frame: `again`.)
        let held = &self.held;
        let drawn = |texture: u32, by_node: u64| held.get(&texture).map_or(by_node, |h| h.1.max(by_node));
        let gone: Vec<usize> = self.parted.iter().filter(|(_, p)| drawn(p.parts.texture, p.frame) + 2 < frame).map(|(&n, _)| n).collect();
        let (gone_before, kept): (Vec<u32>, Vec<u32>) = std::mem::take(&mut self.parted_before).into_iter().partition(|&t| drawn(t, 0) + 2 < frame);
        self.parted_before = kept;
        for texture in gone_before {
            self.uncount(texture);
            self.dropped.push(texture);
        }
        for n in gone {
            if let Some(texture) = self.parted.remove(&n).map(|p| p.parts.texture).filter(|&t| t != 0) {
                self.uncount(texture);
                self.dropped.push(texture);
            }
        }
        // (A page that took its size while it loaded asks for no more of the others: two of react.dev's, 42 MB.)
        self.rendering.retain(|_, (worker, asked)| *asked != GIVEN_UP && *asked + ASKED_WITHIN >= frame || !worker.is_finished());
        self.let_go_of_blobs();
    }

    /// The svg `want` (a key at a size) of a node that shows `before`, drawn on another thread (`late`) while the node
    /// goes on showing the one it has: the texture to show now, which picture's it is when a new one came, and the one
    /// under way (`flying`, given back at the next frame). None when it is to be drawn at once, as any other: one here
    /// already, one these threads do not draw, no picture to show meanwhile. (`upload` is given its tiles' hashes too,
    /// `tiles.rs`.)
    pub fn svg_late(&mut self, want: &str, flying: Option<&str>, before: &str, upload: &mut dyn FnMut(u32, u32, &[u8], Vec<u64>) -> u32) -> Option<LateSvg> {
        if self.uploaded.contains_key(want) || self.moments.contains_key(before) || self.incomplete.contains(before) {
            return None;
        }
        let mut texture = *self.uploaded.get(before).filter(|t| t.texture != 0)?;
        let (mut drawn, mut flying) = (None, flying.map(str::to_owned));
        if let Some(key) = flying.take() {
            if let Some(&t) = self.uploaded.get(&key).filter(|t| t.texture != 0) {
                (texture, drawn) = (t, Some(key));
            } else if let Some(at) = self.late.iter().position(|(job, _)| job.key == key) {
                match self.late[at].0.take() {
                    None => {
                        self.late[at].1 = self.frame;
                        flying = Some(key);
                    }
                    Some(come) => {
                        self.late.remove(at);
                        let (rgba, natural, tiles) = come?;
                        let (w, h) = svg_key(&key).1?;
                        let t = ImageTexture { texture: upload(w, h, &rgba, tiles), width: natural.0, height: natural.1 };
                        if t.texture != 0 {
                            self.count_upload(t.texture, rgba.len());
                        }
                        late::spent(rgba);
                        self.uploaded.insert(key.clone(), t);
                        if t.texture == 0 {
                            return None;
                        }
                        (texture, drawn) = (t, Some(key));
                    }
                }
            }
        }
        if flying.is_none() && drawn.as_deref() != Some(want) {
            if let Some(job) = self.late.iter_mut().find(|(job, _)| job.key == want) {
                job.1 = self.frame;
            } else {
                let mut pictures = HashMap::new();
                if want.contains("image") {
                    for href in &self.inner_hrefs {
                        if let Some(p) = self.picture(href) {
                            pictures.insert(href.clone(), p);
                        }
                    }
                }
                self.late.push((late::ask(want, pictures)?, self.frame));
            }
            flying = Some(want.to_owned());
        }
        if let Some(held) = self.held.get_mut(&texture.texture) {
            held.1 = self.frame;
        }
        Some(LateSvg { texture, drawn, flying })
    }

    /// The svg `key` (an address at a size) of the node `n` in parts, when it is a large picture of plain shapes
    /// (`lilyframe_svg::plain`): the squares of one colour, and the texture of those an edge crosses. None for another, drawn
    /// whole.
    pub fn svg_parts(&mut self, n: usize, key: &str, upload: &mut dyn FnMut(u32, u32, &[u8]) -> u32) -> Option<Rc<SvgParts>> {
        /// How many keys are remembered as none.
        const REMEMBERED: usize = 64;
        let hash = std::hash::BuildHasher::hash_one(&std::hash::BuildHasherDefault::<std::hash::DefaultHasher>::default(), key);
        let frame = self.frame;
        if let Some(parted) = self.parted.get_mut(&n).filter(|p| p.key == hash) {
            parted.frame = frame;
            let parts = parted.parts.clone();
            if let Some(held) = self.held.get_mut(&parts.texture) {
                held.1 = frame;
            }
            return Some(parts);
        }
        if self.whole.contains(&hash) {
            return None;
        }
        let Some((parts, pixels)) = self.part_svg(key, upload) else {
            if self.whole.len() >= REMEMBERED {
                self.whole.pop_front();
            }
            self.whole.push_back(hash);
            return None;
        };
        if parts.texture != 0 {
            self.count_upload(parts.texture, pixels);
        }
        let parts = Rc::new(parts);
        let before = self.parted.insert(n, Parted { key: hash, frame, parts: parts.clone() });
        if let Some(texture) = before.map(|p| p.parts.texture).filter(|&t| t != 0 && t != parts.texture) {
            // (In the list being made already: it goes once no frame draws it, `begin_frame`.)
            if self.held.get(&texture).is_some_and(|h| h.1 == frame) {
                self.parted_before.push(texture);
            } else {
                self.uncount(texture);
                self.dropped.push(texture);
            }
        }
        Some(parts)
    }

    /// The parts of `key`, its texture uploaded, and the bytes of it.
    fn part_svg(&self, key: &str, upload: &mut dyn FnMut(u32, u32, &[u8]) -> u32) -> Option<(SvgParts, usize)> {
        /// A texture's rows go by so many: the next picture's is of the same size, and written over it.
        const ROWS: usize = 4 * crate::svg::plain::SIDE;
        let (_, pixels, box_size) = svg_key(key);
        let ((w, h), (vw, vh)) = (pixels?, box_size.unwrap_or((0.0, 0.0)));
        if svg_area(key).1.is_some() || self.moments.contains_key(key) {
            return None;
        }
        let (text, _) = self.svg_of(key)?;
        if crate::svg_motion::is_moving(&text) {
            return None;
        }
        let mut parts = crate::svg::plain::parts(&text, w, h, vw, vh)?;
        let height = (parts.height as usize).next_multiple_of(ROWS);
        parts.pixels.resize(parts.width as usize * height * 4, 0);
        let texture = if parts.crossed.is_empty() { 0 } else { upload(parts.width, height as u32, &parts.pixels) };
        if texture == 0 && !parts.crossed.is_empty() {
            return None;
        }
        Some((SvgParts { texture, size: (parts.width, height as u32), flat: parts.flat, crossed: parts.crossed }, parts.pixels.len()))
    }

    /// The texture an image is shown at under `key`, when it is.
    pub fn shown(&self, key: &str) -> Option<ImageTexture> {
        self.uploaded.get(key).copied()
    }

    /// The moment the inline svgs' CSS animations are drawn at from now on (ms after the page's started).
    pub fn set_motion_time(&mut self, time: f64) {
        self.motion_time = time;
    }

    /// Whether an svg drawn in this frame has animations still running: the host draws the window again.
    pub fn moving(&self) -> bool {
        self.moved_in == Some(self.frame)
    }

    /// When (`motion_time`'s ms) an animated raster image drawn in this frame shows its next frame: the host draws the
    /// window again then, and not before (a page whose GIFs are scrolled away, or have played their loops, rests).
    pub fn next_change(&self) -> Option<f64> {
        self.next_frame.filter(|(frame, _)| *frame == self.frame).map(|(_, at)| at)
    }

    /// An animated image's next frame at `at` noted for this frame of the host's.
    fn note_next(&mut self, at: Option<f64>) {
        if let Some(at) = at {
            self.next_frame = Some(match self.next_frame {
                Some((frame, other)) if frame == self.frame => (frame, other.min(at)),
                _ => (self.frame, at),
            });
        }
    }

    /// The texture of an animated image under `cache_key` showing the frame of this moment: uploaded again (the frame
    /// before let go) when its frame changed, unless it was drawn in this frame already (one frame a frame).
    fn animate(
        &mut self,
        key: &str,
        cache_key: &str,
        upload_key: &str,
        t: ImageTexture,
        rounded: Option<(f32, f32, f32)>,
        upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32,
    ) -> ImageTexture {
        let Some(a) = self.animations.get(key) else { return t };
        let (index, next) = a.motion.timing.frame_at(self.motion_time - a.start);
        let next = next.map(|n| a.start + n);
        let size = (a.motion.timing.width, a.motion.timing.height);
        let Some(frame) = a.motion.frames.get(index).cloned() else { return t };
        self.note_next(next);
        let Some(&(shown, at_size)) = self.showing.get(cache_key) else { return t };
        if shown == index || at_size != size || self.held.get(&t.texture).is_some_and(|h| h.1 == self.frame) {
            return t;
        }
        let mut cut = Vec::new();
        let rgba: &[u8] = match rounded {
            Some((bw, bh, r)) => {
                cut.extend_from_slice(&frame);
                crate::paint::round_corners(&mut cut, size.0 as usize, size.1 as usize, bw, bh, r);
                &cut
            }
            None => &frame,
        };
        let texture = upload(upload_key, size.0, size.1, rgba);
        if texture == 0 {
            return t;
        }
        if t.texture != 0 && t.texture != texture {
            self.uncount(t.texture);
            self.dropped.push(t.texture);
        }
        self.count_upload(texture, rgba.len());
        let now = ImageTexture { texture, ..t };
        self.uploaded.insert(cache_key.to_owned(), now);
        self.showing.insert(cache_key.to_owned(), (index, size));
        now
    }

    /// The folder of the site the page is compiled from (`open_site`'s): its raster images are read from it (trust's
    /// `within_root`), from a folder granted to the page, and from the files the authority on addresses named for it
    /// (`site::scheme_answer`: an Electron app's main process, another origin's pictures for a page from the web), from
    /// nowhere else.
    pub fn set_site(&mut self, folder: Option<String>) {
        self.site = folder;
        self.rasters.borrow_mut().clear();
        self.addresses.borrow_mut().clear();
        self.decoding.clear();
        self.queued.clear();
        self.refused.clear();
        self.no_room.clear();
        self.refused_now.clear();
        self.upload_failures.clear();
    }

    /// The file or data: URL a raster image's address may be read from, for a page compiled in the process only
    /// (`set_site`): a data: URL, or a file `set_site` allows. A bundle's page reads none: its images are its
    /// writer's, decoded already, and a data: URL a forged bundle names is not given to the system's codecs (M2).
    fn raster_address(&self, address: &str) -> Option<String> {
        if self.site.is_none() {
            trace_image!("site", address, "{}: the page's image store has no site (no file read for it)", traced(address));
            return None;
        }
        if web_image_raster_size(address).is_some() {
            return Some(as_in_file(address).0.to_owned());
        }
        // (Known by the address alone, and not kept: an inline svg a script changes is another at each frame, 15 KB each for a
        // frog, 180 MB after two minutes.)
        let plain = as_in_file(address).0;
        if plain.contains('|') || plain.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:")) {
            return self.find_raster_address(address);
        }
        if let Some(known) = self.addresses.borrow().get(address) {
            return known.clone();
        }
        let checks = self.address_checks.get();
        let found = self.find_raster_address(address);
        if trace_images()
            && !self.images.contains_key(address)
            && !self.is_svg(address)
            && !lilyframe_compiler::gradient::is_gradient(address)
            && !address.contains('|')
        {
            let shown = traced(address);
            match &found {
                Some(f) if f == address => trace_image!("file", address, "{shown}: read from itself"),
                Some(f) => trace_image!("file", address, "{shown}: read from {}", traced(f)),
                None => trace_image!("file", address, "{shown}: no file it may be read from (not the site's, a granted folder's, nor one the main process answered)"),
            }
        }
        // (Nowhere, and no file was asked for to know it: an svg, a gradient. Not kept: the text of a drawing changed at each
        // frame stayed here at each, 15 KB for the demo's frog, 55 MB a minute.)
        if found.is_none() && self.address_checks.get() == checks {
            return None;
        }
        let lower = address.to_ascii_lowercase();
        let transient_remote = found.is_none() && (lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("blob:"));
        if !transient_remote {
            let kept = self.shared(address);
            self.addresses.borrow_mut().insert(kept, found.clone());
        }
        found
    }

    /// The bytes of the file of an image the page draws, by the address its boxes have it by (never one a page's script
    /// gives): kept from the network, in the address itself (`data:`), or a file its images are read from, asked again now.
    pub fn file_of(&self, address: &str) -> Option<Vec<u8>> {
        let address = as_in_file(address).0;
        if let Some(kept) = kept_image_file(address, false) {
            return crate::files::base64_decode(&kept);
        }
        if address.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:")) {
            return lilyframe_compiler::site::read_image(address);
        }
        if self.is_svg(address) {
            return self.read_svg(address);
        }
        lilyframe_compiler::site::read_image(&self.readable_file(address)?)
    }

    /// `raster_address` for an address never asked before: the file system is asked here, and nowhere else.
    fn find_raster_address(&self, address: &str) -> Option<String> {
        self.site.as_ref()?;
        // (A prepared picture is turned already: its file is read for it as it is there.)
        let (address, in_file) = as_in_file(address);
        if self.images.contains_key(address) && !in_file || self.is_svg(address) || lilyframe_compiler::gradient::is_gradient(address) || address.contains('|') {
            return None;
        }
        if address.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:")) || web_image_raster_size(address).is_some() {
            return Some(address.to_owned());
        }
        self.address_checks.set(self.address_checks.get() + 1);
        self.readable_file(address)
    }

    /// The file an image's address names, when the page's images may be read from it.
    fn readable_file(&self, address: &str) -> Option<String> {
        let site = self.site.as_deref()?;
        // The rule the site's files are read by (trust's within_root: by component, as the system resolves it, links
        // and short names included; no share, no stream, no name the system trims).
        if address.starts_with("\\\\") || address.starts_with("//") {
            return None;
        }
        // (Or a file the authority on addresses named for the page: an image of another origin, which an Electron app's
        // main process keeps in that origin's folder.)
        let full = lilyframe_compiler::site::full_path(address);
        (lilyframe_compiler::site::within_root(site, &full) || within_granted_image_roots(&full) || lilyframe_compiler::site::scheme_answer(&full)).then_some(full)
    }

    /// A raster image's natural size, read from its file's header the first time (`decode::size`: nothing is decoded
    /// for it). Its first 64 KiB are read here, not the file (N3: twenty files of 31 MB held the first frame 0.6 s);
    /// the worker that decodes it reads it whole.
    fn raster_size(&self, address: &str) -> Option<(u32, u32)> {
        if let Some(sz) = web_image_raster_size(address) {
            return Some(sz);
        }
        if let Some(&known) = self.rasters.borrow().get(address) {
            return known;
        }
        let from = self.raster_address(address)?;
        let size = lilyframe_compiler::site::read_image_head(&from, crate::decode::HEAD_BYTES).and_then(|(head, length)| {
            let size = crate::decode::size_of_head(&head, length, &mut |at, count| lilyframe_compiler::site::read_image_part(&from, at, count))?;
            Some(if as_in_file(address).1 { size } else { crate::decode::turned(size, crate::decode::orientation(&head)) })
        });
        match size {
            Some((w, h)) => trace_image!("size", address, "{}: {w}x{h} by its header", traced(address)),
            None => trace_image!("size", address, "{}: no size (its file unread, not a format decoded, or past the bounds)", traced(address)),
        }
        self.rasters.borrow_mut().insert(address.to_owned(), size);
        size
    }

    /// A raster image's pixels once a worker has decoded them: None while it has not (`pending` says so: the view
    /// draws it at a later frame), and for good when it cannot be (`refused`). The paint's thread reads and decodes
    /// nothing: at most `DECODES_AT_ONCE` workers do, each image within `decode::MAX_TIME`. With the size they were made for: another than `shrunk` when nothing asks for that one any more.
    fn raster_pixels(&mut self, address: &str, shrunk: Option<(u32, u32)>) -> Option<(Decoded, Option<(u32, u32)>)> {
        use std::sync::atomic::Ordering;
        if self.refused.contains(address) {
            return None;
        }
        if let Some(coming) = self.decoding.get_mut(address) {
            coming.asked = self.frame;
            if coming.at == shrunk {
                coming.at_asked = self.frame;
            } else if coming.at_asked + 1 >= self.frame {
                // (The size it is made for is still drawn: that one takes it.)
                return None;
            }
            // (Too slow, or its worker gone: not shown; the worker ends on its own, its place kept until then.)
            coming.done(self.decode_time)?;
            let decoded = coming.came.take().flatten();
            let (took, at) = (coming.since.elapsed().as_millis(), coming.at);
            self.decoding.remove(address);
            match &decoded {
                Some(d) => trace_image!("decoded", address, "{}: decoded, {}x{} kept at {}x{}, {took} ms", traced(address), d.natural.0, d.natural.1, d.width, d.height),
                None => trace_image!("decoded", address, "{}: not decoded (the codec refused it, or past {} ms)", traced(address), self.decode_time.as_millis()),
            }
            if decoded.is_none() {
                self.refused.insert(address.to_owned());
                self.rasters.borrow_mut().insert(address.to_owned(), None);
            }
            return decoded.map(|d| (d, at));
        }
        // (Decoded before, and there was no room to show it: not again until there is.)
        if let Some(pixels) = self.no_room.get(address).map(|w| w.pixels) {
            if !self.make_room(pixels) {
                let frame = self.frame;
                if let Some(w) = self.no_room.get_mut(address).filter(|w| !w.told && w.since + REFUSED_AFTER <= frame) {
                    w.told = true;
                    self.refused_now.insert(address.to_owned());
                }
                return None;
            }
            self.no_room.remove(address);
        }
        let Some((width, height)) = self.raster_size(address) else {
            self.refused.insert(address.to_owned());
            return None;
        };
        let pixels = u64::from(width) * u64::from(height);
        let frame = self.frame;
        self.decoding.retain(|_, d| if d.ahead { d.since.elapsed() < UNDRAWN } else { d.asked + UNASKED >= frame });
        // A worker's place, taken here and given back by the worker when it ends.
        // (Several large ones together are bounded by their pixels too: each holds them all while it is decoded, and the codec as
        // much again.)
        let most = AT_ONCE.load(Ordering::Relaxed);
        let taken = (DECODING.load(Ordering::SeqCst) < DECODES_AT_ONCE || DECODING_PIXELS.load(Ordering::SeqCst) + pixels <= PIXELS_AT_ONCE)
            && DECODING.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < most).then_some(n + 1)).is_ok();
        if !taken && self.ahead {
            // (Asked for again by the next frame that still comes to it: nothing waits for it.)
            return None;
        }
        if !taken {
            trace_image!("queued", address, "{}: waiting for a decoder ({} decoding in the process)", traced(address), DECODING.load(Ordering::SeqCst));
            self.queued.insert(address.to_owned());
            return None;
        }
        self.queued.remove(address);
        let from = self.raster_address(address);
        trace_image!("decoding", address, "{}: decoding {width}x{height} from {}", traced(address), from.as_deref().map_or_else(|| "nothing".to_owned(), traced));
        // The site's rule asked again by the worker, right before it reads (N6 of the check of 2a70c60): the address's
        // verdict is kept for the page's life, and a site file replaced since by a link out of the site (or to a share)
        // was read and drawn. Asked on the worker, so the paint's thread still asks the file system nothing.
        let site = self.site.clone();
        let in_file = as_in_file(address).1;
        let boards = self.boards.clone();
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        DECODING_PIXELS.fetch_add(pixels, Ordering::SeqCst);
        let worker = std::thread::Builder::new().name("lilyframe-image".into()).spawn(move || {
            let _place = Place(pixels);
            let bytes = from.as_deref().and_then(web_image_bytes).or_else(|| {
                let still = |a: &String| {
                    a.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:"))
                        || site.as_deref().is_some_and(|s| lilyframe_compiler::site::within_root(s, a))
                        || within_granted_image_roots(a)
                        || lilyframe_compiler::site::scheme_answer(a)
                };
                from.filter(still).and_then(|a| lilyframe_compiler::site::read_image(&a)).map(Cold::new)
            });
            let stays = bytes.as_ref().is_some_and(|b| b.stays());
            // Made smaller here, not by the paint's thread, when it is drawn smaller than it is (each frame of an
            // animated one, as soon as it is composed), then turned by its orientation: the fewer pixels.
            let orientation = bytes.as_ref().filter(|_| !in_file).map_or(1, |bytes| crate::decode::orientation(bytes));
            let turned = |size: (u32, u32)| crate::decode::turned(size, orientation);
            let shrunk = shrunk.map(turned);
            let size_kept = |w: u32, h: u32| shrunk.filter(|&(tw, th)| tw < w && th < h).unwrap_or((w, h));
            let first = std::cell::Cell::new(true);
            let keep = |w: u32, h: u32, rgba: Vec<u8>| {
                let (kw, kh) = size_kept(w, h);
                let kept = if (kw, kh) == (w, h) {
                    rgba
                } else {
                    let smaller = downscale(&rgba, w as usize, h as usize, kw as usize, kh as usize);
                    drop(rgba);
                    smaller
                };
                Motion::kept(crate::decode::as_shown((kw, kh, kept), orientation).2, first.replace(false), stays)
            };
            // (A photograph shown as it is: opened where the card reads it.)
            let on_board = bytes.as_ref().filter(|_| shrunk.is_none() && orientation == 1).zip(boards).and_then(|(bytes, boards)| on_a_board(bytes, &*boards));
            let decoded = on_board.or_else(|| bytes.and_then(|bytes| crate::decode::decode_frames_to(&bytes, &keep)).and_then(|mut a| {
                let natural = turned((a.width, a.height));
                let (width, height) = turned(size_kept(a.width, a.height));
                (a.width, a.height) = (width, height);
                let (rgba, motion) = if a.is_animated() { (a.frames.first()?.to_vec(), Some(Motion::new(a))) } else { (a.frames.pop()?.take(), None) };
                Some(Decoded { natural, width, height, rgba, motion, board: None })
            }));
            let _ = send.send(decoded);
            drop(_place);
            decode_ended();
        });
        if worker.is_err() {
            // (No thread to be had now: the picture is as good as it was, and waits for one.)
            DECODING.fetch_sub(1, Ordering::SeqCst);
            DECODING_PIXELS.fetch_sub(pixels, Ordering::SeqCst);
            if !self.ahead {
                self.queued.insert(address.to_owned());
            }
            return None;
        }
        self.raster_decoded_pixels += pixels;
        let coming = Decoding { pixels: receive, since: std::time::Instant::now(), asked: self.frame, at: shrunk, at_asked: self.frame, ahead: false, came: None, told: None };
        self.decoding.insert(address.to_owned(), coming);
        None
    }

    /// The key a raster is drawn by: a bundle's picture was turned when it was made, and has no other pixels.
    fn drawable<'k>(&self, key: &'k str) -> &'k str {
        let (address, in_file) = as_in_file(key);
        if in_file && self.site.is_none() { address } else { key }
    }

    pub fn has(&self, key: &str) -> bool {
        let key = self.drawable(key);
        self.images.get(key).is_some_and(|i| i.has_pixels()) || self.svg_of(key).is_some() || gradient_of(key).is_some() || self.raster_size(key).is_some()
    }

    pub fn is_svg(&self, address: &str) -> bool {
        // (Compared in place, case aside: an address is not lowered whole at every call, a data: URL's megabytes
        // included.)
        let bytes = address.as_bytes();
        let ends = bytes.len() >= 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".svg");
        let data = bytes.get(..18).is_some_and(|start| start.eq_ignore_ascii_case(b"data:image/svg+xml"));
        self.svgs.contains(address) || ends || data || web_image_is_svg(address) || self.is_svg_file(address)
    }

    /// Whether a file whose name does not tell its kind (an address the main process answered: `load~4dd4.php`, the icons
    /// of MediaWiki's pages) holds an SVG, by its first bytes, as a browser goes by its type. Looked at once.
    fn is_svg_file(&self, address: &str) -> bool {
        const RASTERS: [&str; 11] = ["png", "jpg", "jpeg", "gif", "webp", "ico", "bmp", "avif", "apng", "jfif", "cur"];
        let name = address.rsplit(['/', '\\']).next().unwrap_or(address);
        let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
        if address.contains('|')
            || address.contains("://")
            || address.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:"))
            || lilyframe_compiler::gradient::is_gradient(address)
            || RASTERS.iter().any(|r| extension.eq_ignore_ascii_case(r))
        {
            return false;
        }
        if let Some(&known) = self.svg_files.borrow().get(address) {
            return known;
        }
        let Some(bytes) = self.read_svg(address) else { return false };
        let svg = crate::svg::is_svg_text(&String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]));
        self.svg_files.borrow_mut().insert(address.to_owned(), svg);
        svg
    }

    /// The size an SVG with no width or no height of its own takes as a background or a mask in an area
    /// (`crate::svg::sizeless_in`); None for one with both, and for another image. Whether an address has a size is kept:
    /// its text is not read again at each frame.
    pub fn size_in(&self, address: &str, width: f32, height: f32) -> Option<(f32, f32)> {
        if !self.is_svg(address) || self.sized_svgs.borrow().contains(address) {
            return None;
        }
        let (text, _) = self.svg_of(address)?;
        let size = crate::svg::sizeless_in(&text, f64::from(width), f64::from(height)).map(|(w, h)| (w as f32, h as f32));
        if size.is_none() {
            let mut all = self.sized_svgs.borrow_mut();
            // (Bounded, as `svg_texts`: a drawing a script changes left its text here each time.)
            if all.len() >= SVGS_KEPT {
                all.clear();
            }
            all.insert(self.shared(address));
        }
        size
    }

    /// An SVG image the bundle does not carry, by its address or a sized key (`address|PWxPH|WxH`): its text and natural
    /// size (rounded up, as the bundle's; 300×150 for one with none, CSS Images 3 §5.2), read from its address the first
    /// time.
    fn svg_of(&self, key: &str) -> Option<(Rc<str>, (u32, u32))> {
        if self.images.contains_key(key) {
            return None;
        }
        let (address, _, _) = svg_key(key);
        if let Some((text, size)) = web_image_svg(address) {
            return Some((Rc::from(&*text), size));
        }
        if !self.is_svg(address) {
            return None;
        }
        if let Some(known) = self.svg_texts.borrow().get(address) {
            return known.clone();
        }
        // (Bounded: an inline svg a script animates is another address at each frame.)
        if self.svg_texts.borrow().len() >= SVGS_KEPT {
            self.svg_texts.borrow_mut().clear();
        }
        let read = || {
                let bytes = self.read_svg(address)?;
                let text = lilyframe_compiler::site::decode_text(&bytes);
                if !crate::svg::is_svg_text(&text) {
                    return None;
                }
                let size = natural_svg_size(&text)?;
                Some((Rc::from(text.as_str()), size))
        };
        let read = read();
        self.svg_texts.borrow_mut().insert(Rc::from(address), read.clone());
        read
    }

    /// The image under `key`, uploaded with `upload(key, width, height, rgba) -> texture` the first time; with
    /// `rounded` (shown width, height, radius) its corners cut round first. A key ending in `|mask` is its picture in
    /// white, its alpha kept (a mask's coverage, the C# host's LilyImagePainter whites, 188d523e). One ending in
    /// `|*{across}x{down}` (before that) is a block of so many copies of its picture (`copies_of`).
    pub fn image(
        &mut self,
        key: &str,
        rounded: Option<(f32, f32, f32)>,
        shown: (f32, f32),
        upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32,
    ) -> Option<ImageTexture> {
        self.steady = None;
        let t = match key.strip_suffix("|mask") {
            None => self.image_as(key, rounded, shown, upload, false),
            Some(base) => self.image_as(base, rounded, shown, upload, true),
        };
        let moves = |name: &str| self.moments.contains_key(name) || self.incomplete.contains(name) || self.animations.contains_key(name);
        // (An animated image by its address, an svg by its raster's whole name, its corners' too.)
        let steady = !moves(split_copies(key.strip_suffix("|mask").unwrap_or(key)).0)
            && match rounded {
                None => !moves(key),
                Some((w, h, r)) => !moves(&format!("{key}|{w:.0}x{h:.0}|{r:.1}")),
            };
        self.steady = t.filter(|t| steady && t.texture != 0).map(|t| t.texture);
        // (Drawn in this frame: not let go by `release_undrawn`.)
        if let Some(t) = t
            && let Some(held) = self.held.get_mut(&t.texture)
        {
            held.1 = self.frame;
        }
        t
    }

    fn image_as(
        &mut self,
        key: &str,
        rounded: Option<(f32, f32, f32)>,
        shown: (f32, f32),
        upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32,
        white: bool,
    ) -> Option<ImageTexture> {
        // A mask's picture: uploaded in white under its own key; a block of copies, as that block.
        let (key, copies) = split_copies(key);
        let key = self.drawable(key);
        let suffix = match copies {
            Some((across, down)) => format!("|*{across}x{down}{}", if white { "|mask" } else { "" }),
            None => (if white { "|mask" } else { "" }).to_owned(),
        };
        let mut changed = |k: &str, w: u32, h: u32, rgba: &[u8]| -> u32 {
            if suffix.is_empty() {
                return upload(k, w, h, rgba);
            }
            let (across, down) = copies.unwrap_or((1, 1));
            let mut pixels = copies_of(rgba, w as usize, across as usize, down as usize);
            if white {
                for p in pixels.chunks_exact_mut(4) {
                    (p[0], p[1], p[2]) = (255, 255, 255);
                }
            }
            upload(&format!("{k}{suffix}"), w * across, h * down, &pixels)
        };
        let upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32 = &mut changed;
        let suffix = suffix.as_str();
        // (Ahead of a scroll, a file's pixels alone are got ready: the others are drawn by this thread as they come.)
        if self.ahead && (self.images.contains_key(key) || lilyframe_compiler::gradient::is_gradient(key) || self.raster_address(key).is_none()) {
            return None;
        }
        if !self.images.contains_key(key) {
            if lilyframe_compiler::gradient::is_gradient(key) {
                return self.gradient_image(key, upload, suffix);
            }
            if self.raster_address(key).is_some() {
                return self.raster_image(key, rounded, shown, upload, suffix);
            }
            return self.svg_image(key, rounded, upload, suffix);
        }
        let image = self.images.get(key)?;
        let (width, height) = (image.width, image.height);
        // The size it is uploaded at: its own, or (displayed) what it is drawn at when that is smaller.
        let (tw, th) = if self.displayed && shown.0 >= 1.0 && shown.1 >= 1.0 && shown.0 < width as f32 && shown.1 < height as f32
        {
            (shown.0.ceil() as u32, shown.1.ceil() as u32)
        } else {
            (width, height)
        };
        let mut cache_key = match rounded {
            Some((w, h, r)) => format!("{key}|{w:.0}x{h:.0}|{r:.1}"),
            None => key.to_owned(),
        };
        if (tw, th) != (width, height) {
            cache_key.push_str(&format!("@{tw}x{th}"));
        }
        let upload_key = cache_key.clone();
        cache_key.push_str(suffix);
        if let Some(t) = self.uploaded.get(&cache_key) {
            return Some(*t);
        }
        let mut rgba = image.rgba()?;
        if (tw, th) != (width, height) {
            rgba = downscale(&rgba, width as usize, height as usize, tw as usize, th as usize);
        }
        if let Some((w, h, r)) = rounded {
            crate::paint::round_corners(&mut rgba, tw as usize, th as usize, w, h, r);
        }
        let texture = upload(&upload_key, tw, th, &rgba);
        let t = ImageTexture { texture, width, height };
        if texture != 0 {
            self.count_upload(texture, rgba.len());
        }
        self.uploaded.insert(cache_key, t);
        Some(t)
    }

    /// A raster image the bundle does not carry (a page compiled in the process), decoded by a worker and uploaded as a
    /// bundle's is: at its own size, or what it is drawn at when that is smaller (`displayed`, and always for an image of
    /// more than `NATURAL_TEXTURE_PIXELS`), its corners rounded per shown size and radius. None until it is decoded
    /// (`pending`), and for one the page's budgets refuse.
    fn raster_image(
        &mut self,
        key: &str,
        rounded: Option<(f32, f32, f32)>,
        shown: (f32, f32),
        upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32,
        suffix: &str,
    ) -> Option<ImageTexture> {
        let (width, height) = self.raster_size(key)?;
        self.clock += 1;
        let large = u64::from(width) * u64::from(height) > NATURAL_TEXTURE_PIXELS;
        // (Drawn at less than a pixel, it is a pixel's worth: a large one drawn at 0.4 px was uploaded at its capped
        // size, 4 M pixels of the page's budget for nothing seen.)
        let shown = if shown.0 > 0.0 && shown.1 > 0.0 { (shown.0.max(1.0), shown.1.max(1.0)) } else { shown };
        let smaller = shown.0 >= 1.0 && shown.1 >= 1.0 && shown.0 < width as f32 && shown.1 < height as f32;
        let (tw, th) = if large && smaller {
            // A large one drawn smaller: at what it is drawn, by steps of `SIZE_STEP` px of its width (its ratio kept):
            // a window resized pixel by pixel asks for a few sizes, not for one a width (each is a decode of the whole
            // image; 300 widths spent the page's budget of decodes).
            let scale = (f64::from(shown.0) / f64::from(width)).max(f64::from(shown.1) / f64::from(height));
            let step = |w: f64| ((w / SIZE_STEP).ceil() * SIZE_STEP).min(f64::from(width)).max(1.0);
            let w = step(f64::from(width) * scale);
            let of = |w: f64| (w as u32, ((f64::from(height) * w / f64::from(width)).ceil() as u32).clamp(1, height));
            // A box that grows or shrinks with a scroll (animejs.com's editor): one of its textures not much larger does,
            // and one that grew out of its texture is given room to grow, not a decode of the whole image at each step.
            let made = |v: &Variant| made_width(&v.key, key, rounded, suffix).map(f64::from);
            let near = |v: &&Variant| v.frame + GROWING >= self.frame;
            let all = self.variants.get(key).map_or(&[][..], |all| all);
            let larger = all.iter().filter_map(made).filter(|&m| m >= w && m <= w * ROOM).reduce(f64::min);
            let grows = || all.iter().filter(near).filter_map(made).any(|m| m < w && m * ROOM >= w);
            of(larger.unwrap_or_else(|| if grows() { step(w * ROOM) } else { w }))
        } else if self.displayed && smaller {
            (shown.0.ceil() as u32, shown.1.ceil() as u32)
        } else if large {
            // Drawn larger than it is, or at no size yet: within what a texture kept at its own size may hold.
            let ratio = (NATURAL_TEXTURE_PIXELS as f64 / (f64::from(width) * f64::from(height))).sqrt();
            (((f64::from(width) * ratio) as u32).max(1), ((f64::from(height) * ratio) as u32).max(1))
        } else {
            (width, height)
        };
        // (The texture's key, before its suffix and with it.)
        let keys = |at: Option<(u32, u32)>| {
            let mut upload_key = match rounded {
                Some((w, h, r)) => format!("{key}|{w:.0}x{h:.0}|{r:.1}"),
                None => key.to_owned(),
            };
            if let Some((tw, th)) = at {
                upload_key.push_str(&format!("@{tw}x{th}"));
            }
            let cache_key = format!("{upload_key}{suffix}");
            (upload_key, cache_key)
        };
        let wanted = ((tw, th) != (width, height)).then_some((tw, th));
        let (mut upload_key, mut cache_key) = keys(wanted);
        if let Some(t) = self.uploaded.get(&cache_key).copied() {
            let drawn = self.drawn_now();
            if let Some(v) = self.variants.get_mut(key).and_then(|all| all.iter_mut().find(|v| v.key == cache_key)) {
                (v.used, v.frame) = (self.clock, v.frame.max(drawn));
            }
            if self.animations.contains_key(key) {
                return Some(self.animate(key, &cache_key, &upload_key, t, rounded, upload));
            }
            return Some(t);
        }
        if self.ahead && !self.decoding.contains_key(key) && !self.room_ahead(u64::from(tw) * u64::from(th)) {
            return None;
        }
        if let Some(Some(bytes)) = self.upload_failures.get(&cache_key) {
            if self.texture_bytes >= *bytes {
                return None;
            }
            self.upload_failures.remove(&cache_key);
        }
        // When this texture was first asked for: those of the image not drawn since are no longer shown.
        let asked = *self.asked.entry(cache_key.clone()).or_insert(self.clock);
        let Some((decoded, made)) = self.raster_pixels(key, wanted) else {
            if self.refused.contains(key) {
                self.asked.remove(&cache_key);
            }
            return None;
        };
        // Pixels of a size no longer drawn (a window resized): kept as that size's, they stand for this one meanwhile
        // (`meanwhile`), whose own are asked for at once. Kept as this one's, they left it blurred for good.
        if made != wanted {
            (upload_key, cache_key) = keys(made);
            if self.uploaded.contains_key(&cache_key) {
                self.raster_pixels(key, wanted);
                return None;
            }
        }
        self.asked.remove(&cache_key);
        // (Its pixels as the worker kept them; and its natural size as the codec gave it, an icon's being its first image's.)
        let (tw, th, mut rgba, mut board) = (decoded.width, decoded.height, decoded.rgba, decoded.board);
        let (width, height) = decoded.natural;
        // An animated one: its frames kept for its loops (within the page's `PAGE_ANIMATION_PIXELS`), started when
        // first shown, the frame of this moment uploaded.
        let mut shown_frame = None;
        if let Some(motion) = decoded.motion {
            let pixels = motion.pixels();
            let before = self.animations.get(key).map_or(0, |a| a.motion.pixels());
            if self.animation_pixels - before + pixels <= PAGE_ANIMATION_PIXELS {
                let start = self.animations.get(key).map_or(self.motion_time, |a| a.start);
                let (index, next) = motion.timing.frame_at(self.motion_time - start);
                if let Some(frame) = motion.frames.get(index).filter(|_| index != 0) {
                    rgba.copy_from_slice(frame);
                }
                self.note_next(next.map(|n| start + n));
                self.animation_pixels = self.animation_pixels - before + pixels;
                self.animations.insert(key.to_owned(), Animated { motion, start });
                shown_frame = Some(index);
            } else {
                trace_image!("animation", key, "{}: shown still, the page's animations hold {} pixels already", traced(key), self.animation_pixels);
            }
        }
        self.rasters.borrow_mut().insert(key.to_owned(), Some(decoded.natural));
        // The image's textures not drawn since this one was asked for (another size of it: a window resized) are let
        // go, their pixels given back to the page's budget, before this one is counted; but none drawn in this frame of
        // the host's: it is in the list being made (N5).
        let frame = self.frame;
        if let Some(all) = self.variants.get_mut(key) {
            let (kept, gone): (Vec<Variant>, Vec<Variant>) = std::mem::take(all).into_iter().partition(|v| v.used >= asked || v.frame == frame);
            *all = kept;
            for v in gone {
                if let Some(t) = self.uploaded.remove(&v.key) {
                    self.raster_texture_pixels = self.raster_texture_pixels.saturating_sub(v.pixels);
                    self.uncount(t.texture);
                    if t.texture != 0 {
                        self.dropped.push(t.texture);
                    }
                }
            }
        }
        let pixels = u64::from(tw) * u64::from(th);
        if !self.make_room(pixels) {
            if self.ahead {
                // (Not refused: it is asked for again as it comes into view.)
                return None;
            }
            trace_image!("textures", key, "{}: refused, the page's textures hold {} pixels, all on screen or not to be read again", traced(key), self.raster_texture_pixels);
            self.no_room.insert(key.to_owned(), NoRoom { pixels, since: frame, told: false });
            self.asked.remove(&cache_key);
            return None;
        }
        // (Its corners cut in its pixels, or a card that shows none of it: copied out of it.)
        let shown = board.as_deref_mut().filter(|_| rounded.is_none()).and_then(|b| Some(self.boards.as_ref()?.texture(b)).filter(|&t| t != 0));
        if shown.is_none() && let Some(mut b) = board.take() {
            rgba = off_the_board(&mut *b);
        }
        if let Some((bw, bh, r)) = rounded {
            crate::paint::round_corners(&mut rgba, tw as usize, th as usize, bw, bh, r);
        }
        let texture = shown.unwrap_or_else(|| upload(&upload_key, tw, th, &rgba));
        trace_image!("uploaded", cache_key, "{}: uploaded at {tw}x{th}, texture {texture}", traced(key));
        if texture == 0 {
            // A failed upload is not a cache hit. Give the host a frame to reclaim memory,
            // without spending the decode budget every frame if it still has no space.
            if self.upload_failures.contains_key(&cache_key) {
                self.upload_failures.insert(cache_key, Some(self.texture_bytes));
            } else {
                self.upload_failures.insert(cache_key, None);
                self.queued.insert(key.to_owned());
            }
            return None;
        }
        self.upload_failures.remove(&cache_key);
        if let Some(index) = shown_frame {
            self.showing.insert(cache_key.clone(), (index, (tw, th)));
        }
        let t = ImageTexture { texture, width, height };
        self.count_upload(texture, pixels as usize * 4);
        let mut smaller = false;
        match board {
            Some(board) => {
                self.shown_boards.push((texture, board));
                // (Nothing was written by the host's own upload: the card is given another picture all the same.)
                self.on_boards += 1;
            }
            // (Opened whole by who asked for it ahead, and drawn smaller: made so from what is there.)
            None if made.is_none() && made != wanted && rounded.is_none() && shown_frame.is_none() && (tw, th) == (width, height) => {
                smaller = wanted.is_some_and(|to| self.shrink(key, rgba, (tw, th), (width, height), to));
            }
            None => crate::decode::done_with(rgba),
        }
        self.raster_texture_pixels += pixels;
        let drawn = self.drawn_now();
        self.variants.entry(key.to_owned()).or_default().push(Variant { key: cache_key.clone(), pixels, used: self.clock, frame: drawn, texture });
        let of = self.shared(key);
        self.made.insert(texture, (self.uploads, Some(of)));
        self.note_blob(key);
        self.uploaded.insert(cache_key, t);
        if made != wanted {
            // (As if asked for from now: what stands for it goes once it is there.)
            self.asked.insert(keys(wanted).1, self.clock + 1);
            if !smaller {
                self.raster_pixels(key, wanted);
            }
            return None;
        }
        Some(t)
    }

    /// Whether a picture can be drawn in this frame without anything begun for it: true once it is open, or shown at some size; false
    /// while a worker opens it, which goes on for who asks; None when neither. (In a page whose frames are given one by one, each
    /// waits for its own pictures: none stands for another.)
    pub fn there(&mut self, address: &str) -> Option<bool> {
        if self.frames_given {
            return None;
        }
        let address = self.drawable(address).to_owned();
        let shown = |v: &Variant| self.uploaded.get(&v.key).is_some_and(|t| t.texture != 0);
        if self.images.contains_key(&address) || self.variants.get(&address).is_some_and(|all| all.iter().any(shown)) {
            return Some(true);
        }
        let (frame, most) = (self.frame, self.decode_time);
        let coming = self.decoding.get_mut(&address)?;
        coming.asked = frame;
        match coming.done(most) {
            Some(false) => None,
            there => Some(there.is_some()),
        }
    }

    /// The pixels of a picture that is open made smaller by a worker, for the size `to` it is drawn at: its file is not opened again
    /// for that. False when there is no worker to be had.
    fn shrink(&mut self, address: &str, rgba: Vec<u8>, (w, h): (u32, u32), natural: (u32, u32), to: (u32, u32)) -> bool {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        let place = Place::taken(u64::from(w) * u64::from(h));
        let worker = std::thread::Builder::new().name("lilyframe-image".into()).spawn(move || {
            let smaller = downscale(&rgba, w as usize, h as usize, to.0 as usize, to.1 as usize);
            crate::decode::done_with(rgba);
            let _ = send.send(Some(Decoded { natural, width: to.0, height: to.1, rgba: smaller, motion: None, board: None }));
            drop(place);
            decode_ended();
        });
        if worker.is_err() {
            return false;
        }
        trace_image!("smaller", format!("{address}@{}x{}", to.0, to.1), "{}: made {}x{} from its pixels, not opened again", traced(address), to.0, to.1);
        let coming = Decoding { pixels: receive, since: std::time::Instant::now(), asked: self.frame, at: Some(to), at_asked: self.frame, ahead: false, came: None, told: None };
        self.decoding.insert(address.to_owned(), coming);
        true
    }

    /// What stands for a raster image not ready at the size it is drawn at (`raster_image` gave none): the last of its
    /// textures drawn, which is stretched. None when it has none, and for another kind of image.
    pub fn meanwhile(&mut self, key: &str) -> Option<ImageTexture> {
        let (key, white) = key.strip_suffix("|mask").map_or((key, false), |base| (base, true));
        let key = self.drawable(key).to_owned();
        let (drawn, frame) = (self.drawn_now(), self.frame);
        let all = self.variants.get_mut(&key)?;
        let last = all.iter_mut().filter(|v| v.key.ends_with("|mask") == white && !v.key.contains("|*")).max_by_key(|v| (v.frame, v.pixels))?;
        // (Drawn in this frame, so not let go in it; not asked for again: it goes once the other is there.)
        last.frame = last.frame.max(drawn);
        let shown = self.uploaded.get(&last.key).copied()?;
        if let Some(held) = self.held.get_mut(&shown.texture) {
            held.1 = frame;
        }
        self.steady = None;
        Some(shown)
    }

    /// An SVG image the bundle does not carry drawn at the size its key gives (`address|WxH`; its natural size for its
    /// bare address), uploaded once; its width and height are its natural ones.
    fn svg_image(
        &mut self,
        key: &str,
        rounded: Option<(f32, f32, f32)>,
        upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32,
        suffix: &str,
    ) -> Option<ImageTexture> {
        // A static texture already at the requested size needs no SVG lookup,
        // URL decoding or dimension parsing on the next frame.
        if rounded.is_none() && suffix.is_empty()
            && let Some(t) = self.uploaded.get(key)
            && !self.moments.contains_key(key) && !self.incomplete.contains(key)
        {
            return Some(*t);
        }
        let upload_key = match rounded {
            Some((rw, rh, r)) => format!("{key}|{rw:.0}x{rh:.0}|{r:.1}"),
            None => key.to_owned(),
        };
        let cache_key = format!("{upload_key}{suffix}");
        // An inline svg with CSS animations (`svg_motion`, its key in `moments`): drawn at this frame's moment, its
        // texture of an earlier moment let go (never one drawn in this frame: one moment a frame).
        let moment = self.moments.get(&cache_key).copied();
        if self.incomplete.contains(&cache_key)
            && let Some(t) = self.uploaded.get(&cache_key).copied()
        {
            if self.held.get(&t.texture).is_some_and(|h| h.1 == self.frame) {
                return Some(t);
            }
            self.uploaded.remove(&cache_key);
            self.incomplete.remove(&cache_key);
            if t.texture != 0 {
                self.uncount(t.texture);
                self.dropped.push(t.texture);
            }
        }
        if let Some(t) = self.uploaded.get(&cache_key).copied() {
            match moment {
                None => return Some(t),
                // The final sample is stable. A clock rewind still resamples it.
                Some((at, false)) if self.motion_time >= at => return Some(t),
                Some((at, running)) if at == self.motion_time => {
                    if running {
                        self.moved_in = Some(self.frame);
                    }
                    return Some(t);
                }
                Some((_, running)) => {
                    if self.held.get(&t.texture).is_some_and(|h| h.1 == self.frame) {
                        if running {
                            self.moved_in = Some(self.frame);
                        }
                        return Some(t);
                    }
                    self.uploaded.remove(&cache_key);
                    if t.texture != 0 {
                        self.uncount(t.texture);
                        self.dropped.push(t.texture);
                    }
                }
            }
        }
        let (text, natural) = self.svg_of(key)?;
        let (_, pixels, box_size) = svg_key(key);
        let (w, h) = pixels.unwrap_or(natural);
        let (vw, vh) = box_size.unwrap_or((0.0, 0.0));
        let text = if moment.is_some() || crate::svg_motion::is_moving(&text) {
            let (now, running) = crate::svg_motion::at(&text, self.motion_time);
            if running {
                self.moved_in = Some(self.frame);
            }
            self.moments.insert(cache_key.clone(), (self.motion_time, running));
            Rc::from(now.as_str())
        } else {
            text
        };
        // One with no view box nor size takes its user units from the box it fills; one whose overflow is visible covers
        // the area of them its key names, past that box.
        // The pictures its `image`s name (an inline svg's foreignObject holding an img: the compiler's), as this store
        // has them now; one not here yet draws nothing, and the svg is drawn again (not kept) until they all are.
        let own = svg_key(key).0.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:"));
        let (pictures, all_here) = self.svg_pictures(&text, own);
        for href in pictures.keys().filter(|_| own) {
            if !self.inner_hrefs.contains(href) {
                if self.inner_hrefs.len() >= INNER_HREFS {
                    self.inner_hrefs.remove(0);
                }
                self.inner_hrefs.push(href.clone());
            }
        }
        let area = svg_area(key).1;
        let again = rounded.is_none() && area.is_none() && u64::from(w) * u64::from(h) >= REDRAWN_LEAST;
        let (texture, bytes) = if again {
            let of = (drawing_of(key), w, h);
            let before = self.drawn_before(of);
            let lately = before.is_some();
            let picture = crate::svg::with_images(Box::new(move |href| pictures.get(href).cloned()), || crate::svg::render_from(&text, w, h, vw, vh, before.flatten()))?;
            let (texture, bytes) = (upload(&upload_key, w, h, picture.pixels()), picture.pixels().len());
            // (Its pixels are kept once it changes: not those of the many drawn once.)
            if self.redrawn.len() < REDRAWN_MOST {
                self.redrawn.push(Redrawn { of, picture: lately.then_some(picture), frame: self.frame });
            }
            (texture, bytes)
        } else {
            let mut rgba = crate::svg::with_images(Box::new(move |href| pictures.get(href).cloned()), || match area {
                Some(area) => crate::svg::render_area(&text, w, h, vw, vh, area),
                None => crate::svg::render_in(&text, w, h, vw, vh),
            })?;
            if let Some((rw, rh, r)) = rounded {
                crate::paint::round_corners(&mut rgba, w as usize, h as usize, rw, rh, r);
            }
            (upload(&upload_key, w, h, &rgba), rgba.len())
        };
        let t = ImageTexture { texture, width: natural.0, height: natural.1 };
        if texture != 0 {
            self.count_upload(texture, bytes);
        }
        if !all_here {
            self.incomplete.insert(cache_key.clone());
        }
        self.note_blob(svg_key(&cache_key).0);
        self.uploaded.insert(cache_key, t);
        Some(t)
    }

    /// What was drawn of a drawing (`Redrawn::of`) at its last frame before this one, once: Some when it was, with its
    /// picture when that was kept. (Of two alike in all this, each finds its own: they are drawn in one order.)
    fn drawn_before(&mut self, of: (u64, u32, u32)) -> Option<Option<crate::svg::Drawn>> {
        let own = |r: &Redrawn| r.of == of && r.frame < self.frame;
        let last = self.redrawn.iter().filter(|r| own(r)).map(|r| r.frame).max()?;
        let at = self.redrawn.iter().position(|r| own(r) && r.frame == last)?;
        Some(self.redrawn.remove(at).picture)
    }

    /// The pictures kept to draw the next ones from let go: the page is at rest.
    pub fn forget_redrawn(&mut self) {
        self.redrawn = Vec::new();
    }

    /// A gradient drawn at the size its key gives (`address|PWxPH|WxH`: its pixels, and the CSS size it is drawn in; then
    /// its dither, `|d…`, `dither_of`; then the rows of it that are wanted, `split_rows`), uploaded once; its width and
    /// height are its pixels' (it has no natural size).
    fn gradient_image(&mut self, key: &str, upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32, suffix: &str) -> Option<ImageTexture> {
        let cache_key = format!("{key}{suffix}");
        if let Some(t) = self.uploaded.get(&cache_key) {
            return Some(*t);
        }
        let (whole, rows) = split_rows(key);
        let (sized, dither) = split_dither(whole);
        let (rest, css) = sized.rsplit_once('|')?;
        let (address, pixels) = rest.rsplit_once('|')?;
        let (pw, ph) = pixels.split_once('x')?;
        let (w, h) = css.split_once('x')?;
        let (pw, ph): (u32, u32) = (pw.parse().ok()?, ph.parse().ok()?);
        let (w, h): (f32, f32) = (w.parse().ok()?, h.parse().ok()?);
        let gradient = lilyframe_compiler::gradient::Gradient::parse(address)?;
        let (from, count) = rows.unwrap_or((0, ph));
        let shown = from.min(ph) as usize..from.saturating_add(count).min(ph) as usize;
        if shown.is_empty() {
            return None;
        }
        let indices = match dither {
            Some(d) => Some(dither_of(d, pw as usize, shown.clone())?),
            None => None,
        };
        let all = ph as usize;
        let (ph, first) = (shown.len() as u32, shown.start);
        let make = move |gradient: &lilyframe_compiler::gradient::Gradient| match &indices {
            Some((columns, rows)) => gradient.render_dithered_rows(w as f64, h as f64, pw as usize, all, columns, rows, shown.clone()),
            None => gradient.render_rows(w as f64, h as f64, pw as usize, all, shown.clone()),
        };
        let started = std::time::Instant::now();
        let large = pw as u64 * ph as u64 >= WORKER_PIXELS;
        let rgba = if self.at_once || self.waited_for {
            let rgba = by_cores(ph as usize, pw as usize * ph as usize, &|part: std::ops::Range<usize>| {
                let part = first + part.start..first + part.end;
                match dither {
                    Some(d) => dither_of(d, pw as usize, part.clone())
                        .map(|(columns, rows)| gradient.render_dithered_rows(w as f64, h as f64, pw as usize, all, &columns, &rows, part)),
                    None => Some(gradient.render_rows(w as f64, h as f64, pw as usize, all, part)),
                }
            })?;
            if large {
                // (A frame that the machine had no time for says little of the next: a quarter of the way to it.)
                let took = started.elapsed().as_nanos() as f64 / (pw as f64 * ph as f64);
                self.pixel_takes += (took.clamp(0.1, 50.0) - self.pixel_takes) / 4.0;
            }
            rgba
        } else if !large {
            // (Made here, at once; but not at every size of a window resized live: 382 rasters of a 73 px bar in 506
            // sizes of scalpel's window, once the large ones waited.)
            if pw as u64 * ph as u64 >= SETTLE_PIXELS && !self.settled(key, address) {
                return None;
            }
            make(&gradient)
        } else {
            // Made on a worker: None until it is (the view draws its other size meanwhile, and redraws).
            if let Some((_, asked)) = self.rendering.get_mut(key) {
                *asked = self.frame;
            }
            match self.rendering.get(key) {
                None => {
                    if !self.settled(key, address) {
                        return None;
                    }
                    // Another size of this gradient on a worker: let go once made (nothing asks for it any more), waited
                    // for while it is (one worker a gradient; the view draws the size it has meanwhile).
                    // (The bands of one size are made together, a few at a time.)
                    if rows.is_some() && self.rendering.len() >= BANDS_AT_ONCE {
                        return None;
                    }
                    let of_this_size = |k: &str| rows.is_some() && split_rows(k).0 == whole;
                    let others: Vec<String> =
                        self.rendering.keys().filter(|k| gradient_address(k) == Some(address) && !of_this_size(k)).cloned().collect();
                    let mut busy = false;
                    for k in others {
                        if self.rendering.get(&k).is_some_and(|(w, _)| w.is_finished()) {
                            self.rendering.remove(&k);
                        } else {
                            busy = true;
                        }
                    }
                    if busy {
                        return None;
                    }
                    let worker = std::thread::spawn(move || make(&gradient));
                    self.rendering.insert(key.to_owned(), (worker, self.frame));
                    return None;
                }
                Some((worker, _)) if !worker.is_finished() => return None,
                Some(_) => self.rendering.remove(key)?.0.join().ok()?,
            }
        };
        if gradient_trace() {
            let picked = if large { " (picked up; made on a worker)" } else { "" };
            eprintln!("[gradient] {pw}x{ph} in {:.1} ms{picked}: {}", started.elapsed().as_secs_f64() * 1000.0, address.chars().take(90).collect::<String>());
        }
        let texture = upload(key, pw, ph, &rgba);
        let t = ImageTexture { texture, width: pw, height: ph };
        if texture != 0 {
            self.count_upload(texture, rgba.len());
        }
        self.uploaded.insert(cache_key, t);
        Some(t)
    }

    /// How many pixels of large gradients a frame has time to make at once; with `on`, `image` makes those it is asked for so until it
    /// is said to be over, and no worker does. None: it makes them all so, as large as they are (`waited_for`).
    pub fn gradients_at_once(&mut self, on: bool) -> Option<u64> {
        self.at_once = on;
        (!self.waited_for).then(|| (GRADIENTS_TIME.as_nanos() as f64 / self.pixel_takes) as u64)
    }

    /// Whether a gradient's raster at this size may be made: at once when no other size of the gradient is there to
    /// draw, else once it has been asked for `SETTLE` (a window resized live asks for one at every frame; its last size
    /// is drawn stretched until the window stands still). Pending until then.
    fn settled(&mut self, key: &str, address: &str) -> bool {
        let now = std::time::Instant::now();
        self.settling.retain(|_, &mut (_, last)| now.duration_since(last) < SETTLE_GAP * 4);
        // (Another band of a size already drawn: this one stands still.)
        let of_this_size = |k: &str| matches!((split_rows(k), split_rows(key)), ((a, Some(_)), (b, Some(_))) if a == b);
        let mut others = self.uploaded.keys().filter(|k| gradient_address(k) == Some(address)).peekable();
        if others.peek().is_some() && !others.any(|k| of_this_size(k)) && !self.rendering.keys().any(|k| of_this_size(k)) {
            let (first, last) = self.settling.entry(key.to_owned()).or_insert((now, now));
            if now.duration_since(*last) > SETTLE_GAP {
                *first = now;
            }
            *last = now;
            if now.duration_since(*first) < SETTLE {
                return false;
            }
        }
        self.settling.remove(key);
        true
    }

    /// Whether an image's raster is being made (a large gradient on a worker).
    pub fn pending(&self, key: &str) -> bool {
        let key = split_copies(key.strip_suffix("|mask").unwrap_or(key)).0;
        self.rendering.contains_key(key)
            || self.settling.contains_key(key)
            || self.decoding.contains_key(key)
            || self.queued.contains(key)
            // (It may be shown as soon as the next frame: the page is drawn again until it is, or is told that it is not.)
            || self.no_room.get(key).is_some_and(|w| !w.told)
            // (Another size of the gradient on its worker: this one is made after it.)
            || (!self.rendering.is_empty()
                && lilyframe_compiler::gradient::is_gradient(key)
                && gradient_address(key).is_some_and(|a| self.rendering.keys().any(|k| gradient_address(k) == Some(a))))
    }

    /// How many rasters are being made, or wait for their size to stand still (a gradient's asked for lately).
    pub fn pending_count(&self) -> usize {
        let settling = self.settling.values().filter(|(_, last)| last.elapsed() < SETTLE_GAP).count();
        self.rendering.len() + settling + self.decoding.len() + self.queued.len()
    }

    /// How many pictures the last frame drew that are not there yet: what a frame given to who asked for it waits for.
    pub fn pending_drawn(&self) -> usize {
        self.queued.len() + self.decoding.values().filter(|d| d.asked == self.frame).count()
    }

    /// A picture a script asks for before the page draws it (`img.decode()`), by the address the page draws it by: decoded on
    /// a worker and kept for the paint, which takes it without waiting. Who asked is told by `wanted_came`.
    pub fn want(&mut self, address: String) {
        if !self.wanted.contains(&address) {
            self.wanted.push_back(address);
        }
    }

    /// Whether a picture asked for ahead is still to come.
    pub fn wants(&self) -> bool {
        !self.wanted.is_empty()
    }

    /// The pictures asked for ahead begun, as far as there is room for them (`ahead_bytes`) and a worker; those that came since
    /// the last time, true when they can be drawn without waiting.
    pub fn wanted_came(&mut self) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        let mut held: u64 = self.decoding.iter().filter(|(_, d)| d.ahead).filter_map(|(a, _)| self.raster_size(a)).map(|(w, h)| u64::from(w) * u64::from(h) * 4).sum();
        // (A film's picture that shows five photographs weighs 50 MB: as many bytes ahead as are shown now, when that is more than it
        // was given, or the next picture's were begun once this one was drawn.)
        let shown: u64 = if self.frames_given { self.shown_boards.iter().map(|(_, b)| b.size()).map(|(w, h)| u64::from(w) * u64::from(h) * 4).sum() } else { 0 };
        let most = self.ahead_bytes.max(shown.min(4 * self.ahead_bytes));
        let mut still = VecDeque::new();
        while let Some(address) = self.wanted.pop_front() {
            // (On the card already, at whatever size.)
            if self.uploaded.contains_key(&address) || self.variants.get(&address).is_some_and(|all| !all.is_empty()) {
                out.push((address, true));
                continue;
            }
            if self.refused.contains(&address) {
                out.push((address, false));
                continue;
            }
            if let Some(coming) = self.decoding.get_mut(&address) {
                match coming.done(self.decode_time) {
                    Some(there) => {
                        coming.told.get_or_insert_with(std::time::Instant::now);
                        out.push((address, there));
                    }
                    None => still.push_back(address),
                }
                continue;
            }
            let Some((w, h)) = self.raster_size(&address) else {
                out.push((address, false));
                continue;
            };
            let bytes = u64::from(w) * u64::from(h) * 4;
            // (Those asked for and told of, which nothing drew since, give their room: a page that has a hundred photographs
            // decoded before it shows the first waited twenty seconds for the last. Drawn later, one is decoded again.)
            while held > 0 && held + bytes > most {
                let over = |d: &Decoding| d.ahead && d.told.is_some_and(|told| told.elapsed() >= UNDRAWN_BEFORE_OTHERS);
                let Some(oldest) = self.decoding.iter().filter(|(_, d)| over(d)).min_by_key(|(_, d)| d.told).map(|(a, _)| a.clone()) else { break };
                self.decoding.remove(&oldest);
                held = held.saturating_sub(self.raster_size(&oldest).map_or(0, |(w, h)| u64::from(w) * u64::from(h) * 4));
            }
            if held == 0 || held + bytes <= most {
                let was = std::mem::replace(&mut self.ahead, true);
                let _ = self.raster_pixels(&address, None);
                self.ahead = was;
                if let Some(coming) = self.decoding.get_mut(&address) {
                    (coming.ahead, coming.asked, coming.at_asked) = (true, 0, 0);
                    held += bytes;
                }
            }
            still.push_back(address);
        }
        self.wanted = still;
        out
    }

    /// Whether a texture is a board's, which keeps it for its next picture: not the host's to delete.
    pub fn is_of_a_board(&self, texture: u32) -> bool {
        self.shown_boards.iter().any(|(t, _)| *t == texture)
    }

    /// The boards no texture of the store shows any more: the host's to keep until its card has drawn the frames that did.
    pub fn boards_left(&mut self) -> Vec<Box<dyn Board>> {
        let made = &self.made;
        let (shown, left): (Vec<_>, Vec<_>) = std::mem::take(&mut self.shown_boards).into_iter().partition(|(texture, _)| made.contains_key(texture));
        self.shown_boards = shown;
        left.into_iter().map(|(_, board)| board).collect()
    }

    /// How many raster images are being decoded, or decoded and not drawn yet.
    pub fn decodes_held(&self) -> usize {
        self.decoding.len()
    }

    /// Lets go of a raster (a sized SVG's or gradient's key) and its rounded variants (their keys are its own and a
    /// bar): their textures, for the host to delete.
    pub fn forget(&mut self, key: &str) -> Vec<u32> {
        let prefix = format!("{key}|");
        // (A worker still making it: let go, its raster with it once made.)
        self.rendering.retain(|k, _| k != key && !k.starts_with(&prefix));
        self.settling.retain(|k, _| k != key && !k.starts_with(&prefix));
        let gone: Vec<String> = self.uploaded.keys().filter(|k| *k == key || k.starts_with(&prefix)).cloned().collect();
        // (An inline svg's last picture: what was read of it goes too, a script changing it is at another address.)
        let address = svg_key(key).0;
        if address.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:"))
            && !self.uploaded.keys().any(|k| k.starts_with(address) && *k != key && !k.starts_with(&prefix))
        {
            self.svg_texts.borrow_mut().remove(address);
            self.svg_overflows.borrow_mut().remove(address);
            self.sized_svgs.borrow_mut().remove(address);
        }
        let mut textures = Vec::new();
        for k in gone {
            // (What is known of its picture goes with it: the next draw finds it again.)
            self.moments.remove(&k);
            self.incomplete.remove(&k);
            if let Some(t) = self.uploaded.remove(&k)
                && t.texture != 0
            {
                textures.push(t.texture);
                self.uncount(t.texture);
            }
        }
        textures
    }

    /// Lets go of what a worker made of a raster nothing waits for any more (a band scrolled past before it was made, the
    /// gradient a script changed since): kept, it held one of the `BANDS_AT_ONCE` places, and the bands on screen stayed
    /// small; a gradient changed at each frame had six hundred of them kept, a gigabyte. One still being made keeps its
    /// place until it is, and goes then, unless it is asked for again.
    pub fn unwanted(&mut self, key: &str) {
        let key = split_copies(key.strip_suffix("|mask").unwrap_or(key)).0;
        if let Some((worker, asked)) = self.rendering.get_mut(key) {
            *asked = GIVEN_UP;
            if worker.is_finished() {
                self.rendering.remove(key);
            }
        }
    }

    /// Every texture uploaded, let go of (a host done with the page: FrogLight's `--batch` between pages).
    pub fn take_textures(&mut self) -> Vec<u32> {
        self.showing.clear();
        self.textures = 0;
        self.texture_bytes = 0;
        self.held.clear();
        self.made.clear();
        let parted: Vec<u32> = self.parted.drain().map(|(_, p)| p.parts.texture).chain(self.parted_before.drain(..)).collect();
        self.uploaded.drain().map(|(_, t)| t.texture).chain(parted).filter(|&t| t != 0).collect()
    }

    /// The natural size of an image (its raster; an SVG's at its natural size).
    pub fn size(&self, key: &str) -> Option<(u32, u32)> {
        let key = self.drawable(key);
        match self.images.get(key) {
            Some(i) => Some((i.width, i.height)),
            None => self.svg_of(key).map(|s| s.1).or_else(|| self.raster_size(key)),
        }
    }
}

/// How many of the hrefs of inline svgs' `image`s are kept (`ImageStore::inner_hrefs`).
const INNER_HREFS: usize = 8;

/// An svg's natural size in whole pixels, as an image's. With none (an inline svg sized by CSS, Bootstrap's
/// placeholders): 300 by 150 where one is needed, else the box it fills (the C# host's LilyImageResult.SvgSizeless,
/// 0e5a24f9). None when it is no svg.
fn natural_svg_size(text: &str) -> Option<(u32, u32)> {
    let (w, h) = match crate::svg::natural_size(text) {
        Some(size) => size,
        None if crate::svg::is_svg(text) => (300.0, 150.0),
        None => return None,
    };
    Some(((if w > 0.0 { w } else { 32.0 }).ceil() as u32, (if h > 0.0 { h } else { 32.0 }).ceil() as u32))
}

/// An SVG image's key: its address, the pixels it is drawn at and the CSS size of the box it fills (`address|PWxPH|WxH`;
/// `address|PWxPH` and the bare address too).
fn svg_key(key: &str) -> (&str, Option<(u32, u32)>, Option<(f64, f64)>) {
    let key = svg_area(key).0;
    let pixels = |s: &str| -> Option<(u32, u32)> {
        let (w, h) = s.split_once('x')?;
        (s.bytes().all(|b| b.is_ascii_digit() || b == b'x')).then_some(())?;
        Some((w.parse().ok()?, h.parse().ok()?))
    };
    let size = |s: &str| -> Option<(f64, f64)> {
        let (w, h) = s.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    };
    if let Some((rest, last)) = key.rsplit_once('|') {
        if let Some((address, first)) = rest.rsplit_once('|')
            && let (Some(p), Some(b)) = (pixels(first), size(last))
        {
            return (address, Some(p), Some(b));
        }
        if let Some(p) = pixels(last) {
            return (rest, Some(p), None);
        }
    }
    (key, None, None)
}

/// An SVG image's key whose overflow is visible (`address|PWxPH|WxH|@x0,y0,x1,y1`: its pixels cover that area of its user
/// space, past its box, `Images::svg_overflow`): the key before the area, and the area; else the key and None.
pub(crate) fn svg_area(key: &str) -> (&str, Option<[f64; 4]>) {
    if let Some((rest, last)) = key.rsplit_once('|')
        && let Some(numbers) = last.strip_prefix('@')
    {
        let v: Vec<f64> = numbers.split(',').filter_map(|n| n.parse().ok()).collect();
        if let [x0, y0, x1, y1] = v[..]
            && x1 > x0
            && y1 > y0
        {
            return (rest, Some([x0, y0, x1, y1]));
        }
    }
    (key, None)
}

/// A gradient raster's key's gradient (`address|PWxPH|WxH`, a dither after it or not): its address.
fn gradient_address(key: &str) -> Option<&str> {
    let (sized, _) = split_dither(split_rows(split_copies(key.strip_suffix("|mask").unwrap_or(key)).0).0);
    let (rest, _) = sized.rsplit_once('|')?;
    Some(rest.rsplit_once('|')?.0)
}

/// A key without its copies (its last segment, `|*{across}x{down}`), and those: a small tile a background repeats many
/// times is drawn by blocks of them. At most 256 a side, whatever the key says.
fn split_copies(key: &str) -> (&str, Option<(u32, u32)>) {
    let read = |last: &str| -> Option<(u32, u32)> {
        let (across, down) = last.strip_prefix('*')?.split_once('x')?;
        Some((across.parse::<u32>().ok()?.clamp(1, 256), down.parse::<u32>().ok()?.clamp(1, 256)))
    };
    match key.rsplit_once('|').map(|(rest, last)| (rest, read(last))) {
        Some((rest, Some(copies))) => (rest, Some(copies)),
        _ => (key, None),
    }
}

/// A picture `w` pixels wide, `across` times side by side and `down` times one under the other.
fn copies_of(rgba: &[u8], w: usize, across: usize, down: usize) -> Vec<u8> {
    if w == 0 || across * down == 1 {
        return rgba.to_vec();
    }
    let mut row = Vec::with_capacity(rgba.len() * across);
    for line in rgba.chunks_exact(4 * w) {
        for _ in 0..across {
            row.extend_from_slice(line);
        }
    }
    row.repeat(down)
}

/// A gradient key without its rows (its last segment, `|r{first}+{count}`), and those: a large gradient is drawn by bands,
/// each a picture of its own (`View::paint_gradient_bands`).
fn split_rows(key: &str) -> (&str, Option<(u32, u32)>) {
    let read = |last: &str| -> Option<(u32, u32)> {
        let (first, count) = last.strip_prefix('r')?.split_once('+')?;
        Some((first.parse().ok()?, count.parse().ok()?))
    };
    match key.rsplit_once('|').map(|(rest, last)| (rest, read(last))) {
        Some((rest, Some(rows))) => (rest, Some(rows)),
        _ => (key, None),
    }
}

/// A gradient key without its dither (its last segment when it starts `|d`), and that dither.
fn split_dither(key: &str) -> (&str, Option<&str>) {
    match key.rsplit_once('|') {
        Some((sized, last)) if last.starts_with('d') => (sized, Some(&last[1..])),
        _ => (key, None),
    }
}

/// The dither table index of each of a gradient raster's columns and of its rows `shown`, from its key's dither (the C# host's
/// LilyGradient.Dither and LilyImagePainter.Phase, 4baaf022): `L`, a picture of its own (a repeated tile's), from its
/// corner; `V{phase}`, a vertical gradient's band (its columns the table's own, its rows at their place on the page's
/// tiles); `H{phase}`, a horizontal one's; `F{columns},{rows}`, a full raster. A phase is `start.next.tile`
/// (`lilyframe_compiler::gradient::dither_phase`).
fn dither_of(dither: &str, pw: usize, shown: std::ops::Range<usize>) -> Option<(Vec<u8>, Vec<u8>)> {
    use lilyframe_compiler::gradient::{dither_indices, dither_indices_of};
    let phase = |s: &str| -> Option<(i32, i32, i32)> {
        let mut parts = s.split('.');
        let p = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        parts.next().is_none().then_some(p)
    };
    let own = (0, -1, 0);
    let (columns, rows) = match dither.split_at_checked(1)? {
        ("L", "") => (own, own),
        ("V", p) => (own, phase(p)?),
        ("H", p) => (phase(p)?, own),
        ("F", p) => {
            let (x, y) = p.split_once(',')?;
            (phase(x)?, phase(y)?)
        }
        _ => return None,
    };
    Some((dither_indices(pw, columns), dither_indices_of(shown, rows)))
}

/// A gradient's address, or a sized key of one (`address|PWxPH|WxH`, dithered or not), when it reads as one.
fn gradient_of(key: &str) -> Option<lilyframe_compiler::gradient::Gradient> {
    if !lilyframe_compiler::gradient::is_gradient(key) {
        return None;
    }
    let key = split_dither(split_rows(key).0).0;
    let address = match key.rsplit_once('|').and_then(|(rest, _)| rest.rsplit_once('|')) {
        Some((address, _)) => address,
        None => key,
    };
    lilyframe_compiler::gradient::Gradient::parse(address)
}

/// RGBA box-filtered from `w`×`h` down to `tw`×`th` (each target pixel the alpha-weighted mean of the source pixels it
/// covers, partial ones weighted by their share).
pub fn downscale(rgba: &[u8], w: usize, h: usize, tw: usize, th: usize) -> Vec<u8> {
    let mut out = vec![0u8; tw * th * 4];
    let (sx, sy) = (w as f64 / tw as f64, h as f64 / th as f64);
    for ty in 0..th {
        let (y0, y1) = (ty as f64 * sy, (ty as f64 + 1.0) * sy);
        for tx in 0..tw {
            let (x0, x1) = (tx as f64 * sx, (tx as f64 + 1.0) * sx);
            let mut acc = [0f64; 4];
            let mut area = 0f64;
            for y in y0.floor() as usize..(y1.ceil() as usize).min(h) {
                let wy = (y1.min(y as f64 + 1.0) - y0.max(y as f64)).max(0.0);
                for x in x0.floor() as usize..(x1.ceil() as usize).min(w) {
                    let wx = (x1.min(x as f64 + 1.0) - x0.max(x as f64)).max(0.0);
                    let weight = wx * wy;
                    let p = &rgba[(y * w + x) * 4..(y * w + x) * 4 + 4];
                    let a = p[3] as f64 * weight;
                    acc[0] += p[0] as f64 * a;
                    acc[1] += p[1] as f64 * a;
                    acc[2] += p[2] as f64 * a;
                    acc[3] += a;
                    area += weight;
                }
            }
            let o = (ty * tw + tx) * 4;
            if acc[3] > 0.0 {
                for c in 0..3 {
                    out[o + c] = (acc[c] / acc[3]).round().clamp(0.0, 255.0) as u8;
                }
            }
            out[o + 3] = if area > 0.0 { (acc[3] / area).round().clamp(0.0, 255.0) as u8 } else { 0 };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    /// The file of an image that is drawn, and the name to save it by. (What is not the page's to read: `site_roots.rs`.)
    #[test]
    fn an_image_s_file_is_read_and_named_from_its_address() {
        use super::file_name;
        let folder = std::env::temp_dir().join(format!("lfh-image-file-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("a frog.png");
        std::fs::write(&path, b"\x89PNG").unwrap();
        let address = format!("file://{}", path.to_string_lossy().replace(' ', "%20"));
        let mut store = super::ImageStore::new(Default::default());
        store.set_site(folder.to_str().map(str::to_owned));
        assert_eq!(store.file_of(&path.to_string_lossy()).as_deref(), Some(&b"\x89PNG"[..]));
        assert_eq!(store.file_of("data:image/png;base64,iVBORw=="), Some(b"\x89PNG".to_vec()));
        assert_eq!(store.file_of("data:image/svg+xml,%3Csvg/%3E"), Some(b"<svg/>".to_vec()));
        assert_eq!((store.file_of(""), store.file_of("https://pond.example/not-shown.png")), (None, None));
        assert_eq!(file_name(&address, b""), "a frog.png");
        assert_eq!(file_name("https://pond.example/img/frog.webp?w=20#x", b""), "frog.webp");
        assert_eq!(file_name("https://pond.example/picture", b"\xFF\xD8\xFF"), "image.jpg");
        assert_eq!(file_name("data:image/svg+xml,%3Csvg/%3E", b"<svg/>"), "image.svg");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A float's image shape: where each row's pixels above the threshold start and end, of the page's own pictures only.
    #[test]
    #[cfg(any(windows, target_os = "macos"))]
    fn a_picture_s_rows_are_what_it_covers() {
        // 4 by 3, its alpha 0 255 128 0, then 0 0 0 0, then 51 0 0 255.
        const PICTURE: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAQAAAADCAYAAAC09K7GAAAAHklEQVR42mPgEpFjAOL/QNwAYjNABeAYRBgjCfwHAIpOBYIVCXrhAAAAAElFTkSuQmCC";
        let pictures = super::ShapePictures::default();
        let rows = |threshold| pictures.rows(PICTURE, threshold, "/nowhere", true).map(|r| (r.size, r.rows.to_vec()));
        assert_eq!(rows(0.0), Some(((4.0, 3.0), vec![[0.25, 0.75], [1.0, 0.0], [0.0, 1.0]])));
        assert_eq!(rows(0.2), Some(((4.0, 3.0), vec![[0.25, 0.75], [1.0, 0.0], [0.75, 1.0]])), "51 is not above 0.2");
        assert_eq!(rows(0.6), Some(((4.0, 3.0), vec![[0.25, 0.5], [1.0, 0.0], [0.75, 1.0]])));
        assert_eq!(rows(1.0), Some(((4.0, 3.0), vec![[1.0, 0.0]; 3])));
        // One of a long address is read once too.
        let long = PICTURE.replace(',', &format!(",{}", "\n".repeat(20_000)));
        let ask = || pictures.rows(&long, 0.0, "/nowhere", true).unwrap().rows;
        assert!(std::rc::Rc::ptr_eq(&ask(), &ask()));
        assert_eq!(ask()[0], [0.25, 0.75]);
        // An SVG image, drawn at its size.
        let svg = |size: &str| {
            let text = format!("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' {size}><rect x='2' y='1' width='4' height='1'/></svg>");
            pictures.rows(&text, 0.0, "/nowhere", true).map(|r| (r.size, r.rows.to_vec()))
        };
        assert_eq!(svg("width='8' height='2'"), Some(((8.0, 2.0), vec![[1.0, 0.0], [0.25, 0.75]])));
        assert_eq!((svg(""), svg("width='8' height='1e9'")), (None, None));
        // A file: the site's, not one beside its folder, nor any in an iframe.
        let folder = std::env::temp_dir().join(format!("lily-rows-{}", std::process::id()));
        let (site, other) = (folder.join("page.test"), folder.join("other.test"));
        let bytes = lilyframe_compiler::site::read_image(PICTURE).unwrap();
        for at in [&site, &other] {
            std::fs::create_dir_all(at).unwrap();
            std::fs::write(at.join("a.png"), &bytes).unwrap();
        }
        let full = |path: &std::path::Path| lilyframe_compiler::site::full_path(&path.to_string_lossy());
        let ask = |at: &std::path::Path, frame| pictures.rows(&full(&at.join("a.png")), 0.0, &full(&site), frame);
        assert!(ask(&site, false).is_some());
        assert_eq!(ask(&other, false), None);
        assert_eq!(ask(&site, true), None);
        // Another picture in its place.
        std::fs::write(site.join("a.png"), b"no picture").unwrap();
        assert_eq!(ask(&site, false), None);
        // One held without its name, then another in its place.
        std::fs::remove_file(site.join("a.png")).unwrap();
        let hold = |bytes: &[u8], at: u64| {
            let modified = std::time::UNIX_EPOCH + std::time::Duration::from_secs(at);
            lilyframe_compiler::held::hold(&full(&site.join("a.png")), std::sync::Arc::new(bytes.to_vec()), modified);
        };
        hold(&bytes, 1);
        assert!(ask(&site, false).is_some());
        hold(b"no picture", 2);
        assert_eq!(ask(&site, false), None);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A page's pictures are read for its floats' shapes while they have few enough pixels together, each once.
    #[test]
    fn a_page_draws_so_many_pixels_for_its_floats_shapes() {
        let pictures = super::ShapePictures::default();
        let clock = std::cell::Cell::new(std::time::Instant::now());
        let of = |side: u32, what: usize| {
            let text = format!("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='{side}' height='{side}'><rect width='{what}' height='9'/></svg>");
            pictures.rows_at(clock.get(), &text, 0.0, "/nowhere", true)
        };
        let large = (1..=5).filter(|&what| of(4000, what).is_some()).count();
        assert_eq!(large, 4);
        // One that is refused is asked for again without a cost, and there is room for smaller ones.
        let spent = pictures.spent.get();
        assert!(of(4000, 5).is_none() && of(4000, 1).is_some());
        assert_eq!(pictures.spent.get(), spent);
        assert!((1..=100).all(|what| of(100, what).is_some()));
        // Each picture that is none has its cost too: what is kept of them is bounded.
        for what in 0..20_000 {
            pictures.rows_at(clock.get(), &format!("data:image/png,{what}"), 0.0, "/nowhere", true);
        }
        assert!(pictures.seen.borrow().len() <= (super::PAGE_SHAPE_PIXELS / super::KEPT_PICTURE) as usize);
        assert!(of(100, 101).is_none() && of(100, 1).is_some());
        // Those it asks for no longer give theirs back: it may show others, as many again, those still asked for kept.
        let later = |seconds: f32| clock.set(clock.get() + super::SHAPE_IN_USE.mul_f32(seconds));
        for round in 1..=3 {
            later(0.6);
            assert!(of(4000, 1).is_some());
            later(0.6);
            let more: Vec<bool> = (1..=5).map(|what| of(4000, 10 * round + what).is_some()).collect();
            assert_eq!(more, [true, true, true, false, false]);
            assert!(of(4000, 1).is_some());
        }
        // One there was no room for is read once there is.
        later(1.2);
        assert!(of(4000, 35).is_some());
        later(1.2);
        assert!((1..=4).all(|what| of(4096, what).is_none() == (what == 4)));
        assert!(pictures.spent.get() <= super::PAGE_SHAPE_PIXELS);
        // What is kept of narrow ones is bounded as well: a tall one keeps as many rows as a large one.
        let pictures = super::ShapePictures::default();
        for what in 0..600 {
            let text = format!("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='1' height='4096'><rect y='{what}' width='1' height='9'/></svg>");
            pictures.rows_at(clock.get(), &text, 0.0, "/nowhere", true);
        }
        let rows: usize = pictures.seen.borrow().values().filter_map(|picture| Some(picture.rows.as_ref()?.rows.len())).sum();
        assert!(rows <= (super::PAGE_SHAPE_PIXELS / super::KEPT_ROW) as usize && rows > 1 << 20, "{rows}");
    }

    #[test]
    fn a_block_is_so_many_copies_of_its_picture() {
        use super::{copies_of, split_copies};
        assert_eq!(split_copies("a.png|*3x2"), ("a.png", Some((3, 2))));
        assert_eq!(split_copies("a|4x4|4x4|dL|*64x1"), ("a|4x4|4x4|dL", Some((64, 1))));
        assert_eq!(split_copies("a|*9999x0"), ("a", Some((256, 1))));
        for key in ["a.png", "a|4x4", "a|*", "a|*3", "a|*x2"] {
            assert_eq!(split_copies(key), (key, None));
        }
        // Two pixels side by side, three times across and twice down.
        let (a, b) = ([1u8, 2, 3, 4], [5u8, 6, 7, 8]);
        let line = [a, b, a, b, a, b].concat();
        assert_eq!(copies_of(&[a, b].concat(), 2, 3, 2), [line.clone(), line].concat());
        assert_eq!(copies_of(&a, 1, 1, 1), a);
    }

    /// The answer to an img's request kept as it came: its size as `file_image_size` says a file's; what is no image, or
    /// more than the bridge gives of one, is given back whole.
    #[test]
    fn an_answered_image_is_kept_and_its_size_told() {
        use super::{answered_image_key, file_image_size, has_web_image, keep_answered_image, kept_image_file, web_image_bytes};
        let key = |url: &str, opaque: bool| answered_image_key(url, !opaque, "https://page.test");
        // (A GIF's head says its size.)
        let gif = [&b"GIF89a"[..], &[5, 0, 7, 0, 0, 0, 0, 0x2C, 0, 0, 0, 0, 5, 0, 7, 0]].concat();
        let svg = |root: &str| format!("<svg xmlns='http://www.w3.org/2000/svg' {root}></svg>").into_bytes();
        let dir = std::env::temp_dir().join(format!("lfh-answered-image-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // (An SVG's as Edge 159 says an img's: the nearest whole pixels, a side it does not say 300 or 150, or its ratio's.)
        let svgs = [("b.svg", "width='30' height='20'", "[30,20,1]"), ("c.svg", "width='30.4' height='1em'", "[30,16,1]"), ("d.svg", "width='40'", "[40,150,1]"), ("e.svg", "viewBox='0 0 1 1'", "[150,150,1]")];
        for (name, bytes, size) in [("a.gif", gif.clone(), "[5,7]")].into_iter().chain(svgs.map(|(name, root, size)| (name, svg(root), size))) {
            let url = format!("https://answered.test/{name}");
            assert_eq!(keep_answered_image(Some(&url), &key(&url, false), bytes.clone(), false, false).as_deref(), Ok(size), "{name}");
            assert!(has_web_image(&url), "{name}");
            // (A canvas has its file back, an SVG's as a raster's: by its own origin's key, and not as one a script gave.)
            assert_eq!(kept_image_file(&key(&url, false), false), Some(crate::files::base64_encode(&bytes)), "{name}");
            assert_eq!((kept_image_file(&key(&url, true), false), kept_image_file(&url, true)), (None, None), "{name}");
            std::fs::write(dir.join(name), &bytes).unwrap();
            assert_eq!(file_image_size(&dir.join(name)).as_deref(), Some(size), "{name}: as its file's");
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(web_image_bytes("https://answered.test/a.gif").is_some(), "a canvas has its bytes");
        let mut long = gif.clone();
        long.resize((8 << 20) + 1, 0);
        for (name, bytes) in [("c", b"<html>not one</html>".to_vec()), ("d", b"GIF89a".to_vec()), ("e", long.clone()), ("f|2x2", gif.clone()), ("g", Vec::new())] {
            let url = format!("https://answered.test/{name}");
            assert_eq!(keep_answered_image(Some(&url), &key(&url, false), bytes.clone(), false, false), Err(bytes), "{name}");
            assert!(!has_web_image(&url), "{name}");
        }
        // (One no script may be given is kept whatever its length and its address, up to what an image may be.)
        for (name, bytes) in [("e", long), ("f|2x2", gif)] {
            let url = format!("https://answered.test/{name}");
            assert_eq!(keep_answered_image(Some(&url), &key(&url, true), bytes, true, false).as_deref(), Ok("[5,7]"), "{name}");
            assert!(web_image_bytes(&key(&url, true)).is_some() && web_image_bytes(&key(&url, false)).is_none(), "{name}");
        }
    }

    /// Two answers of one address as the page wrote it, one CORS let it read and one it did not: each keeps its own bytes,
    /// for its own origin, and the page draws the one that came last.
    #[test]
    fn answers_of_one_written_address_keep_their_own_bytes() {
        use super::{answered_image_key as key, keep_answered_image, web_image_bytes, web_image_size};
        let gif = |w: u8| [&b"GIF89a"[..], &[w, 0, 7, 0, 0, 0, 0, 0x2C, 0, 0, 0, 0, w, 0, 7, 0]].concat();
        let (cors, opaque) = (key("https://a.twice.test/x.gif", true, "https://p.test"), key("https://b.twice.test/x.gif", false, "https://p.test"));
        assert!(keep_answered_image(Some("twice/x.gif"), &cors, gif(1), false, false).is_ok() && keep_answered_image(Some("twice/x.gif"), &opaque, gif(2), true, false).is_ok());
        assert_eq!(web_image_size("twice/x.gif"), Some((2, 7)));
        assert_eq!(web_image_bytes(&cors).unwrap()[6], 1);
        assert!(web_image_bytes(&key("https://b.twice.test/x.gif", true, "https://p.test")).is_none(), "not as one CORS let through");
        assert!(web_image_bytes(&key("https://a.twice.test/x.gif", true, "https://q.test")).is_none(), "nor for another origin");
    }

    /// An address is an svg's by its extension or its data: URL's type, whatever their case; nothing else is.
    #[test]
    fn an_addresss_hash_tells_texts_apart_by_each_of_their_bytes() {
        use std::hash::BuildHasher;
        let hash = super::AddressHash::default();
        let text: String = (0..1000).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
        let mut seen: std::collections::HashSet<u64> = (0..=text.len()).map(|n| hash.hash_one(&text[..n])).collect();
        for i in 0..text.len() {
            let mut other = text.clone().into_bytes();
            other[i] ^= 1;
            seen.insert(hash.hash_one(String::from_utf8(other).unwrap()));
        }
        assert_eq!(seen.len(), text.len() + 1 + text.len());
        assert_eq!(hash.hash_one(&text), hash.clone().hash_one(text.as_str()));
    }

    #[test]
    fn an_svg_is_known_by_its_extension_or_its_type_whatever_their_case() {
        let store = super::ImageStore::new(std::collections::HashMap::new());
        for address in ["icons/a.svg", "ICONS/A.SVG", "data:image/svg+xml,<svg/>", "DATA:Image/SVG+XML;base64,PHN2Zy8+"] {
            assert!(store.is_svg(address), "{address}");
        }
        for address in ["a.svgz", "svg", "", "a.png", "data:image/png;base64,iVBOR", "data:image/svg", "é.sv"] {
            assert!(!store.is_svg(address), "{address}");
        }
    }

    /// A script that changes an inline svg at each frame makes another address of it each time: what the store keeps of
    /// those let go does not grow with the frames (the demo's night scene grew by 55 MB a minute: `addresses`).
    #[test]
    fn a_drawing_changed_at_each_frame_does_not_grow_the_store() {
        // An animation as the compiler writes it on an inline svg's part (`svg_motion`), without end.
        const MOVING: &str = " data-lily-motion=\"[{&quot;d&quot;:1000,&quot;l&quot;:0,&quot;n&quot;:-1,&quot;r&quot;:0,&quot;f&quot;:0,&quot;k&quot;:[]}]\"";
        let mut store = super::ImageStore::new(std::collections::HashMap::new());
        store.set_site(Some(std::env::temp_dir().to_string_lossy().into_owned()));
        let mut kept = Vec::new();
        for frame in 0..super::SVGS_KEPT * 3 {
            for (style, moves) in [("", false), (MOVING, true)] {
                let address = format!("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'><g{style}><rect width='{frame}' height='4'/></g></svg>");
                assert_eq!(store.size_in(&address, 4.0, 4.0), None, "it has its own size");
                assert_eq!(store.size_in(&address, 4.0, 4.0), None, "known");
                let key = format!("{address}|4x4|4x4");
                assert!(store.image(&key, None, (4.0, 4.0), &mut |_: &str, _: u32, _: u32, _: &[u8]| 1).is_some());
                assert_eq!(store.moments.contains_key(&key), moves);
                assert!(store.has(&address) && store.raster_address(&address).is_none() && store.raster_address(&key).is_none());
                store.forget(&key);
            }
            if (frame + 1) % super::SVGS_KEPT == 0 {
                kept.push((store.moments.len(), store.incomplete.len(), store.uploaded.len(), store.addresses.borrow().len()));
                assert!(store.sized_svgs.borrow().len() <= super::SVGS_KEPT && store.svg_texts.borrow().len() <= super::SVGS_KEPT);
            }
        }
        assert_eq!(kept, [(0, 0, 0, 0); 3]);
        // A file is still asked for once.
        assert_eq!((store.raster_address("//share/a.png"), store.raster_address("//share/a.png")), (None, None));
        assert_eq!((store.address_checks.get(), store.addresses.borrow().len()), (1, 1));
        // The text of one still drawn is not kept twice. (What was read of the others went with them.)
        assert!(store.sized_svgs.borrow().is_empty() && store.svg_texts.borrow().is_empty());
        assert_eq!(store.size_in("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'/>", 4.0, 4.0), None);
        let last = store.sized_svgs.borrow().iter().next().cloned().expect("it is known");
        assert!(store.svg_texts.borrow().get_key_value(&*last).is_some_and(|(text, _)| std::rc::Rc::ptr_eq(text, &last)));
    }

    /// An inline svg whose overflow is visible (Tadpole's wires, in an svg of 1×1 px): the store says what it draws past
    /// its box, and a key naming that area is drawn over all of it; its key's address, pixels and box are read as before.
    #[test]
    fn an_svg_whose_overflow_is_visible_is_drawn_over_the_area_past_its_box() {
        let address = "data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' overflow='visible'>\
                       <path d='M10 10 L50 30' stroke='%23ff0000' stroke-width='4'/></svg>";
        let store_texts = std::collections::HashMap::new();
        let mut store = super::ImageStore::new(store_texts);
        let area = store.svg_overflow(address, 1.0, 1.0).expect("drawn past its box");
        assert_eq!(store.svg_overflow(address, 1.0, 1.0), Some(area), "kept");
        // Other sizes, more than are kept: the same at each ask, the address one text with the svg's.
        let sizes = || (2..40).map(|n| store.svg_overflow(address, n as f32, 1.0)).collect::<Vec<_>>();
        let first = sizes();
        assert!(first.iter().all(Option::is_some) && first == sizes());
        assert_eq!(store.svg_overflow(address, 1.0, 1.0), Some(area));
        let kept = |keys: Vec<std::rc::Rc<str>>| keys.into_iter().find(|k| **k == *address).expect("kept");
        let (texts, overflows) = (kept(store.svg_texts.borrow().keys().cloned().collect()), kept(store.svg_overflows.borrow().keys().cloned().collect()));
        assert!(std::rc::Rc::ptr_eq(&texts, &overflows));
        let (w, h) = ((area[2] - area[0]) as u32, (area[3] - area[1]) as u32);
        let key = format!("{address}|{w}x{h}|1x1|@{},{},{},{}", area[0], area[1], area[2], area[3]);
        assert_eq!(super::svg_key(&key), (address, Some((w, h)), Some((1.0, 1.0))));
        assert_eq!(super::svg_area(&key), (format!("{address}|{w}x{h}|1x1").as_str(), Some(area)));
        assert!(store.has(&key));
        let mut drawn: Option<(u32, u32, Vec<u8>)> = None;
        let mut upload = |_: &str, tw: u32, th: u32, rgba: &[u8]| {
            drawn = Some((tw, th, rgba.to_vec()));
            1
        };
        assert!(store.image(&key, None, (w as f32, h as f32), &mut upload).is_some());
        let (tw, th, rgba) = drawn.expect("uploaded");
        assert_eq!((tw, th), (w, h));
        let (x, y) = ((30.0 - area[0]) as usize, (20.0 - area[1]) as usize);
        assert_eq!(&rgba[(y * tw as usize + x) * 4..][..4], &[255, 0, 0, 255]);
        // One whose overflow is hidden draws within its box.
        assert_eq!(store.svg_overflow(&address.replace(" overflow='visible'", ""), 1.0, 1.0), None);
    }

    /// An inline svg's `image`s (the compiler writes their address, resolved): a data: URL's picture, a file's of the
    /// site, an SVG's; an SVG file's own `image`s name data: URLs alone (Chromium loads nothing else from an image).
    #[test]
    fn an_svgs_images_are_drawn_from_data_urls_and_the_pages_own_files() {
        const RED: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEUlEQVR4nGP4z8DwH4QZYAwAR8oH+WdZbrcAAAAASUVORK5CYII=";
        let folder = std::env::temp_dir().join(format!("lily-svg-images-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // (Windows's canonical paths start with `\\?\`, which no page's address does.)
        let folder = if cfg!(windows) { folder } else { std::fs::canonicalize(&folder).unwrap() };
        std::fs::write(folder.join("blue.svg"), "<svg xmlns='http://www.w3.org/2000/svg' width='2' height='2'><rect width='2' height='2' fill='#00f'/></svg>").unwrap();
        let blue = folder.join("blue.svg").to_string_lossy().into_owned();
        let holder = |name: &str, right: &str| {
            let path = folder.join(name);
            std::fs::write(&path, format!("<svg xmlns='http://www.w3.org/2000/svg' width='4' height='2'>\n<image\n xlink:href='{RED}' width='2' height='2'/><image href='{right}' x='2' width='2' height='2'/></svg>")).unwrap();
            path.to_string_lossy().into_owned()
        };
        let file = holder("holder.svg", &blue);
        let mut store = super::ImageStore::new(std::collections::HashMap::new());
        store.set_root(folder.to_str());
        store.set_site(folder.to_str().map(str::to_string));
        let mut drawn = |key: &str| {
            let mut pixels = Vec::new();
            store.image(key, None, (4.0, 2.0), &mut |_, w, h, rgba| {
                assert_eq!((w, h), (4, 2));
                pixels = rgba.to_vec();
                1
            });
            [&pixels[..4], &pixels[12..16]].map(|p| <[u8; 4]>::try_from(p).unwrap())
        };
        let inline = format!("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='4' height='2'><image href='{RED}' width='2' height='2'/><image href='{blue}' x='2' width='2' height='2'/></svg>");
        assert_eq!(drawn(&inline), [[255, 0, 0, 255], [0, 0, 255, 255]]);
        let [left, right] = drawn(&file);
        assert_eq!((left, right[3]), ([255, 0, 0, 255], 0));
        std::fs::remove_dir_all(&folder).ok();
    }

    /// A drawing a script changes, and one its CSS moves, are drawn from their pictures before, each its own: the same pixels as
    /// drawn whole. One drawn once leaves nothing behind, nor does one that stopped.
    #[test]
    fn an_svg_drawn_again_is_drawn_from_its_picture_before() {
        use super::{HashMap, ImageStore, REDRAWN_WITHIN};
        let svg = |x: u32, colour: &str| format!("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 90 90'%3E%3Ccircle cx='{x}' cy='40' r='9' fill='{colour}'/%3E%3Crect y='60' width='90' height='20' fill='navy'/%3E%3C/svg%3E|90x90|90x90");
        let motion = "[{&quot;d&quot;:1000,&quot;l&quot;:0,&quot;n&quot;:-1,&quot;r&quot;:0,&quot;f&quot;:0,&quot;p&quot;:0,&quot;e&quot;:&quot;linear&quot;,\
            &quot;k&quot;:[[1,&quot;linear&quot;,[[&quot;transform&quot;,&quot;translate(60px)&quot;]]]],&quot;b&quot;:[[&quot;transform&quot;,&quot;none&quot;]]}]";
        let moving = format!("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 91 91'%3E%3Crect width='20' height='60' fill='red' style=\"fill-rule:nonzero\" data-lily-motion=\"{motion}\"/%3E%3Crect y='70' width='20' height='9' fill='blue'/%3E%3C/svg%3E|91x91|91x91");
        let mut store = ImageStore::new(HashMap::new());
        let mut textures = 0;
        let mut drawn = |store: &mut ImageStore, key: &str| {
            let mut pixels = Vec::new();
            store.image(key, None, (90.0, 90.0), &mut |_, _, _, p| {
                pixels = p.to_vec();
                textures += 1;
                textures
            }).unwrap();
            pixels
        };
        let kept = |store: &ImageStore| store.redrawn.iter().filter(|r| r.picture.is_some()).count();
        for frame in 0..12 {
            store.begin_frame();
            store.set_motion_time(f64::from(frame) * 70.0);
            for key in [svg(10 + frame, "red"), svg(70 - frame, "green"), moving.clone()] {
                let mut whole = ImageStore::new(HashMap::new());
                whole.set_motion_time(f64::from(frame) * 70.0);
                let (again, at_once) = (drawn(&mut store, &key), drawn(&mut whole, &key));
                assert!(!again.is_empty() && again == at_once, "frame {frame}: {key}");
            }
            assert_eq!(kept(&store), if frame == 0 { 0 } else { 3 }, "frame {frame}");
        }
        for _ in 0..REDRAWN_WITHIN + 1 {
            store.begin_frame();
        }
        assert_eq!(store.redrawn.len(), 0);
    }

    /// An svg a script changes at each frame: its picture before is shown until another thread has drawn the new one,
    /// which is then, pixel for pixel, what drawing it at once gives.
    #[test]
    fn a_changing_svg_shows_its_picture_before_until_the_new_one_is_drawn() {
        use super::{HashMap, ImageStore};
        let svg = |x: u32| format!("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20'><circle cx='{x}' cy='9' r='6' fill='red'/></svg>|40x40|20x20");
        let mut pixels: Vec<Vec<u8>> = vec![Vec::new()];
        let mut store = ImageStore::new(HashMap::new());
        let mut put = |rgba: &[u8]| {
            pixels.push(rgba.to_vec());
            pixels.len() as u32 - 1
        };
        store.begin_frame();
        let first = store.image(&svg(5), None, (40.0, 40.0), &mut |_, _, _, p| put(p)).unwrap();
        assert!(store.svg_late(&svg(5), None, &svg(5), &mut |_, _, _, _| unreachable!()).is_none(), "here already");
        assert!(store.svg_late(&svg(6), None, &svg(9), &mut |_, _, _, _| unreachable!()).is_none(), "nothing to show meanwhile");
        store.begin_frame();
        let mut late = store.svg_late(&svg(6), None, &svg(5), &mut |_, _, _, _| unreachable!()).unwrap();
        assert_eq!((late.texture, late.drawn.clone(), late.flying.clone()), (first, None, Some(svg(6))));
        let mut before = svg(5);
        for _ in 0..5000 {
            std::thread::sleep(std::time::Duration::from_millis(1));
            store.begin_frame();
            // (Changed again meanwhile: the one under way is shown, then the last.)
            late = store.svg_late(&svg(7), late.flying.as_deref(), &before, &mut |w, h, p, tiles| {
                assert_eq!((w, h), (40, 40));
                assert!(!super::tiles::wanted() || tiles == super::tiles::hashes(w, h, p));
                put(p)
            }).unwrap();
            before = late.drawn.clone().unwrap_or(before);
            if late.flying.is_none() {
                break;
            }
        }
        assert_eq!(before, svg(7));
        assert_ne!(late.texture, first);
        assert_eq!(late.texture.width, first.width);
        assert_eq!(pixels.len(), 4, "each drawn once");
        let mut at_once = ImageStore::new(HashMap::new());
        for (x, texture) in [(6, 2), (7, 3)] {
            at_once.image(&svg(x), None, (40.0, 40.0), &mut |_, _, _, p| {
                assert!(p == pixels[texture], "as drawn at once");
                1
            }).unwrap();
        }
    }

    #[test]
    fn a_sizeless_svg_takes_its_area_and_a_sized_one_its_size() {
        let store = super::ImageStore::new(std::collections::HashMap::new());
        let sizeless = "data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20'/>";
        assert_eq!(store.size_in(sizeless, 48.0, 30.0), Some((30.0, 30.0)));
        let sized = "data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='20' height='10'/>";
        assert_eq!((store.size_in(sized, 48.0, 30.0), store.size_in(sized, 48.0, 30.0)), (None, None));
        assert_eq!(store.size_in("a.png", 48.0, 30.0), None);
    }

    #[test]
    fn a_file_is_an_svg_by_its_content_when_its_name_does_not_tell() {
        let folder = std::env::temp_dir().join(format!("lily-svg-by-content-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("index.html"), "<p>").unwrap();
        std::fs::write(folder.join("load~4dd4.php"), "<?xml version='1.0'?><svg xmlns='http://www.w3.org/2000/svg' width='20' height='20'/>").unwrap();
        std::fs::write(folder.join("page.php"), "<!doctype html><p>text</p>").unwrap();
        let mut store = super::ImageStore::new(std::collections::HashMap::new());
        store.set_root(folder.to_str());
        let at = |name: &str| folder.join(name).to_str().unwrap().to_owned();
        assert!(store.is_svg(&at("load~4dd4.php")) && store.is_svg(&at("load~4dd4.php")));
        assert_eq!(store.size(&at("load~4dd4.php")), Some((20, 20)));
        assert!(!store.is_svg(&at("page.php")) && !store.is_svg(&at("missing.php")));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// A photo is drawn as it was held (its EXIF orientation), whole or made smaller, and its size with it; marked
    /// (`image-orientation: none`), as its file has it. One the page fetched too.
    #[test]
    fn a_picture_is_turned_by_its_orientation_at_any_size() {
        if !cfg!(any(windows, target_os = "macos")) {
            return;
        }
        // 4 by 2, its left half red and its right half blue, of an orientation of 6: held so that the left is the top.
        const PHOTO: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAADwyuo0AAAAGmVYSWZNTQAqAAAACAABARIAAwAAAAEABgAAAAAAANZnS2kAAAATSURBVHjaY/jPwABEYOI/AzIHAGeyB/n3klaCAAAAAElFTkSuQmCC";
        const FETCHED: &str = "https://turned.test/photo.png";
        const RED: [u8; 4] = [255, 0, 0, 255];
        const BLUE: [u8; 4] = [0, 0, 255, 255];
        let in_file = |address: &str| format!("{address}{}", lilyframe_compiler::site::AS_IN_FILE);
        assert_eq!(super::put_web_image(FETCHED, lilyframe_compiler::site::read_image(PHOTO).unwrap()), Some((2, 4)));
        let mut store = super::ImageStore::new(std::collections::HashMap::new());
        store.set_site(std::env::temp_dir().to_str().map(str::to_string));
        store.displayed = true;
        for address in [PHOTO, FETCHED] {
            let marked = in_file(address);
            assert_eq!((store.size(address), store.size(&marked)), (Some((2, 4)), Some((4, 2))), "{address}");
            for (key, (w, h), across) in [(address, (2, 4), false), (address, (1, 2), false), (marked.as_str(), (4, 2), true), (marked.as_str(), (2, 1), true)] {
                let mut drawn = None;
                for _ in 0..5000 {
                    store.begin_frame();
                    let mut upload = |_: &str, w: u32, h: u32, rgba: &[u8]| {
                        drawn = Some((w, h, rgba.to_vec()));
                        1
                    };
                    if store.image(key, None, (w as f32, h as f32), &mut upload).is_some() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                let red = |i: u32| if across { i % w < w / 2 } else { i / w < h / 2 };
                let want: Vec<u8> = (0..w * h).flat_map(|i| if red(i) { RED } else { BLUE }).collect();
                assert_eq!(drawn, Some((w, h, want)), "{key} at {w} by {h}");
            }
        }
    }

    /// A BMP of 1024 by 1024: a head, then its pixels, one bit each.
    fn bitmap(of: u32) -> Vec<u8> {
        let mut file = b"BM\0\0\0\0\0\0\0\0\x3e\0\0\0\x28\0\0\0\0\x04\0\0\0\x04\0\0\x01\0\x01\0\0\0\0\0\0\0\x02\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\xff\xff\xff\0".to_vec();
        file.extend(of.to_le_bytes().iter().cycle().take(1024 * 1024 / 8));
        file
    }

    /// The same by blob: addresses, each revoked as the next one is shown: the process's store of the web's pictures keeps the
    /// one shown, and lets go of it once it is not, or was never.
    #[test]
    fn a_blob_revoked_goes_once_nothing_shows_it() {
        let mut store = super::ImageStore::new(std::collections::HashMap::new());
        store.set_site(Some(std::env::temp_dir().to_string_lossy().into_owned()));
        let url = |i: u32| format!("blob:lily.test/revoked-{i}");
        let here = |i: u32| super::web_images().lock().unwrap().entries.contains_key(&url(i));
        let mut next = 0u32;
        let mut upload = |_: &str, _: u32, _: u32, _: &[u8]| {
            next += 1;
            next
        };
        let mut draw = |store: &mut super::ImageStore, i: u32, frames: usize| {
            let mut shown = None;
            for _ in 0..frames {
                store.begin_frame();
                shown = store.image(&url(i), None, (1024.0, 1024.0), &mut upload).or(shown);
                std::thread::sleep(std::time::Duration::from_micros(500));
            }
            shown
        };
        for i in 0..4 {
            assert_eq!(super::put_web_image(&url(i), bitmap(i)), Some((1024, 1024)));
        }
        // What was fetched of the web is no page's to let go of, whatever it asks.
        let fetched = "https://lily.test/not-a-blob.bmp";
        assert_eq!(super::put_web_image(fetched, bitmap(7)), Some((1024, 1024)));
        super::revoke_web_image(fetched);
        super::revoke_web_image(&url(3));
        assert!(draw(&mut store, 0, 400).is_some());
        assert!(here(0) && here(1) && here(2) && !here(3), "one that no img has and nothing shows");
        assert!(super::web_images().lock().unwrap().entries.contains_key(fetched), "it stays");
        super::revoke_web_image(&url(0));
        assert!(draw(&mut store, 0, 400).is_some());
        assert!(here(0), "shown still");
        assert!(draw(&mut store, 1, 600).is_some());
        assert!(!here(0) && here(1) && here(2));
        assert_eq!((store.variants.len(), store.held.len(), store.blobs.len()), (1, 1, 1));
        // One given again under its name is another picture, not revoked.
        super::revoke_web_image(&url(2));
        super::put_web_image(&url(2), bitmap(9));
        draw(&mut store, 1, 400);
        assert!(here(2));
        // Its page gone, one revoked is shown by nobody.
        super::revoke_web_image(&url(1));
        drop(store);
        let mut other = super::ImageStore::new(std::collections::HashMap::new());
        std::thread::sleep(std::time::Duration::from_millis(60));
        (0..60).for_each(|_| other.begin_frame());
        assert!(!here(1) && here(2));
    }

    /// A film drawn picture by picture: each is decoded as it is asked for, its place taken from those before, however many there were; the
    /// one there is no room for is refused once, and shown when there is.
    #[test]
    fn pictures_follow_one_another_for_as_long_as_the_page_goes_on() {
        use std::time::Duration;
        if !cfg!(any(windows, target_os = "macos")) {
            return;
        }
        const PICTURE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAADCAYAAAC09K7GAAAAHklEQVR42mPgEpFjAOL/QNwAYjNABeAYRBgjCfwHAIpOBYIVCXrhAAAAAElFTkSuQmCC";
        let mut store = super::ImageStore::new(std::collections::HashMap::new());
        store.set_site(std::env::temp_dir().to_str().map(str::to_string));
        // (Three of them at once; and as if a day of them had gone by.)
        (store.most_raster_pixels, store.raster_decoded_pixels) = (3 * 12, 1 << 50);
        let mut made = 0;
        let shown = |store: &mut super::ImageStore, made: &mut u32, addresses: &[String], frames: u32| {
            (0..frames).any(|_| {
                store.begin_frame();
                let there = addresses.iter().filter(|a| store.image(a, None, (4.0, 3.0), &mut |_, _, _, _| { *made += 1; *made }).is_some()).count();
                store.take_dropped();
                std::thread::sleep(Duration::from_millis(1));
                there == addresses.len()
            })
        };
        let picture = |n: u32| format!("data:image/png;picture={n};base64,{PICTURE}");
        for n in 0..60 {
            assert!(shown(&mut store, &mut made, &[picture(n)], 5000), "picture {n}");
            assert!(store.raster_texture_pixels <= 3 * 12);
        }
        assert_eq!(made, 60);
        // Four at once: three are shown, the fourth is refused, which is said once.
        let four: Vec<String> = (100..104).map(picture).collect();
        assert!(!shown(&mut store, &mut made, &four, 300));
        let refused: Vec<bool> = four.iter().map(|a| store.take_refused(a)).collect();
        assert_eq!(refused.iter().filter(|&&r| r).count(), 1, "{refused:?}");
        let (decoded, last) = (store.raster_decoded_pixels, refused.iter().position(|&r| r).unwrap());
        assert!(!shown(&mut store, &mut made, &four, 50) && !four.iter().any(|a| store.take_refused(a)));
        assert_eq!(store.raster_decoded_pixels, decoded, "not decoded again for nothing");
        // One of the others is shown no more.
        let three: Vec<String> = (0..4).filter(|&i| i != (last + 1) % 4).map(|i| four[i].clone()).collect();
        assert!(shown(&mut store, &mut made, &three, 5000), "its turn");
    }

    #[test]
    fn a_box_filter_keeps_flat_colours_and_averages_edges() {
        let mut rgba = vec![0u8; 4 * 4 * 4];
        for p in 0..16 {
            let white = p % 4 < 2;
            rgba[p * 4..p * 4 + 4].copy_from_slice(if white { &[255, 255, 255, 255] } else { &[0, 0, 0, 255] });
        }
        let half = super::downscale(&rgba, 4, 4, 2, 2);
        assert_eq!(&half[..4], &[255, 255, 255, 255]);
        assert_eq!(&half[4..8], &[0, 0, 0, 255]);
        let one = super::downscale(&rgba, 4, 4, 1, 1);
        assert_eq!(one, vec![128, 128, 128, 255]);
    }

    /// A box with a large gradient whose size is animated (a pane landing in scalpel's window) asks for another size at
    /// every frame: one worker at a time makes the gradient, a size no longer asked for is let go once made, every size
    /// asked for meanwhile is said pending (the view draws the one it has and draws again), and once the box stands
    /// still its size is made and nothing is left on a worker. Each worker's raster was kept before (106 MB after twenty
    /// moves of a pane).
    #[test]
    fn an_animated_gradient_keeps_one_worker_and_no_raster_nobody_asks_for() {
        use std::time::{Duration, Instant};
        let mut store = super::ImageStore::new(std::collections::HashMap::new());
        let mut uploads = 0u32;
        let mut upload = |_: &str, _: u32, _: u32, _: &[u8]| {
            uploads += 1;
            uploads
        };
        let gradient = "lily-gradient:linear-gradient(90deg, #ff0000ff, #0000ffff)";
        let key = |w: u32| format!("{gradient}|{w}x300|{w}x300");
        let mut most = 0;
        for i in 0..200u32 {
            let k = key(400 + i);
            if store.image(&k, None, ((400 + i) as f32, 300.0), &mut upload).is_none() {
                assert!(store.pending(&k), "frame {i}: a size not made yet is pending");
            }
            most = most.max(store.pending_count());
            if i % 10 == 0 {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        assert_eq!(most, 1, "one worker at a time for the gradient");
        let last = key(599);
        let started = Instant::now();
        while store.image(&last, None, (599.0, 300.0), &mut upload).is_none() {
            assert!(started.elapsed() < Duration::from_secs(20), "the last size is made");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(store.pending_count(), 0, "no worker left once the box stands still");
        assert!(!store.pending(&last) && !store.pending(&key(400)));
        // A raster let go while still being made: its worker goes with it.
        let next = key(700);
        assert!(store.image(&next, None, (700.0, 300.0), &mut upload).is_none());
        assert_eq!(store.pending_count(), 1);
        assert!(store.forget(&next).is_empty());
        assert_eq!(store.pending_count(), 0);
        // One made that no later frame asks for: kept while the last frame asked for it, let go at rest and, on a page
        // that never rests, after `ASKED_WITHIN` frames.
        let finish = |store: &super::ImageStore, k: &str| while !store.rendering[k].0.is_finished() { std::thread::sleep(Duration::from_millis(2)) };
        let (rest, moving) = (key(701), key(702));
        while !store.rendering.contains_key(&rest) {
            assert!(store.image(&rest, None, (701.0, 300.0), &mut upload).is_none());
            std::thread::sleep(Duration::from_millis(5));
        }
        finish(&store, &rest);
        store.release_undrawn(0);
        assert!(store.pending(&rest), "asked for in the last frame");
        store.begin_frame();
        store.release_undrawn(0);
        assert!(!store.pending(&rest));
        while !store.rendering.contains_key(&moving) {
            assert!(store.image(&moving, None, (702.0, 300.0), &mut upload).is_none());
            std::thread::sleep(Duration::from_millis(5));
        }
        finish(&store, &moving);
        (0..super::ASKED_WITHIN).for_each(|_| store.begin_frame());
        assert!(store.pending(&moving));
        store.begin_frame();
        assert!(!store.pending(&moving));
    }

    /// An inline svg a script changes for hours is a new address each time: nothing is kept of those it was once their
    /// pictures are let go of. One shown at two sizes keeps what is read of it until both are.
    #[test]
    fn what_a_changing_svg_was_is_not_kept() {
        let mut store = super::ImageStore::new(std::collections::HashMap::new());
        store.set_site(Some(std::env::temp_dir().to_string_lossy().into_owned()));
        let mut next = 0u32;
        let mut upload = |_: &str, _: u32, _: u32, _: &[u8]| {
            next += 1;
            next
        };
        let address = |i: u32| format!("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='20' height='20' overflow='visible'><path d='M{i} 0 L20 20' stroke='red'/></svg>");
        let held = |store: &super::ImageStore| (store.addresses.borrow().len(), store.svg_texts.borrow().len(), store.svg_overflows.borrow().len(), store.sized_svgs.borrow().len());
        for i in 0..200 {
            store.begin_frame();
            let key = format!("{}|20x20|20x20", address(i));
            store.svg_overflow(&address(i), 20.0, 20.0);
            store.size_in(&address(i), 20.0, 20.0);
            assert!(store.size(&address(i)).is_some());
            assert!(store.image(&key, None, (20.0, 20.0), &mut upload).is_some());
            if i > 0 {
                assert_eq!(store.forget(&format!("{}|20x20|20x20", address(i - 1))).len(), 1);
            }
            assert_eq!(held(&store), (0, 1, 1, 1), "after {i} changes");
        }
        let (small, large) = (format!("{}|20x20|20x20", address(199)), format!("{}|40x40|40x40", address(199)));
        assert!(store.image(&large, None, (40.0, 40.0), &mut upload).is_some());
        assert_eq!(store.forget(&small).len(), 1);
        assert_eq!(held(&store), (0, 1, 1, 1), "still shown larger");
        assert_eq!(store.forget(&large).len(), 1);
        assert_eq!(held(&store), (0, 0, 0, 0));
    }

    /// The bands of a large gradient: made beside one another, each its own rows of the picture, at once for a size that is
    /// already drawn, after the size has stood still for another.
    #[test]
    fn a_large_gradients_bands_are_made_together() {
        use std::time::{Duration, Instant};
        let mut store = super::ImageStore::new(std::collections::HashMap::new());
        let mut heights = Vec::new();
        let mut upload = |_: &str, w: u32, h: u32, rgba: &[u8]| {
            assert_eq!(rgba.len(), (w * h * 4) as usize);
            heights.push(h);
            heights.len() as u32
        };
        let gradient = "lily-gradient:conic-gradient(#ff0000ff, #0000ffff)";
        let band = |w: u32, at: u32, rows: u32| format!("{gradient}|{w}x700|{w}x700|dF0.-1.0,0.-1.0|r{at}+{rows}");
        let first: Vec<String> = [(0, 256), (256, 256), (512, 188)].map(|(at, rows)| band(600, at, rows)).to_vec();
        for k in &first {
            assert!(store.has(k) && store.image(k, None, (600.0, 256.0), &mut upload).is_none() && store.pending(k));
        }
        assert_eq!(store.pending_count(), 3, "one worker a band");
        let started = Instant::now();
        while first.iter().any(|k| store.image(k, None, (600.0, 256.0), &mut upload).is_none()) {
            assert!(started.elapsed() < Duration::from_secs(20), "the bands are made");
            std::thread::sleep(Duration::from_millis(2));
        }
        // Another size waits to stand still; a band of the first one let go is made again at once.
        assert!(store.image(&band(601, 0, 256), None, (601.0, 256.0), &mut upload).is_none());
        assert_eq!(store.rendering.len(), 0);
        assert_eq!(store.forget(&first[1]).len(), 1);
        assert!(store.image(&first[1], None, (600.0, 256.0), &mut upload).is_none());
        assert_eq!(store.rendering.len(), 1);
        // Scrolled past before it was taken: its place is given back once it is made; the textures stay.
        while store.pending(&first[1]) {
            assert!(started.elapsed() < Duration::from_secs(20), "the band's place is given back");
            store.unwanted(&first[1]);
            std::thread::sleep(Duration::from_millis(2));
        }
        store.unwanted(&first[0]);
        assert!(store.image(&first[0], None, (600.0, 256.0), &mut upload).is_some());
        assert!(store.image(&band(600, 700, 256), None, (600.0, 256.0), &mut upload).is_none(), "past its last row: nothing");
        heights.sort_unstable();
        assert_eq!(heights, [188, 256, 256]);
    }

    /// The memory budget's releaser lets go of the textures no frame drew since the last began, the largest first and
    /// no more than asked, never one the frame being made drew; one let go is made again when drawn again, and the
    /// store's counts follow.
    #[test]
    fn the_budget_lets_go_of_undrawn_textures_only() {
        let mut store = super::ImageStore::new(std::collections::HashMap::new());
        let mut next = 0u32;
        let mut upload = |_: &str, _: u32, _: u32, _: &[u8]| {
            next += 1;
            next
        };
        let gradient = |c: &str, w: u32, h: u32| format!("lily-gradient:linear-gradient(90deg, {c}, #0000ffff)|{w}x{h}|{w}x{h}");
        let (small, large, shown) = (gradient("#ff0000ff", 20, 10), gradient("#00ff00ff", 40, 20), gradient("#ffffffff", 30, 10));
        store.begin_frame();
        let s = store.image(&small, None, (20.0, 10.0), &mut upload).expect("made at once").texture;
        let l = store.image(&large, None, (40.0, 20.0), &mut upload).expect("made at once").texture;
        let w = store.image(&shown, None, (30.0, 10.0), &mut upload).expect("made at once").texture;
        assert_eq!((store.textures, store.texture_bytes), (3, (200 + 800 + 300) * 4));
        // The next frame draws one of them only.
        store.begin_frame();
        assert!(store.image(&shown, None, (30.0, 10.0), &mut upload).is_some());
        // Asked for one byte: the largest undrawn one goes, alone.
        assert_eq!(store.release_undrawn(1), (vec![l], 800 * 4));
        assert_eq!(store.release_undrawn(u64::MAX), (vec![s], 200 * 4));
        assert_eq!(store.release_undrawn(u64::MAX), (vec![], 0), "the one drawn in this frame stays");
        assert_eq!((store.textures, store.texture_bytes), (1, 300 * 4));
        // Drawn again, made again.
        let again = store.image(&large, None, (40.0, 20.0), &mut upload).expect("made again").texture;
        assert_ne!(again, l);
        assert_eq!(store.image(&shown, None, (30.0, 10.0), &mut upload).map(|t| t.texture), Some(w));
        assert_eq!(store.texture_bytes, (800 + 300) * 4);
    }

    /// A host that gives two images one texture (an id it reuses): the budget gives it back once, its bytes once.
    #[test]
    fn a_texture_two_images_share_is_given_back_once() {
        let mut store = super::ImageStore::new(std::collections::HashMap::new());
        let mut upload = |_: &str, _: u32, _: u32, _: &[u8]| 7u32;
        let gradient = |c: &str| format!("lily-gradient:linear-gradient(90deg, {c}, #0000ffff)|20x10|20x10");
        store.begin_frame();
        assert!(store.image(&gradient("#ff0000ff"), None, (20.0, 10.0), &mut upload).is_some());
        assert!(store.image(&gradient("#00ff00ff"), None, (20.0, 10.0), &mut upload).is_some());
        assert_eq!((store.textures, store.texture_bytes), (1, 200 * 4), "one texture counted");
        store.begin_frame();
        let (textures, bytes) = store.release_undrawn(u64::MAX);
        assert_eq!(textures, vec![7], "deleted once");
        assert_eq!(bytes, 200 * 4);
        assert_eq!(store.release_undrawn(u64::MAX), (vec![], 0));
        assert_eq!((store.textures, store.texture_bytes), (0, 0));
    }

    /// A size asked for again after a pause longer than `SETTLE_GAP` (a window dragged back to a size it had passed
    /// through) settles again from that moment: it is not made at once on the strength of the first time it was asked.
    #[test]
    fn a_size_asked_again_after_a_pause_settles_again() {
        use std::time::{Duration, Instant};
        let mut store = super::ImageStore::new(std::collections::HashMap::new());
        let mut upload = |_: &str, _: u32, _: u32, _: &[u8]| 1u32;
        // 200 by 100: past SETTLE_PIXELS, below WORKER_PIXELS, so made here once settled.
        let gradient = "lily-gradient:linear-gradient(90deg, #ff0000ff, #0000ffff)";
        let key = |w: u32| format!("{gradient}|{w}x100|{w}x100");
        assert!(store.image(&key(200), None, (200.0, 100.0), &mut upload).is_some(), "the only size is made at once");
        let next = key(201);
        assert!(store.image(&next, None, (201.0, 100.0), &mut upload).is_none(), "another size waits");
        std::thread::sleep(super::SETTLE_GAP + Duration::from_millis(100));
        assert!(store.image(&next, None, (201.0, 100.0), &mut upload).is_none(), "after a pause it waits again");
        assert!(store.pending(&next));
        let started = Instant::now();
        while store.image(&next, None, (201.0, 100.0), &mut upload).is_none() {
            assert!(started.elapsed() < Duration::from_secs(5), "asked frame after frame, it is made");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(started.elapsed() >= super::SETTLE, "not before it has been asked for SETTLE");
    }

    #[test]
    fn the_image_trace_shows_a_spooled_file_from_its_spool_and_a_data_url_by_its_start() {
        use super::traced;
        assert_eq!(
            traced("/private/var/folders/x/T/unbound-electron-schemes-ab12/https/imgs.example/tile/1.jpg"),
            "<spool>/https/imgs.example/tile/1.jpg"
        );
        assert_eq!(traced("C:\\Temp\\unbound-electron-schemes-9\\https\\a.test\\p.png"), "<spool>/https/a.test/p.png");
        let data = format!("data:image/png;base64,{}", "A".repeat(500));
        let shown = traced(&data);
        assert!(shown.starts_with("data:image/png;base64,AAAA"), "{shown}");
        assert!(shown.ends_with("(522 characters)"), "{shown}");
        assert!(shown.chars().count() < 70, "{shown}");
        assert_eq!(traced("https://a.test/p.png"), "https://a.test/p.png");
    }

    #[test]
    fn the_image_trace_writes_each_line_once() {
        let key = format!("test {}", std::process::id());
        assert!(super::trace_once(&key, format_args!("first")));
        assert!(!super::trace_once(&key, format_args!("again")));
        assert!(super::trace_once(&format!("{key} other"), format_args!("another")));
    }
}
