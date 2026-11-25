//! A page compiled in the process (`open_site`: FrogLight --site, lily-pages) shows its raster images as its bundle
//! shows them: the image store read only the bundle's images (none in the process), gradients and SVGs, so that
//! corpus/agency's masthead (a JPEG its style sheet names from css/, `../assets/img/header-bg.jpg`) was missing and its
//! white text fell on white. Its images are now read from the site's folder only and decoded by the system's codecs.
//! Needs Windows' fonts and codecs (skipped elsewhere).

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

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
    std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists()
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
    assert!(host.uploads.iter().all(|u| (u.1, u.2) == (10, 10)), "each at the size it is drawn: {:?}", host.uploads);
    assert_eq!(host.images.raster_texture_pixels, 12 * 100);
    assert_eq!(host.images.raster_decoded_pixels, 12 * u64::from(side) * u64::from(side), "each decoded once");
    assert!(count > 3, "decoded over frames, not in one");
    assert!(!view.media_loading(), "at rest once they are all drawn");
    if !cfg!(debug_assertions) {
        assert!(longest.as_millis() < 100, "a frame waited for a decode: {longest:?}");
    }
    // A header past the bound (the audit's 16,384 px): no size, never decoded, nothing uploaded.
    let (other, mut view, mut host) = site_of("bomb", &[("bomb.png", large_png(16_384))], "<img src=bomb.png width=10 height=10>");
    let (_, _) = frames(&mut view, &mut host);
    assert!(host.uploads.is_empty() && host.images.raster_decoded_pixels == 0);
    assert_eq!(host.images.size(&other.join("bomb.png").to_string_lossy()), None);
    std::fs::remove_dir_all(&base).ok();
    std::fs::remove_dir_all(&other).ok();
}

/// The page's budgets: past `PAGE_DECODED_PIXELS` decoded, or `PAGE_TEXTURE_PIXELS` held by its textures, an image is
/// not shown (and not asked for again); the others are.
#[test]
fn a_page_past_its_budgets_shows_no_more_images() {
    if !windows() {
        return;
    }
    let files = [("a.png", png([200, 30, 30, 255])), ("b.png", png([30, 200, 30, 255])), ("c.png", png([30, 30, 200, 255]))];
    let body = "<img src=a.png width=40 height=40><img src=b.png width=40 height=40><img src=c.png width=40 height=40>";
    // Its textures' budget: room for one image of 2 by 2 and no more.
    let (base, mut view, mut host) = site_of("budget", &files, body);
    host.images.raster_texture_pixels = lilyframe_host::images::PAGE_TEXTURE_PIXELS - 5;
    frames(&mut view, &mut host);
    assert_eq!(host.uploads.len(), 1, "one image within what is left: {:?}", host.uploads);
    let after = host.images.raster_decoded_pixels;
    frames(&mut view, &mut host);
    assert_eq!((host.uploads.len(), host.images.raster_decoded_pixels), (1, after), "those refused are not decoded again");
    std::fs::remove_dir_all(&base).ok();
    // Its decodes' budget: spent but for one image.
    let (base, mut view, mut host) = site_of("budget-decoded", &files, body);
    host.images.raster_decoded_pixels = lilyframe_host::images::PAGE_DECODED_PIXELS - 5;
    frames(&mut view, &mut host);
    assert_eq!(host.uploads.len(), 1, "{:?}", host.uploads);
    assert_eq!(host.images.raster_decoded_pixels, lilyframe_host::images::PAGE_DECODED_PIXELS - 1);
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
