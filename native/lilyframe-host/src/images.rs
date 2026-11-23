//! The page's images as a host shows them: read from the bundle (packed until first shown), uploaded once through the
//! host's texture call, their pixels let go once on the GPU, a rounded variant cut per shown size and radius.

use std::collections::{HashMap, HashSet};

use crate::bundle::BundleImage;
use crate::view::ImageTexture;

pub struct ImageStore {
    images: HashMap<String, BundleImage>,
    svgs: HashSet<String>,
    uploaded: HashMap<String, ImageTexture>,
    /// Textures uploaded, for memory reports.
    pub textures: usize,
    pub texture_bytes: usize,
}

impl ImageStore {
    pub fn new(images: HashMap<String, BundleImage>) -> Self {
        let svgs = images.keys().filter_map(|k| k.split_once('|').map(|(a, _)| a.to_owned())).collect();
        Self { images, svgs, uploaded: HashMap::new(), textures: 0, texture_bytes: 0 }
    }

    pub fn has(&self, key: &str) -> bool {
        self.images.get(key).is_some_and(|i| !i.packed.is_empty())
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
        upload: &mut dyn FnMut(&str, u32, u32, &[u8]) -> u32,
    ) -> Option<ImageTexture> {
        let cache_key = match rounded {
            Some((w, h, r)) => format!("{key}|{w:.0}x{h:.0}|{r:.1}"),
            None => key.to_owned(),
        };
        if let Some(t) = self.uploaded.get(&cache_key) {
            return Some(*t);
        }
        let image = self.images.get(key)?;
        let (width, height) = (image.width, image.height);
        let mut rgba = image.rgba()?;
        if let Some((w, h, r)) = rounded {
            crate::paint::round_corners(&mut rgba, width as usize, height as usize, w, h, r);
        }
        let texture = upload(&cache_key, width, height, &rgba);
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
