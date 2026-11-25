//! The page's images as a host shows them: read from the bundle (packed until first shown), uploaded once through the
//! host's texture call, their pixels let go once on the GPU, a rounded variant cut per shown size and radius. An SVG
//! image the bundle does not carry (a page compiled in the process, an iframe's page) is read from its file or data:
//! URL the first time it is asked for and drawn at each size it is shown at (`svg::render`, the C# LilySvg). A raster
//! image the bundle does not carry (a PNG, a JPEG… of a page compiled in the process) is read from the site's folder
//! only (`set_site`; or a data: URL) and decoded by the system's codecs (`decode`) when it is first shown.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::bundle::BundleImage;
use crate::view::ImageTexture;

pub struct ImageStore {
    images: HashMap<String, BundleImage>,
    svgs: HashSet<String>,
    uploaded: HashMap<String, ImageTexture>,
    /// Upload a raster no larger than it is drawn (box-filtered down): far less texture memory for a photo shown
    /// smaller than it is, at the price of pixels that differ from a GPU's own minification. Off by default.
    pub displayed: bool,
    /// Textures uploaded, for memory reports.
    pub textures: usize,
    pub texture_bytes: usize,
    /// SVG images read from their address (None: not there, or not SVG this draws), with their natural size (300×150
    /// for one with none).
    svg_texts: RefCell<HashMap<String, Option<(Rc<str>, (u32, u32))>>>,
    /// The large gradient rasters being made on a worker, by key: drawn once made.
    rendering: HashMap<String, std::thread::JoinHandle<Vec<u8>>>,
    /// The folder of the site a page compiled in the process comes from (`set_site`): its raster images are read from
    /// it, and from nowhere else. None (a bundle's page): none is read.
    site: Option<String>,
    /// The raster images read and decoded so far, by address: their natural size (None: not the site's, not there, or
    /// not an image the system decodes). Their pixels are let go once uploaded.
    rasters: RefCell<HashMap<String, Option<(u32, u32)>>>,
}

/// A gradient raster this large is made on a worker: a page of large gradients scrolls without waiting for them (the C#
/// host's LilyImagePainter.WorkerPixels).
const WORKER_PIXELS: u64 = 65536;

/// LILY_GRADIENT_TRACE=1: each gradient raster made (its pixels, how long it took).
fn gradient_trace() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| std::env::var("LILY_GRADIENT_TRACE").as_deref() == Ok("1"))
}

impl ImageStore {
    pub fn new(images: HashMap<String, BundleImage>) -> Self {
        let svgs = images.keys().filter_map(|k| k.split_once('|').map(|(a, _)| a.to_owned())).collect();
        Self {
            images,
            svgs,
            uploaded: HashMap::new(),
            displayed: false,
            textures: 0,
            texture_bytes: 0,
            svg_texts: RefCell::new(HashMap::new()),
            rendering: HashMap::new(),
            site: None,
            rasters: RefCell::new(HashMap::new()),
        }
    }

    /// The folder of the site the page is compiled from (`open_site`'s): its raster images are read from it, from
    /// nowhere else (trust's `within_root`).
    pub fn set_site(&mut self, folder: Option<String>) {
        self.site = folder;
        self.rasters.borrow_mut().clear();
    }

    /// The file or data: URL a raster image's address may be read from: a data: URL, or a file of the site's folder.
    fn raster_address(&self, address: &str) -> Option<String> {
        if self.images.contains_key(address) || self.is_svg(address) || lilyframe_compiler::gradient::is_gradient(address) || address.contains('|') {
            return None;
        }
        if address.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:")) {
            return Some(address.to_owned());
        }
        // The rule the site's files are read by (trust's within_root: by component, as the system resolves it, links
        // and short names included; no share, no stream, no name the system trims).
        let site = self.site.as_deref()?;
        if address.starts_with("\\\\") || address.starts_with("//") {
            return None;
        }
        let full = lilyframe_compiler::site::full_path(address);
        lilyframe_compiler::site::within_root(site, &full).then_some(full)
    }

    /// A raster image's pixels (width, height, straight RGBA), read and decoded; its natural size kept.
    fn raster_pixels(&self, address: &str) -> Option<(u32, u32, Vec<u8>)> {
        let decoded = self
            .raster_address(address)
            .and_then(|a| lilyframe_compiler::site::read_image(&a))
            .and_then(|bytes| crate::decode::decode(&bytes));
        self.rasters.borrow_mut().insert(address.to_owned(), decoded.as_ref().map(|d| (d.0, d.1)));
        decoded
    }

    /// A raster image's natural size, decoded the first time (its pixels then let go).
    fn raster_size(&self, address: &str) -> Option<(u32, u32)> {
        if let Some(&known) = self.rasters.borrow().get(address) {
            return known;
        }
        if self.raster_address(address).is_none() {
            return None;
        }
        self.raster_pixels(address).map(|d| (d.0, d.1))
    }

    pub fn has(&self, key: &str) -> bool {
        self.images.get(key).is_some_and(|i| i.has_pixels()) || self.svg_of(key).is_some() || gradient_of(key).is_some() || self.raster_size(key).is_some()
    }

    pub fn is_svg(&self, address: &str) -> bool {
        let lower = address.to_ascii_lowercase();
        self.svgs.contains(address) || lower.ends_with(".svg") || lower.starts_with("data:image/svg+xml")
    }

    /// An SVG image the bundle does not carry, by its address or a sized key (`address|PWxPH|WxH`): its text and natural
    /// size (rounded up, as the bundle's; 300×150 for one with none, CSS Images 3 §5.2), read from its address the first
    /// time.
    fn svg_of(&self, key: &str) -> Option<(Rc<str>, (u32, u32))> {
        if self.images.contains_key(key) {
            return None;
        }
        let (address, _, _) = svg_key(key);
        if !self.is_svg(address) {
            return None;
        }
        self.svg_texts
            .borrow_mut()
            .entry(address.to_owned())
            .or_insert_with(|| {
                let bytes = lilyframe_compiler::site::read_image(address)?;
                let text = lilyframe_compiler::site::decode_text(&bytes);
                if !crate::svg::is_svg_text(&text) {
                    return None;
                }
                // No natural size (an inline svg sized by CSS, Bootstrap's placeholders): 300 by 150 where one is needed,
                // else the box it fills (the C# host's LilyImageResult.SvgSizeless, 0e5a24f9).
                let (w, h) = match crate::svg::natural_size(&text) {
                    Some(size) => size,
                    None if crate::svg::is_svg(&text) => (300.0, 150.0),
                    None => return None,
                };
                let size = ((if w > 0.0 { w } else { 32.0 }).ceil() as u32, (if h > 0.0 { h } else { 32.0 }).ceil() as u32);
                Some((Rc::from(text.as_str()), size))
            })
            .clone()
    }

    /// The image under `key`, uploaded with `upload(key, width, height, rgba) -> texture` the first time; with
    /// `rounded` (shown width, height, radius) its corners cut round first. A key ending in `|mask` is its picture in
    /// white, its alpha kept (a mask's coverage, the C# host's LilyImagePainter whites, 188d523e).
    pub fn image(
        &mut self,
        key: &str,
        rounded: Option<(f32, f32, f32)>,
        shown: (f32, f32),
        upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32,
    ) -> Option<ImageTexture> {
        let Some(base) = key.strip_suffix("|mask") else {
            return self.image_as(key, rounded, shown, upload, false);
        };
        self.image_as(base, rounded, shown, upload, true)
    }

    fn image_as(
        &mut self,
        key: &str,
        rounded: Option<(f32, f32, f32)>,
        shown: (f32, f32),
        upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32,
        white: bool,
    ) -> Option<ImageTexture> {
        // A mask's picture: uploaded in white under its own key.
        let mut whitened = |k: &str, w: u32, h: u32, rgba: &[u8]| -> u32 {
            if !white {
                return upload(k, w, h, rgba);
            }
            let mut pixels = rgba.to_vec();
            for p in pixels.chunks_exact_mut(4) {
                (p[0], p[1], p[2]) = (255, 255, 255);
            }
            upload(&format!("{k}|mask"), w, h, &pixels)
        };
        let upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32 = &mut whitened;
        let suffix = if white { "|mask" } else { "" };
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
            self.textures += 1;
            self.texture_bytes += rgba.len();
        }
        self.uploaded.insert(cache_key, t);
        Some(t)
    }

    /// A raster image the bundle does not carry (a page compiled in the process), decoded and uploaded as a bundle's is:
    /// at its own size or (displayed) what it is drawn at, its corners rounded per shown size and radius.
    fn raster_image(
        &mut self,
        key: &str,
        rounded: Option<(f32, f32, f32)>,
        shown: (f32, f32),
        upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32,
        suffix: &str,
    ) -> Option<ImageTexture> {
        let (width, height) = self.raster_size(key)?;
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
        let (w, h, mut rgba) = self.raster_pixels(key)?;
        if (tw, th) != (w, h) {
            rgba = downscale(&rgba, w as usize, h as usize, tw as usize, th as usize);
        }
        if let Some((bw, bh, r)) = rounded {
            crate::paint::round_corners(&mut rgba, tw as usize, th as usize, bw, bh, r);
        }
        let texture = upload(&upload_key, tw, th, &rgba);
        let t = ImageTexture { texture, width, height };
        if texture != 0 {
            self.textures += 1;
            self.texture_bytes += rgba.len();
        }
        self.uploaded.insert(cache_key, t);
        Some(t)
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
        let (text, natural) = self.svg_of(key)?;
        let (_, pixels, box_size) = svg_key(key);
        let (w, h) = pixels.unwrap_or(natural);
        let (vw, vh) = box_size.unwrap_or((0.0, 0.0));
        let upload_key = match rounded {
            Some((rw, rh, r)) => format!("{key}|{rw:.0}x{rh:.0}|{r:.1}"),
            None => key.to_owned(),
        };
        let cache_key = format!("{upload_key}{suffix}");
        if let Some(t) = self.uploaded.get(&cache_key) {
            return Some(*t);
        }
        // One with no view box nor size takes its user units from the box it fills.
        let mut rgba = crate::svg::render_in(&text, w, h, vw, vh)?;
        if let Some((rw, rh, r)) = rounded {
            crate::paint::round_corners(&mut rgba, w as usize, h as usize, rw, rh, r);
        }
        let texture = upload(&upload_key, w, h, &rgba);
        let t = ImageTexture { texture, width: natural.0, height: natural.1 };
        if texture != 0 {
            self.textures += 1;
            self.texture_bytes += rgba.len();
        }
        self.uploaded.insert(cache_key, t);
        Some(t)
    }

    /// A gradient drawn at the size its key gives (`address|PWxPH|WxH`: its pixels, and the CSS size it is drawn in; then
    /// its dither, `|d…`, `dither_of`), uploaded once; its width and height are its pixels' (it has no natural size).
    fn gradient_image(&mut self, key: &str, upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32, suffix: &str) -> Option<ImageTexture> {
        let cache_key = format!("{key}{suffix}");
        if let Some(t) = self.uploaded.get(&cache_key) {
            return Some(*t);
        }
        let (sized, dither) = split_dither(key);
        let (rest, css) = sized.rsplit_once('|')?;
        let (address, pixels) = rest.rsplit_once('|')?;
        let (pw, ph) = pixels.split_once('x')?;
        let (w, h) = css.split_once('x')?;
        let (pw, ph): (u32, u32) = (pw.parse().ok()?, ph.parse().ok()?);
        let (w, h): (f32, f32) = (w.parse().ok()?, h.parse().ok()?);
        let gradient = lilyframe_compiler::gradient::Gradient::parse(address)?;
        let indices = match dither {
            Some(d) => Some(dither_of(d, pw as usize, ph as usize)?),
            None => None,
        };
        let make = move |gradient: &lilyframe_compiler::gradient::Gradient| match &indices {
            Some((columns, rows)) => gradient.render_dithered(w as f64, h as f64, pw as usize, ph as usize, columns, rows),
            None => gradient.render(w as f64, h as f64, pw as usize, ph as usize),
        };
        let started = std::time::Instant::now();
        let large = pw as u64 * ph as u64 >= WORKER_PIXELS;
        let rgba = if !large {
            make(&gradient)
        } else {
            // Made on a worker: None until it is (the view draws its other size meanwhile, and redraws).
            match self.rendering.get(key) {
                None => {
                    let worker = std::thread::spawn(move || make(&gradient));
                    self.rendering.insert(key.to_owned(), worker);
                    return None;
                }
                Some(worker) if !worker.is_finished() => return None,
                Some(_) => self.rendering.remove(key)?.join().ok()?,
            }
        };
        if gradient_trace() {
            let picked = if large { " (picked up; made on a worker)" } else { "" };
            eprintln!("[gradient] {pw}x{ph} in {:.1} ms{picked}: {}", started.elapsed().as_secs_f64() * 1000.0, &address[..address.len().min(90)]);
        }
        let texture = upload(key, pw, ph, &rgba);
        let t = ImageTexture { texture, width: pw, height: ph };
        if texture != 0 {
            self.textures += 1;
            self.texture_bytes += rgba.len();
        }
        self.uploaded.insert(cache_key, t);
        Some(t)
    }

    /// Whether an image's raster is being made (a large gradient on a worker).
    pub fn pending(&self, key: &str) -> bool {
        self.rendering.contains_key(key)
    }

    /// How many rasters are being made.
    pub fn pending_count(&self) -> usize {
        self.rendering.len()
    }

    /// Lets go of a raster (a sized SVG's or gradient's key) and its rounded variants (their keys are its own and a
    /// bar): their textures, for the host to delete.
    pub fn forget(&mut self, key: &str) -> Vec<u32> {
        let prefix = format!("{key}|");
        let gone: Vec<String> = self.uploaded.keys().filter(|k| *k == key || k.starts_with(&prefix)).cloned().collect();
        let mut textures = Vec::new();
        for k in gone {
            if let Some(t) = self.uploaded.remove(&k)
                && t.texture != 0
            {
                textures.push(t.texture);
                self.textures = self.textures.saturating_sub(1);
            }
        }
        textures
    }

    /// Every texture uploaded, let go of (a host done with the page: FrogLight's `--batch` between pages).
    pub fn take_textures(&mut self) -> Vec<u32> {
        self.textures = 0;
        self.texture_bytes = 0;
        self.uploaded.drain().map(|(_, t)| t.texture).filter(|&t| t != 0).collect()
    }

    /// The natural size of an image (its raster; an SVG's at its natural size).
    pub fn size(&self, key: &str) -> Option<(u32, u32)> {
        match self.images.get(key) {
            Some(i) => Some((i.width, i.height)),
            None => self.svg_of(key).map(|s| s.1).or_else(|| self.raster_size(key)),
        }
    }
}

/// An SVG image's key: its address, the pixels it is drawn at and the CSS size of the box it fills (`address|PWxPH|WxH`;
/// `address|PWxPH` and the bare address too).
fn svg_key(key: &str) -> (&str, Option<(u32, u32)>, Option<(f64, f64)>) {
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

/// A gradient key without its dither (its last segment when it starts `|d`), and that dither.
fn split_dither(key: &str) -> (&str, Option<&str>) {
    match key.rsplit_once('|') {
        Some((sized, last)) if last.starts_with('d') => (sized, Some(&last[1..])),
        _ => (key, None),
    }
}

/// The dither table index of each of a gradient raster's columns and rows, from its key's dither (the C# host's
/// LilyGradient.Dither and LilyImagePainter.Phase, 4baaf022): `L`, a picture of its own (a repeated tile's), from its
/// corner; `V{phase}`, a vertical gradient's band (its columns the table's own, its rows at their place on the page's
/// tiles); `H{phase}`, a horizontal one's; `F{columns},{rows}`, a full raster. A phase is `start.next.tile`
/// (`lilyframe_compiler::gradient::dither_phase`).
fn dither_of(dither: &str, pw: usize, ph: usize) -> Option<(Vec<u8>, Vec<u8>)> {
    use lilyframe_compiler::gradient::dither_indices;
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
    Some((dither_indices(pw, columns), dither_indices(ph, rows)))
}

/// A gradient's address, or a sized key of one (`address|PWxPH|WxH`, dithered or not), when it reads as one.
fn gradient_of(key: &str) -> Option<lilyframe_compiler::gradient::Gradient> {
    if !lilyframe_compiler::gradient::is_gradient(key) {
        return None;
    }
    let key = split_dither(key).0;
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
}
