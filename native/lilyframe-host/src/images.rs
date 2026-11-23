//! The page's images as a host shows them: read from the bundle (packed until first shown), uploaded once through the
//! host's texture call, their pixels let go once on the GPU, a rounded variant cut per shown size and radius.

use std::collections::{HashMap, HashSet};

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
}

impl ImageStore {
    pub fn new(images: HashMap<String, BundleImage>) -> Self {
        let svgs = images.keys().filter_map(|k| k.split_once('|').map(|(a, _)| a.to_owned())).collect();
        Self { images, svgs, uploaded: HashMap::new(), displayed: false, textures: 0, texture_bytes: 0 }
    }

    pub fn has(&self, key: &str) -> bool {
        self.images.get(key).is_some_and(|i| i.has_pixels())
    }

    pub fn is_svg(&self, address: &str) -> bool {
        self.svgs.contains(address) || address.to_ascii_lowercase().ends_with(".svg")
    }

    /// The image under `key`, uploaded with `upload(key, width, height, rgba) -> texture` the first time; with
    /// `rounded` (shown width, height, radius) its corners cut round first.
    pub fn image(
        &mut self,
        key: &str,
        rounded: Option<(f32, f32, f32)>,
        shown: (f32, f32),
        upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32,
    ) -> Option<ImageTexture> {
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
        let texture = upload(&cache_key, tw, th, &rgba);
        let t = ImageTexture { texture, width, height };
        if texture != 0 {
            self.textures += 1;
            self.texture_bytes += rgba.len();
        }
        self.uploaded.insert(cache_key, t);
        Some(t)
    }

    /// The natural size of an image (its raster; an SVG's at its natural size).
    pub fn size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.get(key).map(|i| (i.width, i.height))
    }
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
