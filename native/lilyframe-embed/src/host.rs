//! What the engine asks of its host while it draws a page: glyphs, images and textures, all in the process's memory, for
//! the software renderer (`paint`); and the clipboard, which is only ever what the application gave or takes.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use lilyframe_host::core;
use lilyframe_host::draw::Rect;
use lilyframe_host::images::ImageStore;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture};

use crate::glyphs::{Faces, MaskKind};
use crate::paint::{self, Texture};
use crate::room::Room;

/// Glyphs kept past the frames that drew them.
const GLYPHS_KEPT: usize = 6000;
/// How long a text the application gave stays there for the user's paste.
const PASTE_FOR: Duration = Duration::from_secs(2);

/// The clipboard between a page and its application: neither reads the system's.
#[derive(Default)]
pub struct Clip {
    /// The text the application gave for the user's paste, and when.
    given: RefCell<Option<(String, Instant)>>,
    /// What the page copied and the application has not been told yet.
    copied: RefCell<Option<String>>,
}

impl Clip {
    pub fn give(&self, text: String) {
        *self.given.borrow_mut() = Some((text, Instant::now()));
    }

    pub fn read(&self) -> Option<String> {
        let mut given = self.given.borrow_mut();
        if given.as_ref().is_some_and(|(_, at)| at.elapsed() > PASTE_FOR) {
            *given = None;
        }
        given.as_ref().map(|(text, _)| text.clone())
    }

    pub fn write(&self, text: &str) {
        *self.copied.borrow_mut() = Some(text.replace('\0', ""));
    }

    pub fn take_copied(&self) -> Option<String> {
        self.copied.borrow_mut().take()
    }
}

/// A glyph as it was made: its face, its size in device pixels, its character, its pen's quarter of a pixel, smoothed.
type GlyphKey = (u32, u32, u32, u8, bool);

struct Kept {
    glyph: Option<Glyph>,
    /// The last frame that drew it.
    drawn: u64,
}

pub struct Drawer {
    /// Device pixels per CSS pixel.
    pub scale: f32,
    pub textures: paint::Textures,
    pub images: ImageStore,
    pub clip: Rc<Clip>,
    keyed: HashMap<String, u32>,
    faces: Faces,
    names: HashMap<String, u32>,
    glyphs: HashMap<GlyphKey, Kept>,
    /// The textures that are colour glyphs.
    colored: HashSet<u32>,
    smooth: bool,
    frame: u64,
    /// What it holds of pictures, among the application's other pages.
    pub room: Room,
}

impl Drawer {
    pub fn new(images: ImageStore, scale: f32, clip: Rc<Clip>) -> Drawer {
        Drawer {
            scale,
            textures: paint::Textures::default(),
            images,
            clip,
            keyed: HashMap::new(),
            faces: Faces::new(),
            names: HashMap::new(),
            glyphs: HashMap::new(),
            colored: HashSet::new(),
            smooth: true,
            frame: 0,
            room: Room::default(),
        }
    }

    pub fn begin_frame(&mut self) {
        self.frame += 1;
        self.smooth = true;
        self.images.begin_frame();
    }

    /// The frame's list is drawn: what it let go is freed, and what it did not show when the pages hold too much. `shadows` gives
    /// back those it did not show.
    pub fn end_frame(&mut self, shadows: impl FnOnce(&mut Drawer)) {
        self.let_go();
        let max = self.room.holds(self.textures.bytes() as u64);
        if max > 0 {
            let before = self.textures.bytes();
            let (gone, bytes) = self.images.release_undrawn(max);
            let (rasters, _) = self.images.release_undrawn_rasters(max.saturating_sub(bytes));
            for texture in gone.into_iter().chain(rasters) {
                self.textures.remove(texture);
            }
            shadows(self);
            let now = self.textures.bytes();
            self.room.gave(before.saturating_sub(now) as u64);
            self.room.holds(now as u64);
        }
        if self.glyphs.len() > GLYPHS_KEPT {
            let (frame, textures, colored) = (self.frame, &mut self.textures, &mut self.colored);
            self.glyphs.retain(|_, k| {
                let stays = k.drawn + 1 >= frame;
                if !stays && let Some(g) = k.glyph.filter(|g| g.texture != 0) {
                    textures.remove(g.texture);
                    colored.remove(&g.texture);
                }
                stays
            });
            self.faces.trim();
        }
    }

    fn let_go(&mut self) {
        for texture in self.images.take_dropped() {
            self.textures.remove(texture);
        }
    }

    fn made(&mut self, font: &str, size: f32, codepoint: u32, quarter: u8) -> Option<Glyph> {
        let px = (size * self.scale).max(1.0);
        if !px.is_finite() {
            return None;
        }
        let face = match self.names.get(font) {
            Some(&n) => n,
            None => {
                let n = self.names.len() as u32;
                self.names.insert(font.to_owned(), n);
                n
            }
        };
        let key = (face, px.to_bits(), codepoint, quarter, self.smooth);
        if let Some(k) = self.glyphs.get_mut(&key) {
            k.drawn = self.frame;
            return k.glyph;
        }
        let s = self.scale;
        let glyph = self.faces.mask(font, px, codepoint, quarter, self.smooth).map(|m| {
            let (w, h, colored) = (m.w, m.h, m.kind == MaskKind::Color);
            let texture = if w == 0 || h == 0 {
                0
            } else {
                self.textures.add(match m.kind {
                    MaskKind::Smooth => Texture::Gray { w, h, px: m.px },
                    MaskKind::Plain => Texture::Plain { w, h, px: m.px },
                    MaskKind::Color => Texture::Rgba { w, h, px: m.px },
                    MaskKind::Lcd => Texture::Lcd { w, h, px: m.px },
                })
            };
            if colored && texture != 0 {
                self.colored.insert(texture);
            }
            Glyph {
                texture,
                width: w as f32 / s,
                height: h as f32 / s,
                bearing_x: m.left as f32 / s,
                bearing_y: m.top as f32 / s,
                uv: Rect::new(0.0, 0.0, 1.0, 1.0),
            }
        });
        self.glyphs.insert(key, Kept { glyph, drawn: self.frame });
        glyph
    }
}

impl Textures for Drawer {
    fn texture(&mut self, key: &str, width: u32, height: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        if let Some(&id) = self.keyed.get(key) {
            return id;
        }
        let id = self.textures.add(Texture::Rgba { w: width, h: height, px: make() });
        self.keyed.insert(key.to_owned(), id);
        id
    }

    fn replace_texture(&mut self, key: &str, width: u32, height: u32, rgba: &[u8]) -> u32 {
        self.forget_texture(key);
        let id = self.textures.add(Texture::Rgba { w: width, h: height, px: rgba.to_vec() });
        self.keyed.insert(key.to_owned(), id);
        id
    }

    fn forget_texture(&mut self, key: &str) {
        if let Some(id) = self.keyed.remove(key) {
            self.textures.remove(id);
        }
    }
}

impl Host for Drawer {
    fn glyph(&mut self, font_file: &str, size: f32, codepoint: u32) -> Option<Glyph> {
        self.made(font_file, size, codepoint, 0)
    }

    /// The pen at the quarter of a device pixel it falls in, as FrogLight's host places it (`EngineHost::quarter_pen`).
    fn place_glyph(&mut self, font_file: &str, size: f32, codepoint: u32, pen_x: f32) -> Option<(Glyph, f32)> {
        let shifted = pen_x * self.scale + 0.125;
        let whole = shifted.floor();
        let quarter = (((shifted - whole) * 4.0) as i32).clamp(0, 3) as u8;
        let g = self.made(font_file, size, codepoint, quarter)?;
        Some((g, whole / self.scale + g.bearing_x))
    }

    fn snap(&self, v: f32) -> f32 {
        lilyframe_host::draw::round(v * self.scale) / self.scale
    }

    fn text_corrected(&mut self, _font_file: &str, _size: f32) -> bool {
        true
    }

    fn texture_is_color(&mut self, texture: u32) -> bool {
        self.colored.contains(&texture)
    }

    fn smooth_text(&mut self, smooth: bool) {
        self.smooth = smooth;
    }

    fn blurs_layers(&self) -> bool {
        true
    }

    fn round_shapes(&self) -> bool {
        true
    }

    fn cut_shapes(&self) -> bool {
        true
    }

    fn round_clips(&self) -> bool {
        true
    }

    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        let textures = &mut self.textures;
        let made =
            self.images.image(key, rounded, shown, &mut |_, w, h, rgba| textures.add(Texture::Rgba { w, h, px: rgba.to_vec() }));
        for texture in self.images.take_dropped() {
            self.textures.remove(texture);
        }
        made
    }

    fn swap_images(&mut self, images: &mut ImageStore) -> bool {
        std::mem::swap(&mut self.images, images);
        true
    }

    fn drop_images(&mut self, mut images: ImageStore) {
        for texture in images.take_textures().into_iter().chain(images.take_dropped()) {
            self.textures.remove(texture);
        }
    }

    fn image_size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.size(key)
    }

    fn image_size_in(&self, address: &str, width: f32, height: f32) -> Option<(f32, f32)> {
        self.images.size_in(address, width, height)
    }

    fn image_pending(&self, key: &str) -> bool {
        self.images.pending(key)
    }

    fn gradients_at_once(&mut self, on: bool) -> Option<u64> {
        self.images.gradients_at_once(on)
    }

    fn image_refused(&mut self, key: &str) -> bool {
        self.images.take_refused(key)
    }

    fn image_stays(&self) -> Option<u64> {
        self.images.stays()
    }

    fn image_again(&mut self, texture: u32, stays: u64) -> bool {
        self.images.again(texture, stays)
    }

    fn forget_image(&mut self, key: &str) {
        for texture in self.images.forget(key) {
            self.textures.remove(texture);
        }
    }

    fn raster_unwanted(&mut self, key: &str) {
        self.images.unwanted(key);
    }

    fn svg_motion_time(&mut self, time: f64) {
        self.images.set_motion_time(time);
    }

    fn svg_moving(&self) -> bool {
        self.images.moving()
    }

    fn images_next_change(&self) -> Option<f64> {
        self.images.next_change()
    }

    fn has_image(&self, key: &str) -> bool {
        self.images.has(key)
    }

    fn is_svg(&self, address: &str) -> bool {
        self.images.is_svg(address)
    }

    fn svg_overflow(&self, address: &str, width: f32, height: f32) -> Option<[f64; 4]> {
        self.images.svg_overflow(address, width, height)
    }

    fn clipboard_set(&mut self, text: &str) {
        self.clip.write(text);
    }

    fn clipboard_get(&mut self) -> Option<String> {
        self.clip.read()
    }

    fn plays_media(&self) -> bool {
        false
    }

    fn text_ahead(&mut self, _font_file: &str, _size: f32, _glyphs: &[core::PaintGlyph], _dx: f32, _smooth: bool) {}
}

#[cfg(test)]
mod room_tests {
    use std::rc::Rc;

    use lilyframe_host::images::ImageStore;
    use lilyframe_host::view::Host;

    use super::{Clip, Drawer};

    /// A page that shows another picture at each frame, and never says which it is done with: what it holds has an end, and what it
    /// shows stays.
    #[test]
    fn a_page_that_lets_go_of_nothing_holds_no_more_than_its_room() {
        const ROOM: u64 = 8 << 20;
        let mut host = Drawer::new(ImageStore::new(Default::default()), 1.0, Rc::new(Clip::default()));
        host.room.most = Some(ROOM);
        let one = 256 * 256 * 4;
        for n in 0..400 {
            host.begin_frame();
            let key = format!("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='256' height='256'><rect width='{n}' height='90'/></svg>|256x256|256x256");
            let shown = host.image(&key, None, (256.0, 256.0)).expect("drawn").texture;
            host.end_frame(|_| {});
            assert!(host.textures.get(shown).is_some(), "frame {n}: what it shows stays");
            assert!(host.textures.bytes() as u64 <= ROOM + one, "frame {n}: {} MB", host.textures.bytes() >> 20);
        }
        // All of it shown at once, and too much: it stays.
        host.begin_frame();
        let all: Vec<u32> = (0..64).map(|n| {
            let key = format!("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='256' height='256'><rect width='{n}' height='30'/></svg>|256x256|256x256");
            host.image(&key, None, (256.0, 256.0)).expect("drawn").texture
        }).collect();
        host.end_frame(|_| {});
        assert!(all.iter().all(|&t| host.textures.get(t).is_some()));
    }
}
