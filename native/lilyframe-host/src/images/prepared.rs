//! Static pictures for an interactive bundle. A raster keeps its natural size. An SVG has only exact
//! pixel-size + CSS viewport variants, so a resize, zoom or overflow crop can use the original vector.
//! Files use site-relative names. Data URLs, including SVGs generated from inline markup, keep their exact text.

use super::{BundleImage, HashMap, HashSet, svg_shown_size};
use crate::draw::{Rect, round};
use crate::{decode, page::Image, paint, svg, view::View};
use lilyframe_compiler::{site, zlib};
use std::io::Read;

const MAGIC: &[u8] = b"LFPIC\x01";
const MAX_SECTION: usize = 16 << 20;
const MAX_PICTURES: usize = 512;
const MAX_KEY: usize = 128 << 10;
const MAX_SOURCE: usize = 4 << 20;
const MAX_SVG: usize = 512 << 10;
const MAX_SOURCES: usize = 32 << 20;
const MAX_PIXELS: usize = 1 << 20;

fn pixel_bytes(w: u32, h: u32) -> Option<usize> {
    let pixels = (w as usize).checked_mul(h as usize)?;
    (pixels != 0 && pixels <= MAX_PIXELS && w <= 2048 && h <= 2048).then(|| pixels * 4)
}

fn data_url(name: &str) -> bool {
    name.get(..11).is_some_and(|p| p.eq_ignore_ascii_case("data:image/"))
}

fn vector(name: &str) -> bool {
    if data_url(name) {
        name.get(..18).is_some_and(|p| p.eq_ignore_ascii_case("data:image/svg+xml"))
    } else {
        name.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("svg"))
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_KEY
        && !name.contains(['|', '\0'])
        && (data_url(name)
            || (!name.contains([':', '/', '?', '#']) && name.split('\\').all(|part| !matches!(part, "" | "." | ".."))))
}

/// Read only local, known site resources. Do not involve the runtime's network registry, grants or schemes.
fn source<'a>(root: &str, address: &'a str, remaining: &mut usize) -> Option<(&'a str, Vec<u8>)> {
    let name = if data_url(address) { address } else { address.strip_prefix(root)?.strip_prefix('\\')? };
    if !valid_name(name) {
        return None;
    }
    let limit = (*remaining).min(if vector(name) { MAX_SVG } else { MAX_SOURCE });
    let bytes = if data_url(address) {
        site::read_image(address)?
    } else {
        if !site::within_root(root, address) {
            return None;
        }
        let file = std::fs::File::open(&*site::os_path(address)).ok()?;
        let metadata = file.metadata().ok()?;
        if !metadata.is_file() || metadata.len() > limit as u64 {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(limit as u64 + 1).read_to_end(&mut bytes).ok()?;
        bytes
    };
    if bytes.is_empty() || bytes.len() > limit {
        return None;
    }
    *remaining -= bytes.len();
    Some((name, bytes))
}

fn static_svg(text: &str) -> bool {
    // Keep animation, font-dependent content and external pictures live. Local paint servers such as
    // url(#gradient) need no other resource and are safe to draw now.
    let lower = text.to_ascii_lowercase();
    !crate::svg_motion::is_moving(text)
        && !["<animate", "<set", "animation", "<image", "href", "<foreignobject", "<script", "<text", "@import"]
            .iter()
            .any(|&p| lower.contains(p))
        && lower.split("url(").skip(1).all(|value| value.trim_start().starts_with('#'))
}

fn still(bytes: &[u8]) -> bool {
    match decode::format(bytes) {
        Some(decode::Format::Gif) => decode::gif_layout(bytes).is_some_and(|layout| layout.frames.len() == 1),
        Some(decode::Format::WebP) => !(bytes.get(12..16) == Some(b"VP8X") && bytes.get(20).is_some_and(|v| v & 2 != 0)),
        Some(decode::Format::Png) => !bytes.windows(4).any(|s| s == b"acTL"),
        Some(_) => true,
        None => false,
    }
}

struct Writer {
    bytes: Vec<u8>,
    count: u32,
}

impl Writer {
    fn new() -> Self {
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&0u32.to_le_bytes());
        Self { bytes, count: 0 }
    }

    fn finish(mut self) -> Vec<u8> {
        self.bytes[MAGIC.len()..MAGIC.len() + 4].copy_from_slice(&self.count.to_le_bytes());
        self.bytes
    }

    fn fits(&self, name: &str, w: u32, h: u32) -> bool {
        self.count < MAX_PICTURES as u32
            && pixel_bytes(w, h).is_some_and(|len| self.bytes.len() + 20 + name.len() + packed_len(len) <= MAX_SECTION)
    }

    fn add(&mut self, name: &str, w: u32, h: u32, viewport: (f32, f32), pixels: &[u8]) {
        if !self.fits(name, w, h) || pixel_bytes(w, h) != Some(pixels.len()) {
            return;
        }
        for field in [name.len() as u32, w, h, viewport.0.to_bits(), viewport.1.to_bits()] {
            self.bytes.extend_from_slice(&field.to_le_bytes());
        }
        self.bytes.extend_from_slice(name.as_bytes());
        self.bytes.extend_from_slice(&zlib::pack_stored(pixels));
        self.count += 1;
    }

    fn raster(&mut self, name: &str, bytes: &[u8]) {
        if let Some((w, h)) = decode::size(bytes)
            && self.fits(name, w, h)
            && still(bytes)
            && let Some((width, height, rgba)) = decode::decode(bytes).map(|picture| decode::as_shown(picture, decode::orientation(bytes)))
        {
            self.add(name, width, height, (0.0, 0.0), &rgba);
        }
    }

    fn svg(&mut self, name: &str, text: &str, boxes: &[(&Image, Option<Rect>)]) {
        if !static_svg(text) {
            return;
        }
        let Some((nw, nh)) = svg_shown_size(text) else { return };
        let mut sizes = HashSet::new();
        for &(image, area) in boxes {
            let area = area.unwrap_or(Rect::new(0.0, 0.0, nw as f32, nh as f32));
            let (w, h) = paint::image_size(&image.size, area, nw as f32, nh as f32);
            if !valid_viewport(w, h) {
                continue;
            }
            let (x, y) = paint::image_position(&image.position, area, w, h);
            let repeat =
                image.repeat.split_whitespace().any(|s| matches!(s, "repeat" | "repeat-x" | "repeat-y" | "round" | "space"));
            for density in [1.0, 2.0] {
                let (_, _, cw, ch) = if repeat { (x, y, w, h) } else { paint::snap_image(x, y, w, h, density) };
                let (pw, ph) = (round(cw * density).max(1.0) as u32, round(ch * density).max(1.0) as u32);
                if valid_viewport(cw, ch)
                    && self.fits(name, pw, ph)
                    && sizes.insert((pw, ph, cw.to_bits(), ch.to_bits()))
                    && let Some(pixels) = svg::render_in(text, pw, ph, f64::from(cw), f64::from(ch))
                {
                    self.add(name, pw, ph, (cw, ch), &pixels);
                }
            }
        }
    }
}

fn valid_viewport(w: f32, h: f32) -> bool {
    w > 0.0 && h > 0.0 && w <= 2048.0 && h <= 2048.0
}

/// Cache the initial page's pictures in first-use order, using its laid-out scene when available.
/// The original resources stay in the application for sizes, motion and images made later by scripts.
pub fn compile(root: &str, view: &View) -> Vec<u8> {
    let mut writer = Writer::new();
    let Some(root) = site::site_root(root) else { return writer.finish() };
    let mut sources: Vec<(&str, Vec<(&Image, Option<Rect>)>)> = Vec::new();
    let mut slots = HashMap::new();
    'nodes: for (n, node) in view.page.nodes.iter().enumerate() {
        for first in [&node.image, &node.background, &node.mask] {
            let mut layer = first.as_deref();
            while let Some(image) = layer {
                layer = image.under.as_deref();
                let address = image.address.as_str();
                if address.len() > MAX_KEY || lilyframe_compiler::gradient::is_gradient(address) || image.alpha <= 0.0 {
                    continue;
                }
                let slot = slots.entry(address).or_insert_with(|| {
                    sources.push((address, Vec::new()));
                    sources.len() - 1
                });
                let boxes = &mut sources[*slot].1;
                if boxes.len() < 8 {
                    let area = view.doc.box_of(n).map(|b| {
                        let border = Rect::new(b.x as f32, b.y as f32, b.width as f32, b.height as f32);
                        let width = node.parent.and_then(|p| view.doc.box_of(p)).map_or(b.width, |p| p.width);
                        match (image.is_background, image.origin) {
                            (true, 0) => border,
                            (true, 2) => paint::inset(border, &node.style, width, true),
                            (background, _) => paint::inset(border, &node.style, width, !background),
                        }
                    });
                    boxes.push((image, area));
                }
                if slots.len() >= MAX_PICTURES {
                    break 'nodes;
                }
            }
        }
    }
    let mut remaining = MAX_SOURCES;
    for (address, boxes) in sources {
        if remaining == 0 || writer.count >= MAX_PICTURES as u32 {
            break;
        }
        let Some((name, bytes)) = source(root.trim_end_matches('\\'), address, &mut remaining) else { continue };
        if vector(name) {
            writer.svg(name, &site::decode_text(&bytes), &boxes);
        } else {
            writer.raster(name, &bytes);
        }
    }
    writer.finish()
}

// zlib's two-byte header, one five-byte header per stored block, then an Adler-32.
fn packed_len(bytes: usize) -> usize {
    6 + bytes + 5 * bytes.div_ceil(65535)
}

fn number(bytes: &mut &[u8]) -> Option<u32> {
    let (word, rest) = bytes.split_first_chunk::<4>()?;
    *bytes = rest;
    Some(u32::from_le_bytes(*word))
}

/// Rebase filenames to the mounted site without opening any files or invoking an image codec.
/// An invalid section is discarded as a whole; the caller can still use the original images.
pub fn load(root: &str, data: &[u8]) -> Option<HashMap<String, BundleImage>> {
    if data.len() > MAX_SECTION {
        return None;
    }
    let root = site::site_root(root)?;
    let mut bytes = data.strip_prefix(MAGIC)?;
    let count = number(&mut bytes)? as usize;
    if count > MAX_PICTURES {
        return None;
    }
    let mut images = HashMap::with_capacity(count);
    for _ in 0..count {
        let len = number(&mut bytes)? as usize;
        let (width, height) = (number(&mut bytes)?, number(&mut bytes)?);
        let size = pixel_bytes(width, height)?;
        let (cw, ch) = (f32::from_bits(number(&mut bytes)?), f32::from_bits(number(&mut bytes)?));
        let (name, rest) = bytes.split_at_checked(len)?;
        let name = std::str::from_utf8(name).ok()?;
        if !valid_name(name) {
            return None;
        }
        let mut key = if data_url(name) { name.to_owned() } else { site::combine(&root, name) };
        if vector(name) {
            if !valid_viewport(cw, ch) {
                return None;
            }
            key.push_str(&format!("|{width}x{height}|{cw}x{ch}"));
        } else if (cw, ch) != (0.0, 0.0) {
            return None;
        }
        let (packed, tail) = rest.split_at_checked(packed_len(size))?;
        bytes = tail;
        if zlib::zlib(packed, size).ok()?.len() != size {
            return None;
        }
        let image =
            BundleImage { width, height, packed: packed.to_vec(), error: String::new(), file: None, at: (0, packed.len()) };
        if images.insert(key, image).is_some() {
            return None;
        }
    }
    bytes.is_empty().then_some(images)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::images::ImageStore;

    const ROOT: &str = if cfg!(windows) { r"C:\site" } else { "/tmp/site" };

    fn image(address: &str) -> Image {
        Image {
            address: address.to_string(),
            is_background: false,
            size: "100% 100%".into(),
            position: "center".into(),
            repeat: "no-repeat".into(),
            alpha: 1.0,
            origin: 1,
            under: None,
        }
    }

    #[test]
    fn site_raster_rebases_and_uploads_without_a_decoder() {
        let mut writer = Writer::new();
        let rgba = [3, 5, 7, 255, 13, 17, 19, 255];
        writer.add(r"assets\test.png", 2, 1, (0.0, 0.0), &rgba);
        let images = load(ROOT, &writer.finish()).unwrap();
        let key = site::full_path(&format!("{ROOT}/assets/test.png"));
        let mut store = ImageStore::new(images);
        assert_eq!(store.size(&key), Some((2, 1)));
        assert!(
            store
                .image(&key, None, (2.0, 1.0), &mut |_, w, h, pixels| {
                    assert_eq!((w, h), (2, 1));
                    assert_eq!(pixels, &rgba);
                    7
                })
                .is_some()
        );
        assert_eq!(store.raster_decoded_pixels, 0);
    }

    #[test]
    fn svg_variants_are_exact_and_other_sizes_still_use_the_vector() {
        let address =
            "data:image/svg+xml,<svg width='4' height='3' viewBox='0 0 4 3'><rect width='4' height='3' fill='red'/></svg>";
        let mut budget = MAX_SOURCES;
        let (_, bytes) = source(ROOT, address, &mut budget).unwrap();
        let svg_text = site::decode_text(&bytes);
        let icon = image(address);
        let first = (&icon, Some(Rect::new(0.0, 0.0, 8.0, 6.0)));
        let mut writer = Writer::new();
        writer.svg(address, &svg_text, &[first, first]);
        let images = load(ROOT, &writer.finish()).unwrap();
        assert_eq!(images.len(), 2);
        for (pw, ph) in [(8, 6), (16, 12)] {
            let key = format!("{address}|{pw}x{ph}|8x6");
            assert_eq!(images[&key].rgba(), svg::render_in(&svg_text, pw, ph, 8.0, 6.0));
        }
        let mut store = ImageStore::new(images);
        assert_eq!(store.size(address), Some((4, 3)));
        let key = format!("{address}|24x18|12x9");
        assert!(!store.images.contains_key(&key));
        assert!(
            store
                .image(&key, None, (24.0, 18.0), &mut |_, w, h, pixels| {
                    assert_eq!((w, h), (24, 18));
                    assert_eq!(pixels, svg::render_in(&svg_text, 24, 18, 12.0, 9.0).unwrap().as_slice());
                    1
                })
                .is_some()
        );
    }

    #[test]
    fn dynamic_external_and_oversized_images_stay_live() {
        for text in [
            "<svg><animateTransform/></svg>",
            "<svg data-lily-motion='x'><image href='a.png'/></svg>",
            "<svg><g data-lily-motion=\"x\"/></svg>",
            "<svg style='animation: spin 1s'></svg>",
            "<svg><use xlink:href='icons.svg#a'/></svg>",
            "<svg fill='url(http://example.invalid/a)'/>",
        ] {
            assert!(!static_svg(text));
        }
        assert!(static_svg("<svg fill='url(#local)'/>"));
        assert!(!still(b"\x89PNG\r\n\x1a\nacTL"));
        assert!(!still(b"RIFF....WEBPVP8X....\x02"));
        for (w, h) in [(0, 1), (1025, 1024), (1, 2049), (u32::MAX, u32::MAX)] {
            assert_eq!(pixel_bytes(w, h), None);
        }
    }

    #[test]
    fn corrupt_dimensions_paths_payload_and_duplicates_are_rejected() {
        let mut writer = Writer::new();
        writer.add("ok.png", 1, 1, (0.0, 0.0), &[0, 0, 0, 255]);
        let packed = writer.finish();
        for i in 0..packed.len() {
            assert!(load(ROOT, &packed[..i]).is_none());
        }
        for at in [0, MAGIC.len(), MAGIC.len() + 4, MAGIC.len() + 8, packed.len() - 1] {
            let mut bad = packed.clone();
            bad[at] ^= 0xff;
            assert!(load(ROOT, &bad).is_none());
        }
        for name in [r"..\icon.png", r"a\..\b.png", "/a.png", r"D:\a.png", "a.png|mask", "https://example.invalid/x.png"] {
            let mut writer = Writer::new();
            writer.add(name, 1, 1, (0.0, 0.0), &[0; 4]);
            assert!(load(ROOT, &writer.finish()).is_none());
        }
        let mut twice = Writer::new();
        for _ in 0..2 {
            twice.add("a.png", 1, 1, (0.0, 0.0), &[0; 4]);
        }
        assert!(load(ROOT, &twice.finish()).is_none());
    }
}
