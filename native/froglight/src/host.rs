//! What the view asks of FrogLight: glyphs from the engine's fonts (FreeType, one atlas per face and size, at the
//! window's density), images and arrows as engine textures, the clipboard through GLFW.

use std::collections::HashMap;
use std::ffi::CStr;

use lilyframe_host::draw::Rect;
use lilyframe_host::images::ImageStore;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture};

use crate::engine::{Engine, c};

const GL_RGBA: i32 = 0x1908;
const LINEAR: i32 = 1;

pub struct EngineHost<'a> {
    pub e: &'a Engine,
    pub window: i32,
    pub scale: f32,
    pub fonts: HashMap<(String, i32), i32>,
    pub glyphs: HashMap<(i32, u32), Option<Glyph>>,
    pub textures: HashMap<String, u32>,
    pub images: ImageStore,
    pub texture_bytes: usize,
}

impl<'a> EngineHost<'a> {
    pub fn new(e: &'a Engine, window: i32, scale: f32, images: ImageStore) -> Self {
        Self {
            e,
            window,
            scale,
            fonts: HashMap::new(),
            glyphs: HashMap::new(),
            textures: HashMap::new(),
            images,
            texture_bytes: 0,
        }
    }

    fn font(&mut self, file: &str, size: i32) -> i32 {
        let physical = ((size as f32 * self.scale).round_ties_even() as i32).max(1);
        let key = (file.to_owned(), physical);
        if let Some(&h) = self.fonts.get(&key) {
            return h;
        }
        // SAFETY: the engine is loaded and the window's context is current.
        let handle = unsafe { (self.e.font_load)(c(file).as_ptr(), physical, self.window) };
        if handle >= 0 {
            // FrogUI's CacheCommonCharacters: ASCII rasterized up front.
            unsafe { (self.e.font_cache_char_range)(handle, 32, 126, self.window) };
        }
        self.fonts.insert(key, handle);
        handle
    }

    pub fn upload(&mut self, width: u32, height: u32, rgba: &[u8]) -> u32 {
        if width == 0 || height == 0 || rgba.len() < (width * height * 4) as usize {
            return 0;
        }
        self.texture_bytes += rgba.len();
        // SAFETY: the pixels live through the call.
        unsafe {
            (self.e.texture_create_from_pixels)(rgba.as_ptr(), width as i32, height as i32, 0, GL_RGBA, LINEAR, self.window)
        }
    }
}

impl Textures for EngineHost<'_> {
    fn texture(&mut self, key: &str, width: u32, height: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        if let Some(&t) = self.textures.get(key) {
            return t;
        }
        let rgba = make();
        let t = self.upload(width, height, &rgba);
        self.textures.insert(key.to_owned(), t);
        t
    }
}

impl Host for EngineHost<'_> {
    fn glyph(&mut self, font_file: &str, size: i32, codepoint: u32) -> Option<Glyph> {
        let font = self.font(font_file, size);
        if font < 0 {
            return None;
        }
        if let Some(g) = self.glyphs.get(&(font, codepoint)) {
            return *g;
        }
        let (mut tex, mut w, mut h, mut bx, mut by, mut adv) = (0u32, 0, 0, 0, 0, 0);
        let (mut u0, mut v0, mut u1, mut v1) = (0f32, 0f32, 0f32, 0f32);
        // SAFETY: the out pointers are valid.
        let status = unsafe {
            (self.e.font_get_glyph_info_uv)(
                font, codepoint, &mut tex, &mut w, &mut h, &mut bx, &mut by, &mut adv, &mut u0, &mut v0, &mut u1, &mut v1,
            )
        };
        let s = self.scale;
        // Logical pixels, rounded as FrogUI's CachedFont.ToLogical rounds them.
        let g = (status == 0).then(|| Glyph {
            texture: tex,
            width: (w as f32 / s).round_ties_even(),
            height: (h as f32 / s).round_ties_even(),
            bearing_x: (bx as f32 / s).round_ties_even(),
            bearing_y: (by as f32 / s).round_ties_even(),
            uv: Rect::new(u0, v0, u1 - u0, v1 - v0),
        });
        self.glyphs.insert((font, codepoint), g);
        g
    }

    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        let mut images = std::mem::replace(&mut self.images, ImageStore::new(HashMap::new()));
        let result = images.image(key, rounded, shown, &mut |_, w, h, rgba| self.upload(w, h, rgba));
        self.images = images;
        result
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

    fn clipboard_set(&mut self, text: &str) {
        // SAFETY: the string lives through the call.
        unsafe { (self.e.glfw_set_clipboard)(self.window, c(text).as_ptr()) }
    }

    fn clipboard_get(&mut self) -> Option<String> {
        // SAFETY: GLFW owns the returned string until the next clipboard call; it is copied at once.
        let p = unsafe { (self.e.glfw_get_clipboard)(self.window) };
        (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
    }
}
