//! A page compiled in the process (`open_site`: FrogLight --site, lily-pages) shows its raster images as its bundle
//! shows them: the image store read only the bundle's images (none in the process), gradients and SVGs, so that
//! corpus/agency's masthead (a JPEG its style sheet names from css/, `../assets/img/header-bg.jpg`) was missing and its
//! white text fell on white. Its images are now read from the site's folder only and decoded by the system's codecs.
//! Needs Windows' fonts and codecs (skipped elsewhere).

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

#[path = "support/arial.rs"]
mod arial;

/// A host whose images come from a store, each upload's key kept (texture n is keys[n - 1]).
struct Recorder {
    images: ImageStore,
    keys: Vec<String>,
}

impl Textures for Recorder {
    fn texture(&mut self, key: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        self.keys.push(key.to_owned());
        self.keys.len() as u32
    }
}

impl Host for Recorder {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: 100_000, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
    }
    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        let keys = &mut self.keys;
        self.images.image(key, rounded, shown, &mut |k, _, _, _| {
            keys.push(k.to_owned());
            keys.len() as u32
        })
    }
    fn image_size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.size(key)
    }
    fn image_pending(&self, key: &str) -> bool {
        self.images.pending(key)
    }
    fn has_image(&self, key: &str) -> bool {
        self.images.has(key)
    }
    fn is_svg(&self, address: &str) -> bool {
        self.images.is_svg(address)
    }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

/// The raster images a frame draws: each one's file name (lower case) and where, to the pixel.
fn images_drawn(view: &mut View, host: &mut Recorder, w: f32, h: f32) -> Vec<(String, [i32; 4])> {
    // Frames until its raster images are decoded (by workers: a frame draws what is ready and asks for another).
    let mut list = DrawList::new();
    let started = std::time::Instant::now();
    for n in 0.. {
        list.clear();
        view.frame(host, &mut list, Rect::new(0.0, 0.0, w, h), 1.0).expect("a frame");
        if n >= 3 && host.images.pending_count() == 0 || started.elapsed().as_secs() >= 20 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let mut drawn: Vec<(String, [i32; 4])> = list
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Image && i.texture >= 1 && (i.texture as usize) <= host.keys.len())
        .filter_map(|i| {
            let key = &host.keys[i.texture as usize - 1];
            let address = key.split('|').next().unwrap_or(key);
            let name = address.rsplit(['\\', '/']).next()?.to_lowercase();
            (!name.ends_with(".svg")).then(|| (name, [i.rect.x, i.rect.y, i.rect.w, i.rect.h].map(|v| v.round() as i32)))
        })
        .collect();
    drawn.sort();
    drawn.dedup();
    drawn
}

/// A 2 by 2 PNG of one colour, written by hand (stored zlib block).
fn png(rgba: [u8; 4]) -> Vec<u8> {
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
    let row: Vec<u8> = std::iter::once(0).chain(rgba.iter().copied().cycle().take(8)).collect();
    let raw: Vec<u8> = row.iter().chain(row.iter()).copied().collect();
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    let n = raw.len() as u16;
    let mut z = vec![0x78, 0x01, 1];
    z.extend_from_slice(&n.to_le_bytes());
    z.extend_from_slice(&(!n).to_le_bytes());
    z.extend_from_slice(&raw);
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&2u32.to_be_bytes());
    ihdr.extend_from_slice(&2u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn windows() -> bool {
    arial::there()
}

#[test]
fn a_sites_raster_images_are_drawn_from_its_folder_only() {
    if !windows() {
        return;
    }
    let base = std::env::temp_dir().join(format!("lilyframe-site-images-{}", std::process::id()));
    let site = base.join("site");
    std::fs::create_dir_all(site.join("css")).unwrap();
    std::fs::create_dir_all(site.join("img")).unwrap();
    std::fs::write(site.join("img").join("bg.png"), png([200, 30, 30, 255])).unwrap();
    std::fs::write(site.join("img").join("a.png"), png([30, 30, 200, 255])).unwrap();
    // Beside the site, not in it: never read, whatever the page names.
    std::fs::write(base.join("outside.png"), png([0, 0, 0, 255])).unwrap();
    std::fs::write(site.join("css").join("s.css"), ".hero { width: 200px; height: 100px; background-image: url(\"../img/bg.png\"); background-size: cover }").unwrap();
    let outside = base.join("outside.png").to_string_lossy().replace('\\', "/");
    std::fs::write(
        site.join("index.html"),
        format!(
            "<!doctype html><html><head><link rel=stylesheet href=css/s.css></head><body style='margin:0'><div class=hero></div><img src=img/a.png width=40 height=40><img src=\"{outside}\" width=40 height=40><div style='width:50px;height:50px;background:url(../outside.png)'></div></body></html>"
        ),
    )
    .unwrap();
    let opened = lilyframe_host::open_site(&site.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
    assert_eq!(opened.site.as_deref(), Some(&*site.to_string_lossy()), "a page compiled in the process names its site");
    let mut images = ImageStore::new(opened.images);
    images.set_site(opened.site.clone());
    let mut host = Recorder { images, keys: Vec::new() };
    let mut view = opened.view;
    let drawn = images_drawn(&mut view, &mut host, 800.0, 600.0);
    let names: Vec<&str> = drawn.iter().map(|d| d.0.as_str()).collect();
    assert!(names.contains(&"bg.png"), "the style sheet's background, its url() from css/: {drawn:?}");
    assert!(names.contains(&"a.png"), "the page's <img>: {drawn:?}");
    assert!(!names.contains(&"outside.png"), "nothing from outside the site: {drawn:?}");
    let hero = drawn.iter().find(|d| d.0 == "bg.png").unwrap();
    assert_eq!(hero.1, [0, 0, 200, 200], "cover: a square image as wide as its box, clipped to it");
    // The store itself reads nothing outside the site, even asked by its file's path; without a site, nothing at all.
    let outside_path = base.join("outside.png").to_string_lossy().into_owned();
    assert!(!host.images.has(&outside_path) && host.images.size(&outside_path).is_none());
    let inside = site.join("img").join("a.png").to_string_lossy().into_owned();
    assert_eq!(host.images.size(&inside), Some((2, 2)));
    let mut bundle_like = ImageStore::new(Default::default());
    assert!(!bundle_like.has(&inside), "a bundle's store reads no file");
    bundle_like.set_site(Some(site.to_string_lossy().into_owned()));
    assert!(bundle_like.has(&inside));
    // A sibling folder whose name starts as the site's is outside it; so is a link inside the site that leads out of it
    // (trust's within_root, as the system resolves the path), when this machine lets a test make one.
    let sibling = base.join("sitex");
    std::fs::create_dir_all(&sibling).unwrap();
    std::fs::write(sibling.join("s.png"), png([9, 9, 9, 255])).unwrap();
    assert!(!host.images.has(&sibling.join("s.png").to_string_lossy()), "a sibling whose name starts as the site's");
    let link = site.join("img").join("link.png");
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(base.join("outside.png"), &link).is_ok();
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(base.join("outside.png"), &link).is_ok();
    if made {
        assert!(!host.images.has(&link.to_string_lossy()), "a link of the site to a file outside it");
    }
    std::fs::remove_dir_all(&base).ok();
}

/// The corpus: a site in --site and its bundle (written by the C# host) draw the same raster images at the same places.
/// LFH_CORPUS_SITES (conformance-data/sites) and LFH_CORPUS_BUNDLES (the fast bench's cache: corpus-<page>.lfb); skipped
/// without them.
#[test]
fn a_corpus_site_draws_the_images_of_its_bundle() {
    let (Ok(sites), Ok(bundles)) = (std::env::var("LFH_CORPUS_SITES"), std::env::var("LFH_CORPUS_BUNDLES")) else {
        eprintln!("LFH_CORPUS_SITES and LFH_CORPUS_BUNDLES not set: skipped");
        return;
    };
    let pages = std::env::var("LFH_CORPUS_PAGES").unwrap_or_else(|_| "agency".into());
    let mut differ = Vec::new();
    for page in pages.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let site = std::path::Path::new(&sites).join(page);
        let bundle = std::path::Path::new(&bundles).join(format!("corpus-{page}.lfb"));
        if !site.join("index.html").exists() || !bundle.exists() {
            eprintln!("{page}: no site or no bundle, skipped");
            continue;
        }
        let live = lilyframe_host::open_site(&site.to_string_lossy(), "index.html", 1000.0, 1000.0, None).unwrap();
        let mut store = ImageStore::new(live.images);
        store.set_site(live.site.clone());
        let mut host = Recorder { images: store, keys: Vec::new() };
        let mut view = live.view;
        let from_site = images_drawn(&mut view, &mut host, 1000.0, 1000.0);
        let packed = lilyframe_host::open(&bundle, None).unwrap();
        let mut host = Recorder { images: ImageStore::new(packed.images), keys: Vec::new() };
        let mut view = packed.view;
        let from_bundle = images_drawn(&mut view, &mut host, 1000.0, 1000.0);
        eprintln!("{page}: {} images from the site, {} from its bundle", from_site.len(), from_bundle.len());
        if from_site != from_bundle {
            differ.push(format!("{page}:\n  site   {from_site:?}\n  bundle {from_bundle:?}"));
        }
    }
    assert!(differ.is_empty(), "--site and the bundle draw other images:\n{}", differ.join("\n"));
}

/// A PNG of one colour declaring `side` by `side` pixels, its rows deflated as stored blocks of zeros would be too long
/// to write: fixed-Huffman runs instead (0.4 MB for 4,096 by 4,096, 64 MB of pixels; black, transparent).
fn large_png(side: u32) -> Vec<u8> {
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
    // The raw data: side rows of a filter byte and side * 4 zeros. Deflated with fixed codes: a literal 0 (8 bits,
    // 00110000), then matches of length 258 at distance 1 (code 285: 11000101, distance 0: 00000), the rest as literals.
    let raw = (side as u64) * (side as u64 * 4 + 1);
    let mut bits: Vec<bool> = Vec::new();
    let push = |bits: &mut Vec<bool>, value: u32, count: u32| {
        for i in (0..count).rev() {
            bits.push(value >> i & 1 != 0);
        }
    };
    // Block header: final, fixed Huffman (bits in stream order: 1, then 01 least significant first).
    bits.extend([true, true, false]);
    push(&mut bits, 0b0011_0000, 8);
    let mut left = raw - 1;
    while left >= 258 {
        push(&mut bits, 0b1100_0101, 8);
        push(&mut bits, 0, 5);
        left -= 258;
    }
    for _ in 0..left {
        push(&mut bits, 0b0011_0000, 8);
    }
    push(&mut bits, 0, 7);
    let mut z = vec![0x78, 0x01];
    for byte in bits.chunks(8) {
        z.push(byte.iter().enumerate().fold(0u8, |b, (i, &on)| b | (u8::from(on) << i)));
    }
    // Adler-32 of zeros: a = 1, b = the count.
    let adler = (((raw % 65521) as u32) << 16) | 1;
    z.extend_from_slice(&adler.to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&side.to_be_bytes());
    ihdr.extend_from_slice(&side.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// A host whose images come from a store: each upload's size kept.
struct Sizes {
    images: ImageStore,
    uploads: Vec<(String, u32, u32)>,
}

impl Textures for Sizes {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        900_000
    }
}

impl Host for Sizes {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: 100_000, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
    }
    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        let uploads = &mut self.uploads;
        self.images.image(key, rounded, shown, &mut |k, w, h, rgba| {
            assert_eq!(rgba.len(), w as usize * h as usize * 4);
            uploads.push((k.to_owned(), w, h));
            uploads.len() as u32
        })
    }
    fn image_size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.size(key)
    }
    fn image_pending(&self, key: &str) -> bool {
        self.images.pending(key)
    }
    fn has_image(&self, key: &str) -> bool {
        self.images.has(key)
    }
    fn is_svg(&self, address: &str) -> bool {
        self.images.is_svg(address)
    }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

fn site_of(name: &str, files: &[(&str, Vec<u8>)], body: &str) -> (std::path::PathBuf, View, Sizes) {
    let base = std::env::temp_dir().join(format!("lilyframe-site-images-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        std::fs::write(base.join(file), bytes).unwrap();
    }
    std::fs::write(base.join("index.html"), format!("<!doctype html><html><body style='margin:0'>{body}</body></html>")).unwrap();
    let opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
    let mut images = ImageStore::new(opened.images);
    images.set_site(opened.site.clone());
    (base, opened.view, Sizes { images, uploads: Vec::new() })
}

/// Frames until the store waits for no image: the longest frame, and how many frames.
fn frames(view: &mut View, host: &mut Sizes) -> (std::time::Duration, usize) {
    let mut list = DrawList::new();
    let (mut longest, started) = (std::time::Duration::ZERO, std::time::Instant::now());
    for n in 0.. {
        list.clear();
        let frame = std::time::Instant::now();
        view.frame(host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
        longest = longest.max(frame.elapsed());
        if n >= 3 && host.images.pending_count() == 0 || started.elapsed().as_secs() >= 60 {
            return (longest, n + 1);
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    unreachable!()
}

/// E1 of site-images' audit: twelve images of 0.4 MB each declaring 4,096 by 4,096 (16 M pixels, 64 MB of
/// RGBA each), drawn at 10 px. The page froze 17.6 s on its first frame and uploaded each at its own size (12 GB with
/// the audit's 16,384 px ones, which their header now refuses). Now no frame waits for a decode (workers decode, two
/// at a time), each is decoded once, and each texture is the 10 px it is drawn at.
#[test]
fn large_images_drawn_small_are_decoded_off_the_frame_and_uploaded_small() {
    if !windows() {
        return;
    }
    // (A debug build decodes and shrinks ten times slower, beside this file's other tests and their two workers: a
    // smaller image there, still past what is uploaded at its own size.)
    let side: u32 = if cfg!(debug_assertions) { 2304 } else { 4096 };
    let big = large_png(side);
    assert!(big.len() < 500_000, "{} bytes", big.len());
    let files: Vec<(String, Vec<u8>)> = (0..12).map(|k| (format!("b{k}.png"), big.clone())).collect();
    let files: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    let body: String = (0..12).map(|k| format!("<img src=b{k}.png width=10 height=10>")).collect();
    let (base, mut view, mut host) = site_of("large", &files, &body);
    // Its first frame draws none of them (workers have them) and asks for another: the view is not at rest, and a
    // capture waits (the short check's mutant: a view that asked for no frame showed them only at the next input).
    let mut list = DrawList::new();
    view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    assert!(host.uploads.is_empty() && host.images.pending_count() > 0, "decoded by workers, not by the frame");
    assert!(view.animating() && view.settling() && view.media_loading(), "the view asks for another frame");
    let started = std::time::Instant::now();
    let (longest, count) = frames(&mut view, &mut host);
    eprintln!("12 images of {side} px drawn at 10 px: {count} frames in {:?}, the longest {longest:?}", started.elapsed());
    assert_eq!(host.uploads.len(), 12, "{:?}", host.uploads);
    // (Drawn at 10 px: uploaded at the first step of widths, 64 px, not at its own 16 M pixels.)
    assert!(host.uploads.iter().all(|u| (u.1, u.2) == (64, 64)), "each at the step over the size it is drawn: {:?}", host.uploads);
    assert_eq!(host.images.raster_texture_pixels, 12 * 64 * 64);
    assert_eq!(host.images.raster_decoded_pixels, 12 * u64::from(side) * u64::from(side), "each decoded once");
    assert!(count > 3, "decoded over frames, not in one");
    assert!(!view.media_loading(), "at rest once they are all drawn");
    // (No bound on a frame's time here: on a machine other sessions load it fails without a fault. What a frame must
    // not do is counted instead: `the_file_system_is_asked_once_an_address`, and no decode but by a worker, above.)
    let _ = longest;
    // A header past the bound (the audit's 16,384 px): no size, never decoded, nothing uploaded.
    let (other, mut view, mut host) = site_of("bomb", &[("bomb.png", large_png(16_384))], "<img src=bomb.png width=10 height=10>");
    let (_, _) = frames(&mut view, &mut host);
    assert!(host.uploads.is_empty() && host.images.raster_decoded_pixels == 0);
    assert_eq!(host.images.size(&other.join("bomb.png").to_string_lossy()), None);
    std::fs::remove_dir_all(&base).ok();
    std::fs::remove_dir_all(&other).ok();
}

/// What a page shows at once has an end, `PAGE_TEXTURE_PIXELS`: past it an image is not shown, and not decoded again at each frame; once
/// another is gone, it is.
#[test]
fn a_page_shows_at_once_no_more_than_its_room_and_the_rest_once_there_is() {
    if !windows() {
        return;
    }
    let files = [("a.png", png([200, 30, 30, 255])), ("b.png", png([30, 200, 30, 255])), ("c.png", png([30, 30, 200, 255]))];
    let body = "<img src=a.png width=40 height=40><img src=b.png width=40 height=40><img src=c.png width=40 height=40>";
    // Room for one image of 2 by 2 and no more.
    let (base, mut view, mut host) = site_of("budget", &files, body);
    let most = host.images.most_raster_pixels;
    host.images.raster_texture_pixels = most - 5;
    frames(&mut view, &mut host);
    assert_eq!(host.uploads.len(), 1, "one image within what is left: {:?}", host.uploads);
    let after = host.images.raster_decoded_pixels;
    frames(&mut view, &mut host);
    assert_eq!((host.uploads.len(), host.images.raster_decoded_pixels), (1, after), "those refused are not decoded again");
    // Another page's worth of textures goes.
    host.images.raster_texture_pixels = 4;
    frames(&mut view, &mut host);
    assert_eq!(host.uploads.len(), 3, "there is room: {:?}", host.uploads);
    std::fs::remove_dir_all(&base).ok();
    // However much it decoded before.
    let (base, mut view, mut host) = site_of("budget-decoded", &files, body);
    host.images.raster_decoded_pixels = 1 << 50;
    frames(&mut view, &mut host);
    assert_eq!(host.uploads.len(), 3, "{:?}", host.uploads);
    std::fs::remove_dir_all(&base).ok();
}

/// M1 and M2: a file that is none of the six formats is not shown whatever its name (a TIFF named t.png); a data: URL
/// is decoded for a site's page, never for a bundle's store (a forged bundle reached the system's codecs through one).
#[test]
fn another_format_under_a_png_name_and_a_bundles_data_url_are_not_decoded() {
    if !windows() {
        return;
    }
    let mut tiff = b"II*\0\x08\0\0\0\x01\0\0\x01\x03\0\x01\0\0\0\x01\0\0\0\0\0\0\0".to_vec();
    tiff.resize(64, 0);
    let data = {
        const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let bytes = png([10, 200, 10, 255]);
        let mut out = String::from("data:image/png;base64,");
        for c in bytes.chunks(3) {
            let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
            out.push(TABLE[(n >> 18) as usize & 63] as char);
            out.push(TABLE[(n >> 12) as usize & 63] as char);
            out.push(if c.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
            out.push(if c.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
        }
        out
    };
    let body = format!("<img src=t.png width=40 height=40><img src=a.png width=40 height=40><img src=\"{data}\" width=40 height=40>");
    let (base, mut view, mut host) = site_of("formats", &[("t.png", tiff), ("a.png", png([200, 30, 30, 255]))], &body);
    frames(&mut view, &mut host);
    let names: Vec<&str> = host.uploads.iter().map(|u| u.0.as_str()).collect();
    assert_eq!(host.uploads.len(), 2, "the PNG and the data: URL, not the TIFF: {names:?}");
    assert!(names.iter().any(|n| n.ends_with("a.png")) && names.iter().any(|n| n.starts_with("data:")) && !names.iter().any(|n| n.ends_with("t.png")));
    let tiff_path = base.join("t.png").to_string_lossy().into_owned();
    assert!(!host.images.has(&tiff_path) && host.images.size(&tiff_path).is_none());
    // A bundle's store (no site): the same data: URL is no image, and nothing is decoded for it.
    let mut bundle = ImageStore::new(Default::default());
    assert!(!bundle.has(&data) && bundle.size(&data).is_none());
    let mut uploads = 0;
    for _ in 0..50 {
        assert!(bundle.image(&data, None, (40.0, 40.0), &mut |_, _, _, _| { uploads += 1; 1 }).is_none());
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!((uploads, bundle.raster_decoded_pixels, bundle.pending_count()), (0, 0, 0));
    assert!(host.images.has(&data), "a site's page shows it");
    std::fs::remove_dir_all(&base).ok();
}

/// É1 of the check of 61935a0: the thread that paints asked the file system where an image is at every draw (two
/// canonicalize: 0.3 ms; one file named 10,000 times took 5.3 s a frame, for ever). An address is looked for once:
/// 10,000 draws of an image, uploaded or not, and of one that is not the site's, ask the file system twice in all.
#[test]
fn the_file_system_is_asked_once_an_address() {
    if !windows() {
        return;
    }
    let (base, mut view, mut host) = site_of("asked-once", &[("a.png", png([200, 30, 30, 255]))], "<img src=a.png width=40 height=40>");
    frames(&mut view, &mut host);
    assert_eq!(host.uploads.len(), 1);
    // (By the address the page asks by: another way to write it is another picture.)
    let inside = host.uploads[0].0.split('|').next().unwrap().to_owned();
    let outside = inside.replace("a.png", if inside.contains('\\') { "..\\elsewhere.png" } else { "../elsewhere.png" });
    let before = host.images.address_checks.get();
    let mut uploads = 0;
    for _ in 0..10_000 {
        assert!(host.images.image(&inside, None, (40.0, 40.0), &mut |_, _, _, _| { uploads += 1; 1 }).is_some());
        assert!(host.images.image(&outside, None, (40.0, 40.0), &mut |_, _, _, _| { uploads += 1; 1 }).is_none());
        assert!(host.images.has(&inside) && !host.images.has(&outside));
        assert_eq!(host.images.size(&inside), Some((2, 2)));
    }
    assert_eq!(uploads, 0, "uploaded once, before");
    assert!(host.images.address_checks.get() - before <= 1, "{} checks for 40,000 questions", host.images.address_checks.get() - before);
    // The whole page too: a hundred frames more ask nothing.
    let at = host.images.address_checks.get();
    let mut list = DrawList::new();
    for _ in 0..100 {
        list.clear();
        view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    }
    assert_eq!(host.images.address_checks.get(), at);
    std::fs::remove_dir_all(&base).ok();
}

/// A GIF: `screen` its logical screen's side, `frame` its only image's (both square), one colour, its pixels' data
/// whatever (`data`: the LZW blocks).
fn gif(screen: u16, frame: u16, data: &[u8]) -> Vec<u8> {
    let mut g = b"GIF89a".to_vec();
    g.extend_from_slice(&screen.to_le_bytes());
    g.extend_from_slice(&screen.to_le_bytes());
    g.extend_from_slice(&[0x80, 0, 0, 0xFF, 0xFF, 0xFF, 0, 0, 0]);
    g.extend_from_slice(&[0x2C, 0, 0, 0, 0]);
    g.extend_from_slice(&frame.to_le_bytes());
    g.extend_from_slice(&frame.to_le_bytes());
    g.push(0);
    g.extend_from_slice(data);
    g.push(0x3B);
    g
}

/// N1: a codec's frame larger than the header said is not decoded (a GIF of 46 KB, its screen 1 by 1 and its frame
/// 8,192 by 8,192, was counted one pixel, decoded to 257 MB and uploaded whole for a 10 px drawing): nothing is
/// uploaded for it, and the page's other images are shown. One whose frame is its screen's size, or smaller, is shown.
#[test]
fn a_frame_larger_than_its_header_is_not_decoded() {
    if !windows() {
        return;
    }
    // One pixel of index 0 (clear, 0, end); two by two of it (clear, 0, 0, 0, 0, end: the codes stay 3 bits).
    let one = [2u8, 2, 0x44, 0x01, 0];
    let four = [2u8, 3, 0x04, 0x00, 0x05, 0];
    let files = [("big.gif", gif(1, 2, &four)), ("same.gif", gif(2, 2, &four)), ("small.gif", gif(2, 1, &one)), ("a.png", png([200, 30, 30, 255]))];
    let body = "<img src=big.gif width=10 height=10><img src=same.gif width=10 height=10><img src=small.gif width=10 height=10><img src=a.png width=10 height=10>";
    let (base, mut view, mut host) = site_of("frame", &files, body);
    frames(&mut view, &mut host);
    let names: Vec<&str> = host.uploads.iter().map(|u| u.0.rsplit(['\\', '/']).next().unwrap()).collect();
    // (macOS's decoder cuts it to the screen, as browsers do; where the codec gives the whole frame, it is not shown.)
    let big: Vec<(u32, u32)> = host.uploads.iter().filter(|u| u.0.contains("big.gif")).map(|u| (u.1, u.2)).collect();
    assert!(big.iter().all(|&size| size == (1, 1)) && (big.is_empty() || cfg!(target_os = "macos")), "a frame of 2 by 2 on a screen of 1 by 1: {big:?}");
    assert!(names.iter().any(|n| n.starts_with("a.png")), "the page's other images are shown: {names:?}");
    assert!(names.iter().any(|n| n.starts_with("same.gif")), "a frame the size of its screen is shown: {names:?}");
    assert!(host.uploads.iter().all(|u| u.1 <= 2 && u.2 <= 2), "{:?}", host.uploads);
    assert!(host.images.raster_texture_pixels <= 4 + 4 + 4, "{}", host.images.raster_texture_pixels);
    std::fs::remove_dir_all(&base).ok();
}

/// A large image drawn at two sizes at once: each has the pixels made for it, whichever looks first once a worker is done
/// (the other took them, and stayed blurred for good). Pixels made for a size drawn no more stand for the one that is.
#[test]
fn each_size_of_a_large_image_has_its_own_pixels() {
    if !windows() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-site-images-two-sizes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("big.png"), large_png(2304)).unwrap();
    let address = dir.join("big.png").to_string_lossy().into_owned();
    let opened = || {
        let mut store = ImageStore::new(Default::default());
        store.set_site(Some(dir.to_string_lossy().into_owned()));
        store
    };
    let mut uploads: Vec<(String, u32)> = Vec::new();
    let mut draw = |store: &mut ImageStore, width: f32, uploads: &mut Vec<(String, u32)>| {
        store
            .image(&address, None, (width, width), &mut |key, w, _, _| {
                uploads.push((key.rsplit('@').next().unwrap().to_owned(), w));
                uploads.len() as u32
            })
            .is_some()
    };
    let wait = || std::thread::sleep(std::time::Duration::from_millis(2));
    // The small one asks first, and looks last at every frame after.
    let mut store = opened();
    store.begin_frame();
    while store.decodes_held() == 0 {
        assert!(!draw(&mut store, 100.0, &mut uploads));
        wait();
    }
    for _ in 0..4000 {
        store.begin_frame();
        let large = draw(&mut store, 500.0, &mut uploads);
        if draw(&mut store, 100.0, &mut uploads) && large {
            break;
        }
        wait();
    }
    uploads.sort();
    assert_eq!(uploads, [("128x128".to_owned(), 128), ("512x512".to_owned(), 512)]);
    assert_eq!(store.raster_texture_pixels, 128 * 128 + 512 * 512);
    // One that was drawn small, and is large by the time its pixels are there.
    uploads.clear();
    let mut store = opened();
    store.begin_frame();
    while store.decodes_held() == 0 {
        assert!(!draw(&mut store, 100.0, &mut uploads));
        wait();
    }
    let mut stood = false;
    for _ in 0..4000 {
        store.begin_frame();
        if draw(&mut store, 500.0, &mut uploads) {
            break;
        }
        assert!(store.pending(&address), "neither shown nor coming: {uploads:?}");
        stood |= store.meanwhile(&address).is_some();
        wait();
    }
    assert!(stood, "nothing stood for it: {uploads:?}");
    assert_eq!(uploads, [("128x128".to_owned(), 128), ("512x512".to_owned(), 512)]);
    assert_eq!((store.take_dropped().len(), store.raster_texture_pixels), (1, 512 * 512), "what stood for it is given back");
    std::fs::remove_dir_all(&dir).ok();
}

/// N2: a large image drawn at another size (a window resized) gives back the texture of the size it is drawn at no
/// more, and its pixels to the page's budget (a photo in `width: 100%` kept a texture a window width: at the 99th it
/// was shown no more, 267 MB kept). And it asks for a few sizes, by steps, not for one a pixel.
#[test]
fn a_large_image_resized_gives_back_the_sizes_it_is_drawn_at_no_more() {
    if !windows() {
        return;
    }
    let side: u32 = 2304;
    let dir = std::env::temp_dir().join(format!("lilyframe-site-images-resized-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("big.png"), large_png(side)).unwrap();
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(dir.to_string_lossy().into_owned()));
    let address = dir.join("big.png").to_string_lossy().into_owned();
    let mut uploads: Vec<(u32, u32)> = Vec::new();
    let mut dropped: Vec<u32> = Vec::new();
    let started = std::time::Instant::now();
    // Drawn at 300 widths, 2 px apart, each until it is shown.
    for step in 0..300u32 {
        let width = 200.0 + 2.0 * step as f32;
        loop {
            // (Each draw a frame of the host's, as FrogLight begins one.)
            store.begin_frame();
            let shown = store.image(&address, None, (width, width), &mut |_, w, h, _| {
                uploads.push((w, h));
                uploads.len() as u32
            });
            dropped.extend(store.take_dropped());
            if shown.is_some() {
                break;
            }
            assert!(store.pending(&address), "at {width} px: neither shown nor coming ({} uploads, {} decoded)", uploads.len(), store.raster_decoded_pixels);
            // (The size it had stands for it meanwhile: a background that grew was gone for the time of each decode.)
            assert_eq!(store.meanwhile(&address).is_some(), !uploads.is_empty(), "at {width} px: nothing stands for it");
            assert!(started.elapsed().as_secs() < 240);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    // 200 to 798 px, each made with room to grow: a few sizes, not 300, none much larger than it is drawn.
    assert!((3..=6).contains(&uploads.len()), "{} sizes uploaded: {uploads:?}", uploads.len());
    assert!(uploads.last().unwrap().0 <= 1280, "{uploads:?}");
    assert!(uploads.iter().all(|u| u.0 % 64 == 0 && u.0 == u.1), "{uploads:?}");
    // All but the one drawn now given back, each once; the budget holds that one only.
    assert_eq!(dropped.len(), uploads.len() - 1, "{dropped:?}");
    let mut once = dropped.clone();
    once.sort();
    once.dedup();
    assert_eq!(once.len(), dropped.len());
    assert!(!dropped.contains(&(uploads.len() as u32)), "the texture drawn now is kept");
    let last = uploads.last().unwrap();
    assert_eq!(store.raster_texture_pixels, u64::from(last.0) * u64::from(last.1));
    assert_eq!(store.raster_decoded_pixels, uploads.len() as u64 * u64::from(side) * u64::from(side), "one decode a size");
    // Two sizes of it drawn at every frame (two elements) keep both.
    let mut two = ImageStore::new(Default::default());
    two.set_site(Some(dir.to_string_lossy().into_owned()));
    let (mut made, mut gone) = (0u32, 0usize);
    for _ in 0..4000 {
        two.begin_frame();
        let mut shown = 0;
        for width in [100.0f32, 500.0] {
            shown += usize::from(two.image(&address, None, (width, width), &mut |_, _, _, _| { made += 1; made }).is_some());
            gone += two.take_dropped().len();
        }
        if shown == 2 && two.pending_count() == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    for _ in 0..50 {
        two.begin_frame();
        for width in [100.0f32, 500.0] {
            assert!(two.image(&address, None, (width, width), &mut |_, _, _, _| { made += 1; made }).is_some());
            gone += two.take_dropped().len();
        }
    }
    assert!(made <= 3 && gone <= 1, "{made} uploads, {gone} given back: both sizes kept once settled");
    assert_eq!(two.raster_texture_pixels, 128 * 128 + 512 * 512);
    std::fs::remove_dir_all(&dir).ok();
}

/// N3 and the bounds of what is drawn: a file's size is read from its head, not the file (a 31 MB file with a PNG's
/// header: its size known without its megabytes; an icon's first image past the head, read where it is); a large image
/// drawn at no size, larger than it is, or at less than a pixel is uploaded within NATURAL_TEXTURE_PIXELS, a step or a
/// pixel's worth, never at its own size.
#[test]
fn a_size_is_read_from_the_head_and_a_large_image_is_never_uploaded_whole() {
    if !windows() {
        return;
    }
    use lilyframe_host::images::NATURAL_TEXTURE_PIXELS;
    let dir = std::env::temp_dir().join(format!("lilyframe-site-images-head-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // A PNG's header, then 31 MB the size never reads (its length set, not written).
    let long = dir.join("long.png");
    std::fs::write(&long, &png([1, 2, 3, 255])[..64]).unwrap();
    std::fs::OpenOptions::new().write(true).open(&long).unwrap().set_len(31 << 20).unwrap();
    // An icon whose only image, a PNG of 2 by 2, starts 100 KB into the file.
    let image = png([9, 9, 9, 255]);
    let mut ico = vec![0u8, 0, 1, 0, 1, 0, 2, 2, 0, 0, 1, 0, 32, 0];
    ico.extend_from_slice(&(image.len() as u32).to_le_bytes());
    ico.extend_from_slice(&100_000u32.to_le_bytes());
    ico.resize(100_000, 0);
    ico.extend_from_slice(&image);
    std::fs::write(dir.join("far.ico"), &ico).unwrap();
    std::fs::write(dir.join("big.png"), large_png(2304)).unwrap();
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(dir.to_string_lossy().into_owned()));
    let at = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let started = std::time::Instant::now();
    assert_eq!(store.size(&at("long.png")), Some((2, 2)));
    assert_eq!(store.size(&at("far.ico")), Some((2, 2)), "its first image's header, read where it is");
    assert_eq!(store.size(&at("big.png")), Some((2304, 2304)));
    eprintln!("three sizes read in {:?}", started.elapsed());
    // The large one at no size, larger than it is, at less than a pixel.
    for (shown, most) in [((0.0f32, 0.0f32), NATURAL_TEXTURE_PIXELS), ((5000.0, 5000.0), NATURAL_TEXTURE_PIXELS), ((0.4, 0.4), 64 * 64)] {
        let mut fresh = ImageStore::new(Default::default());
        fresh.set_site(Some(dir.to_string_lossy().into_owned()));
        let mut uploaded = None;
        for _ in 0..60_000 {
            if fresh.image(&at("big.png"), None, shown, &mut |_, w, h, _| { uploaded = Some((w, h)); 1 }).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let (w, h) = uploaded.unwrap_or_else(|| panic!("never uploaded at {shown:?}"));
        assert!(u64::from(w) * u64::from(h) <= most && w < 2304, "drawn at {shown:?}: uploaded {w} by {h}");
        assert_eq!(fresh.raster_texture_pixels, u64::from(w) * u64::from(h));
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// The workers: two decodes at most at once in the process, the others waiting and said to be coming (a capture waits
/// for them); a decode slower than the store waits for is given up, the image shown no more and not asked again.
#[test]
fn two_decodes_at_once_the_others_wait_and_a_slow_one_is_given_up() {
    if !windows() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-site-images-workers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let names: Vec<String> = (0..6).map(|k| format!("w{k}.png")).collect();
    for name in &names {
        std::fs::write(dir.join(name), large_png(2304)).unwrap();
    }
    let at = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(dir.to_string_lossy().into_owned()));
    let mut shown = vec![false; names.len()];
    let (mut most, mut waited) = (0usize, 0usize);
    let started = std::time::Instant::now();
    while shown.iter().any(|s| !s) {
        for (k, name) in names.iter().enumerate() {
            if !shown[k] {
                shown[k] = store.image(&at(name), None, (10.0, 10.0), &mut |_, _, _, _| 1).is_some();
                // Not shown yet: coming, whether a worker has it or it waits for one.
                assert!(shown[k] || store.pending(&at(name)), "{name}: neither shown nor coming");
            }
        }
        let running = ImageStore::decodes_running();
        most = most.max(running);
        waited = waited.max(store.pending_count().saturating_sub(running));
        assert!(running <= lilyframe_host::images::DECODES_AT_ONCE, "{running} decodes at once");
        assert!(started.elapsed().as_secs() < 240);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(most, lilyframe_host::images::DECODES_AT_ONCE, "both places taken at some time");
    assert!(waited >= 1, "some waited for a place");
    // A decode the store waits no time for: given up at the next draw, not waited for, not asked again.
    let mut hasty = ImageStore::new(Default::default());
    hasty.set_site(Some(dir.to_string_lossy().into_owned()));
    hasty.decode_time = std::time::Duration::ZERO;
    let mut uploads = 0;
    // (It may wait for a place first, the file's other tests decoding too: drawn until a worker has had it for a
    // moment, which is longer than this store waits.)
    let started = std::time::Instant::now();
    loop {
        assert!(hasty.image(&at("w0.png"), None, (10.0, 10.0), &mut |_, _, _, _| { uploads += 1; 1 }).is_none(), "shown: its decode was waited for");
        if !hasty.pending(&at("w0.png")) {
            break;
        }
        assert!(started.elapsed().as_secs() < 120, "still coming");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let decoded = hasty.raster_decoded_pixels;
    std::thread::sleep(std::time::Duration::from_millis(300));
    for _ in 0..20 {
        assert!(hasty.image(&at("w0.png"), None, (10.0, 10.0), &mut |_, _, _, _| { uploads += 1; 1 }).is_none());
    }
    assert_eq!((uploads, hasty.raster_decoded_pixels, hasty.pending_count()), (0, decoded, 0), "not asked again");
    // (Its worker ends on its own and gives its place back.)
    for _ in 0..5000 {
        if ImageStore::decodes_running() == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// Draws `address` at `width` until it is shown (each call a frame of the host's), the textures given back collected.
fn shown_at(store: &mut ImageStore, address: &str, width: f32, made: &mut u32, dropped: &mut Vec<u32>) -> u32 {
    let started = std::time::Instant::now();
    loop {
        store.begin_frame();
        let shown = store.image(address, None, (width, width), &mut |_, _, _, _| {
            *made += 1;
            *made
        });
        dropped.extend(store.take_dropped());
        if let Some(t) = shown {
            return t.texture;
        }
        assert!(store.pending(address), "at {width} px: neither shown nor coming");
        assert!(started.elapsed().as_secs() < 120);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// Pictures about to come into view (`ImageStore::ahead`) take the room the others leave: those scrolled past give their
/// place first, then they do, to one that is seen. Past that room one is not decoded, nor refused: it is shown as it comes.
#[test]
fn pictures_ahead_take_the_room_the_others_leave() {
    const SIDE: u64 = 64 * 64;
    let dir = std::env::temp_dir().join(format!("lilyframe-site-images-ahead-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let address: Vec<String> = (0..3000)
        .map(|n| {
            let file = dir.join(format!("{n}.png"));
            // (A file has at most 1,024 links on NTFS.)
            let first = dir.join(format!("{}.png", n / 1000 * 1000));
            if n % 1000 == 0 {
                std::fs::write(&first, large_png(64)).unwrap();
            } else {
                std::fs::hard_link(&first, &file).unwrap();
            }
            file.to_string_lossy().into_owned()
        })
        .collect();
    let opened = |room: u64| {
        let mut store = ImageStore::new(Default::default());
        store.set_site(Some(dir.to_string_lossy().into_owned()));
        store.most_raster_pixels = room * SIDE;
        store
    };
    // Frames that ask for some pictures in view and some ahead, until as many as said are there: which.
    let mut made = 0u32;
    let mut frames = |store: &mut ImageStore, seen: &[usize], ahead: &[usize], want: usize| {
        for n in 0.. {
            store.begin_frame();
            let mut there = Vec::new();
            for (list, is_ahead) in [(seen, false), (ahead, true)] {
                store.ahead = is_ahead;
                for &k in list {
                    let shown = store.image(&address[k], None, (64.0, 64.0), &mut |_, _, _, _| {
                        made += 1;
                        made
                    });
                    if shown.is_some() {
                        there.push(k);
                    }
                }
                store.ahead = false;
            }
            assert!(store.raster_texture_pixels <= store.most_raster_pixels);
            // (Some more, for one too many to come.)
            // (Those in view among them: a picture ahead may still have the place of one that is being decoded.)
            if n > 20 && there.len() >= want && seen.iter().all(|k| there.contains(k)) {
                return there;
            }
            assert!(n < 10_000, "{there:?} there of {want}");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        unreachable!()
    };
    let mut store = opened(4);
    assert_eq!(frames(&mut store, &[0, 1], &[], 2), [0, 1]);
    // Two ahead beside them; then, those in view gone by, two more in their place.
    assert_eq!(frames(&mut store, &[0, 1], &[2, 3], 4), [0, 1, 2, 3]);
    assert_eq!(frames(&mut store, &[2], &[3, 4, 5], 4), [2, 3, 4, 5]);
    // No room left: not decoded, and nothing waits for it.
    let decoded = store.raster_decoded_pixels;
    assert_eq!(frames(&mut store, &[2], &[3, 4, 5, 6], 4), [2, 3, 4, 5]);
    assert_eq!(store.raster_decoded_pixels, decoded);
    // Seen, it takes the place of one that is ahead.
    assert_eq!(frames(&mut store, &[2, 6], &[3, 4, 5], 4), [2, 6, 4, 5]);
    assert_eq!(frames(&mut store, &[6, 7, 8, 9], &[3, 4, 5], 4), [6, 7, 8, 9]);

    // 3,000 pictures scrolled through, three in view and forty ahead: no more held than the page may, and every one there
    // when the page stops, wherever it does.
    let mut store = opened(12);
    let (mut most, mut waiting) = (0, 0);
    for first in (0..2950).step_by(3) {
        store.begin_frame();
        for (from, to, is_ahead) in [(first, first + 3, false), (first + 3, first + 43, true)] {
            store.ahead = is_ahead;
            for a in &address[from..to] {
                store.image(a, None, (64.0, 64.0), &mut |_, _, _, _| 1);
            }
            store.ahead = false;
        }
        most = most.max(store.raster_texture_pixels / SIDE);
        waiting = waiting.max(store.decodes_held());
        std::thread::sleep(std::time::Duration::from_micros(300));
    }
    assert!(most <= 12 && waiting <= 60, "{most} held, and {waiting} decoded that nothing asks for any more");
    assert_eq!(frames(&mut store, &[2947, 2948, 2949], &[], 3), [2947, 2948, 2949]);
    for k in (0..2950).step_by(295) {
        assert_eq!(frames(&mut store, &[k], &[], 1), [k]);
    }

    // One begun ahead of a scroll that turned back is not kept for ever.
    let mut store = opened(12);
    store.begin_frame();
    store.ahead = true;
    while store.decodes_held() == 0 {
        store.image(&address[20], None, (64.0, 64.0), &mut |_, _, _, _| 1);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    store.ahead = false;
    (0..13).for_each(|_| store.begin_frame());
    assert_eq!((frames(&mut store, &[0], &[], 1), store.decodes_held()), (vec![0], 0));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Past what a page's textures may hold, the pictures scrolled out of sight give their place, the oldest first, and are
/// shown again when they come back; with all of them on screen, the one too many is not shown.
#[test]
fn pictures_out_of_sight_give_their_place_to_those_shown() {
    let dir = std::env::temp_dir().join(format!("lilyframe-site-images-many-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(dir.to_string_lossy().into_owned()));
    store.most_raster_pixels = 4 * 64 * 64;
    let address: Vec<String> = (0..10)
        .map(|n| {
            let file = dir.join(format!("{n}.png"));
            std::fs::write(&file, large_png(64)).unwrap();
            file.to_string_lossy().into_owned()
        })
        .collect();
    let (mut made, mut dropped) = (0u32, Vec::new());
    // Scrolled through one by one, then back to the first.
    for a in address.iter().chain(&address[..1]) {
        shown_at(&mut store, a, 64.0, &mut made, &mut dropped);
        assert!(store.raster_texture_pixels <= store.most_raster_pixels);
    }
    assert_eq!((made, dropped), (11, (1..=7).collect()), "the oldest first, each once");
    // Five in one frame, where four fit: four are shown at every frame, none of them let go.
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(dir.to_string_lossy().into_owned()));
    store.most_raster_pixels = 4 * 64 * 64;
    let started = std::time::Instant::now();
    let (mut made, mut shown) = (0u32, 0);
    while shown < 4 || store.pending_count() > 0 {
        assert!(started.elapsed().as_secs() < 120);
        store.begin_frame();
        shown = address[..5].iter().filter(|a| store.image(a, None, (64.0, 64.0), &mut |_, _, _, _| { made += 1; made }).is_some()).count();
        assert_eq!(store.take_dropped(), Vec::<u32>::new());
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!((shown, made), (4, 4));
    std::fs::remove_dir_all(&dir).ok();
}

/// Short of memory, the pictures no longer drawn give their textures back, the one drawn longest ago first; one drawn
/// again is decoded again, the one on screen stays, and one whose file is gone too.
#[test]
fn a_warning_takes_the_pictures_not_on_screen_and_they_come_back() {
    let dir = std::env::temp_dir().join(format!("lilyframe-site-images-warned-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let names = ["a.png", "b.png", "gone.png", "shown.png"];
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(dir.to_string_lossy().into_owned()));
    let address = names.map(|n| {
        std::fs::write(dir.join(n), large_png(64)).unwrap();
        dir.join(n).to_string_lossy().into_owned()
    });
    let (mut made, mut dropped) = (0u32, Vec::new());
    let texture = address.clone().map(|a| shown_at(&mut store, &a, 64.0, &mut made, &mut dropped));
    std::fs::remove_file(dir.join("gone.png")).unwrap();
    let one = 64 * 64 * 4;
    assert_eq!(store.release_undrawn(u64::MAX), (vec![], 0), "kept while there is memory");
    assert_eq!(store.release_undrawn_rasters(1), (vec![texture[0]], one));
    assert_eq!(store.release_undrawn_rasters(u64::MAX), (vec![texture[1]], one));
    assert_eq!((store.raster_texture_pixels, store.texture_bytes as u64), (2 * 64 * 64, 2 * one));
    let again = shown_at(&mut store, &address[0], 64.0, &mut made, &mut dropped);
    assert_eq!((again, store.raster_texture_pixels, dropped.len()), (5, 3 * 64 * 64, 0));
    std::fs::remove_dir_all(&dir).ok();
}

/// Two elements share a file, but each must get its own displayed size, even if the order changes
/// while the first decode is in flight.
#[cfg(any(windows, target_os = "macos", target_os = "android"))]
#[test]
fn two_displayed_sizes_share_neither_the_workers_pixels_nor_the_cache_key() {
    let dir = std::env::temp_dir().join(format!("lfh-sizes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("picture.png"), large_png(64)).unwrap();
    let address = dir.join("picture.png").to_string_lossy().into_owned();
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(dir.to_string_lossy().into_owned()));
    store.displayed = true;
    let mut uploads = 0;
    for frame in 0..5000 {
        store.begin_frame();
        let mut shown = 0;
        for side in if frame % 2 == 0 { [12, 38] } else { [38, 12] } {
            let result = store.image(&address, None, (side as f32, side as f32), &mut |_, w, h, _| {
                assert_eq!((w, h), (side, side));
                uploads += 1;
                side
            });
            if let Some(t) = result {
                assert_eq!((t.texture, t.width, t.height), (side, 64, 64));
                shown += 1;
            }
        }
        if shown == 2 {
            assert_eq!(uploads, 2);
            assert_eq!(store.raster_decoded_pixels, 2 * 64 * 64);
            std::fs::remove_dir_all(&dir).ok();
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("both sizes should be available together");
}

/// A refused upload is retried once. A persistent refusal waits for the host to free space,
/// without spending the decode budget every frame or permanently caching a zero texture.
#[cfg(any(windows, target_os = "macos", target_os = "android"))]
#[test]
fn a_refused_raster_upload_can_recover() {
    let dir = std::env::temp_dir().join(format!("lfh-upload-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["a.png", "b.png"] {
        std::fs::write(dir.join(name), png([7, 8, 9, 255])).unwrap();
    }
    let a = dir.join("a.png").to_string_lossy().into_owned();
    let b = dir.join("b.png").to_string_lossy().into_owned();
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(dir.to_string_lossy().into_owned()));
    let mut attempts = 0;
    let mut draw = |store: &mut ImageStore, name: &str, fail: u32| {
        for _ in 0..5000 {
            store.begin_frame();
            let picture = store.image(name, None, (2.0, 2.0), &mut |_, _, _, _| {
                attempts += 1;
                if attempts <= fail { 0 } else { attempts }
            });
            if !store.pending(name) {
                return picture.map(|t| t.texture);
            }
            assert!(picture.is_none());
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("no result for {name}");
    };
    assert_eq!(draw(&mut store, &a, 1), Some(2));
    assert_eq!(draw(&mut store, &a, 1), Some(2));
    assert_eq!(draw(&mut store, &b, 4), None);
    let decoded = store.raster_decoded_pixels;
    for _ in 0..10 {
        assert_eq!(draw(&mut store, &b, 4), None);
    }
    assert_eq!(store.raster_decoded_pixels, decoded);
    assert_eq!(store.release_undrawn_rasters(1), (vec![2], 16));
    assert_eq!(draw(&mut store, &b, 4), Some(5));
    std::fs::remove_dir_all(&dir).ok();
}

/// N5 of the check of 2a70c60: a texture drawn in the frame being made is never given back in it. The probe's
/// sequence: an image shown at 300 px; a decode at 500 px started, then ended; in one frame, 300 px drawn (its texture
/// found), then 700 px asked for the first time (the ended decode's pixels, drawn no more at 500 px, kept in that call to
/// stand for it, its `asked` now).
/// The 300 px texture, drawn earlier in that frame, was given back and FrogLight deleted it before drawing the list.
#[cfg(any(windows, target_os = "macos", target_os = "android"))]
#[test]
fn a_texture_drawn_in_the_frame_being_made_is_never_given_back() {
    let dir = std::env::temp_dir().join(format!("lilyframe-site-images-midframe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("big.png"), large_png(2304)).unwrap();
    let address = dir.join("big.png").to_string_lossy().into_owned();
    // The sequence needs the 500 px decode to have ended when 700 px is first asked for. The decodes' places are the
    // process's (the other tests of this file decode at once), so it is played again on a fresh store until it happens,
    // and the test fails if it never does (a test that saw nothing proves nothing).
    let mut reproduced = 0;
    for _ in 0..30 {
        let mut store = ImageStore::new(Default::default());
        store.set_site(Some(dir.to_string_lossy().into_owned()));
        let (mut made, mut dropped) = (0u32, Vec::new());
        let small = shown_at(&mut store, &address, 300.0, &mut made, &mut dropped);
        // A decode at 500 px started (a place free first), and let end.
        let started = std::time::Instant::now();
        while ImageStore::decodes_running() > 0 {
            assert!(started.elapsed().as_secs() < 60);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        store.begin_frame();
        assert!(store.image(&address, None, (500.0, 500.0), &mut |_, _, _, _| unreachable!("not decoded yet")).is_none());
        if store.decodes_held() == 0 {
            continue; // Another test took the last decoder before this one could start.
        }
        while ImageStore::decodes_running() > 0 {
            assert!(started.elapsed().as_secs() < 60);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        // One frame, once 500 px is drawn no more: 300 px drawn (found), then 700 px asked for the first time.
        for _ in 0..3 {
            store.begin_frame();
        }
        let drawn = store.image(&address, None, (300.0, 300.0), &mut |_, _, _, _| unreachable!("found")).expect("300 px shown");
        assert_eq!(drawn.texture, small);
        let before = made;
        let large = store.image(&address, None, (700.0, 700.0), &mut |_, _, _, _| {
            made += 1;
            made
        });
        let given_back = store.take_dropped();
        if made == before {
            continue;
        }
        reproduced += 1;
        assert!(large.is_none(), "the pixels of 500 px given for those of 700 px");
        assert!(!given_back.contains(&small), "the 300 px texture of this frame's list given back in it: {given_back:?}");
        assert_eq!(store.meanwhile(&address).map(|t| t.texture), Some(made), "what came stands for it");
        assert!(!given_back.contains(&made));
        // A later frame that draws only the large size lets the small one go (N2's bound kept).
        let _ = shown_at(&mut store, &address, 700.0, &mut made, &mut dropped);
        let _ = shown_at(&mut store, &address, 1200.0, &mut made, &mut dropped);
        assert!(dropped.contains(&small) || store.take_dropped().contains(&small), "the small size never let go: {dropped:?}");
        if reproduced >= 2 {
            break;
        }
    }
    assert!(reproduced >= 1, "the sequence never happened in 30 tries: nothing was tested");
    std::fs::remove_dir_all(&dir).ok();
}

/// N6 of the check of 2a70c60: the worker asks the site's rule again right before it reads. A site's file drawn once,
/// then its folder replaced by a junction to a folder out of the site: the image asked at another size (another
/// decode) is not read through the junction.
#[test]
fn a_file_replaced_by_a_link_out_of_the_site_is_not_read() {
    if !windows() {
        return;
    }
    let base = std::env::temp_dir().join(format!("lilyframe-site-images-relink-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (site, outside) = (base.join("site"), base.join("outside"));
    std::fs::create_dir_all(site.join("pics")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(site.join("pics").join("big.png"), large_png(2304)).unwrap();
    std::fs::write(outside.join("big.png"), large_png(2304)).unwrap();
    let address = site.join("pics").join("big.png").to_string_lossy().into_owned();
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(site.to_string_lossy().into_owned()));
    let (mut made, mut dropped) = (0u32, Vec::new());
    shown_at(&mut store, &address, 300.0, &mut made, &mut dropped);
    // The site's folder replaced by a junction out of it (made without privileges).
    std::fs::remove_dir_all(site.join("pics")).unwrap();
    let junction = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(site.join("pics")).arg(&outside).output();
    if !junction.is_ok_and(|o| o.status.success()) {
        eprintln!("(no junction made: not run)");
        std::fs::remove_dir_all(&base).ok();
        return;
    }
    assert!(std::fs::read(site.join("pics").join("big.png")).is_ok(), "the junction leads out");
    // Another size: another decode, which the worker no longer reads.
    let before = made;
    let started = std::time::Instant::now();
    loop {
        store.begin_frame();
        let shown = store.image(&address, None, (700.0, 700.0), &mut |_, _, _, _| {
            made += 1;
            made
        });
        assert!(shown.is_none(), "drawn from a file out of the site");
        if !store.pending(&address) {
            break;
        }
        assert!(started.elapsed().as_secs() < 60);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(made, before, "nothing uploaded");
    std::fs::remove_dir(site.join("pics")).unwrap();
    std::fs::remove_dir_all(&base).ok();
}

/// V4 of the check of 2a70c60 (a mutant that survived): a store given another site forgets where the previous site's
/// addresses could be read from. An address of the first site is read; under a second site it is out, and refused.
#[test]
fn another_site_forgets_the_previous_sites_verdicts() {
    if !windows() {
        return;
    }
    let base = std::env::temp_dir().join(format!("lilyframe-site-images-resite-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (first, second) = (base.join("first"), base.join("second"));
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    std::fs::write(first.join("red.png"), png([255, 0, 0, 255])).unwrap();
    let address = first.join("red.png").to_string_lossy().into_owned();
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(first.to_string_lossy().into_owned()));
    let (mut made, mut dropped) = (0u32, Vec::new());
    shown_at(&mut store, &address, 10.0, &mut made, &mut dropped);
    store.set_site(Some(second.to_string_lossy().into_owned()));
    // Not even its header read: the address is out of this site (a verdict kept from the first site read it).
    assert_eq!(store.size(&address), None, "the previous site's file read under the new one");
    let before = made;
    let started = std::time::Instant::now();
    loop {
        assert!(started.elapsed().as_secs() < 60, "still pending after 60 s");
        store.begin_frame();
        let shown = store.image(&address, Some((9.0, 9.0, 2.0)), (9.0, 9.0), &mut |_, _, _, _| {
            made += 1;
            made
        });
        assert!(shown.is_none(), "an address of the previous site drawn under the new one");
        if !store.pending(&address) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(made, before);
    std::fs::remove_dir_all(&base).ok();
}

/// H5 of the check of main after the merge of 26/11 (a mutant that survived): set_site forgets the previous site's
/// refusals too. An image whose decode was given up (too slow: the store allowed it no time) is refused for good; the
/// site given again (a host opening it anew), it is decoded and shown.
#[test]
fn another_site_forgets_the_previous_sites_refusals() {
    if !windows() {
        return;
    }
    let base = std::env::temp_dir().join(format!("lilyframe-site-images-unrefuse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("red.png"), png([255, 0, 0, 255])).unwrap();
    let address = base.join("red.png").to_string_lossy().into_owned();
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(base.to_string_lossy().into_owned()));
    let allowed = store.decode_time;
    store.decode_time = std::time::Duration::ZERO;
    let started = std::time::Instant::now();
    loop {
        store.begin_frame();
        assert!(store.image(&address, None, (10.0, 10.0), &mut |_, _, _, _| 1).is_none(), "a decode given up shown");
        if !store.pending(&address) {
            break;
        }
        // (Asked again at once: in two milliseconds a Mac has decoded it.)
        assert!(started.elapsed().as_secs() < 60);
    }
    // Refused for good while the site stands.
    store.begin_frame();
    assert!(store.image(&address, None, (10.0, 10.0), &mut |_, _, _, _| 1).is_none() && !store.pending(&address));
    store.decode_time = allowed;
    store.set_site(Some(base.to_string_lossy().into_owned()));
    let (mut made, mut dropped) = (0u32, Vec::new());
    assert!(shown_at(&mut store, &address, 10.0, &mut made, &mut dropped) > 0);
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn a_picture_a_script_asked_for_ahead_is_drawn_without_waiting_and_decoded_once() {
    let (dir, side) = (std::env::temp_dir().join(format!("lilyframe-site-images-ahead-{}", std::process::id())), 512u32);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["one.png", "two.png"] {
        std::fs::write(dir.join(name), large_png(side)).unwrap();
    }
    std::fs::write(dir.join("broken.png"), b"\x89PNG\r\n\x1a\nnothing").unwrap();
    let address = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(dir.to_string_lossy().into_owned()));
    for name in ["one.png", "two.png", "broken.png", "none.png", "one.png"] {
        store.want(address(name));
    }
    let (mut came, started) = (Vec::new(), std::time::Instant::now());
    while store.wants() {
        assert!(started.elapsed().as_secs() < 60);
        store.begin_frame();
        came.extend(store.wanted_came());
        // (Nothing draws them: no frame waits for them.)
        assert_eq!(store.pending_drawn(), 0);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    came.sort();
    let mut due = vec![(address("one.png"), true), (address("two.png"), true), (address("broken.png"), false), (address("none.png"), false)];
    due.sort();
    assert_eq!(came, due, "each said once");
    // Many frames later still (one begun for the paint and asked for no more goes after a few), the first frame that draws one has
    // it at once, from that same decode.
    for _ in 0..40 {
        store.begin_frame();
    }
    let mut uploads = 0u32;
    for name in ["one.png", "two.png"] {
        store.begin_frame();
        assert!(store.image(&address(name), None, (64.0, 64.0), &mut |_, _, _, _| { uploads += 1; uploads }).is_some(), "{name} waited for");
        assert_eq!(store.pending_drawn(), 0);
    }
    assert_eq!((uploads, store.raster_decoded_pixels), (2, 2 * u64::from(side) * u64::from(side)), "decoded once each");
    // One that is on the card already is there.
    store.want(address("two.png"));
    assert_eq!(store.wanted_came(), [(address("two.png"), true)]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_hundred_pictures_asked_for_ahead_and_not_drawn_all_come() {
    let (dir, side) = (std::env::temp_dir().join(format!("lilyframe-site-images-hundred-{}", std::process::id())), 1024u32);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("0.png"), large_png(side)).unwrap();
    let address = |n: usize| dir.join(format!("{n}.png")).to_string_lossy().into_owned();
    for n in 1..100 {
        std::fs::hard_link(address(0), address(n)).unwrap();
    }
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(dir.to_string_lossy().into_owned()));
    (0..100).for_each(|n| store.want(address(n)));
    // (400 MB of pixels, of which 64 at a time.)
    let (mut came, started) = (Vec::new(), std::time::Instant::now());
    while store.wants() {
        assert!(started.elapsed().as_secs() < 60, "{} of 100 came", came.len());
        store.begin_frame();
        came.extend(store.wanted_came());
        assert!(store.decodes_held() <= 17, "{} held", store.decodes_held());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(came.len() == 100 && came.iter().all(|c| c.1), "{} of 100 came, {} refused", came.len(), came.iter().filter(|c| !c.1).count());
    let _ = std::fs::remove_dir_all(&dir);
}
