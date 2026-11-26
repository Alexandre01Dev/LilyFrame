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
/// The largest physical size whose ASCII is rasterized when its face is made (UIFontCache.PrecacheAsciiUpTo).
const PRECACHE_ASCII_UP_TO: f32 = 48.0;

pub struct EngineHost<'a> {
    pub e: &'a Engine,
    pub window: i32,
    pub scale: f32,
    /// Faces by file and physical size (its f32 bits: fractional sizes are faces of their own).
    pub fonts: HashMap<(String, u32), i32>,
    pub glyphs: HashMap<(i32, u32), Option<Glyph>>,
    /// Glyphs at quarter-pixel offsets of their pen (1..3), and whether each face is drawn corrected.
    pub offset_glyphs: HashMap<(i32, u32, i32), Option<Glyph>>,
    /// Grayscale glyphs (a filtered layer's text), by face, character and quarter-pixel offset.
    pub gray_glyphs: HashMap<(i32, u32, i32), Option<Glyph>>,
    pub corrected: HashMap<i32, bool>,
    pub textures: HashMap<String, u32>,
    pub images: ImageStore,
    pub texture_bytes: usize,
    /// The web view module, when the project turned it on: the iframes it shows.
    pub webviews: Option<crate::webview::WebViews>,
    /// Two views drawn each frame (the start-up snapshot over the page starting under it): no face given back, as each
    /// view reports only its own and would give back the other's, made again (its glyphs rasterized again) at once.
    pub keep_fonts: bool,
    /// The faces loaded that the last frames did not draw, since when (`fonts_in_use`).
    unused_since: HashMap<(String, u32), std::time::Instant>,
}

impl<'a> EngineHost<'a> {
    pub fn new(e: &'a Engine, window: i32, scale: f32, images: ImageStore) -> Self {
        Self {
            e,
            window,
            scale,
            fonts: HashMap::new(),
            glyphs: HashMap::new(),
            offset_glyphs: HashMap::new(),
            gray_glyphs: HashMap::new(),
            corrected: HashMap::new(),
            textures: HashMap::new(),
            images,
            texture_bytes: 0,
            webviews: None,
            keep_fonts: false,
            unused_since: HashMap::new(),
        }
    }

    /// The iframes the web view shows now (from a page compiled again): views of those gone or showing something else
    /// end, their textures deleted.
    pub fn set_frames(&mut self, frames: HashMap<usize, crate::webview::FrameInfo>) {
        let (e, window) = (self.e, self.window);
        if let Some(views) = self.webviews.as_mut() {
            // SAFETY: a texture of this window, deleted once.
            views.set_frames(frames, &mut |t| unsafe { (e.texture_delete)(t, window) });
        }
    }

    fn font(&mut self, file: &str, size: f32) -> i32 {
        // Exactly the size times the scale, as the C# host's UIFontCache.Get(path, float): a whole size loads as it
        // always did, a fractional one through font_load_px (the nearest whole size with an engine that lacks it).
        let physical = (size * self.scale).max(1.0);
        let key = (file.to_owned(), physical.to_bits());
        if let Some(&h) = self.fonts.get(&key) {
            return h;
        }
        let name = c(file);
        // SAFETY: the engine is loaded and the window's context is current.
        let handle = unsafe {
            match self.e.optional.font_load_px {
                Some(load_px) if physical != physical.floor() => load_px(name.as_ptr(), physical, self.window),
                _ => (self.e.font_load)(name.as_ptr(), (physical.round_ties_even() as i32).max(1), self.window),
            }
        };
        if handle >= 0 && physical <= PRECACHE_ASCII_UP_TO {
            // FrogUI's CacheCommonCharacters: ASCII rasterized up front, only at a text size (UIFontCache.Get): a
            // heading's face at 210 px would rasterize 95 glyphs, two atlas pages, for the three letters it draws.
            unsafe { (self.e.font_cache_char_range)(handle, 32, 126, self.window) };
        }
        self.fonts.insert(key, handle);
        handle
    }

    /// Whether the engine draws this face corrected (FROG_TEXT_RENDERING=edge): false with an engine without text options.
    fn is_corrected(&mut self, font: i32) -> bool {
        if let Some(&known) = self.corrected.get(&font) {
            return known;
        }
        // SAFETY: a face handle of this engine.
        let corrected = self.e.optional.font_is_corrected.is_some_and(|f| unsafe { f(font) } == 1);
        self.corrected.insert(font, corrected);
        corrected
    }

    /// The glyph at a quarter-pixel offset (1..3) of its pen, in logical pixels (scale 1 only).
    fn offset_glyph(&mut self, font: i32, codepoint: u32, quarter: i32) -> Option<Glyph> {
        if let Some(g) = self.offset_glyphs.get(&(font, codepoint, quarter)) {
            return *g;
        }
        let f = self.e.optional.font_get_glyph_info_subpixel?;
        let (mut tex, mut w, mut h, mut bx, mut by, mut adv) = (0u32, 0, 0, 0, 0, 0);
        let (mut u0, mut v0, mut u1, mut v1) = (0f32, 0f32, 0f32, 0f32);
        // SAFETY: the out pointers are valid.
        let status = unsafe {
            f(font, codepoint, quarter, &mut tex, &mut w, &mut h, &mut bx, &mut by, &mut adv, &mut u0, &mut v0, &mut u1, &mut v1)
        };
        let g = (status >= 0).then(|| Glyph {
            texture: tex,
            width: w as f32,
            height: h as f32,
            bearing_x: bx as f32,
            bearing_y: by as f32,
            uv: Rect::new(u0, v0, u1 - u0, v1 - v0),
        });
        self.offset_glyphs.insert((font, codepoint, quarter), g);
        g
    }

    /// A glyph in grayscale at a quarter-pixel offset (0..3) of its pen, in logical pixels (the C# host's
    /// Font.GetGlyphInfo(c, subpixel, grayscale: true), e7a4bfaa).
    fn gray_glyph(&mut self, font: i32, codepoint: u32, quarter: i32) -> Option<Glyph> {
        if let Some(g) = self.gray_glyphs.get(&(font, codepoint, quarter)) {
            return *g;
        }
        let f = self.e.optional.font_get_glyph_info_variant?;
        let (mut tex, mut w, mut h, mut bx, mut by, mut adv) = (0u32, 0, 0, 0, 0, 0);
        let (mut u0, mut v0, mut u1, mut v1) = (0f32, 0f32, 0f32, 0f32);
        // SAFETY: the out pointers are valid.
        let status = unsafe {
            f(font, codepoint, quarter, crate::engine::FONT_GLYPH_GRAYSCALE, &mut tex, &mut w, &mut h, &mut bx, &mut by, &mut adv, &mut u0, &mut v0, &mut u1, &mut v1)
        };
        let s = self.scale;
        let g = (status >= 0).then(|| Glyph {
            texture: tex,
            width: w as f32 / s,
            height: h as f32 / s,
            bearing_x: bx as f32 / s,
            bearing_y: by as f32 / s,
            uv: Rect::new(u0, v0, u1 - u0, v1 - v0),
        });
        self.gray_glyphs.insert((font, codepoint, quarter), g);
        g
    }

    pub fn upload(&mut self, width: u32, height: u32, rgba: &[u8]) -> u32 {
        // (Its size in 64 bits: a product of two u32 overflows silently in release, F4.)
        let Some(bytes) = (width as usize).checked_mul(height as usize).and_then(|p| p.checked_mul(4)) else { return 0 };
        if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 || rgba.len() < bytes {
            return 0;
        }
        self.texture_bytes += rgba.len();
        // SAFETY: the pixels live through the call.
        unsafe {
            (self.e.texture_create_from_pixels)(rgba.as_ptr(), width as i32, height as i32, 0, GL_RGBA, LINEAR, self.window)
        }
    }
}

/// The last step before the platform's player: `address` checked again (`video::local_file`: an absolute local MP4 or
/// WebM file, not on a share), then given to `open` as the file it names; nothing else reaches `open`.
pub fn open_checked<T>(address: &str, open: impl FnOnce(&str) -> Option<T>) -> Option<T> {
    match lilyframe_host::video::local_file(address) {
        Ok(file) => open(&file.to_string_lossy()),
        Err(why) => {
            eprintln!("video: {address} not opened: {why}");
            None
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

    fn forget_texture(&mut self, key: &str) {
        if let Some(old) = self.textures.remove(key)
            && old != 0
        {
            // SAFETY: a texture this host made; the draw list being made no longer uses it.
            unsafe { (self.e.texture_delete)(old, self.window) };
        }
    }

    fn replace_texture(&mut self, key: &str, width: u32, height: u32, rgba: &[u8]) -> u32 {
        if let Some(old) = self.textures.remove(key)
            && old != 0
        {
            // SAFETY: a texture this host made; the draw list being made no longer uses it.
            unsafe { (self.e.texture_delete)(old, self.window) };
        }
        let t = self.upload(width, height, rgba);
        self.textures.insert(key.to_owned(), t);
        t
    }
}

impl Host for EngineHost<'_> {
    fn fonts_in_use(&mut self, fonts: &[(String, f32)]) {
        if self.keep_fonts {
            return;
        }
        let Some(unload) = self.e.optional.font_unload else { return };
        // The keys `font` makes for them.
        let keep: std::collections::HashSet<(String, u32)> =
            fonts.iter().map(|(file, size)| (file.clone(), (size * self.scale).max(1.0).to_bits())).collect();
        // A face given back only after ten seconds without being drawn: one a tooltip or a hover draws now and then was
        // made again each time, its glyphs rasterized again and its atlas page made again.
        let now = std::time::Instant::now();
        self.unused_since.retain(|k, _| !keep.contains(k));
        for k in self.fonts.keys().filter(|k| !keep.contains(*k)) {
            self.unused_since.entry(k.clone()).or_insert(now);
        }
        let gone: Vec<(String, u32)> = self
            .unused_since
            .iter()
            .filter(|(_, since)| now.duration_since(**since) >= std::time::Duration::from_secs(10))
            .map(|(k, _)| k.clone())
            .collect();
        if gone.is_empty() {
            return;
        }
        for key in &gone {
            self.unused_since.remove(key);
        }
        for key in gone {
            if let Some(handle) = self.fonts.remove(&key)
                && handle >= 0
            {
                // SAFETY: a face this host loaded, not drawn from since: the draw list is being made from the fonts kept.
                unsafe { unload(handle, self.window) };
                self.corrected.remove(&handle);
            }
        }
        // The glyphs of the faces given back (a handle may be given again to another face).
        let live: std::collections::HashSet<i32> = self.fonts.values().copied().collect();
        self.glyphs.retain(|(font, _), _| live.contains(font));
        self.offset_glyphs.retain(|(font, _, _), _| live.contains(font));
        self.gray_glyphs.retain(|(font, _, _), _| live.contains(font));
    }

    fn snap(&self, v: f32) -> f32 {
        lilyframe_host::draw::round(v * self.scale) / self.scale
    }

    fn place_glyph(&mut self, font_file: &str, size: f32, codepoint: u32, pen_x: f32) -> Option<(Glyph, f32)> {
        let font = self.font(font_file, size);
        let quarter_pens = self.scale == 1.0 && font >= 0 && self.is_corrected(font);
        if !quarter_pens {
            let g = self.glyph(font_file, size, codepoint)?;
            return Some((g, self.snap(pen_x + g.bearing_x)));
        }
        // Skia's rounding, as the C# host's CachedFont.PlaceGlyph: the pen plus an eighth, its quarter picking one of
        // four rasterisations of the glyph.
        let shifted = pen_x + 0.125;
        let whole = shifted.floor();
        let quarter = (((shifted - whole) * 4.0) as i32).clamp(0, 3);
        let g = if quarter == 0 { self.glyph(font_file, size, codepoint) } else { self.offset_glyph(font, codepoint, quarter) }?;
        Some((g, whole + g.bearing_x))
    }

    fn round_shapes(&self) -> bool {
        // The engine's UI shader draws a rectangle with corners of their own (mode 11: engine_ui_shader_modes 12 or more);
        // FROG_UI_ROUND_SHAPES=0 keeps the decomposition.
        std::env::var("FROG_UI_ROUND_SHAPES").as_deref() != Ok("0")
            && self.e.optional.engine_ui_shader_modes.is_some_and(|modes| unsafe { modes() } >= 12)
    }

    fn cut_shapes(&self) -> bool {
        // A fill less an ellipse, a texture through it or not (mode 12: engine_ui_shader_modes 13 or more).
        self.e.optional.engine_ui_shader_modes.is_some_and(|modes| unsafe { modes() } >= 13)
    }

    fn blurs_layers(&self) -> bool {
        // The engine's UI shader blurs (mode 8: engine_ui_shader_modes 9 or more), as the renderer decides it.
        std::env::var("FROG_UI_FILTER_COMPOSITE").as_deref() != Ok("0")
            && self.e.optional.engine_ui_shader_modes.is_some_and(|modes| unsafe { modes() } >= 9)
    }

    fn place_glyph_variant(&mut self, font_file: &str, size: f32, codepoint: u32, pen_x: f32, grayscale: bool) -> Option<(Glyph, f32)> {
        // In grayscale inside a filtered layer, as Edge draws it (the C# host's CachedFont.PlaceGlyph(c, pen, grayscale));
        // a face not drawn corrected is grayscale already, and an engine without glyph variants gives the glyph itself.
        let font = if grayscale { self.font(font_file, size) } else { -1 };
        if font < 0 || !self.is_corrected(font) || self.e.optional.font_get_glyph_info_variant.is_none() {
            return self.place_glyph(font_file, size, codepoint, pen_x);
        }
        let quarter_pens = self.scale == 1.0;
        let (mut pixel, mut offset) = (0f32, 0i32);
        if quarter_pens {
            let pen = pen_x + 0.125;
            pixel = pen.floor();
            offset = (((pen - pixel) * 4.0) as i32).clamp(0, 3);
        }
        let g = self.gray_glyph(font, codepoint, offset)?;
        Some((g, if quarter_pens { pixel + g.bearing_x } else { self.snap(pen_x + g.bearing_x) }))
    }

    fn text_corrected(&mut self, font_file: &str, size: f32) -> bool {
        let font = self.font(font_file, size);
        font >= 0 && self.is_corrected(font)
    }

    fn texture_is_color(&mut self, texture: u32) -> bool {
        // Asked of the engine each time (a lock and a lookup): a coverage page given back may lend its texture to a colour
        // page later, which a cache would miss.
        // SAFETY: any texture name may be asked.
        texture != 0 && self.e.optional.font_texture_is_color.is_some_and(|f| unsafe { f(texture) } == 1)
    }

    fn glyph(&mut self, font_file: &str, size: f32, codepoint: u32) -> Option<Glyph> {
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
        // Logical pixels, exactly: the glyph is rasterized at the device's scale, so its bitmap and its bearings are
        // whole device pixels (rounding them to logical pixels moved and stretched each glyph by up to a device pixel at
        // 2x: uneven letter spacing). At scale 1 they are whole logical pixels, as before.
        let g = (status == 0).then(|| Glyph {
            texture: tex,
            width: w as f32 / s,
            height: h as f32 / s,
            bearing_x: bx as f32 / s,
            bearing_y: by as f32 / s,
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

    fn image_pending(&self, key: &str) -> bool {
        self.images.pending(key)
    }

    fn forget_image(&mut self, key: &str) {
        for texture in self.images.forget(key) {
            // SAFETY: a texture this host uploaded, drawn from no more (the draw list is being made without it).
            unsafe { (self.e.texture_delete)(texture, self.window) };
        }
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

    fn open_video(&mut self, address: &str, muted: bool, looping: bool, autoplay: bool) -> Option<Box<dyn lilyframe_host::video::VideoPlayer>> {
        // The view gives a file it checked against its page's folder (`video::playable`); its form, its share and its
        // container checked again here, the last step before the platform's player (the video audit's E2, M3).
        open_checked(address, |file| crate::media::open(file, muted, looping, autoplay))
    }

    fn frame_texture(&mut self, node: usize, content: Rect, scale: f32) -> Option<ImageTexture> {
        let mut views = self.webviews.take()?;
        let (e, window) = (self.e, self.window);
        // SAFETY: a texture of this window, deleted once.
        let picture = views.texture(node, content, scale, &mut |w, h, rgba| self.upload(w, h, rgba), &mut |t| unsafe {
            (e.texture_delete)(t, window)
        });
        self.webviews = Some(views);
        picture.map(|(texture, width, height)| ImageTexture { texture, width, height })
    }

    fn frame_pointer(&mut self, node: usize, pointer: &lilyframe_host::Pointer) -> bool {
        self.webviews.as_mut().is_some_and(|w| w.pointer(node, pointer))
    }
}

#[cfg(test)]
mod open_checked_tests {
    /// E2's re-check before the player (its mutant survived the audit's counter-check): only a local MP4 or WebM file
    /// reaches the opener, as the file it names; a URL, a share, a device path, another container never do.
    #[test]
    fn only_a_checked_file_reaches_the_player() {
        let dir = std::env::temp_dir().join(format!("froglight-open-checked-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mp4");
        std::fs::write(&clip, b"\0\0\0\x18ftypisom\0\0\x02\0isomiso2").unwrap();
        std::fs::write(dir.join("riff.mp4"), b"RIFF\0\0\0\x18ftypisomWAVEfmt ").unwrap();
        let clip = clip.to_string_lossy().into_owned();
        let mut given = Vec::new();
        assert!(super::open_checked(&clip, |f| {
            given.push(f.to_string());
            Some(())
        })
        .is_some());
        for refused in [
            "http://127.0.0.1/clip.mp4".to_string(),
            format!("file:///{}", clip.replace('\\', "/")),
            r"\\127.0.0.1\D$\clip.mp4".into(),
            format!(r"\\?\{clip}"),
            "data:/../clip.mp4".into(),
            dir.join("riff.mp4").to_string_lossy().into_owned(),
            dir.join("missing.mp4").to_string_lossy().into_owned(),
        ] {
            assert!(super::open_checked(&refused, |f| {
                given.push(f.to_string());
                Some(())
            })
            .is_none(), "{refused}");
        }
        assert_eq!(given.len(), 1, "{given:?}");
        assert!(given[0].ends_with("clip.mp4"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
