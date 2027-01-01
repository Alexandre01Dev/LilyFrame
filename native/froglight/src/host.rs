//! What the view asks of FrogLight: glyphs from the engine's fonts (FreeType, one atlas per face and size, at the
//! window's density), images and arrows as engine textures, the clipboard through GLFW.

use std::collections::HashMap;
use std::ffi::CStr;

use lilyframe_host::draw::Rect;
use lilyframe_host::images::ImageStore;
use lilyframe_host::number_map::IdMap;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, LateSvg, SharedTexture};

use crate::engine::{Engine, c};

const GL_RGBA: i32 = 0x1908;
const LINEAR: i32 = 1;
/// The largest physical size whose ASCII is rasterized when its face is made (UIFontCache.PrecacheAsciiUpTo).
const PRECACHE_ASCII_UP_TO: f32 = 48.0;

/// The glyphs made at one scale: `EngineHost::glyphs`, `offset_glyphs` and `gray_glyphs`.
type KeptGlyphs = (IdMap<(i32, u32), Option<Glyph>>, IdMap<(i32, u32, i32), Option<Glyph>>, IdMap<(i32, u32, i32), Option<Glyph>>);
/// How many zooms' glyphs are kept beside those in use (`page_zoom`).
const KEPT_ZOOMS: usize = 3;

pub struct EngineHost<'a> {
    pub e: &'a Engine,
    pub window: i32,
    pub scale: f32,
    /// Faces by file and physical size (its f32 bits: fractional sizes are faces of their own).
    pub fonts: HashMap<(String, u32), i32>,
    /// Zero-allocation lookup by `&str` file path -> `(physical_bits, handle)` pairs, plus a 1-slot hot run cache.
    fonts_by_file: HashMap<String, Vec<(u32, i32)>>,
    last_font: Option<(String, u32, i32)>,
    /// Per-frame cache of `font_texture_is_color` so drawing thousands of glyphs from 1–2 atlas pages avoids FFI locks.
    color_textures: IdMap<u32, bool>,
    pub glyphs: IdMap<(i32, u32), Option<Glyph>>,
    /// Glyphs at quarter-pixel offsets of their pen (1..3), and whether each face is drawn corrected.
    pub offset_glyphs: IdMap<(i32, u32, i32), Option<Glyph>>,
    /// Grayscale glyphs (a filtered layer's text), by face, character and quarter-pixel offset.
    pub gray_glyphs: IdMap<(i32, u32, i32), Option<Glyph>>,
    /// The scale without `page_zoom`, and the glyphs of the other zooms a window's pages were drawn at, by the scale they
    /// were made for (`KEPT_ZOOMS` at most): a frame of a window at 100 % whose view is at 150 % goes from one to the other
    /// and back, and each time forgot them all.
    unzoomed: f32,
    kept_glyphs: Vec<(u32, KeptGlyphs)>,
    /// The glyphs `text_ahead` was told of and that were never drawn: their fonts, codepoints, quarters and flags.
    ahead: (Vec<i32>, Vec<u32>, Vec<i32>, Vec<i32>),
    pub corrected: IdMap<i32, bool>,
    // Per-channel LCD coverage cannot be represented by one surface alpha.
    grayscale_surface: bool,
    /// The text being drawn is without the system's font smoothing (`Host::smooth_text`).
    unsmoothed: bool,
    pub textures: HashMap<String, u32>,
    /// Those of `textures` that are another device's, by their key: the handle each was opened by (`shared_texture`).
    #[cfg(not(target_os = "macos"))]
    shared: HashMap<String, u64>,
    /// The canvases' pictures that ANGLE drew (`shared_texture`): in none of `textures`.
    #[cfg(target_os = "macos")]
    surfaces: crate::canvas_surfaces::Surfaces,
    pub images: ImageStore,
    pub texture_bytes: usize,
    /// The web view module, when the project turned it on: the iframes it shows.
    pub webviews: Option<crate::webview::WebViews>,
    /// Which view draws now (`FontReporter`). Several views may be drawn each frame (the start-up snapshot over the page
    /// starting under it, the inspector beside the page, an app's WebContentsViews); each reports only its own faces,
    /// and only when they change, so each report is kept under the view that made it and a face is given back only when
    /// none of them draws it. (Before, two views kept every face ever drawn: 743 faces, 300 MB, F12 open on Sources.)
    pub font_reporter: FontReporter,
    /// The faces each view drawn reported last (`fonts_in_use`'s keys).
    font_reports: HashMap<FontReporter, std::collections::HashSet<(String, u32)>>,
    /// The faces loaded that the last frames did not draw, since when (`fonts_in_use`).
    unused_since: HashMap<(String, u32), std::time::Instant>,
    /// When they were last looked at (`give_back_faces`).
    faces_looked: Option<std::time::Instant>,
    /// The faces the engine did not load, each said once (`font`).
    not_loaded: std::collections::HashSet<String>,
    /// Whether a picture that changes at each frame (a gauge's svg) is written into the texture of the one it was, in place
    /// of a texture made and one deleted a frame: for a page host (`--view-out`), whose frames `rewrites` tells apart, for
    /// every window on Windows, and on macOS where the engine writes over a texture (`rewrites_textures`).
    pub reuses_textures: bool,
    /// Whether such a picture is drawn on another thread too, a frame late: a page host's, and on Windows.
    pub draws_late: bool,
    /// How many textures were written over: the same draw list after one is another picture (main.rs `picture_key`).
    pub rewrites: u64,
    /// The frames begun (`begin_frame`).
    frame: u64,
    /// The size of each image's texture and what is known of its tiles, and the textures let go of that the next pictures
    /// of their size take.
    sizes: HashMap<u32, Written>,
    spares: Vec<Spare>,
    /// The sizes of the pictures made in this frame and in the one before, and which frame each was: one let go of is a
    /// spare for the next of its size only where there are such.
    made: Vec<((u32, u32), u64)>,
    /// The videos' textures by key, with their size, and the pass that draws a decoder's picture into them (made at the
    /// first one; None inside where it cannot be: Metal).
    #[cfg(target_os = "macos")]
    films: HashMap<String, (u32, (u32, u32))>,
    #[cfg(target_os = "macos")]
    planes: Option<Option<crate::media::gl::Planes>>,
    /// The same pass on Metal, made at the first one; None inside where the engine shows no surface.
    #[cfg(target_os = "macos")]
    films_on_metal: Option<Option<crate::media::metal::Films>>,
}

/// What was written in an image's texture: its size, and the hashes of its tiles where they were given (`images::tiles`).
struct Written {
    size: (u32, u32),
    tiles: Vec<u64>,
}

/// A texture no image shows any more, since when, and in which frame.
struct Spare {
    texture: u32,
    of: Written,
    since: std::time::Instant,
    frame: u64,
}

/// A face is given back only after this long without being drawn: one a tooltip or a hover draws now and then was made again
/// each time, its glyphs rasterized again and its atlas page made again.
const FACE_FOR: std::time::Duration = std::time::Duration::from_secs(10);
/// Past so many texels of glyphs in the faces drawn no more, the ones left longest ago go after `PASSING_FACE_FOR`. A text
/// under an animated scale is another face at each frame: a film of ours held sixty atlas pages so, 120 MB.
const UNUSED_TEXELS: u64 = 2 * 1024 * 1024;
const PASSING_FACE_FOR: std::time::Duration = std::time::Duration::from_millis(50);
const FACES_LOOKED_EVERY: std::time::Duration = std::time::Duration::from_millis(40);

/// Which of the faces drawn no more are given back: each with how long it has not been drawn, and its glyphs' texels.
fn stale_faces<K>(mut unused: Vec<(K, std::time::Duration, u64)>) -> Vec<K> {
    unused.sort_by_key(|&(_, age, _)| age);
    let mut held = 0;
    unused
        .into_iter()
        .filter_map(|(face, age, texels)| {
            held += texels;
            (age >= FACE_FOR || held > UNUSED_TEXELS && age >= PASSING_FACE_FOR).then_some(face)
        })
        .collect()
}

/// How many spares are kept, of how many pixels in all, and for how long.
const SPARES: usize = 6;
const SPARE_PIXELS: u64 = 6 * 1024 * 1024;
const SPARE_FOR: std::time::Duration = std::time::Duration::from_millis(400);
/// A picture of as many pixels is worth looking for what changed of it.
const TILED: u64 = 256 * 256;

/// What an image's upload changes of its host, the image store borrowed apart.
struct Uploads<'a> {
    e: &'a Engine,
    window: i32,
    bytes: &'a mut usize,
    spares: &'a mut Vec<Spare>,
    made: &'a mut Vec<((u32, u32), u64)>,
    sizes: &'a mut HashMap<u32, Written>,
    rewrites: &'a mut u64,
    frame: u64,
    reuses: bool,
}

impl Uploads<'_> {
    /// An image's pixels, in the texture of one let go of or in a new one.
    /// (`tiles`: its tiles' hashes, or none. Of a texture whose tiles are known, those that changed are written alone.)
    fn put(&mut self, w: u32, h: u32, rgba: &[u8], mut tiles: Vec<u64>) -> u32 {
        use lilyframe_host::images::tiles;
        if self.reuses {
            note_made(self.made, (w, h), self.frame);
        }
        if let Some((texture, before)) = spare_for(self.spares, (w, h), self.frame) {
            // (A large picture that changes: a window's drawing where a line moves is 16 MB, its line a few tiles.)
            if tiles.is_empty() && tiles::wanted() && u64::from(w) * u64::from(h) >= TILED {
                tiles = tiles::hashes(w, h, rgba);
            }
            let parts = tiles::changed(w, h, &before, &tiles);
            if parts.is_some_and(|parts| write_parts(self.e, texture, (w, h), rgba, &parts)) || write_over(self.e, texture, (w, h), rgba) {
                *self.rewrites += 1;
                self.sizes.insert(texture, Written { size: (w, h), tiles });
                return texture;
            }
            // SAFETY: a texture this host uploaded, which nothing shows.
            unsafe { (self.e.texture_delete)(texture, self.window) };
        }
        // (New pixels, perhaps under a name the last list drew: another picture, as `EngineHost::upload` says.)
        *self.rewrites += 1;
        let texture = EngineHost::upload_pixels(self.e, self.window, self.bytes, self.reuses, w, h, rgba);
        // (One reduced to what the GPU takes is not of its picture's size: no other is written over it.)
        if self.reuses && texture != 0 && w.max(h) <= MOST_TEXELS {
            self.sizes.insert(texture, Written { size: (w, h), tiles });
        }
        texture
    }
}

/// The most texels a side of a texture has (GL_MAX_TEXTURE_SIZE on every Mac, Metal's and Direct3D 11's limit).
const MOST_TEXELS: u32 = 16384;

/// A picture with a side longer than the GPU takes, brought down to it, each texel the average of those it stands for:
/// it draws over the same box, its coordinates being shares of its size. (Before, `glTexImage2D` refused it, error 1281,
/// and its box showed nothing: a gradient over a 20,000 px line, a sprite 17,000 px high.)
fn within_texture_limit(width: u32, height: u32, rgba: &[u8], most: u32) -> (u32, u32, Vec<u8>) {
    let (w, h) = (width.min(most), height.min(most));
    let from = |i: u32, to: u32, of: u32| (u64::from(i) * u64::from(of) / u64::from(to)) as usize;
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        let rows = from(y, h, height)..from(y + 1, h, height);
        for x in 0..w {
            let columns = from(x, w, width)..from(x + 1, w, width);
            let mut sum = [0u32; 4];
            for row in rows.clone() {
                let at = row * width as usize * 4;
                for texel in rgba[at + columns.start * 4..at + columns.end * 4].as_chunks::<4>().0 {
                    for (s, c) in sum.iter_mut().zip(texel) {
                        *s += u32::from(*c);
                    }
                }
            }
            let n = (rows.len() * columns.len()) as u32;
            out.extend(sum.map(|s| ((s + n / 2) / n) as u8));
        }
    }
    (w, h, out)
}

/// A picture of `size` made in frame `frame`.
fn note_made(made: &mut Vec<((u32, u32), u64)>, size: (u32, u32), frame: u64) {
    made.retain(|&(of, at)| of != size && at + 1 >= frame);
    made.push((size, frame));
}

/// Whether pictures of `size` are being made. (A drawing that grows is another size at each frame: the ones it was took 24 MB
/// for nothing, up to six of them.)
fn is_made(made: &[((u32, u32), u64)], size: (u32, u32), frame: u64) -> bool {
    made.iter().any(|&(of, at)| of == size && at + 1 >= frame)
}

/// The spare a picture of `size` made in frame `frame` takes: one let go of in an earlier frame (the picture the last one
/// showed may still be on its way to the screen: the oldest first).
fn spare_for(spares: &mut Vec<Spare>, size: (u32, u32), frame: u64) -> Option<(u32, Vec<u64>)> {
    let at = spares.iter().position(|s| s.of.size == size && s.frame < frame)?;
    let spare = spares.remove(at);
    Some((spare.texture, spare.of.tiles))
}

/// Writes the `parts` of `rgba`, a picture of `size`, over the same ones of the texture `texture`, of that size; false where
/// it cannot be done (what is written of it before is written again with the rest).
fn write_parts(e: &Engine, texture: u32, (width, height): (u32, u32), rgba: &[u8], parts: &[lilyframe_host::images::tiles::Part]) -> bool {
    let Some(write) = e.optional.engine_rewrite_texture_part else { return false };
    let row = width as usize * 4;
    parts.iter().all(|&(x, y, w, h)| {
        let from = y as usize * row + x as usize * 4;
        let within = w > 0 && h > 0 && x + w <= width && y + h <= height && from + (h as usize - 1) * row + w as usize * 4 <= rgba.len();
        // SAFETY: the engine's export on its thread, which looks whether the part is within the texture; the rows it reads
        // are within `rgba`, which lives through the call.
        within && unsafe { write(texture, x as i32, y as i32, w as i32, h as i32, rgba[from..].as_ptr(), row as i32) } == 0
    })
}

/// Whether the engine writes over a texture of its own (Metal's do, since they say how far the graphics card is).
#[cfg(target_os = "macos")]
pub fn rewrites_textures(e: &Engine) -> bool {
    e.optional.engine_rewrite_texture.is_some() && crate::canvas_surfaces::Progress::now(e).is_some()
}

/// Writes `rgba` over the texture `texture`, of the same size; false where it cannot be done.
#[cfg(target_os = "macos")]
fn write_over(e: &Engine, texture: u32, (width, height): (u32, u32), rgba: &[u8]) -> bool {
    #[link(name = "OpenGL", kind = "framework")]
    unsafe extern "C" {
        fn glActiveTexture(unit: u32);
        fn glBindTexture(target: u32, id: u32);
        fn glTexSubImage2D(target: u32, level: i32, x: i32, y: i32, w: i32, h: i32, format: u32, kind: u32, pixels: *const u8);
    }
    const GL_TEXTURE0: u32 = 0x84C0;
    const GL_TEXTURE_2D: u32 = 0x0DE1;
    const GL_UNSIGNED_BYTE: u32 = 0x1401;
    if rgba.len() < width as usize * height as usize * 4 {
        return false;
    }
    if !crate::view_surface::gl_current() {
        // SAFETY: the engine's export on its thread, which looks whether the texture is of that size; the pixels, as many
        // as it reads, live through the call.
        return e.optional.engine_rewrite_texture.is_some_and(|write| unsafe { write(texture, width as i32, height as i32, rgba.as_ptr()) } == 0);
    }
    // SAFETY: a context is current; the pixels, as many as the texture's, live through the call. (The binding is left as
    // the engine's own upload leaves it: unit 0, nothing bound.)
    unsafe {
        glActiveTexture(GL_TEXTURE0);
        glBindTexture(GL_TEXTURE_2D, texture);
        glTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, width as i32, height as i32, GL_RGBA as u32, GL_UNSIGNED_BYTE, rgba.as_ptr());
        glBindTexture(GL_TEXTURE_2D, 0);
    }
    true
}

#[cfg(not(target_os = "macos"))]
fn write_over(e: &Engine, texture: u32, (width, height): (u32, u32), rgba: &[u8]) -> bool {
    let whole = (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4)).is_some_and(|n| n <= rgba.len());
    // SAFETY: the engine's export on its thread, which looks whether the texture is of that size; the pixels, as many as it
    // reads, live through the call.
    whole && e.optional.engine_rewrite_texture.is_some_and(|write| unsafe { write(texture, width as i32, height as i32, rgba.as_ptr()) } == 0)
}

/// The variable by which a page's WebGL knows that its canvases' pictures may be textures (lilyframe-webgl's `shared.rs`,
/// which is in the script bridge too, a library of its own).
const SHARES: &str = "LILYFRAME_WEBGL_SHARES";

/// Has this process's canvases give their WebGL pictures as textures, where the engine opens another device's.
pub fn share_canvases(e: &Engine, window: i32) {
    if std::env::var_os("FROGLIGHT_WEBGL_COPIES").is_some() {
        return;
    }
    #[cfg(target_os = "macos")]
    let opens = crate::canvas_surfaces::opens(e, window);
    #[cfg(not(target_os = "macos"))]
    let (opens, _) = (cfg!(windows) && e.optional.engine_open_shared_texture.is_some(), window);
    if opens {
        // (Numbers from the system's generator, as each `RandomState` is made of.)
        let random = || std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), 0u8);
        // SAFETY: Windows's variables, and macOS's, are read and written under a lock of the system's, from any thread.
        unsafe { std::env::set_var(SHARES, format!("{:016x}{:016x}", random(), random())) };
    }
}

/// Windows: an application's WebGL shaders are compiled at its first start alone, and kept beside the engine's own
/// (graphic_angle's stages.rs; those of its package's folder ShaderCache are not compiled at all). Not for the web's pages.
pub fn keep_shaders() {
    #[cfg(all(windows, feature = "webgl"))]
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|p| !p.is_empty()) {
        lilyframe_host::webgl_device::keep_stages(std::path::Path::new(&local).join("FrogEngine").join("ShaderCache"));
    }
}

/// Has the pages' WebGL draw with the engine's graphics device, where it can be lent (Direct3D 11), and not with one of
/// its own; on the engine's thread, before the first page. (FROGLIGHT_WEBGL_DEVICE=own: one of its own.)
pub fn lend_graphics(e: &Engine) {
    #[cfg(all(windows, feature = "webgl"))]
    if let (Some(lend), Some(enter), Some(leave), Some(back)) =
        (e.optional.engine_lend_graphics, e.optional.engine_guest_enter, e.optional.engine_guest_leave, e.optional.engine_graphics_back)
        && std::env::var_os("FROGLIGHT_WEBGL_DEVICE").is_none_or(|v| v != "own")
    {
        // SAFETY: the engine's exports, which is never unloaded, on the thread it draws on.
        unsafe { lilyframe_host::webgl_device::set_lender(lilyframe_host::webgl_device::Lender { lend, enter, leave, back }) };
    }
    #[cfg(not(all(windows, feature = "webgl")))]
    let _ = e;
}

/// Whether the engine's graphics device is in the hands of a page's WebGL: it cannot be let go of.
pub fn graphics_are_lent() -> bool {
    #[cfg(all(windows, feature = "webgl"))]
    return lilyframe_host::webgl_device::is_lent();
    #[cfg(not(all(windows, feature = "webgl")))]
    false
}

fn no_shared_canvases() {
    // SAFETY: as above.
    unsafe { std::env::remove_var(SHARES) };
}

/// The pixels of the atlas pages `glyphs` are on, at device scale `s`: each page once, its size the largest a glyph
/// of it gives (its pixels over its share of the page's texels), at most 16,384 a side.
fn atlas_pixels<'g>(glyphs: impl Iterator<Item = &'g Glyph>, s: f64) -> f64 {
    let mut pages: HashMap<u32, (f64, f64)> = HashMap::new();
    for g in glyphs {
        if g.width <= 0.0 || g.height <= 0.0 || g.uv.w <= 0.0 || g.uv.h <= 0.0 {
            continue;
        }
        let w = (f64::from(g.width) * s / f64::from(g.uv.w)).round().min(16_384.0);
        let h = (f64::from(g.height) * s / f64::from(g.uv.h)).round().min(16_384.0);
        let page = pages.entry(g.texture).or_insert((0.0, 0.0));
        *page = (page.0.max(w), page.1.max(h));
    }
    pages.values().map(|(w, h)| w * h).sum()
}

/// The faces each view drawn reported last, `reported` now `reporter`'s: their union, the faces to keep
/// (`EngineHost::faces_kept`).
fn faces_kept(
    reports: &mut HashMap<FontReporter, std::collections::HashSet<(String, u32)>>,
    reporter: FontReporter,
    reported: std::collections::HashSet<(String, u32)>,
) -> std::collections::HashSet<(String, u32)> {
    let entry = reports.entry(reporter).or_default();
    if reporter == FontReporter::ViewPages {
        entry.extend(reported);
    } else {
        *entry = reported;
    }
    reports.values().flatten().cloned().collect()
}

/// A view that draws with the host's faces in a frame (`EngineHost::font_reporter`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontReporter {
    Page,
    Snapshot,
    ViewPages,
    Inspector,
}

impl<'a> EngineHost<'a> {
    pub fn new(e: &'a Engine, window: i32, scale: f32, images: ImageStore) -> Self {
        Self {
            e,
            window,
            scale,
            fonts: HashMap::new(),
            fonts_by_file: HashMap::new(),
            last_font: None,
            color_textures: IdMap::default(),
            glyphs: IdMap::default(),
            offset_glyphs: IdMap::default(),
            gray_glyphs: IdMap::default(),
            unzoomed: scale,
            kept_glyphs: Vec::new(),
            ahead: Default::default(),
            corrected: IdMap::default(),
            grayscale_surface: crate::win_polish::glass_requested() || crate::app::window_effect().is_some(),
            unsmoothed: false,
            textures: HashMap::new(),
            #[cfg(not(target_os = "macos"))]
            shared: HashMap::new(),
            #[cfg(target_os = "macos")]
            surfaces: Default::default(),
            images,
            texture_bytes: 0,
            webviews: None,
            font_reporter: FontReporter::Page,
            font_reports: HashMap::new(),
            unused_since: HashMap::new(),
            faces_looked: None,
            not_loaded: std::collections::HashSet::new(),
            reuses_textures: false,
            draws_late: false,
            rewrites: 0,
            frame: 0,
            sizes: HashMap::new(),
            spares: Vec::new(),
            made: Vec::new(),
            #[cfg(target_os = "macos")]
            films: HashMap::new(),
            #[cfg(target_os = "macos")]
            planes: None,
            #[cfg(target_os = "macos")]
            films_on_metal: None,
        }
    }

    /// The graphics device is let go of (`engine_suspend_graphics`), and every texture and face made on it with it: all of
    /// them forgotten, each made again when a frame draws it.
    pub fn forget_graphics(&mut self) {
        self.images.begin_frame();
        self.images.trim();
        drop(self.images.take_textures());
        drop(self.images.take_dropped());
        self.textures.clear();
        #[cfg(not(target_os = "macos"))]
        self.shared.clear();
        #[cfg(target_os = "macos")]
        self.surfaces.forget();
        self.texture_bytes = 0;
        self.sizes.clear();
        self.spares.clear();
        self.fonts.clear();
        self.fonts_by_file.clear();
        self.last_font = None;
        self.color_textures.clear();
        self.glyphs.clear();
        self.offset_glyphs.clear();
        self.gray_glyphs.clear();
        self.kept_glyphs.clear();
        self.corrected.clear();
        self.unused_since.clear();
        self.rewrites += 1;
    }

    /// Starts a new frame: marks raster image textures and resets the per-frame font atlas colour-page cache.
    pub fn begin_frame(&mut self) {
        self.images.begin_frame();
        self.color_textures.clear();
        self.frame += 1;
        self.take_dropped();
        if !self.spares.is_empty() {
            self.drop_spares(Some(SPARE_FOR));
        }
        if let Some(unload) = self.e.optional.font_unload {
            self.give_back_faces(std::time::Instant::now(), unload);
        }
    }

    /// The page at rest: no picture comes to take the spare textures, nor to be drawn from the one before.
    pub fn trim_spares(&mut self) {
        self.images.forget_redrawn();
        self.take_dropped();
        self.drop_spares(None);
    }

    /// A frame was given to the graphics card (`render_swap_buffers`).
    pub fn frame_sent(&mut self) {
        #[cfg(target_os = "macos")]
        for texture in self.surfaces.frame_sent(crate::canvas_surfaces::Progress::now(self.e)) {
            // SAFETY: a texture this host made, that no frame draws.
            unsafe { (self.e.texture_delete)(texture, self.window) };
        }
    }

    /// Before the page's scripts draw: the canvases' surfaces that no frame draws any more are theirs again.
    pub fn scripts_draw(&mut self) {
        #[cfg(target_os = "macos")]
        if self.surfaces.waiting()
            && let Some(now) = crate::canvas_surfaces::Progress::now(self.e)
        {
            self.surfaces.finished(now);
        }
    }

    /// Deletes the spare textures kept for longer than `kept` (all of them without it).
    fn drop_spares(&mut self, kept: Option<std::time::Duration>) {
        let (e, window) = (self.e, self.window);
        self.spares.retain(|s| {
            let keep = kept.is_some_and(|k| s.since.elapsed() < k);
            if !keep {
                // SAFETY: a texture this host uploaded, which nothing shows.
                unsafe { (e.texture_delete)(s.texture, window) };
            }
            keep
        });
    }

    /// The textures the page's store let go of, which no frame draws from now on. Asked for after each way a picture is made, each of which
    /// lets some go, and as a frame begins, which does too. (It was after an ordinary image alone: a page whose large svg changes at each
    /// frame, drawn in parts, kept the texture of each of its frames until the page went: 260 MB a second.)
    fn take_dropped(&mut self) {
        for texture in self.images.take_dropped() {
            if !self.images.is_of_a_board(texture) {
                self.let_go(texture);
            }
        }
    }

    /// An image's texture drawn from no more: kept a moment for the next picture of its size, or deleted.
    fn let_go(&mut self, texture: u32) {
        let pixels = |of: &Written| u64::from(of.size.0) * u64::from(of.size.1);
        let of = self.sizes.remove(&texture);
        if let Some(of) = of.filter(|of| self.reuses_textures && pixels(of) <= SPARE_PIXELS && is_made(&self.made, of.size, self.frame)) {
            while self.spares.len() >= SPARES || self.spares.iter().map(|s| pixels(&s.of)).sum::<u64>() + pixels(&of) > SPARE_PIXELS {
                let oldest = self.spares.remove(0);
                // SAFETY: as below.
                unsafe { (self.e.texture_delete)(oldest.texture, self.window) };
            }
            self.spares.push(Spare { texture, of, since: std::time::Instant::now(), frame: self.frame });
            return;
        }
        // SAFETY: a texture this host uploaded, drawn from no more.
        unsafe { (self.e.texture_delete)(texture, self.window) };
    }

    /// Updates the device/raster scale, invalidating logical-scaled `Glyph` entries when the scale changes (e.g. moving a
    /// window between a 2x Retina display and a 1x external monitor, or changing pinch-zoom raster scale).
    pub fn set_scale(&mut self, scale: f32) {
        self.unzoomed = scale;
        if scale.to_bits() != self.scale.to_bits() {
            self.scale = scale;
            self.last_font = None;
            self.color_textures.clear();
            self.glyphs.clear();
            self.offset_glyphs.clear();
            self.gray_glyphs.clear();
            self.kept_glyphs.clear();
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
        let bits = physical.to_bits();
        if let Some((ref last_file, last_bits, handle)) = self.last_font
            && last_bits == bits
            && last_file == file
        {
            return handle;
        }
        if let Some(sizes) = self.fonts_by_file.get(file)
            && let Some(&(_, handle)) = sizes.iter().find(|&&(b, _)| b == bits)
        {
            match &mut self.last_font {
                Some((last_file, last_bits, last_h)) => {
                    last_file.clear();
                    last_file.push_str(file);
                    *last_bits = bits;
                    *last_h = handle;
                }
                None => self.last_font = Some((file.to_owned(), bits, handle)),
            }
            return handle;
        }
        let (e, window) = (self.e, self.window);
        let handle = load_face(file, |name| {
            let name = c(name);
            // SAFETY: the engine is loaded and the window's context is current.
            unsafe {
                match e.optional.font_load_px {
                    Some(load_px) if physical != physical.floor() => load_px(name.as_ptr(), physical, window),
                    _ => (e.font_load)(name.as_ptr(), (physical.round_ties_even() as i32).max(1), window),
                }
            }
        });
        // Said once a face: its text is not drawn (its room is kept: the page was measured from the file).
        if let Some(said) = said_once(handle, file, &mut self.not_loaded) {
            eprintln!("froglight: {said}");
        }
        if handle >= 0 && self.font_reporter != FontReporter::Snapshot && physical <= PRECACHE_ASCII_UP_TO
            && !self.fonts_by_file.contains_key(file)
            && (!cfg!(any(target_os = "macos", windows)) || std::env::var_os("FROGLIGHT_PRECACHE_ASCII").is_some_and(|v| v == "1"))
        {
            // On macOS and Windows every new face (including symbol fonts) otherwise rasterizes
            // 95 characters before presenting (8 ms of a page's first picture on Windows, most of them at a pen's whole
            // pixel, where a text rarely has them). Populate the atlas on actual draws.
            // A launch preview only needs its visible glyphs. It may include whole icon fonts.
            // Warm the first size only. During zoom rasterize additional sizes on demand.
            // FrogUI's CacheCommonCharacters: ASCII rasterized up front, only at a text size (UIFontCache.Get): a
            // heading's face at 210 px would rasterize 95 glyphs, two atlas pages, for the three letters it draws.
            unsafe { (self.e.font_cache_char_range)(handle, 32, 126, self.window) };
        }
        let owned = file.to_owned();
        self.fonts.insert((owned.clone(), bits), handle);
        self.fonts_by_file.entry(owned.clone()).or_default().push((bits, handle));
        self.last_font = Some((owned, bits, handle));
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

    /// The glyph at a quarter-pixel offset (1..3) of its pen, in logical pixels.
    fn offset_glyph(&mut self, font: i32, codepoint: u32, quarter: i32) -> Option<Glyph> {
        if let Some(g) = self.offset_glyphs.get(&(font, codepoint, quarter)) {
            return *g;
        }
        let f = self.e.optional.font_get_glyph_info_subpixel?;
        let (mut tex, mut w, mut h, mut bx, mut by) = (0u32, 0, 0, 0, 0);
        let (mut u0, mut v0, mut u1, mut v1) = (0f32, 0f32, 0f32, 0f32);
        // SAFETY: the out pointers are valid.
        let status = unsafe {
            f(font, codepoint, quarter, &mut tex, &mut w, &mut h, &mut bx, &mut by, std::ptr::null_mut(), &mut u0, &mut v0, &mut u1, &mut v1)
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
        self.offset_glyphs.insert((font, codepoint, quarter), g);
        g
    }

    /// A glyph in grayscale (FONT_GLYPH_GRAYSCALE) or without the system's smoothing (FONT_GLYPH_UNSMOOTHED) at a
    /// quarter-pixel offset (0..3) of its pen, in logical pixels (the C# host's Font.GetGlyphInfo(c, subpixel,
    /// grayscale: true), e7a4bfaa).
    fn variant_glyph(&mut self, font: i32, codepoint: u32, quarter: i32, flags: i32) -> Option<Glyph> {
        let variant = quarter | flags << 2;
        if let Some(g) = self.gray_glyphs.get(&(font, codepoint, variant)) {
            return *g;
        }
        let f = self.e.optional.font_get_glyph_info_variant?;
        let (mut tex, mut w, mut h, mut bx, mut by) = (0u32, 0, 0, 0, 0);
        let (mut u0, mut v0, mut u1, mut v1) = (0f32, 0f32, 0f32, 0f32);
        // SAFETY: the out pointers are valid.
        let status = unsafe {
            f(font, codepoint, quarter, flags, &mut tex, &mut w, &mut h, &mut bx, &mut by, std::ptr::null_mut(), &mut u0, &mut v0, &mut u1, &mut v1)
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
        self.gray_glyphs.insert((font, codepoint, variant), g);
        g
    }

    fn glyph_of_font(&mut self, font: i32, codepoint: u32) -> Option<Glyph> {
        if font < 0 {
            return None;
        }
        if let Some(g) = self.glyphs.get(&(font, codepoint)) {
            return *g;
        }
        let (mut tex, mut w, mut h, mut bx, mut by) = (0u32, 0, 0, 0, 0);
        let (mut u0, mut v0, mut u1, mut v1) = (0f32, 0f32, 0f32, 0f32);
        // SAFETY: the out pointers are valid.
        let status = unsafe {
            (self.e.font_get_glyph_info_uv)(
                font, codepoint, &mut tex, &mut w, &mut h, &mut bx, &mut by, std::ptr::null_mut(), &mut u0, &mut v0, &mut u1, &mut v1,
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

    fn place_glyph_of(&mut self, font: i32, codepoint: u32, pen_x: f32) -> Option<(Glyph, f32)> {
        if font < 0 || !self.is_corrected(font) {
            let g = self.glyph_of_font(font, codepoint)?;
            return Some((g, self.snap(pen_x + g.bearing_x)));
        }
        let (whole, quarter) = self.quarter_pen(pen_x);
        let g = self.glyph_at(font, codepoint, quarter)?;
        Some((g, whole + g.bearing_x))
    }

    /// Skia's rounding, as the C# host's CachedFont.PlaceGlyph, on the device's pixels whatever their density: the pen plus
    /// an eighth of one, its quarter picking one of four rasterisations of the glyph. (Whole device pixels at 2x moved each
    /// letter by up to a quarter of a CSS pixel from where Chromium draws it.) The whole one in logical pixels.
    fn quarter_pen(&self, pen_x: f32) -> (f32, i32) {
        let shifted = pen_x * self.scale + 0.125;
        let whole = shifted.floor();
        (whole / self.scale, (((shifted - whole) * 4.0) as i32).clamp(0, 3))
    }

    /// The glyph at a quarter-pixel offset (0..3), as the text being drawn wants it (`Host::smooth_text`).
    fn glyph_at(&mut self, font: i32, codepoint: u32, quarter: i32) -> Option<Glyph> {
        if self.unsmoothed && self.is_corrected(font) && let Some(g) = self.variant_glyph(font, codepoint, quarter, crate::engine::FONT_GLYPH_UNSMOOTHED) {
            return Some(g);
        }
        if quarter == 0 { self.glyph_of_font(font, codepoint) } else { self.offset_glyph(font, codepoint, quarter) }
    }

    pub fn upload(&mut self, width: u32, height: u32, rgba: &[u8]) -> u32 {
        // New pixels are another picture, even under the name of a texture the last list drew: OpenGL (a page host's
        // renderer) gives a deleted texture's name to the next one made. A WebGL canvas's picture, replaced at each of
        // its frames, came back under its name, the list was the same, and the frame was not drawn again (main.rs
        // `picture_key`): the page animated at 60 frames a second behind the first picture shown, a black one.
        self.rewrites += 1;
        Self::upload_pixels(self.e, self.window, &mut self.texture_bytes, self.reuses_textures, width, height, rgba)
    }

    /// (`own`: a page host's, whose one OpenGL context is current.)
    fn upload_pixels(e: &Engine, window: i32, texture_bytes: &mut usize, own: bool, width: u32, height: u32, rgba: &[u8]) -> u32 {
        // (Its size in 64 bits: a product of two u32 overflows silently in release, F4.)
        let Some(bytes) = (width as usize).checked_mul(height as usize).and_then(|p| p.checked_mul(4)) else { return 0 };
        if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 || rgba.len() < bytes {
            return 0;
        }
        let reduced;
        let (width, height, rgba) = if width.max(height) > MOST_TEXELS {
            reduced = within_texture_limit(width, height, rgba, MOST_TEXELS);
            (reduced.0, reduced.1, &reduced.2[..])
        } else {
            (width, height, rgba)
        };
        *texture_bytes += rgba.len();
        if own
            && rgba.len() > WHOLE_BYTES
            && let Some(register) = e.optional.texture_register_external
            && let Some(texture) = upload_in_bands((width, height), rgba)
        {
            // SAFETY: a texture just made in the engine's context, given to it: `texture_delete` deletes it as its own.
            unsafe { register(texture, width as i32, height as i32, 0, 1) };
            return texture;
        }
        // SAFETY: the pixels live through the call.
        unsafe {
            (e.texture_create_from_pixels)(rgba.as_ptr(), width as i32, height as i32, 0, GL_RGBA, LINEAR, window)
        }
    }
}

/// A picture of more bytes than this goes to OpenGL in bands of `BAND_BYTES`. Past 16 MB in one call, macOS's driver
/// copies the pixels into a buffer of twice their size it keeps for good, the texture deleted or not: 34 MB for a
/// page's gradient of 2560 by 2071 pixels. In bands none is made, and the upload takes 7 ms where it took 18.
const WHOLE_BYTES: usize = 8 << 20;
const BAND_BYTES: usize = 1 << 20;

/// The rows of each band of a picture `size`: where it starts, and how many.
fn bands((width, height): (u32, u32)) -> impl Iterator<Item = (u32, u32)> {
    let rows = (BAND_BYTES / (width as usize * 4).max(1)).max(1) as u32;
    (0..height).step_by(rows as usize).map(move |y| (y, rows.min(height - y)))
}

/// `rgba` in a new texture, band by band, as the engine's own upload makes it (linear, repeated); None where OpenGL is
/// not what draws, or has no room for it.
#[cfg(target_os = "macos")]
fn upload_in_bands((width, height): (u32, u32), rgba: &[u8]) -> Option<u32> {
    #[link(name = "OpenGL", kind = "framework")]
    unsafe extern "C" {
        fn glActiveTexture(unit: u32);
        fn glBindTexture(target: u32, id: u32);
        fn glDeleteTextures(n: i32, ids: *const u32);
        fn glGenTextures(n: i32, ids: *mut u32);
        fn glGetError() -> u32;
        fn glTexImage2D(target: u32, level: i32, inner: i32, w: i32, h: i32, border: i32, format: u32, kind: u32, pixels: *const u8);
        fn glTexParameteri(target: u32, name: u32, value: i32);
        fn glTexSubImage2D(target: u32, level: i32, x: i32, y: i32, w: i32, h: i32, format: u32, kind: u32, pixels: *const u8);
    }
    const GL_TEXTURE0: u32 = 0x84C0;
    const GL_TEXTURE_2D: u32 = 0x0DE1;
    const GL_UNSIGNED_BYTE: u32 = 0x1401;
    /// GL_TEXTURE_MAG_FILTER and _MIN_FILTER, GL_LINEAR; GL_TEXTURE_WRAP_S and _T, GL_REPEAT.
    const PARAMETERS: [(u32, i32); 4] = [(0x2800, 0x2601), (0x2801, 0x2601), (0x2802, 0x2901), (0x2803, 0x2901)];
    let row = width as usize * 4;
    if !crate::view_surface::gl_current() || rgba.len() < row * height as usize {
        return None;
    }
    let mut texture = 0u32;
    // SAFETY: a context is current; each band's pixels are within `rgba`, which lives through the calls. (The binding is
    // left as the engine's own upload leaves it: unit 0, nothing bound.)
    unsafe {
        while glGetError() != 0 {}
        glGenTextures(1, &mut texture);
        glActiveTexture(GL_TEXTURE0);
        glBindTexture(GL_TEXTURE_2D, texture);
        for (name, value) in PARAMETERS {
            glTexParameteri(GL_TEXTURE_2D, name, value);
        }
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, width as i32, height as i32, 0, GL_RGBA as u32, GL_UNSIGNED_BYTE, std::ptr::null());
        for (y, rows) in bands((width, height)) {
            glTexSubImage2D(GL_TEXTURE_2D, 0, 0, y as i32, width as i32, rows as i32, GL_RGBA as u32, GL_UNSIGNED_BYTE, rgba[y as usize * row..].as_ptr());
        }
        glBindTexture(GL_TEXTURE_2D, 0);
        if glGetError() != 0 {
            glDeleteTextures(1, &texture);
            return None;
        }
    }
    (texture != 0).then_some(texture)
}

#[cfg(not(target_os = "macos"))]
fn upload_in_bands(_: (u32, u32), _: &[u8]) -> Option<u32> {
    None
}

/// What FROG_UI_ROUND_SHAPES, FROG_UI_ROUND_CLIPS and FROG_UI_FILTER_COMPOSITE leave on (`0` turns one off). Asked of the
/// environment once: every frame wants them, several times.
struct Switches {
    round_shapes: bool,
    round_clips: bool,
    filter_composite: bool,
}

fn switches() -> &'static Switches {
    static ALL: std::sync::OnceLock<Switches> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let on = |name: &str| std::env::var(name).as_deref() != Ok("0");
        Switches {
            round_shapes: on("FROG_UI_ROUND_SHAPES"),
            round_clips: on("FROG_UI_ROUND_CLIPS"),
            filter_composite: on("FROG_UI_FILTER_COMPOSITE"),
        }
    })
}

/// FROGLIGHT_TRACE_UPLOADS: each texture a page's image puts on the GPU, with its size and key, on stderr.
fn trace_uploads() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("FROGLIGHT_TRACE_UPLOADS").is_some_and(|v| v != "0"))
}

/// The file and the index of a collection's face named "file#index", as the compilers name one
/// (C:\Windows\Fonts\cambria.ttc#0 is Cambria, #1 Cambria Math) and as `truetype::split_face` and the engine's
/// `faceFile` (FrogEngine-CPP engine_font.cpp) read it: one to four digits after the last '#'. None for a file, whole.
fn collection_face(face: &str) -> Option<(&str, usize)> {
    let (file, index) = lilyframe_host::truetype::split_face(face);
    (file.len() < face.len()).then(|| (&face[..file.len()], index))
}

/// Loads a face as it is named, through `load` (the engine's font_load or font_load_px: a handle, negative when
/// nothing was loaded). A collection's first face the engine refuses under its name, "file#0", is asked for again by
/// its file alone. An engine built before faces of collections (FrogEngine-CPP before f276ccd, 2026-11-24) takes the
/// name whole for a file's, which is not there, and drew none of the text in Cambria, MS Gothic, SimSun, Microsoft
/// YaHei or Yu Gothic; given the file, it opens it at face 0 (FreeType: FT_New_Face(file, 0, …), where sfnt_init_face
/// seeks to ttc_header.offsets[0], freetype/src/sfnt/sfobjs.c; DirectWrite: CreateFontFace(…, 0, …)), the face that
/// was named. A later face ("file#1") is never the file's first one: it stays not loaded, and `font` says so.
fn load_face(face: &str, mut load: impl FnMut(&str) -> i32) -> i32 {
    let handle = load(face);
    match collection_face(face) {
        Some((file, 0)) if handle < 0 => load(file),
        _ => handle,
    }
}

/// What is said on stderr of a face loaded or not (`handle`), once a name: the message the first time the engine refuses
/// a face, None after (another size of the same face, another frame), None for a face loaded and for no face. `said`
/// keeps the names already said (one entry a distinct name the page gives). The audit of cambria-collection's B1: the
/// "once" had no test.
fn said_once(handle: i32, face: &str, said: &mut std::collections::HashSet<String>) -> Option<String> {
    (handle < 0 && !face.is_empty() && said.insert(face.to_owned())).then(|| not_loaded(face))
}

/// What is said of a face the engine did not load, its name made printable (`files::printable`: a line break or a
/// terminal's escape in a name the page gave does not forge a line, B2).
fn not_loaded(face: &str) -> String {
    let face = &lilyframe_host::files::printable(face);
    match collection_face(face) {
        Some((_, index)) if index > 0 => format!(
            "the engine does not load the font {face}: its text is not drawn (face {index} of a collection: an engine that reads \"file#index\", FrogEngine-CPP f276ccd on, is needed; FROG_ENGINE names the engine to load)"
        ),
        _ => format!("the engine does not load the font {face}: its text is not drawn"),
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
        if trace_uploads() {
            eprintln!("upload: texture {width}x{height} {}", key.chars().take(120).collect::<String>());
        }
        let t = self.upload(width, height, &rgba);
        self.textures.insert(key.to_owned(), t);
        t
    }

    fn forget_texture(&mut self, key: &str) {
        #[cfg(target_os = "macos")]
        if let Some((texture, _)) = self.films.remove(key) {
            crate::media::gl::delete(texture);
        }
        #[cfg(target_os = "macos")]
        if let Some(films) = self.films_on_metal.as_mut().and_then(Option::as_mut) {
            films.forget(key);
        }
        #[cfg(target_os = "macos")]
        self.surfaces.leave(key, true);
        if let Some(old) = self.textures.remove(key)
            && old != 0
        {
            // SAFETY: a texture this host made; the draw list being made no longer uses it.
            unsafe { (self.e.texture_delete)(old, self.window) };
        }
    }

    fn replace_texture(&mut self, key: &str, width: u32, height: u32, rgba: &[u8]) -> u32 {
        // (Another device's was in none of `textures`.)
        #[cfg(target_os = "macos")]
        let foreign = {
            self.surfaces.leave(key, true);
            !self.reuses_textures || crate::view_surface::gl_current()
        };
        #[cfg(not(target_os = "macos"))]
        let foreign = self.shared.remove(key).is_some();
        // (Direct3D: over the ones it shows, where a texture made and one deleted a frame cost 1.5 ms of a canvas of 610 px.
        // Metal: a canvas of the window's size was held seven times, three textures with their staging buffers and its own.)
        #[cfg(any(windows, target_os = "macos"))]
        if !foreign
            && let Some(&texture) = self.textures.get(key)
            && write_over(self.e, texture, (width, height), rgba)
        {
            self.rewrites += 1;
            return texture;
        }
        let _ = foreign;
        if let Some(old) = self.textures.remove(key)
            && old != 0
        {
            // SAFETY: a texture this host made; the draw list being made no longer uses it.
            unsafe { (self.e.texture_delete)(old, self.window) };
        }
        if trace_uploads() {
            eprintln!("upload: replaced {width}x{height} {}", key.chars().take(120).collect::<String>());
        }
        let t = self.upload(width, height, rgba);
        self.textures.insert(key.to_owned(), t);
        t
    }
}

impl EngineHost<'_> {
    /// The images of a page that is gone, in a window that goes on: none, their textures deleted.
    pub fn let_go_images(&mut self) {
        let mut none = ImageStore::new(Default::default());
        none.displayed = self.images.displayed;
        let gone = std::mem::replace(&mut self.images, none);
        Host::drop_images(self, gone);
    }

    /// Gives the faces back to the engine (their atlas pages with them) and forgets their glyphs.
    fn unload_faces(&mut self, gone: Vec<(String, u32)>, unload: unsafe extern "C" fn(i32, i32)) {
        if gone.is_empty() {
            return;
        }
        for key in &gone {
            self.unused_since.remove(key);
        }
        for key in gone {
            if let Some(sizes) = self.fonts_by_file.get_mut(&key.0) {
                sizes.retain(|&(b, _)| b != key.1);
                if sizes.is_empty() {
                    self.fonts_by_file.remove(&key.0);
                }
            }
            if let Some(handle) = self.fonts.remove(&key)
                && handle >= 0
            {
                // SAFETY: a face this host loaded, not drawn from since: the draw list is being made from the fonts kept.
                unsafe { unload(handle, self.window) };
                self.corrected.remove(&handle);
            }
        }
        self.last_font = None;
        self.color_textures.clear();
        // The glyphs of the faces given back (a handle may be given again to another face).
        let live: std::collections::HashSet<i32> = self.fonts.values().copied().collect();
        self.glyphs.retain(|(font, _), _| live.contains(font));
        self.offset_glyphs.retain(|(font, _, _), _| live.contains(font));
        self.gray_glyphs.retain(|(font, _, _), _| live.contains(font));
        for (_, (plain, offset, gray)) in &mut self.kept_glyphs {
            plain.retain(|(font, _), _| live.contains(font));
            offset.retain(|(font, _, _), _| live.contains(font));
            gray.retain(|(font, _, _), _| live.contains(font));
        }
    }

    /// What the glyphs rasterized hold in the engine's atlases, for the memory budget: the atlas pages they are on, each
    /// counted whole once, four bytes a pixel (the engine reports no atlas size: a page's is a glyph's pixels over its
    /// share of the page's texels); at least the glyphs' own pixels. (The glyphs alone said 0.3 MB of 5.25 MB of pages.)
    pub fn glyph_bytes(&self) -> u64 {
        let s = f64::from(self.scale.max(1.0));
        let all = || self.glyphs.values().chain(self.offset_glyphs.values()).chain(self.gray_glyphs.values()).flatten();
        let px = |g: &Glyph| (f64::from(g.width) * s).ceil() * (f64::from(g.height) * s).ceil();
        let glyphs: f64 = all().map(px).sum();
        (atlas_pixels(all(), s).max(glyphs) * 4.0) as u64
    }

    /// The faces to keep after `reported`, the faces the view drawing now reported: those of every view drawn, as each
    /// reported them last (kept with one view too: the page's are known when the inspector opens). The WebContentsViews'
    /// pages report under one name, so theirs add up while they are shown.
    fn faces_kept(&mut self, reported: std::collections::HashSet<(String, u32)>) -> std::collections::HashSet<(String, u32)> {
        faces_kept(&mut self.font_reports, self.font_reporter, reported)
    }

    /// The views drawn in this frame: the reports of the others forgotten (their faces given back ten seconds on, as
    /// any face no view draws).
    pub fn font_reporters_drawn(&mut self, drawn: &[FontReporter]) {
        self.font_reports.retain(|r, _| drawn.contains(r));
    }

    /// The faces not drawn for a while given back (`stale_faces`), looked at a few times a second.
    fn give_back_faces(&mut self, now: std::time::Instant, unload: unsafe extern "C" fn(i32, i32)) {
        if self.unused_since.is_empty() || self.faces_looked.is_some_and(|t| now.duration_since(t) < FACES_LOOKED_EVERY) {
            return;
        }
        self.faces_looked = Some(now);
        let mut texels: HashMap<i32, u64> = self.unused_since.keys().filter_map(|k| Some((*self.fonts.get(k)?, 0))).collect();
        let s = f64::from(self.scale.max(1.0));
        let all = self.glyphs.iter().map(|((f, _), g)| (f, g)).chain(self.offset_glyphs.iter().map(|((f, ..), g)| (f, g)));
        for (font, g) in all.chain(self.gray_glyphs.iter().map(|((f, ..), g)| (f, g))) {
            if let (Some(sum), Some(g)) = (texels.get_mut(font), g) {
                *sum += ((f64::from(g.width) * s).ceil() * (f64::from(g.height) * s).ceil()) as u64;
            }
        }
        let unused: Vec<_> = self
            .unused_since
            .iter()
            .map(|(k, &since)| (k.clone(), now.duration_since(since), self.fonts.get(k).and_then(|f| texels.get(f)).copied().unwrap_or(0)))
            .collect();
        self.unload_faces(stale_faces(unused), unload);
    }

    /// The page at rest: the faces drawn no more go without waiting for another frame to look at them (a text that grew
    /// left one for each of its sizes, and no frame after its last).
    pub fn trim_faces(&mut self) {
        if let Some(unload) = self.e.optional.font_unload {
            self.faces_looked = None;
            self.give_back_faces(std::time::Instant::now(), unload);
        }
    }

    /// The memory budget's releaser: the faces the last frames did not draw given back now, without the ten seconds
    /// `fonts_in_use` waits (they are loaded and rasterized again when drawn). Returns the glyph bytes given back.
    pub fn release_unused_faces(&mut self) -> u64 {
        let Some(unload) = self.e.optional.font_unload else { return 0 };
        let before = self.glyph_bytes();
        let gone: Vec<(String, u32)> = self.unused_since.keys().cloned().collect();
        self.unload_faces(gone, unload);
        before.saturating_sub(self.glyph_bytes())
    }

    /// The memory budget's releaser: the textures of images no frame drew since the last began, deleted (made again
    /// when drawn). Returns their bytes.
    pub fn release_undrawn_images(&mut self, max: u64) -> u64 {
        let (textures, bytes) = self.images.release_undrawn(max);
        self.drop_spares(None);
        self.delete_undrawn(textures);
        bytes
    }

    /// The same of the pages' pictures, at a warning of the system (each is decoded again when drawn).
    pub fn release_undrawn_rasters(&mut self, max: u64) -> u64 {
        let (textures, bytes) = self.images.release_undrawn_rasters(max);
        self.delete_undrawn(textures);
        bytes
    }

    fn delete_undrawn(&mut self, textures: Vec<u32>) {
        for texture in textures {
            self.sizes.remove(&texture);
            if self.images.is_of_a_board(texture) {
                continue;
            }
            // SAFETY: a texture this host uploaded, not drawn in the last frame (its list no longer names it).
            unsafe { (self.e.texture_delete)(texture, self.window) };
        }
    }
}

#[cfg(target_os = "macos")]
impl EngineHost<'_> {
    /// The texture of a surface of this process, the picture under `key` from now on; `changed`: drawn again since it was
    /// last shown. None where the engine opens none.
    fn show_surface(&mut self, key: &str, size: (u32, u32), given: &SharedTexture, changed: bool) -> Option<u32> {
        // (Its pixels, when it was shown by them before.)
        if let Some(old) = self.textures.remove(key) {
            // SAFETY: a texture this host made; the draw list being made no longer uses it.
            unsafe { (self.e.texture_delete)(old, self.window) };
        }
        let e = self.e;
        let texture = self.surfaces.show(key, size, given, || crate::canvas_surfaces::open(e, given.handle, size))?;
        if changed {
            // (The same texture, another picture: the frame is drawn, as `upload` says.)
            self.rewrites += 1;
            if let Some(wait) = self.e.optional.engine_wait_shared_event {
                // SAFETY: the engine's export on its thread; an event that lives as long as the process, and that reaches
                // the value whatever happens (graphic-angle's `event.rs`, media/metal.rs).
                unsafe { wait(given.ready.0 as *mut std::ffi::c_void, given.ready.1) };
            }
        }
        Some(texture)
    }
}

impl Host for EngineHost<'_> {
    #[cfg(target_os = "macos")]
    fn shared_texture(&mut self, key: &str, width: u32, height: u32, given: &SharedTexture, changed: bool) -> u32 {
        self.show_surface(key, (width, height), given, changed).unwrap_or_else(|| {
            // (Its pixels from the next one on.)
            no_shared_canvases();
            0
        })
    }

    #[cfg(target_os = "macos")]
    fn foreign_texture(&mut self, key: &str, width: u32, height: u32, given: &SharedTexture, changed: bool) -> u32 {
        self.show_surface(key, (width, height), given, changed).unwrap_or(0)
    }

    #[cfg(not(target_os = "macos"))]
    fn shared_texture(&mut self, key: &str, width: u32, height: u32, given: &SharedTexture, changed: bool) -> u32 {
        let handle = given.handle;
        if changed {
            // (The same texture, another picture: the frame is drawn, as `upload` says.)
            self.rewrites += 1;
        }
        if self.shared.get(key) == Some(&handle)
            && let Some(&texture) = self.textures.get(key)
        {
            return texture;
        }
        if let Some(old) = self.textures.remove(key) {
            // SAFETY: a texture this host made; the draw list being made no longer uses it.
            unsafe { (self.e.texture_delete)(old, self.window) };
        }
        self.shared.retain(|k, _| self.textures.contains_key(k));
        let mut texture = 0u32;
        // SAFETY: the engine's export on its thread; one out value.
        let opened = self.e.optional.engine_open_shared_texture.is_some_and(|open| unsafe { open(handle, width as i32, height as i32, &mut texture) } == 0);
        if !opened || texture == 0 {
            // (Its pixels from the next one on.)
            no_shared_canvases();
            return 0;
        }
        self.textures.insert(key.to_owned(), texture);
        self.shared.insert(key.to_owned(), handle);
        texture
    }

    fn take_shared(&mut self, name: &str, width: i32, height: i32, texture: &mut u32) -> i32 {
        let Some(take) = self.e.optional.engine_take_shared_texture else { return -1 };
        // SAFETY: the engine's export on the loop's thread; the name and the out value live through the call.
        let taken = unsafe { take(crate::engine::c(name).as_ptr(), width, height, texture) };
        // (Another picture under the same texture: `upload`.)
        self.rewrites += u64::from(taken == 0);
        taken
    }

    fn drop_shared(&mut self, texture: u32) {
        // SAFETY: a texture `take_shared` made, drawn no more.
        unsafe { (self.e.texture_delete)(texture, self.window) };
    }

    fn page_zoom(&mut self, zoom: f32) {
        let scale = if zoom == 1.0 { self.unzoomed } else { self.unzoomed * zoom };
        if scale.to_bits() == self.scale.to_bits() {
            return;
        }
        let next = match self.kept_glyphs.iter().position(|(at, _)| *at == scale.to_bits()) {
            Some(i) => self.kept_glyphs.remove(i).1,
            None => Default::default(),
        };
        let (plain, offset, gray) = next;
        let before = (
            std::mem::replace(&mut self.glyphs, plain),
            std::mem::replace(&mut self.offset_glyphs, offset),
            std::mem::replace(&mut self.gray_glyphs, gray),
        );
        if self.kept_glyphs.len() >= KEPT_ZOOMS {
            self.kept_glyphs.remove(0);
        }
        self.kept_glyphs.push((self.scale.to_bits(), before));
        self.scale = scale;
        self.last_font = None;
    }

    fn keeps_textures(&self) -> bool {
        // (Windows's graphics device is let go of while nobody sees the page: `forget_graphics`.)
        cfg!(target_os = "macos")
    }

    fn fonts_in_use(&mut self, fonts: &[(String, f32)]) {
        let Some(unload) = self.e.optional.font_unload else { return };
        // The keys `font` makes for them.
        let reported: std::collections::HashSet<(String, u32)> =
            fonts.iter().map(|(file, size)| (file.clone(), (size * self.scale).max(1.0).to_bits())).collect();
        let keep = self.faces_kept(reported);
        let now = std::time::Instant::now();
        self.unused_since.retain(|k, _| !keep.contains(k));
        for k in self.fonts.keys().filter(|k| !keep.contains(*k)) {
            self.unused_since.entry(k.clone()).or_insert(now);
        }
        self.give_back_faces(now, unload);
    }

    fn snap(&self, v: f32) -> f32 {
        lilyframe_host::draw::round(v * self.scale) / self.scale
    }

    fn place_glyph(&mut self, font_file: &str, size: f32, codepoint: u32, pen_x: f32) -> Option<(Glyph, f32)> {
        let font = self.font(font_file, size);
        self.place_glyph_of(font, codepoint, pen_x)
    }

    fn round_shapes(&self) -> bool {
        // The engine's UI shader draws a rectangle with corners of their own (mode 11: engine_ui_shader_modes 12 or more);
        // FROG_UI_ROUND_SHAPES=0 keeps the decomposition.
        switches().round_shapes
            && self.e.optional.engine_ui_shader_modes.is_some_and(|modes| unsafe { modes() } >= 12)
    }

    fn cut_shapes(&self) -> bool {
        // A fill less an ellipse, a texture through it or not (mode 12: engine_ui_shader_modes 13 or more).
        self.e.optional.engine_ui_shader_modes.is_some_and(|modes| unsafe { modes() } >= 13)
    }

    fn turned_cuts(&self) -> bool {
        // (`renderer::write_shape`.)
        self.cut_shapes()
    }

    fn fine_shapes(&self) -> bool {
        true
    }

    fn round_clips(&self) -> bool {
        // The engine's UI shader cuts a run's rounded clip (engine_ui_shader_rounded_clip): a rounded `overflow: hidden`
        // needs no mask layer. FROG_UI_ROUND_CLIPS=0 keeps the masks (to compare the two).
        switches().round_clips
            && self.e.optional.engine_ui_shader_rounded_clip.is_some_and(|cuts| unsafe { cuts() } != 0)
    }

    fn blurs_layers(&self) -> bool {
        // The engine's UI shader blurs (mode 8: engine_ui_shader_modes 9 or more), as the renderer decides it.
        switches().filter_composite
            && self.e.optional.engine_ui_shader_modes.is_some_and(|modes| unsafe { modes() } >= 9)
    }

    fn place_glyph_variant(&mut self, font_file: &str, size: f32, codepoint: u32, pen_x: f32, grayscale: bool) -> Option<(Glyph, f32)> {
        // In grayscale inside a filtered layer, as Edge draws it (the C# host's CachedFont.PlaceGlyph(c, pen, grayscale));
        // a face not drawn corrected is grayscale already, and an engine without glyph variants gives the glyph itself.
        let font = self.font(font_file, size);
        if !(grayscale || self.grayscale_surface) || font < 0 || !self.is_corrected(font) || self.e.optional.font_get_glyph_info_variant.is_none() {
            return self.place_glyph_of(font, codepoint, pen_x);
        }
        let unsmoothed = if self.unsmoothed { crate::engine::FONT_GLYPH_UNSMOOTHED } else { 0 };
        let (whole, quarter) = self.quarter_pen(pen_x);
        let g = self.variant_glyph(font, codepoint, quarter, crate::engine::FONT_GLYPH_GRAYSCALE | unsmoothed)?;
        Some((g, whole + g.bearing_x))
    }

    fn text_ahead(&mut self, font_file: &str, size: f32, glyphs: &[lilyframe_host::core::PaintGlyph], dx: f32, smooth: bool) {
        if self.e.optional.font_draw_glyphs_ahead.is_none() {
            return;
        }
        let font = self.font(font_file, size);
        if font < 0 || !self.is_corrected(font) {
            return;
        }
        // (As `place_glyph_variant` and `glyph_at` ask for them.)
        let unsmoothed = cfg!(target_os = "macos") && !smooth;
        let flags = if unsmoothed { crate::engine::FONT_GLYPH_UNSMOOTHED } else { 0 }
            | if self.grayscale_surface { crate::engine::FONT_GLYPH_GRAYSCALE } else { 0 };
        // (An upright character of a vertical line is drawn at another place: when it comes.)
        for g in glyphs.iter().filter(|g| !g.upright()) {
            let (_, quarter) = self.quarter_pen(g.x + dx);
            let drawn = if flags != 0 {
                self.gray_glyphs.contains_key(&(font, g.codepoint, quarter | flags << 2))
            } else if quarter == 0 {
                self.glyphs.contains_key(&(font, g.codepoint))
            } else {
                self.offset_glyphs.contains_key(&(font, g.codepoint, quarter))
            };
            if !drawn {
                self.ahead.0.push(font);
                self.ahead.1.push(g.codepoint);
                self.ahead.2.push(quarter);
                self.ahead.3.push(flags);
            }
        }
    }

    fn draw_texts_ahead(&mut self) {
        // (A few: drawn as fast one after the other.)
        const WORTH_IT: usize = 24;
        let (fonts, codepoints, quarters, flags) = std::mem::take(&mut self.ahead);
        if let Some(draw) = self.e.optional.font_draw_glyphs_ahead
            && fonts.len() >= WORTH_IT
        {
            // SAFETY: four lists of that many numbers, read during the call.
            unsafe { draw(fonts.as_ptr(), codepoints.as_ptr(), quarters.as_ptr(), flags.as_ptr(), fonts.len() as i32) };
        }
    }

    fn smooth_text(&mut self, smooth: bool) {
        // (The other systems smooth no text: their glyphs are the same.)
        self.unsmoothed = cfg!(target_os = "macos") && !smooth;
    }

    fn text_corrected(&mut self, font_file: &str, size: f32) -> bool {
        let font = self.font(font_file, size);
        font >= 0 && self.is_corrected(font)
    }

    fn texture_is_color(&mut self, texture: u32) -> bool {
        if texture == 0 {
            return false;
        }
        if let Some(&known) = self.color_textures.get(&texture) {
            return known;
        }
        // Cleared at `begin_frame` and whenever `fonts_in_use` unloads faces so recycled atlas textures are re-queried.
        // SAFETY: any texture name may be asked.
        let color = self.e.optional.font_texture_is_color.is_some_and(|f| unsafe { f(texture) } == 1);
        self.color_textures.insert(texture, color);
        color
    }

    fn glyph(&mut self, font_file: &str, size: f32, codepoint: u32) -> Option<Glyph> {
        let font = self.font(font_file, size);
        self.glyph_at(font, codepoint, 0)
    }

    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        // Borrow the uploader separately. Even a cache hit used to construct
        // and drop a temporary ImageStore for every icon in every frame.
        let mut uploads = Uploads {
            e: self.e,
            window: self.window,
            bytes: &mut self.texture_bytes,
            spares: &mut self.spares,
            made: &mut self.made,
            sizes: &mut self.sizes,
            rewrites: &mut self.rewrites,
            frame: self.frame,
            reuses: self.reuses_textures,
        };
        let result = self.images.image(key, rounded, shown, &mut |_, w, h, rgba| {
            if trace_uploads() {
                eprintln!("upload: image {w}x{h} shown {:.0}x{:.0} {}", shown.0, shown.1, key.chars().take(120).collect::<String>());
            }
            uploads.put(w, h, rgba, Vec::new())
        });
        self.take_dropped();
        result
    }

    /// A WebContentsView's page drawn in this window (lilyframe-host's view_pages.rs) brings its own images (its own
    /// site's): they are the host's while it is drawn, the window's page's put back after.
    fn swap_images(&mut self, images: &mut ImageStore) -> bool {
        // (Of the store that leaves: no other asks for what it let go of.)
        self.take_dropped();
        std::mem::swap(&mut self.images, images);
        true
    }

    /// A view's page out of sight: the textures of its images deleted, as the window's own at rest (`release_undrawn_images`).
    fn release_images(&mut self, images: &mut ImageStore, photos: bool) {
        // (A frame of its own begins, in which it draws nothing.)
        images.begin_frame();
        images.trim();
        let (textures, _) = images.release_undrawn(u64::MAX);
        self.delete_undrawn(textures);
        if photos {
            let (textures, _) = images.release_undrawn_rasters(u64::MAX);
            self.delete_undrawn(textures);
        }
    }

    /// A view's page gone: the textures of its images deleted.
    fn drop_images(&mut self, mut images: ImageStore) {
        for texture in images.take_textures().into_iter().chain(images.take_dropped()) {
            self.sizes.remove(&texture);
            // SAFETY: a texture this host uploaded for that page, which is drawn no more.
            unsafe { (self.e.texture_delete)(texture, self.window) };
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

    fn image_refused(&mut self, key: &str) -> bool {
        self.images.take_refused(key)
    }

    fn image_there(&mut self, address: &str) -> Option<bool> {
        self.images.there(address)
    }

    fn image_meanwhile(&mut self, key: &str) -> Option<ImageTexture> {
        self.images.meanwhile(key)
    }

    fn gradients_at_once(&mut self, on: bool) -> Option<u64> {
        self.images.gradients_at_once(on)
    }

    fn pictures_ahead(&mut self, on: bool) -> bool {
        self.images.ahead = on;
        true
    }

    fn late_raster(&self, key: &str) -> Option<ImageTexture> {
        self.draws_late.then(|| self.images.shown(key)).flatten()
    }

    fn svg_parts(&mut self, node: usize, key: &str) -> Option<std::rc::Rc<lilyframe_host::images::SvgParts>> {
        let mut uploads = Uploads {
            e: self.e,
            window: self.window,
            bytes: &mut self.texture_bytes,
            spares: &mut self.spares,
            made: &mut self.made,
            sizes: &mut self.sizes,
            rewrites: &mut self.rewrites,
            frame: self.frame,
            reuses: self.reuses_textures,
        };
        let parts = self.images.svg_parts(node, key, &mut |w, h, rgba| uploads.put(w, h, rgba, Vec::new()));
        self.take_dropped();
        parts
    }

    fn svg_late(&mut self, want: &str, flying: Option<&str>, before: &str) -> Option<LateSvg> {
        if !self.draws_late {
            return None;
        }
        let mut uploads = Uploads {
            e: self.e,
            window: self.window,
            bytes: &mut self.texture_bytes,
            spares: &mut self.spares,
            made: &mut self.made,
            sizes: &mut self.sizes,
            rewrites: &mut self.rewrites,
            frame: self.frame,
            reuses: true,
        };
        let late = self.images.svg_late(want, flying, before, &mut |w, h, rgba, tiles| {
            if trace_uploads() {
                eprintln!("upload: image {w}x{h} drawn late");
            }
            uploads.put(w, h, rgba, tiles)
        });
        self.take_dropped();
        late
    }

    fn forget_image(&mut self, key: &str) {
        // (Drawn from no more: the draw list is being made without it.)
        for texture in self.images.forget(key) {
            self.let_go(texture);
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

    fn image_stays(&self) -> Option<u64> {
        self.images.stays()
    }

    fn image_made(&self, texture: u32) -> Option<u64> {
        self.images.made_at(texture)
    }

    fn image_again(&mut self, texture: u32, stays: u64) -> bool {
        self.images.again(texture, stays)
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
        #[cfg(target_os = "macos")]
        if self.films_on_metal.is_none() && self.e.optional.engine_wait_shared_event.is_some() {
            // (What draws its pictures, before the first of them.)
            crate::media::metal::Films::start();
        }
        #[cfg(target_os = "macos")]
        return crate::media::open(&lilyframe_host::video::local_readable(address).ok()?.to_string_lossy(), muted, looping, autoplay);
        #[cfg(not(target_os = "macos"))]
        open_checked(address, |file| crate::media::open(file, muted, looping, autoplay))
    }

    fn open_audio(&mut self, address: &str, muted: bool, looping: bool, autoplay: bool) -> Option<Box<dyn lilyframe_host::video::VideoPlayer>> {
        let check = if cfg!(target_os = "macos") { lilyframe_host::video::local_readable } else { lilyframe_host::video::local_audio_file };
        let file = check(address).ok()?;
        crate::media::open_audio(&file.to_string_lossy(), muted, looping, autoplay)
    }

    fn plays_media(&self) -> bool {
        crate::media::PLAYS
    }

    #[cfg(target_os = "macos")]
    fn picture_texture(&mut self, key: &str, picture: &std::sync::Arc<dyn lilyframe_host::media::player::Picture>) -> u32 {
        let size = picture.size();
        let (texture, was) = self.films.get(key).copied().unwrap_or_default();
        if let Some(texture) = self.planes.get_or_insert_with(crate::media::gl::Planes::new).as_ref().and_then(|p| p.draw(&**picture, texture, was == size)) {
            self.films.insert(key.to_owned(), (texture, size));
            self.rewrites += 1;
            return texture;
        }
        if self.films_on_metal.is_none() {
            // (FROGLIGHT_VIDEO_CPU=1: its pixels copied, to compare.)
            if self.e.optional.engine_wait_shared_event.is_none() || std::env::var_os("FROGLIGHT_VIDEO_CPU").is_some() {
                self.films_on_metal = Some(None);
            } else {
                crate::media::metal::Films::start();
                self.films_on_metal = crate::media::metal::Films::take();
            }
        }
        if let Some(Some(films)) = self.films_on_metal.as_mut()
            && let Some(given) = films.draw(key, picture)
        {
            if let Some(texture) = self.show_surface(key, size, &given, true) {
                return texture;
            }
            // (An engine that opens no surface: none from now on.)
            self.films_on_metal = Some(None);
        }
        picture.rgba().map_or(0, |rgba| self.replace_texture(key, size.0, size.1, &rgba))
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

/// A collection's faces ("file#index") with an engine that knows none (FrogEngine-CPP before f276ccd: the engine
/// FrogLight found by default drew no text in regular Cambria, cambria.ttc#0) and with one that does.
#[cfg(test)]
mod collection_face_tests {
    use std::collections::HashMap;

    use lilyframe_host::draw::{DrawList, ItemKind, Rect};
    use lilyframe_host::scrollbar::Textures;
    use lilyframe_host::view::{Glyph, Host, ImageTexture};

    use super::{collection_face, load_face, not_loaded};

    /// font_load before f276ccd: the name whole is a file's (FT_New_Face(name, 0, …)); what it was asked is kept.
    fn load_as_a_file(asked: &mut Vec<String>, name: &str) -> i32 {
        asked.push(name.to_owned());
        if std::path::Path::new(name).is_file() { asked.len() as i32 } else { -1 }
    }

    /// font_load from f276ccd on: "file#index" is that face of the file (any index: these files are no fonts).
    fn load_as_a_face(asked: &mut Vec<String>, name: &str) -> i32 {
        asked.push(name.to_owned());
        let file = collection_face(name).map_or(name, |(file, _)| file);
        if std::path::Path::new(file).is_file() { asked.len() as i32 } else { -1 }
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("froglight-collection-face-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_name_is_a_collections_face_as_the_engine_reads_it() {
        assert_eq!(collection_face(r"C:\Windows\Fonts\cambria.ttc#0"), Some((r"C:\Windows\Fonts\cambria.ttc", 0)));
        assert_eq!(collection_face("/fonts/msgothic.ttc#2"), Some(("/fonts/msgothic.ttc", 2)));
        assert_eq!(collection_face("a.ttc#0000"), Some(("a.ttc", 0)));
        assert_eq!(collection_face("a.ttc#0012"), Some(("a.ttc", 12)));
        // Not an index: a plain file, a '#' in a folder's name, no digit, five digits, a sign.
        for file in ["a.ttf", "C#/a.ttf", "a.ttc#", "a.ttc#00000", "a.ttc#+1", "a.ttc#1x", ""] {
            assert_eq!(collection_face(file), None, "{file}");
        }
        // The last '#' is the index's.
        assert_eq!(collection_face("C#/a.ttc#1"), Some(("C#/a.ttc", 1)));
    }

    #[test]
    fn a_collections_first_face_is_loaded_by_its_file_when_its_name_is_refused() {
        let dir = folder("first");
        let file = dir.join("faces.ttc").to_string_lossy().into_owned();
        std::fs::write(&file, b"ttcf").unwrap();
        let mut asked = Vec::new();
        // Its first face: by its name, then by its file.
        assert!(load_face(&format!("{file}#0"), |name| load_as_a_file(&mut asked, name)) >= 0);
        assert_eq!(asked, [format!("{file}#0"), file.clone()]);
        // A later face is not the file's first one: asked for once, not loaded.
        for later in ["#1", "#2", "#01", "#10"] {
            asked.clear();
            assert!(load_face(&format!("{file}{later}"), |name| load_as_a_file(&mut asked, name)) < 0, "{later}");
            assert_eq!(asked, [format!("{file}{later}")]);
        }
        // A plain file, there or not: asked for once.
        asked.clear();
        assert!(load_face(&file, |name| load_as_a_file(&mut asked, name)) >= 0);
        let missing = dir.join("missing.ttf").to_string_lossy().into_owned();
        assert!(load_face(&missing, |name| load_as_a_file(&mut asked, name)) < 0);
        assert_eq!(asked, [file.clone(), missing]);
        // A first face whose file is not there: both asked, not loaded.
        asked.clear();
        let gone = dir.join("gone.ttc").to_string_lossy().into_owned();
        assert!(load_face(&format!("{gone}#0"), |name| load_as_a_file(&mut asked, name)) < 0);
        assert_eq!(asked, [format!("{gone}#0"), gone]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_engine_that_reads_face_indices_is_asked_for_the_face_as_named() {
        let dir = folder("named");
        let file = dir.join("faces.ttc").to_string_lossy().into_owned();
        std::fs::write(&file, b"ttcf").unwrap();
        for face in ["#0", "#1", ""] {
            let mut asked = Vec::new();
            assert!(load_face(&format!("{file}{face}"), |name| load_as_a_face(&mut asked, name)) >= 0, "{face}");
            assert_eq!(asked, [format!("{file}{face}")], "the index reaches the engine");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_face_not_loaded_is_said_with_what_it_needs() {
        assert!(not_loaded("a.ttc#1").contains("FROG_ENGINE"));
        assert!(not_loaded("a.ttc#1").contains("a.ttc#1"));
        // The first face and a plain file were asked for by their file: no newer engine would load them.
        assert!(!not_loaded("a.ttc#0").contains("FROG_ENGINE"));
        assert!(!not_loaded("a.ttf").contains("FROG_ENGINE"));
        // A name the page gave forges no line on stderr (B2 of the audit of cambria-collection).
        let forged = not_loaded("a.ttc#1\n\u{1b}[2Jfroglight: forged line");
        assert!(!forged.chars().any(char::is_control), "{forged:?}");
    }

    /// B1 of the audit of cambria-collection: a face the engine refuses is said once, whatever the sizes and frames
    /// that ask for it again; each distinct name once; nothing for a face loaded or for no face.
    #[test]
    fn a_face_refused_is_said_once_a_name() {
        let mut said = std::collections::HashSet::new();
        assert!(super::said_once(-1, "a.ttc#1", &mut said).is_some());
        for _ in 0..10 {
            assert_eq!(super::said_once(-1, "a.ttc#1", &mut said), None, "said again");
        }
        let distinct = (0..1000).filter(|k| super::said_once(-1, &format!("f{k}.ttf"), &mut said).is_some()).count();
        assert_eq!(distinct, 1000);
        assert_eq!(said.len(), 1001);
        assert_eq!(super::said_once(3, "loaded.ttf", &mut said), None);
        assert_eq!(super::said_once(-1, "", &mut said), None);
        assert!(!said.contains("loaded.ttf") && !said.contains(""));
    }

    /// A host as EngineHost is over an engine that knows no face of a collection: each face is loaded as
    /// `EngineHost::font` loads it (load_face) by an engine to which a name is a file's, and a face that loaded has
    /// its glyphs.
    #[derive(Default)]
    struct OldEngineHost {
        faces: HashMap<String, i32>,
        asked: Vec<String>,
        drawn: Vec<(String, char)>,
    }

    impl Textures for OldEngineHost {
        fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
            make();
            1
        }
    }

    impl Host for OldEngineHost {
        fn glyph(&mut self, font_file: &str, _: f32, codepoint: u32) -> Option<Glyph> {
            let handle = match self.faces.get(font_file) {
                Some(&handle) => handle,
                None => {
                    let asked = &mut self.asked;
                    let handle = load_face(font_file, |name| load_as_a_file(asked, name));
                    self.faces.insert(font_file.to_owned(), handle);
                    handle
                }
            };
            if handle < 0 || codepoint == ' ' as u32 {
                return None;
            }
            self.drawn.push((font_file.to_owned(), char::from_u32(codepoint).unwrap_or('?')));
            Some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
        }
        fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
            None
        }
        fn image_size(&self, _: &str) -> Option<(u32, u32)> {
            None
        }
        fn has_image(&self, _: &str) -> bool {
            false
        }
        fn is_svg(&self, _: &str) -> bool {
            false
        }
        fn clipboard_set(&mut self, _: &str) {}
        fn clipboard_get(&mut self) -> Option<String> {
            None
        }
    }

    /// The page that showed it (`froglight --site`): its first line is in regular Cambria, which the compiler names
    /// cambria.ttc#0; Georgia and bold Cambria (cambriab.ttf) are plain files. Skipped where Cambria is not a
    /// collection's face (no cambria.ttc: elsewhere than Windows).
    #[test]
    fn regular_cambria_is_drawn_by_an_engine_that_knows_no_face_of_a_collection() {
        const PAGE: &str = "<body style=\"font:15px Cambria,serif\"><p>Plain Cambria</p><p style=\"font-family:Georgia\">Georgia</p><p style=\"font-weight:700\">Bold Cambria</p>";
        let dir = folder("cambria");
        std::fs::write(dir.join("index.html"), PAGE).unwrap();
        let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 150.0, None).unwrap();
        let mut host = OldEngineHost::default();
        let mut list = DrawList::new();
        opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 400.0, 150.0), 1.0).expect("a frame");
        std::fs::remove_dir_all(&dir).ok();
        let Some(cambria) = host.faces.keys().find(|f| f.to_lowercase().ends_with("cambria.ttc#0")).cloned() else {
            eprintln!("skipped: regular Cambria is not a collection's face here ({:?})", host.faces.keys().collect::<Vec<_>>());
            return;
        };
        // Asked for by its name, then by its file, and loaded.
        let file = cambria[..cambria.len() - 2].to_owned();
        assert!(host.asked.windows(2).any(|w| w[0] == cambria && w[1] == file), "{:?}", host.asked);
        assert!(host.faces[&cambria] >= 0, "regular Cambria loaded");
        let mut letters: Vec<char> = host.drawn.iter().filter(|(f, _)| *f == cambria).map(|(_, c)| *c).collect();
        letters.sort();
        letters.dedup();
        assert_eq!(letters.iter().collect::<String>(), "CPabilmnr", "the first line's letters, from regular Cambria");
        // Three lines of glyphs, the first one's twelve letters among them (the fake glyphs of a line share a top).
        let mut lines: Vec<(i32, usize)> = Vec::new();
        for item in list.items.iter().filter(|i| i.kind == ItemKind::Glyph) {
            let top = item.rect.y.round() as i32;
            match lines.iter_mut().find(|(y, _)| *y == top) {
                Some(line) => line.1 += 1,
                None => lines.push((top, 1)),
            }
        }
        lines.sort();
        assert_eq!(lines.iter().map(|l| l.1).collect::<Vec<_>>(), [12, 7, 11], "Plain Cambria, Georgia, Bold Cambria: {lines:?}");
    }
}

/// A page's textures are let go of by every way a picture is made, on an engine without a graphics card: what it makes and deletes is counted.
#[cfg(test)]
mod dropped_tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeSet;

    use lilyframe_host::images::ImageStore;
    use lilyframe_host::view::Host;

    use super::{EngineHost, SPARES};
    use crate::engine::Engine;

    thread_local! {
        static MADE: Cell<u32> = const { Cell::new(0) };
        static ALIVE: RefCell<BTreeSet<u32>> = const { RefCell::new(BTreeSet::new()) };
        static WRONG: Cell<u32> = const { Cell::new(0) };
    }

    unsafe extern "C" fn make(_: *const u8, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> u32 {
        MADE.set(MADE.get() + 1);
        ALIVE.with_borrow_mut(|alive| alive.insert(MADE.get()));
        MADE.get()
    }

    unsafe extern "C" fn delete(texture: u32, _: i32) {
        if !ALIVE.with_borrow_mut(|alive| alive.remove(&texture)) {
            WRONG.set(WRONG.get() + 1);
        }
    }

    fn engine() -> Engine {
        Engine { texture_create_from_pixels: make, texture_delete: delete, ..Engine::without_a_card() }
    }

    fn alive() -> usize {
        ALIVE.with_borrow(BTreeSet::len)
    }

    /// A drawing large enough to be drawn in parts, its edge at `y`.
    fn curtain(y: usize) -> String {
        format!("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='640' height='512'><path fill='teal' d='M0 0H640V{y}L0 {}Z'/></svg>|640x512|640x512", y + 40)
    }

    #[test]
    fn a_large_drawing_that_changes_at_each_frame_keeps_a_bounded_number_of_textures() {
        let engine = engine();
        for reuses in [false, true] {
            let mut host = EngineHost::new(&engine, 0, 1.0, ImageStore::new(Default::default()));
            host.reuses_textures = reuses;
            let (from, mut most) = (MADE.get(), 0);
            for frame in 0..200 {
                host.begin_frame();
                let parts = host.svg_parts(7, &curtain(20 + frame * 2)).expect("a plain drawing is drawn in parts");
                assert!(ALIVE.with_borrow(|alive| alive.contains(&parts.texture)), "the one drawn now is there");
                most = most.max(alive());
            }
            assert_eq!(MADE.get() - from, 200, "no ordinary image was asked for, and each frame made its own");
            assert!(most <= 2 + if reuses { SPARES } else { 0 }, "{most} textures alive at once, of 200 (reuses: {reuses})");
            // Nothing draws it any more: it goes with the frames that follow, whatever else they draw.
            (0..4).for_each(|_| host.begin_frame());
            host.trim_spares();
            assert_eq!((alive(), WRONG.get()), (0, 0), "none left, none deleted twice");
        }
    }

    /// A page transition shows the page as it was: the texture of its drawing stays as long as it is said again, though the drawing changed.
    #[test]
    fn a_drawing_that_a_kept_picture_still_shows_stays_until_it_does_not() {
        let engine = engine();
        let mut host = EngineHost::new(&engine, 0, 1.0, ImageStore::new(Default::default()));
        host.begin_frame();
        let old = host.svg_parts(7, &curtain(100)).expect("in parts").texture;
        let stays = host.image_made(old).expect("just made");
        for frame in 0..20 {
            host.begin_frame();
            assert!(host.image_again(old, stays), "frame {frame}");
            // (The node shows another for a while, then nothing.)
            if frame < 10 {
                host.svg_parts(7, &curtain(110 + frame));
            }
            assert!(ALIVE.with_borrow(|alive| alive.contains(&old)), "frame {frame}: still shown");
        }
        (0..4).for_each(|_| host.begin_frame());
        assert_eq!((alive(), WRONG.get()), (0, 0));
    }

    /// The store of a view's page is the host's only while it is drawn: what it lets go of goes then.
    #[test]
    fn a_view_of_its_own_store_lets_go_too() {
        let engine = engine();
        let mut host = EngineHost::new(&engine, 0, 1.0, ImageStore::new(Default::default()));
        let mut view = ImageStore::new(Default::default());
        for frame in 0..50 {
            host.begin_frame();
            view.begin_frame();
            host.swap_images(&mut view);
            host.svg_parts(3, &curtain(20 + frame));
            host.swap_images(&mut view);
            assert!(alive() <= 2, "frame {frame}: {} textures", alive());
        }
        host.drop_images(view);
        assert_eq!((alive(), WRONG.get()), (0, 0));
    }
}

#[cfg(test)]
mod spare_tests {
    use super::{BAND_BYTES, Spare, Written, bands, is_made, note_made, spare_for, stale_faces, within_texture_limit};

    /// A picture takes the texture of one of its size, let go of before this frame: the one the last frame shows is not
    /// written over in the frame that lets it go.
    #[test]
    fn a_picture_longer_than_a_texture_is_brought_down_to_it() {
        // Six texels in two rows, three texels at most: each the average of two; the rows kept.
        let row: Vec<u8> = [0u8, 10, 100, 200, 40, 60].iter().flat_map(|&c| [c, 0, 0, 255]).collect();
        let (w, h, out) = within_texture_limit(6, 2, &[row.clone(), row].concat(), 3);
        assert_eq!((w, h), (3, 2));
        assert_eq!(out.as_chunks::<4>().0.iter().map(|t| (t[0], t[3])).collect::<Vec<_>>(), [(5, 255), (150, 255), (50, 255)].repeat(2));
        // A side not a multiple of the limit: every texel stands for one at least.
        let (w, h, out) = within_texture_limit(1, 5, &[9, 9, 9, 9].repeat(5), 4);
        assert_eq!((w, h, out), (1, 4, vec![9; 16]));
    }

    #[test]
    fn a_picture_goes_up_in_bands_that_hold_each_of_its_rows_once() {
        for (width, height) in [(2560, 2071), (16384, 1), (16384, 16384), (1, 3_000_000), (300, 70_000)] {
            let mut next = 0;
            for (y, rows) in bands((width, height)) {
                assert_eq!(y, next, "{width}x{height}");
                assert!(rows > 0 && rows as usize * width as usize * 4 <= BAND_BYTES, "{width}x{height}: {rows} rows");
                next += rows;
            }
            assert_eq!(next, height, "{width}x{height}");
        }
    }

    #[test]
    fn the_faces_of_a_growing_text_go_before_those_of_a_tooltip() {
        let ms = std::time::Duration::from_millis;
        let small = 40_000;
        assert_eq!(stale_faces(vec![("a", ms(9_000), small), ("b", ms(10_000), small)]), ["b"], "a few small ones: ten seconds");
        // A face at each frame, of 200 px letters.
        let growing: Vec<_> = (0..120).map(|i| (i, ms(8 * i), 300_000)).collect();
        let gone = stale_faces(growing);
        assert_eq!(gone, (7..120).collect::<Vec<_>>(), "all but the last ones, 2 M texels of them, once they are 50 ms old");
        let tooltip = vec![("tooltip", ms(20), small), ("grew", ms(400), 1_000_000), ("grew before", ms(500), 1_500_000)];
        assert_eq!(stale_faces(tooltip), ["grew before"]);
    }

    #[test]
    fn a_picture_takes_a_texture_let_go_of_in_an_earlier_frame() {
        let spare = |texture, size, frame| Spare { texture, of: Written { size, tiles: vec![u64::from(texture)] }, since: std::time::Instant::now(), frame };
        let mut spares = vec![spare(1, (80, 80), 4), spare(2, (572, 572), 5), spare(3, (572, 572), 6)];
        assert_eq!(spare_for(&mut spares, (80, 40), 6), None);
        assert_eq!(spare_for(&mut spares, (572, 572), 6), Some((2, vec![2])), "with what is written in it");
        assert_eq!(spare_for(&mut spares, (572, 572), 6), None, "let go of in this frame");
        assert_eq!(spare_for(&mut spares, (572, 572), 7), Some((3, vec![3])));
        assert_eq!(spares.len(), 1);
        let mut made = Vec::new();
        note_made(&mut made, (572, 572), 7);
        assert!(is_made(&made, (572, 572), 7) && is_made(&made, (572, 572), 8) && !is_made(&made, (572, 572), 9));
        assert!(!is_made(&made, (571, 571), 7), "a drawing that shrinks: another size at each frame");
        note_made(&mut made, (571, 571), 9);
        assert_eq!(made, [((571, 571), 9)]);
    }
}

#[cfg(test)]
mod atlas_tests {
    use lilyframe_host::draw::Rect;
    use lilyframe_host::view::Glyph;

    fn glyph(texture: u32, w: f32, h: f32, uv: Rect) -> Glyph {
        Glyph { texture, width: w, height: h, bearing_x: 0.0, bearing_y: 0.0, uv }
    }

    #[test]
    fn each_atlas_page_is_counted_whole_once() {
        // Two glyphs on a 1,024 x 512 page, one on a 256 x 256 page, one empty: the pages' pixels, not the glyphs'.
        let gs = [
            glyph(1, 8.0, 16.0, Rect::new(0.0, 0.0, 8.0 / 1024.0, 16.0 / 512.0)),
            glyph(1, 10.0, 12.0, Rect::new(0.5, 0.5, 10.0 / 1024.0, 12.0 / 512.0)),
            glyph(2, 16.0, 16.0, Rect::new(0.0, 0.0, 16.0 / 256.0, 16.0 / 256.0)),
            glyph(3, 0.0, 0.0, Rect::new(0.0, 0.0, 0.0, 0.0)),
        ];
        assert_eq!(super::atlas_pixels(gs.iter(), 1.0), 1024.0 * 512.0 + 256.0 * 256.0);
        // At device scale 2 the glyphs' logical pixels are twice as many device pixels: the same pages at twice the size.
        let gs2 = [glyph(1, 4.0, 8.0, Rect::new(0.0, 0.0, 8.0 / 1024.0, 16.0 / 512.0))];
        assert_eq!(super::atlas_pixels(gs2.iter(), 2.0), 1024.0 * 512.0);
    }
}

#[cfg(test)]
mod font_report_tests {
    use std::collections::{HashMap, HashSet};

    use super::{FontReporter as R, faces_kept};

    fn faces(names: &[&str]) -> HashSet<(String, u32)> {
        names.iter().map(|n| (n.to_string(), 16)).collect()
    }

    fn sorted(s: HashSet<(String, u32)>) -> Vec<String> {
        let mut v: Vec<String> = s.into_iter().map(|(n, _)| n).collect();
        v.sort();
        v
    }

    #[test]
    fn a_face_is_kept_while_any_view_drawn_draws_it() {
        let mut reports = HashMap::new();
        assert_eq!(sorted(faces_kept(&mut reports, R::Page, faces(&["page"]))), ["page"]);
        // The inspector opens and reports its own: the page's, reported before, still kept.
        assert_eq!(sorted(faces_kept(&mut reports, R::Inspector, faces(&["mono", "ui"]))), ["mono", "page", "ui"]);
        // The inspector draws other faces: the one it no longer draws is not kept.
        assert_eq!(sorted(faces_kept(&mut reports, R::Inspector, faces(&["ui"]))), ["page", "ui"]);
        // The inspector closed: its report forgotten.
        reports.retain(|r, _| [R::Page].contains(r));
        assert_eq!(sorted(faces_kept(&mut reports, R::Page, faces(&["page"]))), ["page"]);
    }

    #[test]
    fn the_views_pages_reports_add_up() {
        let mut reports = HashMap::new();
        faces_kept(&mut reports, R::ViewPages, faces(&["a"]));
        assert_eq!(sorted(faces_kept(&mut reports, R::ViewPages, faces(&["b"]))), ["a", "b"]);
    }
}
