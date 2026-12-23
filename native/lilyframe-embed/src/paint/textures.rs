//! The textures a draw list names by number: pictures, and the coverages of glyphs.

use std::collections::HashMap;

/// One texture, its rows from the top. Pixels too few for its sizes: it is held, and draws nothing.
pub enum Texture {
    /// A picture: straight red, green, blue and alpha.
    Rgba { w: u32, h: u32, px: Vec<u8> },
    /// A glyph's coverage, smoothed: it goes through the text colour's table.
    Gray { w: u32, h: u32, px: Vec<u8> },
    /// A glyph's coverage as it is (text that is not smoothed).
    Plain { w: u32, h: u32, px: Vec<u8> },
    /// A glyph's coverage of the red, green and blue of each pixel (Windows).
    Lcd { w: u32, h: u32, px: Vec<u8> },
}

impl Texture {
    /// Its sizes, its bytes and how many of them a pixel takes.
    pub(super) fn parts(&self) -> (u32, u32, &[u8], usize) {
        match self {
            Texture::Rgba { w, h, px } => (*w, *h, px, 4),
            Texture::Gray { w, h, px } | Texture::Plain { w, h, px } => (*w, *h, px, 1),
            Texture::Lcd { w, h, px } => (*w, *h, px, 3),
        }
    }
}

/// A texture as the painter reads it: its sizes checked against its bytes, once.
pub(super) struct Held {
    texture: Texture,
    /// Every pixel of a picture is opaque.
    pub opaque: bool,
    /// Its bytes are enough for its sizes, which are not zero.
    sound: bool,
}

/// What the painter reads of a sound texture: `px` holds at least `w * h * bytes a pixel` bytes, `w` and `h` at least 1.
#[derive(Clone, Copy)]
pub(super) struct Texels<'a> {
    pub w: usize,
    pub h: usize,
    pub px: &'a [u8],
    pub kind: TexelKind,
    pub opaque: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum TexelKind {
    Rgba,
    Gray,
    Plain,
    Lcd,
}

impl Held {
    fn new(texture: Texture) -> Held {
        let (w, h, px, each) = texture.parts();
        // (Sizes past an i32 have no place in the painter's arithmetic, and no memory holds them.)
        let need = u64::from(w).saturating_mul(u64::from(h)).saturating_mul(each as u64);
        let sound = w > 0 && h > 0 && w <= 1 << 20 && h <= 1 << 20 && need <= px.len() as u64;
        let opaque = sound && each == 4 && px[..need as usize].as_chunks::<4>().0.iter().all(|p| p[3] == 255);
        Held { texture, opaque, sound }
    }

    pub fn texels(&self) -> Option<Texels<'_>> {
        if !self.sound {
            return None;
        }
        let (w, h, px, _) = self.texture.parts();
        let kind = match self.texture {
            Texture::Rgba { .. } => TexelKind::Rgba,
            Texture::Gray { .. } => TexelKind::Gray,
            Texture::Plain { .. } => TexelKind::Plain,
            Texture::Lcd { .. } => TexelKind::Lcd,
        };
        Some(Texels { w: w as usize, h: h as usize, px, kind, opaque: self.opaque })
    }
}

/// The textures of a page, by number. A number is never given twice: the painter knows a texture's pixels by it.
#[derive(Default)]
pub struct Textures {
    held: HashMap<u32, Held>,
    last: u32,
    bytes: usize,
}

impl Textures {
    /// Holds a texture and gives its number, never 0. (Past four thousand million of them, nothing more is held.)
    pub fn add(&mut self, texture: Texture) -> u32 {
        let Some(number) = self.last.checked_add(1) else { return u32::MAX };
        self.last = number;
        self.bytes += texture.parts().2.len();
        self.held.insert(number, Held::new(texture));
        number
    }

    // (This and `bytes` are part of what was asked of this module, whether or not the crate reads them.)
    #[allow(dead_code)]
    pub fn get(&self, number: u32) -> Option<&Texture> {
        self.held.get(&number).map(|h| &h.texture)
    }

    pub fn remove(&mut self, number: u32) {
        if let Some(gone) = self.held.remove(&number) {
            self.bytes -= gone.texture.parts().2.len();
        }
    }

    /// The bytes of the pixels held.
    #[allow(dead_code)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub(super) fn texels(&self, number: u32) -> Option<Texels<'_>> {
        self.held.get(&number).and_then(Held::texels)
    }
}
