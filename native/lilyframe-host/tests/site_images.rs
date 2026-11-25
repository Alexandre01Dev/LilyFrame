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
    let mut list = DrawList::new();
    for _ in 0..3 {
        list.clear();
        view.frame(host, &mut list, Rect::new(0.0, 0.0, w, h), 1.0).expect("a frame");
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
