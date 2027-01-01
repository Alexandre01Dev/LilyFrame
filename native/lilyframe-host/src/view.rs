//! A page in a window (the C# host's LilyFrameView): each frame lays the page out at the window's size with its states,
//! scrolls it, and draws the core's display list in CSS's painting order into a draw list, with what the host draws
//! beside it (images, borders by side, form controls, outlines, the focus ring, the selection, the caret, the
//! scrollbar). Input is in `input.rs`. Everything an engine does (glyphs, textures, the clipboard) goes through `Host`.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::core;
use crate::document::{CoreError, Document};
use crate::draw::{Corners, DrawList, Rect, round, snap};
use crate::field::Field;
use crate::page::{Control, Page, StateKey};
use crate::paint;
use crate::paint_order;
use crate::scroll::{ScrollAnimation, ScrollBehavior};
use crate::scrollbar::{Geometry, Scrollbar, ScrollbarStyle, Textures};
use crate::selection::{SelectionStyle, TextSelection};

#[path = "view_gone.rs"]
mod gone;
#[path = "view_changing.rs"]
mod changing;
#[path = "view_moving.rs"]
mod moving;
#[path = "view_painted.rs"]
mod painted;
#[path = "view_transition.rs"]
pub mod transition;
#[path = "view_lazy.rs"]
mod lazy;
#[path = "view_pictures.rs"]
mod pictures;
#[path = "view_ahead.rs"]
mod ahead;
#[path = "view_dormant.rs"]
mod dormant;
pub(crate) use dormant::enabled as dormant_enabled;


/// A glyph as the host rasterized it, in logical pixels: its atlas, size, bearings and UVs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub texture: u32,
    pub width: f32,
    pub height: f32,
    pub bearing_x: f32,
    pub bearing_y: f32,
    pub uv: Rect,
}

/// A picture on the graphics card, drawn there by another device of this process (`lilyframe_webgl::shared::Texture`).
#[derive(Clone, Debug)]
pub struct SharedTexture {
    /// What the host opens it by (`Host::shared_texture`).
    pub handle: u64,
    /// Which one it is: the same for every picture drawn in it, no other's.
    pub name: u64,
    /// What the host's own device waits for before it reads it: an event and its value, or zeros.
    pub ready: (u64, u64),
    /// Its memory, kept for as long as the picture is.
    pub kept: Option<std::sync::Arc<dyn std::any::Any + Send + Sync>>,
}

/// A canvas's pixels as its page's scripts drew them (RGBA, its bitmap's size), and which of them is on the GPU.
#[derive(Debug)]
pub struct CanvasPicture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// The texture its picture is in, in place of pixels (`set_canvas_texture`).
    pub texture: Option<SharedTexture>,
    pub version: u64,
    pub uploaded: u64,
    /// Its texture's key in the host, never another canvas's. A page and its iframes' pages draw through one host, and
    /// each document numbers its elements from its own start: keyed by its element's id alone, a canvas often had
    /// another document's canvas's key, the view that drew last took it, and the other canvas showed its pixels
    /// (Claude's sign-in challenge lost its pictures once the window was touched). Given back when the picture goes
    /// (`RETIRED_CANVAS_TEXTURES`).
    key: String,
}

static NEXT_CANVAS_KEY: AtomicU64 = AtomicU64::new(1);
/// The texture keys of the canvas pictures let go (their view gone: a frame navigated or removed, a page replaced),
/// given back to the host by the next frame drawn (`View::frame`); a key that host does not have is nothing to it.
static RETIRED_CANVAS_TEXTURES: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl Default for CanvasPicture {
    fn default() -> Self {
        let key = format!("canvas:{}", NEXT_CANVAS_KEY.fetch_add(1, Ordering::Relaxed));
        Self { width: 0, height: 0, rgba: Vec::new(), texture: None, version: 0, uploaded: 0, key }
    }
}

impl Clone for CanvasPicture {
    /// The same pixels under a key of its own, uploaded the first time it is drawn.
    fn clone(&self) -> Self {
        let mut picture = Self::default();
        (picture.width, picture.height, picture.rgba, picture.texture, picture.version) = (self.width, self.height, self.rgba.clone(), self.texture.clone(), self.version);
        picture
    }
}

impl Drop for CanvasPicture {
    fn drop(&mut self) {
        if self.uploaded > 0
            && let Ok(mut retired) = RETIRED_CANVAS_TEXTURES.lock()
        {
            retired.push(std::mem::take(&mut self.key));
        }
    }
}

/// An image on the GPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageTexture {
    pub texture: u32,
    pub width: u32,
    pub height: u32,
}

/// An svg a script changes at each frame, drawn a frame late (`Host::svg_late`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LateSvg {
    /// What to show now.
    pub texture: ImageTexture,
    /// The key of the picture it is, when it is another than the one shown before.
    pub drawn: Option<String>,
    /// The key of the picture under way, to be given at the next frame.
    pub flying: Option<String>,
}

/// What a view asks of its host.
pub trait Host: Textures {
    /// A glyph of a font file at a pixel size (fractional or not: 13.333, an h3's 18.72), rasterized; `None` when the
    /// font has none.
    fn glyph(&mut self, font_file: &str, size: f32, codepoint: u32) -> Option<Glyph>;
    /// A logical coordinate on the device's pixel grid: the nearest whole pixel by default (scale 1); a host drawing at a
    /// scale snaps to its device pixels (half a logical pixel at 2x), where its glyphs are rasterized.
    fn snap(&self, v: f32) -> f32 {
        round(v)
    }
    /// What is asked from now on is for a page drawn `zoom` times larger than the host's scale says (a view's page zoomed
    /// apart from its window's, `view_pages`): its glyphs rasterized, and its places snapped, for the pixels it covers. 1
    /// puts the scale back. Nothing by default: a host without a scale.
    fn page_zoom(&mut self, _zoom: f32) {}
    /// Whether the engine draws this font's text corrected (FROG_TEXT_RENDERING=edge: one setting for every font of the
    /// process), at a size it is drawn at: turned text is then rasterized at twice its size, as Edge's weight.
    fn text_corrected(&mut self, _font_file: &str, _size: f32) -> bool {
        false
    }
    /// Whether a glyph's texture is a colour page: an emoji face's colour glyph (COLR/CPAL, Segoe UI Emoji), its layers
    /// composed by the engine in their palette's colours, drawn as an image at the text's alpha instead of as coverage in
    /// the text's colour (FrogLight's EngineHost: font_texture_is_color; the C# host's GlyphInfo.IsColor). None by default.
    fn texture_is_color(&mut self, _texture: u32) -> bool {
        false
    }
    /// The glyph for a pen at `pen_x` (logical px) and the x of its quad: rounded to the device pixel by default, as the
    /// C# host's CachedFont.Snap; a host whose engine draws text as Edge does places it at a quarter-pixel pen instead
    /// (FrogLight's EngineHost, the C# host's CachedFont.PlaceGlyph).
    fn place_glyph(&mut self, font_file: &str, size: f32, codepoint: u32, pen_x: f32) -> Option<(Glyph, f32)> {
        let g = self.glyph(font_file, size, codepoint)?;
        Some((g, self.snap(pen_x + g.bearing_x)))
    }
    /// `place_glyph`, in grayscale when `grayscale` (a filtered layer's text, as Edge draws it; a background-clip: text
    /// mask): a host whose engine has glyph variants gives the grayscale glyph of a face drawn corrected; by default the
    /// glyph itself.
    fn place_glyph_variant(&mut self, font_file: &str, size: f32, codepoint: u32, pen_x: f32, _grayscale: bool) -> Option<(Glyph, f32)> {
        self.place_glyph(font_file, size, codepoint, pen_x)
    }
    /// A text about to be drawn: its glyphs, asked for next (`place_glyph_variant`), each at its place plus `dx`, in
    /// grayscale and smoothed as the text is. Nothing by default: each is drawn as it is asked for.
    fn text_ahead(&mut self, _font_file: &str, _size: f32, _glyphs: &[core::PaintGlyph], _dx: f32, _smooth: bool) {}
    /// The glyphs of the texts said to `text_ahead` drawn, several at a time.
    fn draw_texts_ahead(&mut self) {}
    /// Whether the glyphs asked for next are drawn with the system's font smoothing (macOS makes their strokes heavier) or,
    /// for a text of `-webkit-font-smoothing: antialiased`, without. Nothing by default: a host without smoothing.
    fn smooth_text(&mut self, _smooth: bool) {}
    /// Whether the renderer blurs a layer's picture (the engine's UI shader mode 8): a blurred text shadow is then cast
    /// from the text's silhouette in a layer; without it only the sharp shadows are drawn (FrogUI's UIRenderer.BlursLayers).
    fn blurs_layers(&self) -> bool {
        false
    }
    /// Whether the renderer draws `crate::draw::ItemKind::Shape` (the engine's UI shader mode 11: `engine_ui_shader_modes` 12 or
    /// more): rounded rectangles and borders are then one item each, their corners analytic (CSS border-radius, any four
    /// radii); without it, decomposed into the items it has. None by default.
    fn round_shapes(&self) -> bool {
        false
    }
    /// Whether it draws cut shapes too (`Shape::is_cut`, mode 12: `engine_ui_shader_modes` 13 or more): a translucent
    /// box's shadow is left out of the box's curve with no mask layer. Only with `round_shapes`; none by default.
    fn cut_shapes(&self) -> bool {
        false
    }
    /// Whether it draws them turned too (`DrawList::turned_cuts`). Only with `cut_shapes`; none by default.
    fn turned_cuts(&self) -> bool {
        false
    }
    /// Whether its renderer draws the pixels a shape's edges cover in part (`draw::BETWEEN_PIXELS`).
    fn fine_shapes(&self) -> bool {
        false
    }
    /// Whether the renderer cuts a clip's rounded corners off what it draws through it (`DrawList::clip_rounds`; the
    /// engine's `engine_ui_shader_rounded_clip`): `overflow: hidden` on a box with rounded corners then needs no mask layer
    /// and no target of its own. None by default: masked.
    fn round_clips(&self) -> bool {
        false
    }
    /// An image of the page (an address, or `address|WxH` for an SVG drawn at that size), uploaded; with `rounded`
    /// (shown width, height, corner radius) its corners cut round; `shown` is the size it is drawn at in physical pixels
    /// (a host may upload it no larger). Its width and height are always its natural ones. `None` when it is not there.
    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture>;
    /// An image's natural size, without uploading it.
    fn image_size(&self, key: &str) -> Option<(u32, u32)>;
    /// The size an SVG with no width or no height of its own takes as a background or a mask in an area
    /// (`Images::size_in`); None for one with both: its natural size (`image_size`).
    fn image_size_in(&self, _address: &str, _width: f32, _height: f32) -> Option<(f32, f32)> {
        None
    }
    /// The pictures asked for until it is said to be over are not seen yet, but about to be (`view_ahead.rs`): made ready
    /// in the room and the time the others leave. False: this host makes none ready, and is asked for none.
    fn pictures_ahead(&mut self, _on: bool) -> bool {
        false
    }
    /// Whether a picture can be drawn in this frame, nothing being begun for it: true; false when it is being opened; None when it is
    /// neither, and for a host that does not say (`ImageStore::there`).
    fn image_there(&mut self, _address: &str) -> Option<bool> {
        None
    }
    /// What stands for a picture `image` gave none of, at the size it was last drawn at (`ImageStore::meanwhile`).
    fn image_meanwhile(&mut self, _key: &str) -> Option<ImageTexture> {
        None
    }
    /// How many pixels of large gradients `image` can make at once in a frame (`ImageStore::gradients_at_once`), and with `on` it does
    /// until it is said to be over, not on a worker. None: this host makes none so, or makes all of them so by itself.
    fn gradients_at_once(&mut self, _on: bool) -> Option<u64> {
        None
    }
    /// Whether an image's raster is being made (a large gradient on a worker): drawn once made.
    fn image_pending(&self, _key: &str) -> bool {
        false
    }
    /// Whether the image under `key` was just refused: the page shows more at once than its textures may hold
    /// (`ImageStore::take_refused`). Said once each time, for the page to be told.
    fn image_refused(&mut self, _key: &str) -> bool {
        false
    }
    /// The texture a raster (a sized SVG's key) is shown at, when this host draws the svgs that change at each frame on
    /// other threads (`svg_late`).
    fn late_raster(&self, _key: &str) -> Option<ImageTexture> {
        None
    }
    /// The svg `want` of a node that shows `before`, drawn while the node goes on showing that (`ImageStore::svg_late`);
    /// None: draw it at once.
    fn svg_late(&mut self, _want: &str, _flying: Option<&str>, _before: &str) -> Option<LateSvg> {
        None
    }
    /// The large svg of plain shapes a node shows, in parts (`ImageStore::svg_parts`); None: draw it whole.
    fn svg_parts(&mut self, _node: usize, _key: &str) -> Option<std::rc::Rc<crate::images::SvgParts>> {
        None
    }
    /// Lets go of a raster drawn at a size (a sized SVG's or gradient's key), here and on the GPU.
    fn forget_image(&mut self, _key: &str) {}
    /// A raster asked for and no longer shown: what its worker made is let go when nothing took it (a texture stays).
    fn raster_unwanted(&mut self, _key: &str) {}
    /// The moment the inline svgs' CSS animations are drawn at (`svg_motion`), in milliseconds after the page's
    /// animations started: given at each frame, before it is drawn. A host that does not take it draws them at rest.
    fn svg_motion_time(&mut self, _time: f64) {}
    /// Whether an svg drawn in the last frame has animations still running (the window is drawn again).
    fn svg_moving(&self) -> bool {
        false
    }
    /// Whether the last picture `image` gave stays the one its key names until the page's pictures change (it does not
    /// move, nothing of it is still to come): what `image_again` wants back; None when it may be another next time.
    fn image_stays(&self) -> Option<u64> {
        None
    }
    /// When a texture of this host's images was made, whatever it is of: what `image_again` wants for a kept picture that names it. None:
    /// it is none of theirs.
    fn image_made(&self, _texture: u32) -> Option<u64> {
        None
    }
    /// The texture of a picture that stays, drawn again as it is: false when it was let go since.
    fn image_again(&mut self, _texture: u32, _stays: u64) -> bool {
        false
    }
    /// When the next frame of an animated raster image (GIF, WebP) drawn in the last frame comes, on `svg_motion_time`'s
    /// clock: the view asks to be drawn again then (`wake_at`). None: nothing animated drawn, or their loops played.
    fn images_next_change(&self) -> Option<f64> {
        None
    }
    /// Whether the page has that image (without uploading it).
    fn has_image(&self, key: &str) -> bool;
    /// Whether an address is an SVG (drawn at the size it is shown at).
    fn is_svg(&self, address: &str) -> bool;
    /// What an inline svg filling a box of `width`×`height` CSS pixels draws past it when its overflow is visible
    /// ([x0, y0, x1, y1] in CSS pixels from its corner, `Images::svg_overflow`); None when it draws within its box.
    fn svg_overflow(&self, _address: &str, _width: f32, _height: f32) -> Option<[f64; 4]> {
        None
    }
    fn clipboard_set(&mut self, text: &str);
    fn clipboard_get(&mut self) -> Option<String>;
    /// The picture of an iframe's page when the host shows that iframe itself (the web view module; later a nested view
    /// of our own pages), for its content box `content` (window coordinates, logical pixels; `scale` the device's):
    /// drawn there in the page's painting order. `None`: the iframe shows nothing of its own.
    fn frame_texture(&mut self, node: usize, content: Rect, scale: f32) -> Option<ImageTexture> {
        let _ = (node, content, scale);
        None
    }
    /// A `<video>`'s player for `address` (a file path or a web address), the platform's (FrogLight: Media Foundation's
    /// Media Engine): None where the host has none (the video then shows its poster, without controls).
    fn open_video(&mut self, address: &str, muted: bool, looping: bool, autoplay: bool) -> Option<Box<dyn crate::video::VideoPlayer>> {
        let _ = (address, muted, looping, autoplay);
        None
    }
    /// Audio uses the same player API with a separate container check.
    fn open_audio(&mut self, _address: &str, _muted: bool, _looping: bool, _autoplay: bool) -> Option<Box<dyn crate::video::VideoPlayer>> {
        None
    }
    /// Whether `open_video` and `open_audio` play anything here: where they do not, a page's media are not fetched.
    fn plays_media(&self) -> bool {
        true
    }
    /// A decoded picture under `key`, in place of the one there: a host whose GPU reads its surface copies nothing.
    /// (Shared: one its GPU still reads is kept.)
    fn picture_texture(&mut self, key: &str, picture: &std::sync::Arc<dyn crate::media::player::Picture>) -> u32 {
        let (w, h) = picture.size();
        picture.rgba().map_or(0, |rgba| self.replace_texture(key, w, h, &rgba))
    }
    /// The pointer over an iframe's node (window coordinates, as the content box `frame_texture` was given): true when
    /// the host's iframe took it.
    fn frame_pointer(&mut self, node: usize, pointer: &crate::Pointer) -> bool {
        let _ = (node, pointer);
        false
    }
    /// The fonts (file, size as `glyph` is asked for it) the page's display list draws its text with, the whole page's
    /// and not only what is in the window, each time it changes: a host may give back the faces it loaded for others
    /// (a window resized through font sizes in vw makes new sizes at each width).
    fn fonts_in_use(&mut self, _fonts: &[(String, f32)]) {}
    /// Whether a texture this host made (`replace_texture`) stays until it is forgotten by its key: the pixels it was
    /// made of are let go of.
    fn keeps_textures(&self) -> bool {
        false
    }
    /// The texture another graphics device of this process shares (`View::set_canvas_texture`), under `key`, in place of the
    /// one there; `changed`: drawn into since it was last asked for. 0 for a host that opens none.
    fn shared_texture(&mut self, _key: &str, _width: u32, _height: u32, _texture: &SharedTexture, _changed: bool) -> u32 {
        0
    }
    /// The same for a surface of another process's, a page of the web's (`web_sites.rs`): one that is refused is that page's
    /// matter, and says nothing of the surfaces of this process.
    fn foreign_texture(&mut self, key: &str, width: u32, height: u32, texture: &SharedTexture, changed: bool) -> u32 {
        self.shared_texture(key, width, height, texture, changed)
    }
    /// The last picture another process shared under `name` (a view's page host's, `view_pages.rs`), `width` by `height`
    /// pixels, its bottom row first: taken into `texture`, this process's own, made when it is 0. 0 taken, 1 not there yet,
    /// -1 when nothing is shared under that name, or this host shows no such picture.
    fn take_shared(&mut self, _name: &str, _width: i32, _height: i32, _texture: &mut u32) -> i32 {
        -1
    }
    /// A texture `take_shared` made, drawn no more.
    fn drop_shared(&mut self, _texture: u32) {}
    /// The images of another page drawn now (an Electron WebContentsView's, `view_pages.rs`, of a site of its own):
    /// swapped with the host's own, and swapped back once it is drawn. False for a host that keeps no images of its own.
    fn swap_images(&mut self, _images: &mut crate::images::ImageStore) -> bool {
        false
    }
    /// The images of a page nobody sees now (a view's, `view_pages.rs`): their textures given back, each made again when the
    /// page draws it; `photos`: those decoded from files too, which a worker decodes again. Nothing by default.
    fn release_images(&mut self, _images: &mut crate::images::ImageStore, _photos: bool) {}
    /// A page's images that no page draws any more (a view's page gone): their textures given back.
    fn drop_images(&mut self, _images: crate::images::ImageStore) {}
}

pub use lilyframe_compiler::compiler::WindowBorder;

/// The pointer's look a view asks for: the arrow, or a CSS keyword (LilyFrame's numbering: 0 auto … 35 zoom-out).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Default,
    Keyword(u8),
}

pub const CURSOR_POINTER: u8 = 5;
pub const CURSOR_TEXT: u8 = 10;

/// What a view's cursor was worked out from (`View::update_cursor`): the pointer, the states (where the hover was found,
/// at what scroll, revision and boxes' scrolling), the document's revision, the page's serial and its restyles.
pub(crate) type CursorKey = ((f32, f32), (Option<(f32, f32)>, f32, u64, u64), u64, u64, u64);

/// Options a view starts with.
#[derive(Debug, Clone)]
pub struct ViewOptions {
    pub scrollbar: ScrollbarStyle,
    pub behavior: ScrollBehavior,
    pub selection: SelectionStyle,
    /// Whether the page restyles itself as the pointer and the focus move (its :hover, :active, :focus…).
    pub states: bool,
    pub focus_ring_rgba: u32,
    pub caret_blink: Duration,
    /// Whether the page can be zoomed, as a browser's: Ctrl and the wheel, Ctrl + - and 0 (Cmd on a Mac too), and the
    /// trackpad's pinch when `pinch_zoom`. On by default; off, Ctrl and the wheel scrolls.
    pub zoom_enabled: bool,
    /// Whether a trackpad's pinch zooms the page (macOS) as Ctrl and the wheel do, when `zoom_enabled` too. On by default.
    /// The page hears the pinch first either way (Chromium's wheel with Ctrl held, `session::Input::Pinch`): one that
    /// cancels it zooms what it likes (VS Code's editor font) and the page is not magnified.
    pub pinch_zoom: bool,
    /// Whether Ctrl and the wheel zoom the page, when `zoom_enabled` too (the page hears the wheel first). On by default;
    /// off, as an Electron app's window (VS Code's), the keys still zoom it and the wheel scrolls.
    pub wheel_zoom: bool,
    /// Whether the window's scrollbars grow with the page's zoom. Off by default, as Edge: the page is zoomed, its bars
    /// keep their size (the page keeps a gutter of their width over the zoom).
    pub scrollbar_zooms: bool,
    /// Whether a page's code chooses its window's bar (`<meta name="scrollbar" content="mobile">`,
    /// `app_window::scrollbar_of`) over `scrollbar`. On by default; off where the user chose one (FrogLight's
    /// `--scrollbar`).
    pub page_scrollbar: bool,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            scrollbar: ScrollbarStyle::platform(),
            behavior: ScrollBehavior::chromium(),
            selection: SelectionStyle::platform(),
            states: true,
            focus_ring_rgba: 0x4CC2FFFF,
            caret_blink: system_caret_blink(),
            zoom_enabled: true,
            pinch_zoom: true,
            wheel_zoom: true,
            scrollbar_zooms: false,
            page_scrollbar: true,
        }
    }
}

/// The system's caret blink: Windows' GetCaretBlinkTime (0 when blinking is off), 500 ms on macOS, 600 elsewhere.
pub fn system_caret_blink() -> Duration {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetCaretBlinkTime() -> u32;
        }
        // SAFETY: no arguments.
        let ms = unsafe { GetCaretBlinkTime() };
        if ms == u32::MAX {
            return Duration::ZERO;
        }
        Duration::from_millis(if ms > 0 && ms < 10_000 { ms as u64 } else { 530 })
    }
    #[cfg(not(windows))]
    {
        Duration::from_millis(if cfg!(target_os = "macos") { 500 } else { 600 })
    }
}

/// The most pixels a slanted or round gradient without an edge is drawn with, one for each it covers (4 MB): larger, a
/// small picture of it is stretched (`Gradient::coarse_size`).
const MOST_GRADIENT_PIXELS: u64 = 1 << 20;

/// The most pixels of a drawing that reaches past its box (`svg_overflow`) drawn whole, 16 MB; of a larger one, what is in
/// the window: a thing a drawing keeps far away until it is needed makes it as large as the way there.
const MOST_PAST_PIXELS: f32 = 4_194_304.0;

/// The most pixels a side a gradient's raster has: what every renderer's textures go to.
const LONGEST_RASTER: u32 = 16384;

/// What a motion changes of a box that moves no other box: its transformation (sent as its position), whether it is a
/// group (its opacity), its colours and its corners.
const MOVES_ALONE: u32 = {
    use crate::style::field::{BORDER_RGBA, DISPLAY, POSITION, RADII, RGBA, TEXT_RGBA};
    POSITION | DISPLAY | RGBA | BORDER_RGBA | TEXT_RGBA | RADII
};

// Chromium's form controls as Edge 158 draws them on Windows 11.
const CONTROL_BORDER: u32 = 0x767676FF;
const CONTROL_BORDER_HOVER: u32 = 0x4F4F4FFF;
const CONTROL_BORDER_PRESSED: u32 = 0x8D8D8DFF;
const CONTROL_BORDER_DISABLED: u32 = 0x7676764D;
const BUTTON_FACE: u32 = 0xEFEFEFFF;
const BUTTON_FACE_HOVER: u32 = 0xE5E5E5FF;
const BUTTON_FACE_PRESSED: u32 = 0xF5F5F5FF;
const FOCUS_RING: u32 = 0x101010FF;
const RESIZE_GRIP: u32 = 0x666666FF;
// The same in a dark used colour scheme (measured on Chromium 152): a button's frame is its face's colour.
const DARK_BORDER: u32 = 0x858585FF;
const DARK_BORDER_HOVER: u32 = 0xACACACFF;
const DARK_BORDER_DISABLED: u32 = 0x626262FF;
/// A disabled list's, as the page has it: faded with the whole of it.
const DARK_LIST_BORDER_DISABLED: u32 = 0x626262B3;
// What is drawn of a disabled control, light: the page shows through its frame, and through its face inside it (Edge 159, on
// white and on green).
const FIELD_FRAME_DISABLED: u32 = 0x7E7E7E5F;
const BUTTON_FRAME_DISABLED: u32 = 0x97979776;
const BUTTON_FACE_DISABLED: u32 = 0xD8D8D870;
const DARK_FACE: u32 = 0x6B6B6BFF;
const DARK_FACE_HOVER: u32 = 0x7B7B7BFF;
const DARK_FACE_PRESSED: u32 = 0x616161FF;
const DARK_FACE_DISABLED: u32 = 0x363636FF;
const DARK_FOCUS_RING: u32 = 0x99C8FFFF;
const DARK_RESIZE_GRIP: u32 = 0x171717FF;
/// Under the dark grip's pixels.
const DARK_RESIZE_GRIP_EDGE: u32 = 0xB0B0B0FF;
const CONTROL_RADIUS: f32 = 2.0;

/// `LILYFRAME_CORE_ANCHORS=0`: the view resolves every anchored box after layout and the core none, as before it placed
/// them (a comparison's switch).
fn core_anchors() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LILYFRAME_CORE_ANCHORS").map_or(true, |value| value != "0"))
}

/// An anchored box's insets (left, top, right, bottom), width and height, as its style holds them.
fn anchor_lengths(style: &crate::style::Style) -> [crate::style::Length; 6] {
    [style.length_at(344), style.length_at(360), style.length_at(376), style.length_at(392), style.length_at(88), style.length_at(104)]
}

/// Where the margin box (`outer` long) of a box centered on its anchor (`anchor-center`) starts in its containing
/// block (`size` long), from the anchor's `center` and the box's insets: kept inside its inset-modified containing block
/// when it fits there, else inside the containing block, else at its start; `unsafe` (`stays`) not moved back, `safe`
/// only off the inset-modified block's start (Chromium 152, as the core's `Pass::anchor_centered`).
fn anchor_centered(center: f64, (start, end): (f64, f64), outer: f64, size: f64, (safe, stays): (bool, bool)) -> f64 {
    let at = center - outer / 2.0;
    if stays {
        at
    } else if safe {
        at.max(start)
    } else if outer <= size - start - end {
        at.max(start).min(size - end - outer)
    } else if outer <= size {
        at.max(0.0).min(size - outer)
    } else {
        0.0
    }
}

/// The nodes by each anchor name they have, in tree order; and, once an absolute box asks, those of each name in each
/// containing block (a list whose rows each hold an anchor by one name and a box anchored to it reads each row's at once).
struct AnchorNames {
    all: HashMap<String, Vec<usize>>,
    in_block: std::cell::OnceCell<HashMap<(usize, String), BlockAnchors>>,
}

/// The anchors by one name in one containing block, in tree order. In an inline box, those in its absolute boxes are apart
/// (`held`), each after the box it is in: a box anchored there reads the last one laid out before it at once, however many
/// boxes have the name.
#[derive(Default)]
struct BlockAnchors {
    flow: Vec<usize>,
    held: Vec<(usize, usize)>,
}

/// The anchors among `nodes` (`View::anchor_nodes`) by their names.
fn anchor_names(page: &Page, nodes: &[usize]) -> AnchorNames {
    let mut all: HashMap<String, Vec<usize>> = HashMap::new();
    for &n in nodes {
        for name in page.nodes[n].anchor.as_ref().map_or(&[][..], |a| &a.names[..]) {
            all.entry(name.clone()).or_default().push(n);
        }
    }
    AnchorNames { all, in_block: std::cell::OnceCell::new() }
}

/// The containing block of the absolute node `n`: the nearest node around it that holds absolute boxes, else the page's
/// root.
fn absolute_block(page: &Page, n: usize) -> usize {
    let mut at = page.nodes[n].parent;
    while let Some(p) = at.filter(|&p| !page.nodes[p].style.contains_absolute()) {
        at = page.nodes[p].parent;
    }
    at.unwrap_or(page.root())
}

/// Whether node `n` is `of` or inside it.
fn inside(page: &Page, mut n: usize, of: usize) -> bool {
    loop {
        if n == of {
            return true;
        }
        match page.nodes[n].parent {
            Some(p) => n = p,
            None => return false,
        }
    }
}

/// The anchor a name points to for node `n`: the last node in tree order by that name, outside `n`; for an absolute box,
/// of those in its containing block (CSS Anchor Positioning 1 §2.4: an anchor is laid out before the box).
fn anchor_named(page: &Page, named: &AnchorNames, name: &str, n: usize) -> Option<usize> {
    let all = named.all.get(name)?;
    let block = Some(page).filter(|page| page.nodes[n].style.position() == crate::style::POSITION_ABSOLUTE).map(|page| absolute_block(page, n));
    let Some(block) = block.filter(|&block| page.nodes[block].parent.is_some()) else {
        return all.iter().rev().copied().find(|&a| !inside(page, a, n));
    };
    let in_block = named.in_block.get_or_init(|| {
        let mut blocks: HashMap<(usize, String), BlockAnchors> = HashMap::new();
        for (name, anchors) in &named.all {
            for &anchor in anchors {
                let mut at = page.nodes[anchor].parent;
                while let Some(p) = at {
                    if page.nodes[p].style.contains_absolute() {
                        let block = blocks.entry((p, name.clone())).or_default();
                        // (In an inline box, whose absolute boxes the view places.)
                        let inline = page.nodes[p].style.display() == crate::style::DISPLAY_INLINE;
                        match inline.then(|| laid_out_by(page, anchor, p)).flatten() {
                            Some(holder) => block.held.push((holder, anchor)),
                            None => block.flow.push(anchor),
                        }
                    }
                    at = page.nodes[p].parent;
                }
            }
        }
        blocks
    });
    let anchors = in_block.get(&(block, name.to_string()))?;
    // (Not in an absolute box laid out after `n`, as the core has it elsewhere, nor in `n`.)
    let before = anchors.held.partition_point(|&(holder, _)| holder < n);
    let held = before.checked_sub(1).map(|at| anchors.held[at].1);
    anchors.flow.iter().rev().copied().find(|&a| !inside(page, a, n)).max(held)
}

/// The absolute box `anchor` is or is in that its containing block `block` lays out after what is in flow, if any.
fn laid_out_by(page: &Page, anchor: usize, block: usize) -> Option<usize> {
    #[cfg(test)]
    HOLDERS_ASKED.with(|asked| asked.set(asked.get() + 1));
    std::iter::successors(Some(anchor), |&at| page.nodes[at].parent)
        .take_while(|&at| at != block)
        .find(|&at| page.nodes[at].style.position() == crate::style::POSITION_ABSOLUTE && absolute_block(page, at) == block)
}

#[cfg(test)]
thread_local! {
    /// How many times `laid_out_by` was asked.
    static HOLDERS_ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many fragments `Moved::places_in` looked for a point in.
    pub(crate) static PARTS_ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many times a layout is given what the view reads from its anchors: a chain of as many boxes, each anchored to the
/// one before it, is in place; two boxes that would follow each other stop there.
const ANCHOR_ROUNDS: usize = 8;

/// Whether the core places the anchored node `n` (its rules and fallbacks sent): an absolute or a fixed box, but one whose
/// containing block is an inline box (the core lays that out on its lines, where it reads no anchors).
fn core_places(page: &Page, n: usize) -> bool {
    use crate::style::{DISPLAY_INLINE, POSITION_ABSOLUTE, POSITION_FIXED};
    let position = page.nodes[n].style.position();
    if !matches!(position, POSITION_ABSOLUTE | POSITION_FIXED) {
        return false;
    }
    let block = positioned_block(page, n);
    if position == POSITION_ABSOLUTE && page.nodes[block].parent.is_some() && page.nodes[block].style.display() == DISPLAY_INLINE {
        return false;
    }
    page.nodes[n].anchor.is_some()
}

/// The containing block of the absolute or fixed node `n`: a fixed one's, the nearest transformed node around it, else the
/// page's root.
fn positioned_block(page: &Page, n: usize) -> usize {
    if page.nodes[n].style.position() != crate::style::POSITION_FIXED {
        return absolute_block(page, n);
    }
    let mut above = std::iter::successors(page.nodes[n].parent, |&p| page.nodes[p].parent);
    above.find(|&p| page.nodes[p].style.transformed()).unwrap_or(page.root())
}

/// Whether the fixed node `n` stays where it is in the window: no box around it is transformed.
fn fixed_in_window(page: &Page, n: usize) -> bool {
    page.nodes[n].style.position() == crate::style::POSITION_FIXED && positioned_block(page, n) == page.root()
}

/// Keep the default control frame only when the page has not styled the control's box.
fn uses_page_frame(node: &crate::page::Node) -> bool {
    matches!(node.control, Control::Select | Control::ListBox | Control::ColorWell)
        && (node.page_look
            || node.style.radii() != [0.0; 4]
            || node.border_sides.is_some()
            || !if node.control_dark {
                matches!(node.style.border_rgba(), DARK_BORDER | DARK_LIST_BORDER_DISABLED)
            } else {
                matches!(node.style.border_rgba(), CONTROL_BORDER | CONTROL_BORDER_DISABLED)
            })
}

/// Whether a node is the button of a file input of the browser's own look (the compiler marks its box, which has no control of
/// its own: a click on it is the input's).
fn is_file_button(node: &crate::page::Node) -> bool {
    node.control == Control::None && node.tag.is_none() && node.style.rgba() == FILL_MARKER && node.background.is_none()
        && node.name.as_deref() == Some("::file-selector-button")
}

/// A node whose background is its image only (LilyImage.FillMarker): the core paints a FILL, the host no colour.
pub const FILL_MARKER: u32 = 0x0000_0001;

/// How long the page rests after a scroll before the hover follows what is under the pointer (Chromium's ~100 ms).
const HOVER_AFTER_SCROLL: std::time::Duration = std::time::Duration::from_millis(100);
/// How often what is under a pointer that rests is looked for again while the page itself changes: at every frame of an
/// animated one, it was a tenth of its time.
const HOVER_AS_IT_CHANGES: std::time::Duration = std::time::Duration::from_millis(100);

/// How far outside the window a command is still drawn (shadows, overhanging glyphs).
const CULL_MARGIN: f32 = 128.0;

/// Where an iframe's page is shown, on screen (the draw list's space, as its clips are): its viewport's origin, the part
/// of it the boxes and iframes around it leave visible (None: out of sight, or not drawn), and the top page's viewport.
/// What its scripts' observers with the implicit root see through (Edge 158's: the top page's viewport is their root).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FramePlace {
    pub origin: (f32, f32),
    pub visible: Option<Rect>,
    pub top: Rect,
}

/// What the scripts' elements must follow since they last looked (`View::pending_element_places`): a change's splices
/// and the elements whose nodes it made, or several changes (every element's place then taken again,
/// `LiveStates::element_places`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ElementPlaces {
    Spliced { splices: Vec<crate::live::Splice>, added: Vec<(lilyframe_compiler::html::ElementId, usize)> },
    Whole,
}

/// A glyph as `paint_glyphs` draws it: its atlas, rect, texels, colour and whether it is a colour glyph (an emoji's,
/// drawn as a picture).
type GlyphQuad = (u32, Rect, Rect, u32, bool);

/// The most glyphs `paint_glyphs`' buffers keep between texts (a paragraph's; a longer text's buffer is let go).
const GLYPH_BUF_KEEP: usize = 4096;

/// The page in a window.
pub struct View {
    /// The view's number in the process (from 1), as a draw list's paint attribution names it (`DrawList::owner_marks`).
    pub inspect_id: u64,
    pub page: Page,
    pub doc: Document,
    pub options: ViewOptions,
    pub bounds: Rect,
    pub fields: HashMap<usize, Field>,
    pub(crate) scroll_y: f32,
    pub(crate) motion: ScrollAnimation,
    /// It went on already for the frame being made (`go_on_scrolling`).
    scrolled_for_frame: bool,
    pub(crate) bar: Scrollbar,
    /// The sideways bar (a page wider than its window), its thumb's drag and its held arrow.
    pub(crate) hbar: Scrollbar,
    pub(crate) drag_start_x: f32,
    pub(crate) drag_start_scroll_x: f32,
    pub(crate) arrow_pressed_x: Instant,
    pub(crate) arrow_repeated_x: Instant,
    pub selection: TextSelection,
    /// `paint_glyphs`' buffers, kept from one text to the next (a frame draws hundreds of texts; each allocated two
    /// vectors, 155 to 216 MB a minute while Scalpel's divider was dragged).
    glyph_buf: Vec<core::PaintGlyph>,
    /// The scaled texts' sizes as last drawn (`moving_raster`), by node.
    moving_texts: HashMap<u64, MovingText>,
    quad_buf: Vec<GlyphQuad>,
    /// The canvases a page's scripts drew into, by their element's id (`set_canvas`), and the node each is now.
    pub canvases: HashMap<i32, CanvasPicture>,
    pub canvas_at: HashMap<usize, i32>,
    /// The players of its scripts' media elements (`media::element`).
    pub media: crate::media::element::Elements,
    /// What the page rested at when its elements far from the screen were last looked at (`sleep_offscreen`): its
    /// geometry, scroll, boxes' scrolls and nodes.
    dormant_key: Option<(u64, u32, u64, usize)>,
    /// The scroll containers' offsets to put back once the page is laid out: after elements slept or woke, or the page was
    /// compiled again.
    dormant_scrolls: Vec<PutBack>,
    /// The answers for pictures (`electron::pictures_come`) when they were last looked at, and when the next that come
    /// may be brought in (`bring_in_pictures`).
    pictures_seen: u64,
    /// The lazy images that wait to be near the window (`view_lazy.rs`).
    pub(crate) lazy: lazy::LazyPictures,
    /// Audios and videos of the web pressed to play (`play_wanted`), and whether one asked for is still to come.
    pub(crate) media_wanted: std::collections::HashSet<String>,
    media_coming: bool,
    pictures_next: std::time::Instant,
    /// Not before then for one near the window (`pictures_due`); when the part this frame lays out began to be brought in.
    pictures_soon: std::time::Instant,
    pictures_brought: Option<std::time::Instant>,
    /// The answers that had come when the pictures were last looked at for one near the window, whether there was one, and
    /// not again before then.
    pictures_looked: std::cell::Cell<(u64, bool, std::time::Instant)>,
    /// The pictures the page's scroll is about to bring in.
    ahead: ahead::Ahead,
    /// Since when the first of the page's late fonts to have come waits for the others (`brings_fonts`), and whether the
    /// texts whose font is late are seen without it.
    fonts_since: Option<std::time::Instant>,
    late_texts_shown: bool,
    /// Element-to-node places produced by the latest `View::rebase` (including `:hover` and `@media` restyles) not yet
    /// consumed by `Scripts`, so JS element<->node maps stay synchronized when boxes are added or removed outside `Scripts`.
    pub(crate) pending_element_places: Option<ElementPlaces>,
    pub(crate) content_height: f32,
    /// Scrolled sideways (a page wider than its window), bounded by the content's width; a precise gesture's axis lock
    /// (None until its first movement; 0 free, 1 sideways only, 2 up and down only), as a Mac locks a straight swipe.
    pub(crate) scroll_x: f32,
    pub(crate) content_width: f32,
    /// How far the page's content goes left of the window, and above it (0 or less): what a page whose content goes that
    /// way scrolls to (`page_goes_back`).
    pub(crate) content_start: [f32; 2],
    pub(crate) axis_lock: Option<u8>,
    /// The nodes fixed in the window or in a box that is (`fixed_nodes`): asked for between two frames too, by a script, by
    /// the pointer, when what is fixed has changed since.
    pub(crate) fixed: std::cell::OnceCell<NodeSet>,
    pub(crate) clipped: Option<NodeSet>,
    outlined: Option<Vec<usize>>,
    pub(crate) hovered: Option<usize>,
    pub(crate) pressed: Option<usize>,
    /// The DOM already applied or cancelled activation for this release.
    pub(crate) dom_release: bool,
    /// What the user ticked of a page without scripts.
    pub(crate) ticks: crate::ticks::Ticks,
    pub(crate) clicks: HashMap<usize, u32>,
    // The page's states: where the pointer is in the view, what a press is on, the node found under the pointer.
    pub(crate) states_at: Option<(f32, f32)>,
    pub(crate) states_active: Option<usize>,
    states_hover: Option<usize>,
    /// The elements an inline svg draws that are hovered and pressed (`svg_pointer`), what was found in one lately, and those
    /// asked of first.
    pub(crate) states_drawn: [Option<lilyframe_compiler::html::ElementId>; 2],
    pub(crate) svg_lately: std::cell::RefCell<Vec<crate::svg_pointer::Lately>>,
    pub(crate) svg_loose: std::cell::RefCell<crate::svg_pointer::Loose>,
    /// Where the svgs may take the pointer, by node; and where those that move were drawn last, from their boxes' corners.
    pub(crate) svg_reaches: std::cell::RefCell<HashMap<usize, crate::svg_pointer::Reaches>>,
    pub(crate) svg_drawn: HashMap<usize, [f32; 4]>,
    pub(crate) svg_cursor: crate::svg_pointer::Cursor,
    /// What the hover was found for: the pointer, the page's scroll, the document's revision, its boxes' scrolling
    /// (`Document::scroll_serial`).
    pub(crate) states_key: (Option<(f32, f32)>, f32, u64, u64),
    /// When what is under the pointer was last looked for.
    states_looked: Option<Instant>,
    /// When the page last scrolled (the hover waits for the scroll to end, as Chromium's) and where; how far its boxes
    /// had scrolled then (`Document::scroll_serial`).
    scrolled_at: Option<Instant>,
    scrolled_y: f32,
    scrolled_boxes: u64,
    /// The paint order of the display list read at a revision.
    pub(crate) plan: Option<Plan>,
    /// Consumed once. Interaction never reads or writes a startup artifact.
    initial_plan: Option<crate::prepared::Cache>,
    /// How many times the paint order was planned, and the time it took in all in milliseconds (for measures and tests).
    pub plans: u64,
    pub plans_ms: f64,
    /// The least height of page this frame draws (`frame_filling`).
    least_height: Option<f32>,
    states_width: f32,
    /// The density of the screen they were last styled for (`set_screen_scale`).
    states_ratio: f64,
    /// `prefers-reduced-motion`, as the page's states are styled for it.
    states_less_motion: bool,
    states_height: f32,
    /// A page compiled in the process that a resize could not restyle in place (it adds or removes boxes): to be
    /// compiled again for the window's size.
    pub recompile_wanted: bool,
    /// The page runs no scripts and is read again from its file to be compiled again (`live::Reopen`): what the user did of
    /// its controls is the view's alone.
    pub(crate) read_again: bool,
    /// What is restyled was in no layout before: it goes to its styles without a transition (`measure_containers`).
    restyled_at_rest: bool,
    /// Whether the page's refusal was said (`Page::refusal`: it is then drawn no more).
    refusal_said: bool,
    /// Whether its console was told that a picture of it has more items than a frame draws (`draw::MOST_ITEMS`).
    full_said: bool,
    /// What the page's console is to be told by the host itself (its scripts' next turn takes it).
    pub(crate) says: Vec<String>,
    /// The window of a site shown as an installed app (`open_app`): its display mode, and with a Window Controls
    /// Overlay the buttons drawn over the page and the title bar regions the host gives the window.
    pub app_window: Option<crate::app_window::AppWindow>,
    /// Its host opens another page of its site in its place when its scripts ask (`Scripts::take_navigation`): said before
    /// its scripts start. Else that is the host's to decide, later: the page goes on being read meanwhile.
    pub opens_pages: bool,
    /// The host tells the page's scripts when a picture they ask for ahead is there (`img.decode()`): `take_wanted_pictures`
    /// each turn, then `Scripts::pictures_decoded`.
    pub settles_pictures: bool,
    /// The page's frames are a film's, its clock led: a text whose size moves is drawn as in a window (`moving_raster`), its time
    /// the film's, counted from this moment. (A capture's frames are each of a page that stands still.)
    pub film: Option<Instant>,
    /// The pictures asked for so since the last turn: what the page's scripts call each, and the address it is drawn by.
    pub(crate) wanted_pictures: Vec<(String, String)>,
    /// The main document's title as its scripts say it (the JS bridge's `title`), for the window's title.
    pub document_title: Option<String>,
    /// The main document's icons as its scripts say them (the JS bridge's `icons`): a JSON array of addresses.
    pub document_icons: Option<String>,
    /// The screen the window is on, for the page's `screen`: width, height, then the work area's left, top, width and
    /// height, in CSS pixels; None: the viewport stands for it.
    pub screen: Option<[f32; 6]>,
    /// The node to focus once the page is laid out (the element that had the focus before the page was compiled
    /// again, or one a script focused before that layout), and whether visibly.
    pub refocus: Option<(usize, bool)>,
    /// The node with the page's focus, asked about before it was laid out: the frame that lays it out wakes the page when it
    /// does not show, or is none (`Scripts::report_focus`).
    pub(crate) focus_watch: Option<Option<usize>>,
    /// What the next frame brings in view, once laid out, of what has the focus then (in_view.rs).
    pub(crate) seen: Option<crate::in_view::Seen>,
    /// How many times the page changed its nodes: replaced by one compiled again (`replace_page`) or its scripts'
    /// changes compiled into it (`rebase`). What a host keeps by node, such as its iframes' web views, is read again
    /// when it changes.
    pub page_serial: u64,
    /// What it shows is not its page, which failed (failed.rs): 1, the page that says so; 2, nothing, that one failed too.
    pub(crate) failed: u8,
    /// Its host was told (`just_failed`).
    pub(crate) failure_told: bool,
    // Selecting with the mouse.
    pub(crate) selecting: bool,
    pub(crate) held: bool,
    pub(crate) presses: u32,
    /// What a double or a triple press selected: a drag from there goes by whole words, or whole texts.
    pub(crate) pressed_text: Option<(crate::selection::Place, crate::selection::Place)>,
    pub(crate) down_at: Instant,
    pub(crate) down_point: (f32, f32),
    pub(crate) drag_point: (f32, f32),
    // The scrollbar's thumb and arrows.
    pub(crate) drag_start_y: f32,
    pub(crate) drag_start_scroll: f32,
    pub(crate) arrow_pressed: Instant,
    pub(crate) arrow_repeated: Instant,
    // Date and time inputs (dates.rs): the one the keyboard is in, its part (a field's index, -1 its indicator), the part a
    // press chose before the focus reached it, the highlighted field's text colour, what is being typed, the values to
    // tell the page's scripts.
    pub(crate) date_node: Option<usize>,
    pub(crate) date_part: i32,
    pub(crate) date_pressed_part: Option<i32>,
    pub(crate) date_text_rgba: u32,
    pub(crate) date_typing: lilyframe_compiler::dates::DateTyping,
    pub(crate) form_inputs: Vec<(usize, String)>,
    // The text the user typed into fields (not a date input's), for a Froglet page's input handlers.
    pub(crate) field_inputs: Vec<(usize, String)>,
    // The slider the pointer holds, with its value before the press; whether the page's DOM moves its sliders itself.
    pub(crate) slider_held: Option<(usize, f64)>,
    pub(crate) dom_slides: bool,
    pub(crate) dates_touched: Vec<usize>,
    // The open picker of a date or time input (date_picker.rs).
    pub(crate) date_picker: Option<Box<crate::date_picker::OpenPicker>>,
    // Fields.
    pub(crate) editing: Option<usize>,
    pub(crate) caret_shown: Instant,
    pub(crate) reveal_caret: bool,
    // The page's editing (editing.rs): its caret, its host's node, whether the press was given it, and the selection's ends
    // as the scripts know them (what the user selects since is told them).
    pub(crate) edit_caret: Option<crate::editing::EditCaret>,
    pub(crate) edit_host: Option<usize>,
    pub(crate) press_edits: bool,
    pub(crate) selection_told: SelectionEnds,
    pub(crate) field_scroll: HashMap<usize, f32>,
    pub(crate) field_scroll_y: HashMap<usize, f32>,
    /// Scrolls waiting for layout. A missing axis keeps its current offset.
    pub(crate) script_box_scrolls: Vec<(usize, Option<f64>, Option<f64>)>,
    /// The scroller the current precise gesture is latched to (see `precise_scroll`).
    pub(crate) scroll_latch: Option<crate::input::ScrollLatch>,
    /// When the window's own scroll last took a scroll event (`held`): None when the page took the last one.
    pub(crate) window_scrolled: Option<Instant>,
    pub(crate) scrolled_down: bool,
    /// The page being drawn to be held, not in a frame.
    pub(crate) hold: Option<crate::held::Holding>,
    /// Boxes of the page that scroll (overflow auto, scroll; the C# host's 90a02fdd): each one's bars (the window's style,
    /// their own pointer and fade), its scrollport where it was last drawn (as laid out, and where it is seen once the
    /// page's sideways scroll moved it), its bars where they were drawn this frame in painting order (the last over a
    /// point is on top), and the thumb being dragged (box, sideways, the pointer's start, the box's scroll then).
    pub(crate) box_bars: HashMap<usize, (Scrollbar, Scrollbar)>,
    pub(crate) scrollports: HashMap<usize, (Rect, Rect)>,
    /// The clip commands open while painting; kept from frame to frame.
    clip_commands: Vec<usize>,
    /// The boxes the last frame drew as planes seen in depth.
    pub(crate) planes: crate::planes::Planes,
    /// The transformed boxes (`moved_boxes`), found once for the document's revision, its boxes' scrolling, the scene
    /// the number of nodes and the scale they were found at.
    turned: std::cell::RefCell<(PlacesKey, std::rc::Rc<TurnedBoxes>)>,
    /// Where the boxes in planes are drawn, each asked of the core once while nothing moves (`drawn_in_plane`).
    plane_places: std::cell::RefCell<(PlacesKey, HashMap<usize, Option<[f64; 4]>>)>,
    /// What was found at a few points since the page last changed (`found_at`).
    lately_found: std::cell::RefCell<(FoundKey, Vec<Found>)>,
    /// The window's bars' look over a dark background (`ScrollbarStyle::on_dark`), vertical and sideways: made at its
    /// first use, again once the look changes (`bar_style`).
    dark_bars: Option<(ScrollbarStyle, ScrollbarStyle)>,
    /// The looks boxes' own bars ask for (`ScrollbarStyle::styled`), by what they ask, the room they were laid out with
    /// and whether over a dark background: made at their first use, again once the look changes (`bar_style`).
    box_looks: Vec<(lilyframe_compiler::computed::CompiledScrollbar, f32, bool, ScrollbarStyle)>,
    /// The window's bars are in the look the page gave them (`page_bar_style`), not the window's style
    /// (`options.scrollbar`), which its boxes' bars start from.
    page_bar: bool,
    pub box_geometry: Vec<(usize, Geometry, Geometry, Rect)>,
    /// The clip-path coverage textures made, the oldest first (the last 48 kept).
    /// (Their names, the last frame that drew them, their pixels.)
    clip_textures: std::collections::VecDeque<(String, u64, u64)>,
    /// The pictures of borders' sides cut aslant (`cut_side`), by name, with the last frame that drew each.
    cut_sides: std::cell::RefCell<std::collections::VecDeque<(String, u64)>>,
    /// Whether each node scaled more one way than the other holds a text (`squashes_a_text`), in which frame.
    squashed: std::cell::RefCell<(u64, HashMap<usize, bool>)>,
    /// The last large shapes drawn in parts (`paint_shape_parts`).
    shape_parts: Vec<ShapeParts>,
    pub(crate) strokes: crate::text_stroke::Strokes,
    /// Whether the text being drawn is the first of its element's lines, and the last; and how wide the lines of the box its
    /// decoration is of are together (`TextInset`).
    line_ends: ([bool; 2], f32),
    /// The texts each background cut to them is seen through (`paint_text_mask`), by its element, and the list they were
    /// found in: the frame, where the list is and how long, and which reading of it.
    clip_texts: ((u64, usize, usize, u64), HashMap<usize, Vec<(usize, usize)>>),
    /// The box-shadow textures asked of the host, by what they hold (found again without a string).
    pub(crate) shadow_textures: crate::shadow::Cache,
    /// The page's `<video>` nodes, and what the view keeps of each (its player, its picture).
    media_nodes: Vec<usize>,
    videos: HashMap<usize, crate::video::Video>,
    /// Videos let go while the host was not at hand (their nodes went in `rebase`): their textures given back at the
    /// next frame.
    retired_videos: Vec<crate::video::Video>,
    /// The view transition of the page that is on, the elements the frame being drawn draws apart for it, and the rasters it
    /// kept from being forgotten, forgotten at the next frame.
    transition: Option<Box<transition::ViewTransition>>,
    apart: Option<Box<transition::Apart>>,
    rasters_let_go: Vec<String>,
    /// The right end of each line of the blocks that ellipsize (text-overflow), by block and baseline: their text runs'
    /// furthest right edge in this frame's commands.
    ellipsis_lines: HashMap<(usize, u32), (f32, f32)>,
    /// The left edge and width of the clip of each block that ellipsizes, as painted in this frame's commands.
    ellipsis_clips: HashMap<usize, (f32, f32)>,
    pub(crate) box_drag: Option<(usize, bool, f32, f64)>,
    /// The node the keys scroll from (the last pressed; the C# host's b81b94c1): its innermost box that scrolls that way
    /// moves before the page.
    pub(crate) keys_scroll_from: Option<usize>,
    /// The current precise scroll's phases (the fingers', the momentum's), as `precise_scroll` was given them.
    pub(crate) precise_phase: (u8, u8),
    /// The window's elastic band past an end (macOS's rubber band): pixels the page is drawn past its scroll (negative:
    /// pulled down past the top), never a scroll position; `stretch_raw` the fingers' pull before the band's resistance;
    /// `bounce` its way back; `momentum_absorbed` once a momentum reached an end (the rest of it is not applied).
    pub(crate) stretch: f32,
    pub(crate) stretch_raw: f32,
    pub(crate) bounce: Option<crate::scroll::Bounce>,
    pub(crate) momentum_absorbed: bool,
    pub(crate) last_precise: Option<Instant>,
    /// The page's zoom (1 for 100 %): a host lays it out for its window's size over it and draws it that much larger
    /// (FrogLight: the device's scale times it); `pinch` the trackpad pinch's magnification over it (Chromium's
    /// pinch-zoom: the page keeps its layout, drawn larger; see `pinch::Pinch`); `window_pointer` where the pointer is in
    /// the window before the magnification (the window's own bars are not magnified).
    pub(crate) zoom: f32,
    /// The page's own gutter at zoom 1 (its compiled scrollbar width), kept once the zoom changes it.
    pub(crate) native_gutter: Option<f32>,
    pub(crate) pinch: crate::pinch::Pinch,
    pub(crate) window_pointer: (f32, f32),
    rest_look: HashMap<usize, (u32, u32)>,
    pub(crate) field_selecting: bool,
    pub(crate) field_presses: u32,
    pub(crate) field_down_at: Instant,
    pub(crate) field_down_point: (f32, f32),
    /// A key the view used: the character it would type is not typed (FrogUI's SwallowTypedCharacters).
    pub(crate) swallow_text: bool,
    /// Ctrl held (a list box's Ctrl+click adds or takes away an option).
    pub(crate) ctrl: bool,
    pub cursor: CursorShape,
    /// Where the pointer was when the page last worked its cursor out (the window's units, as `cursor_for` takes it):
    /// worked out again there when the page changes under a pointer that does not move (`update_cursor`). None when the
    /// last event's cursor is not the page's to work out again (a bar, a drag, a field pressed) or the pointer left.
    pub(crate) cursor_point: Option<(f32, f32)>,
    /// What the cursor was last worked out from (`update_cursor`).
    pub(crate) cursor_key: Option<CursorKey>,
    /// Counts the page's restyles: what the host works a cursor out from (a node's `click`, its field) may have changed
    /// with no change in the core.
    pub(crate) cursor_generation: u64,
    /// Where this page is shown when it is an iframe's (the view around it sets it as it paints it): its scripts'
    /// observers with the implicit root see the top page's viewport through it (`Scripts`' `frame`); None for the top
    /// page.
    pub frame_place: Option<FramePlace>,
    /// What the window shows of the page around it all, for an iframe's page, in the same coordinates as `bounds`, and
    /// whether a lazy iframe in it is loaded at a distance from that (`frames::LAZY_DISTANCE`): in the window's own origin's
    /// pages, as the margin of an IntersectionObserver's root holds; another's once it is in view. None for the window's
    /// own page (its `bounds`).
    pub(crate) top_view: Option<(Rect, bool)>,
    /// How far to the left of where it is drawn an iframe's page then shows: the sideways scrolls of the windows around it,
    /// which move all they drew once it is drawn (`sideways`, in the painting).
    pub(crate) drawn_left: f32,
    /// An iframe's page told nothing of the page around it (its scripts' `frame` is `[]`, no place): an iframe with a
    /// `sandbox` attribute, one whose host cannot read its attributes (a page opened from a bundle), and every iframe
    /// within such a one. An opaque origin learns nothing of the page that embeds it.
    pub frame_withheld: bool,
    /// It is being scrolled by its window (`lead`): painted further the way the scroll goes.
    pub moved_by_window: bool,
    /// Messages for its iframes' pages (`contentWindow.postMessage`), by iframe node: given to each frame's world at its
    /// next turn (`frames.rs`), kept until it has one. Each the origin of this page, a newline, the bridge's message.
    pub(crate) frame_posts: HashMap<usize, Vec<crate::frames::Posted>>,
    /// Messages its iframes' pages posted to it (`parent.postMessage`), with their iframe nodes: its scripts' next turn.
    pub(crate) frame_messages: Vec<(usize, String)>,
    /// Whether the page's scripts move its focus themselves at Tab (`Scripts`); else the core does.
    pub(crate) scripted: bool,
    /// The turns those scripts had: by then they heard which of its iframes had loaded (`frames::go_on`).
    pub(crate) turns: u64,
    /// Whether the page an iframe shows has the focus of the pages around it; None for a window's own page.
    pub(crate) focus_here: Option<bool>,
    /// Its script gave the focus to one of its elements, which it had not: the page around gives it to the iframe.
    pub(crate) takes_focus: bool,
    /// Tab went past the last thing this page stops at (backwards: true), an iframe's; and past that of the iframe with this
    /// page's focus: this page's Tab goes on from it.
    pub(crate) tab_left: Option<bool>,
    pub(crate) tab_out: Option<bool>,
    /// Its iframes as each one's page finds the others (`parent.frames[name]`), shared with them, with the serial
    /// each keeps while its node moves; None until they are listed again (`list_frames`).
    pub(crate) frame_list: std::rc::Rc<std::cell::RefCell<Vec<crate::frames::Sibling>>>,
    pub(crate) frame_serials: HashMap<usize, u64>,
    pub(crate) frames_listed: bool,
    /// An iframe's page's: its serial and the list it is in, the page around it's.
    pub(crate) siblings: Option<(u64, std::rc::Rc<std::cell::RefCell<Vec<crate::frames::Sibling>>>)>,
    /// The same of the pages around it, the nearest first (`top.frames[name]` in an iframe's iframe).
    pub(crate) outer: Vec<(u64, std::rc::Rc<std::cell::RefCell<Vec<crate::frames::Sibling>>>)>,
    /// What it has of the messages for pages further than its own iframes and the page around it.
    pub(crate) far: crate::frames::FarPosts,
    /// The pages it, or one of its iframes', asked to go elsewhere, on their way there (`frames::exchange_goes`).
    pub(crate) goes: Vec<crate::goes::Routed>,
    /// The history it shares with the pages around it and its iframes'.
    pub(crate) joint: std::rc::Rc<std::cell::RefCell<crate::goes::Joint>>,
    /// Its iframes that show another document since its scripts were last told (`__lily_frame_went`).
    pub(crate) frames_went: Vec<usize>,
    /// The documents of its iframes its own scripts read before their frames started.
    pub(crate) frames_ahead: std::cell::RefCell<Vec<crate::frames::Ahead>>,
    /// The origin of its page, serialized (`frames::origin_of`: "null" for a file's, as a browser's file: pages have;
    /// "" for an opaque one, a sandbox's without allow-same-origin): what a message's target origin is checked against,
    /// and the origin its messages come from. An iframe's page's is set as it starts (a srcdoc's is its page's).
    pub(crate) origin: String,
    /// An iframe's page's: the origin of the page around it (its `parent.postMessage`'s target is checked against it).
    pub(crate) parent_origin: Option<String>,
    /// An iframe's page's: the origins of the pages around it, the nearest first (HTML's `location.ancestorOrigins`).
    pub(crate) ancestors: Vec<String>,
    /// The addresses of its page and of the pages around it, the nearest first, without their fragments: what an iframe may
    /// show no third time (`holds_itself`). Never told to a page. The iframes' pages of the whole window, counted together.
    pub(crate) within: Vec<std::rc::Rc<str>>,
    pub(crate) framed: crate::frames::Framed,
    /// The address its request named as the page it came from (`document.referrer`), empty without one.
    pub(crate) referrer: String,
    /// Who it asks the main process as (an Electron app's window; the window's page by default), said for every turn of its
    /// scripts and every frame it is drawn in (`electron::asked_by`).
    pub(crate) asker: crate::electron::Asker,
    /// The sandbox it is in, an iframe's page's: its iframe's own and those around, which hold for the pages within it too.
    pub(crate) sandboxed: crate::frames::Sandboxed,
    /// `bounds` on screen, where the draw list puts them as this frame starts (through the transformations around this
    /// view, not its elements' own): what its iframes' places are measured in.
    pub(crate) screen_bounds: Rect,
    /// The device pixels a CSS pixel covered at the last frame (the host's `pixel_scale`: the screen's scale times the
    /// page's zoom, as a browser's `devicePixelRatio`). The screen's until the first frame, an iframe's the page's around it.
    pub(crate) pixel_ratio: f32,
    pub frames: u64,
    pub(crate) wake: Option<Instant>,
    /// The page's snap containers (`snap`).
    pub(crate) snapping: crate::snap::Snapping,
    fonts_for_faces: HashMap<String, String>,
    /// What the content's height was walked for (the boxes' revision, what is fixed and clipped).
    height_for: Option<(u64, u64)>,
    /// Bumped each time what is fixed and clipped is looked for again.
    pub(crate) subtrees_version: u64,
    /// The nodes that drag the window or keep from it (`app_regions`), as found at that `subtrees_version` of that page.
    pub(crate) region_nodes: std::cell::RefCell<Option<((u64, u64, usize), Vec<usize>)>>,
    /// The nodes whose places are by anchors (`resolve_anchors`), as found at that `subtrees_version`; with those that
    /// are anchors, all the nodes with an anchor spec.
    anchored: Option<(u64, Vec<usize>)>,
    anchor_nodes: Vec<usize>,
    /// Those of the anchored nodes the view resolves when the core places the others (`core_places`), found as their
    /// records are sent.
    view_anchored: Vec<usize>,
    /// The lengths an anchored box the view places was given (its insets, width and height), and those the view wrote
    /// it (`resolve_anchors`): while its style holds the second, the first are its own (an `anchor-center` box's
    /// inset-modified containing block; what it gets back when the core takes it over: `restore_declared`).
    anchor_written: HashMap<usize, ([crate::style::Length; 6], [crate::style::Length; 6])>,
    /// The core places the absolute anchored boxes (`Document::sync_anchors`; `LILYFRAME_CORE_ANCHORS=0`: the view
    /// resolves them all after layout, as before).
    pub(crate) core_anchors: bool,
    /// Those on an offset path of their containing blocks (`resolve_motion_paths`), found with them.
    on_paths: Vec<usize>,
    /// position: sticky against the window's scroll: the sticky boxes not inside another scroll container (found again
    /// when boxes may have moved), each node under one of them, and how far each is drawn from where the core put it.
    sticky_for: (u64, u64),
    /// The scroll, the window's height and the layout they were last placed for (`follow_sticky`).
    sticky_at: (u32, u32, u64, u64),
    pub(crate) sticky_boxes: Vec<crate::held::StickyBox>,
    pub(crate) sticky_of: HashMap<usize, usize>,
    sticky_offsets: HashMap<usize, f32>,
    /// Where the page's iframes find their pages (the site's folder, the page's): set by the host; None, they show none.
    pub frame_site: Option<crate::frames::FrameSite>,
    /// What runs the scripts of the page's iframes (a JS world each): set by the host; None, they do not run.
    pub worlds: Option<crate::frames::Worlds>,
    /// What runs the Froglet logic of the page's iframes' pages: set by the host when the user granted it; None, it
    /// does not run.
    pub froglet_worlds: Option<crate::frames::FrogletWorlds>,
    /// The MathML assembly glyphs the page and its frames share (security audit R1), and this page's key in it (0: its
    /// page was not compiled here).
    pub math_budget: std::rc::Rc<lilyframe_compiler::compiler::MathBudget>,
    pub math_budget_key: u64,
    /// The page's iframes showing a page of ours, by node, once drawn or loaded; the nodes of those it has (found once).
    pub(crate) iframes: HashMap<usize, crate::frames::Frame>,
    /// Iframes' pages gone while a script ran (the page restructured inside a script's call: `give_frames`), freed at the
    /// view's next frame: a frame's JS world cannot be freed while another world is entered (V8 aborted the process).
    pub(crate) retired_frames: Vec<crate::frames::Frame>,
    pub(crate) iframe_nodes: Option<Vec<usize>>,
    /// The iframe pressed in (it has the pointer until the release), the one last under the pointer.
    pub(crate) pointer_frame: Option<usize>,
    pub(crate) hover_frame: Option<usize>,
    /// The page's scripts were told the pointer left the page for one of its iframes (`script_input`).
    pub(crate) pointer_left_for_frame: bool,
    /// The context menu the last press or release asks for (text_at.rs), until the host takes it.
    pub(crate) menu_asked: Option<crate::text_at::MenuAsked>,
    /// The page's scripts heard a press not yet released: the pointer is theirs until then, over an iframe too.
    pub(crate) page_pressed: bool,
    /// The page's script has the pointer locked (pointer_lock.rs).
    pub(crate) pointer_lock: bool,
    /// GLFW's modifier bits with the pointer's last event (`Session::pointer`): its iframes' pages hear them with it.
    pub(crate) pointer_mods: i32,
    /// An iframe's page: its fonts are reported by the page around it (with its own), not to the host.
    pub(crate) nested: bool,
    pub(crate) own_fonts: Vec<(String, f32)>,
    pub(crate) fonts_changed: bool,
    /// The page's running transitions and animations (CSS Transitions 1, CSS Animations 1), and whether its animations
    /// were started (with its first frame).
    transitions: crate::motion::Transitions,
    animations: crate::motion::Animations,
    animations_started: bool,
    /// A script set an animation's clock since the last moment worked out, and how much was worked out between two frames
    /// for such (`bring_clocks`).
    pub(crate) clocks_set: bool,
    late_moments: usize,
    motion_epoch: Instant,
    /// When the page's first animations started (`motion_now`'s ms), which the inline svgs' animations count from
    /// (`Host::svg_motion_time`): kept by a page compiled again, as its animations carry on.
    pub(crate) svg_motion_epoch: Option<f64>,
    /// What transitions and animations moved out of the window and the core does not have yet, by node: sent once it
    /// comes near the window (a spinner scrolled away does not lay the page out at every frame).
    motion_stale: HashMap<usize, u32>,
    /// Whether some of it may move other boxes.
    motion_stale_lays: bool,
    /// For a node whose transformation waits there and became transformed or stopped being so: whether the core has it
    /// transformed (what the paint order reads, so that its stacking contexts are the core's).
    motion_core_transformed: HashMap<usize, bool>,
    /// A capture's clock: a 60th of a second a frame, whatever the machine's speed (as LilyFrameDesktop's).
    pub motion_virtual_clock: bool,
    /// The time between two frames of the screen the page is shown on, for its scripts' animation frames (the host's, each
    /// turn; None: not known, a frame 16 ms after it is asked for).
    pub frame_step: Option<std::time::Duration>,
    /// Whether the engine draws text corrected (asked once, at the first turned text).
    text_corrected: Option<bool>,
    /// The raster each node last showed each SVG or gradient at, and the one before when the two are a pixel apart at
    /// most (a scroll that moves its snapped edges: both kept); whether one was being made this frame.
    shown_rasters: NodeRasters,
    twin_rasters: NodeRasters,
    /// The nodes that showed a picture they did not have before, and in which frame (`let_go_of_older`).
    new_rasters: HashMap<usize, u64>,
    /// The bands made of each node's large gradients: their picture's key, and which (`paint_gradient_bands`).
    /// (And the last frame that drew it so.)
    gradient_bands: HashMap<usize, Vec<(String, Vec<u32>, u64)>>,
    /// The nodes that drew one in the last frame.
    bands_drawn: Vec<usize>,
    /// The large gradients workers make, by the nodes that wait for them; the rasters of nodes that went.
    gradients_waited: gone::Waited,
    gradients_moving: moving::Moving,
    /// What the boxes whose picture changes show until the new one is there.
    changing: changing::Changing,
    rasters_gone: gone::Gone,
    rasters_pending: bool,
    /// The pictures drawn, kept for the next frame (`view_painted`).
    painted: painted::PaintedPictures,
    /// The svg being drawn on another thread for a node whose picture a script changes at each frame (`Host::svg_late`).
    late_svgs: HashMap<usize, String>,
    /// A raster image drawn by the last frame is still being decoded by a worker (`media_loading`).
    images_decoding: bool,
    /// An iframe's page: its parent's clock of this frame (an iframe's animations follow it, a capture's virtual one).
    pub(crate) motion_clock: Option<f64>,
    /// The page this one replaced (compiled again), until its elements are matched with this page's (`adopt`).
    previous: Option<Box<Previous>>,
    /// What the replaced page had running, carried on with the first frame (its states applied).
    adoption: Option<Box<Adoption>>,
    /// Window border / corner radius preferences read from root CSS or MOSS tokens.
    pub window_border: lilyframe_compiler::compiler::WindowBorder,
}

/// The page a view showed before it was compiled again: its nodes, its transitions and animations, and what the user was
/// in the middle of on them.
struct Previous {
    nodes: Vec<crate::page::Node>,
    transitions: crate::motion::Transitions,
    animations: crate::motion::Animations,
    hands: Hands,
}

/// Where a scroll container is to be put back once laid out (by place), and where it was put when it already was and waits
/// for the page's first frame (`View::put_scrolls_back`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PutBack {
    pub(crate) node: usize,
    pub(crate) to: (f64, f64),
    pub(crate) put: Option<(f64, f64)>,
}

/// What the user typed, scrolled, selected and holds, by the page's nodes (the view's fields of the same names).
struct Hands {
    fields: HashMap<usize, Field>,
    field_scroll: HashMap<usize, f32>,
    field_scroll_y: HashMap<usize, f32>,
    /// Where its boxes are scrolled; those that wait for a layout to be put there.
    scrolls: Vec<PutBack>,
    dormant_scrolls: Vec<PutBack>,
    script_box_scrolls: Vec<(usize, Option<f64>, Option<f64>)>,
    box_bars: HashMap<usize, (Scrollbar, Scrollbar)>,
    box_drag: Option<(usize, bool, f32, f64)>,
    scroll_latch: Option<crate::input::ScrollLatch>,
    keys_scroll_from: Option<usize>,
    pressed: Option<usize>,
    states_active: Option<usize>,
    slider_held: Option<(usize, f64)>,
    clicks: HashMap<usize, u32>,
    form_inputs: Vec<(usize, String)>,
    field_inputs: Vec<(usize, String)>,
    editing: Option<usize>,
    edit_caret: Option<crate::editing::EditCaret>,
    edit_host: Option<usize>,
    selected: SelectionEnds,
    selection_told: SelectionEnds,
    pointer_frame: Option<usize>,
    hover_frame: Option<usize>,
    /// The date and time inputs the user changed or is in, as they stand.
    dates: Vec<(usize, Box<lilyframe_compiler::dates::DateInput>)>,
    date_node: Option<usize>,
    date_picker: Option<Box<crate::date_picker::OpenPicker>>,
}

impl Hands {
    /// The nodes it is on.
    fn nodes(&self) -> impl Iterator<Item = usize> + '_ {
        let ends = [self.selected.0, self.selected.1, self.selection_told.0, self.selection_told.1];
        let latched = self.scroll_latch.and_then(|l| if let crate::input::ScrollLatch::Field(n) = l { Some(n) } else { None });
        let one = [self.keys_scroll_from, self.pressed, self.states_active, self.editing, self.edit_host, self.pointer_frame, self.hover_frame];
        let dated = [self.date_node, self.date_picker.as_ref().map(|p| p.input())];
        let held = [self.box_drag.map(|d| d.0), self.slider_held.map(|s| s.0), self.edit_caret.map(|c| c.spot.node()), latched];
        let typed = self.form_inputs.iter().chain(&self.field_inputs).map(|t| t.0).chain(self.dates.iter().map(|d| d.0));
        let scrolls = self.scrolls.iter().chain(&self.dormant_scrolls).map(|s| s.node);
        let scrolled = scrolls.chain(self.script_box_scrolls.iter().map(|s| s.0)).chain(self.box_bars.keys().copied());
        let fields = self.fields.keys().chain(self.field_scroll.keys()).chain(self.field_scroll_y.keys()).chain(self.clicks.keys()).copied();
        ends.into_iter().flatten().map(|p| p.leaf).chain([&one[..], &dated, &held].concat().into_iter().flatten()).chain(typed).chain(scrolled).chain(fields)
    }
}

/// What is kept by node, at its nodes' new places.
fn remap_in_place<V>(m: &mut HashMap<usize, V>, place: impl Fn(usize) -> Option<usize>) {
    if m.is_empty() {
        return;
    }
    let entries: Vec<(usize, V)> = m.drain().filter_map(|(n, v)| place(n).map(|p| (p, v))).collect();
    m.extend(entries);
}

/// `remap_in_place`, which gives what those that went held.
fn remap_taking<V>(m: &mut HashMap<usize, V>, place: impl Fn(usize) -> Option<usize>) -> Vec<V> {
    let mut gone = Vec::new();
    for (n, v) in std::mem::take(m) {
        match place(n) {
            Some(p) => drop(m.insert(p, v)),
            None => gone.push(v),
        }
    }
    gone
}

/// The rows of a band of a large gradient (`View::paint_gradient_bands`), and a band's name by its gradient's.
const BAND_ROWS: u32 = 256;

fn band_name(key: &str, band: u32) -> String {
    format!("{key}|r{}+{BAND_ROWS}", band * BAND_ROWS)
}

fn band_pixels(key: &str) -> u64 {
    named_size(key).map_or(0, |(w, h)| w * h.min(u64::from(BAND_ROWS)))
}

/// The bands of the nodes that went, as `NodeRasters::take_gone` gives the other rasters.
fn take_bands(m: &mut HashMap<usize, Vec<(String, Vec<u32>, u64)>>, place: impl Fn(usize) -> Option<usize>) -> Vec<(u64, String, u64)> {
    let bands = remap_taking(m, place).into_iter().flatten();
    bands.flat_map(|(key, bands, _)| bands.into_iter().map(move |b| (gone::mark(&band_name(&key, b)), band_name(&key, b), band_pixels(&key)))).collect()
}

/// The pixels of a raster, `address|WxH|…`, whatever is before its size.
fn named_size(raster: &str) -> Option<(u64, u64)> {
    raster.rsplit('|').filter_map(|part| part.split_once('x')).filter_map(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).last()
}

fn named_pixels(raster: &str) -> u64 {
    named_size(raster).map_or(0, |(w, h)| w * h)
}

/// A selection's anchor and focus.
type SelectionEnds = (Option<crate::selection::Place>, Option<crate::selection::Place>);

/// What a node is painted with in the stacking context of a fixed box of negative z-index (`View::over_fixed_behind`):
/// outside that context, as its own background (the context itself), in its flow, with the positioned box of z-index
/// auto it is in, or with the stacking context it is in (each the outermost below the context).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layer {
    Outside,
    Background,
    InFlow,
    Positioned(usize),
    Context(usize),
}

/// The node painted over the others found so far at a point (`View::topmost`): its ancestors from the tree's root, each
/// one's place among them, and for each the place of the nearest stacking context at or above it and the deepest
/// positioned box between the two.
#[derive(Default)]
struct Topmost {
    path: Vec<usize>,
    index: HashMap<usize, usize>,
    context: Vec<usize>,
    positioned: Vec<Option<usize>>,
}

/// A box of the page scrolled away from its origin (`View::scrolled_boxes`): its node, the last node of its subtree, and
/// how far right and down it is scrolled.
#[derive(Debug, Clone, Copy)]
struct Scrolled {
    node: usize,
    end: usize,
    x: f64,
    y: f64,
}

/// A box of the page drawn through a transformation: its node, the last node of its subtree, the nearest such box it is in
/// (its place among them), and the map from where a point is drawn to where what is there is laid out, `x' = a x + c y + e`,
/// `y' = b x + d y + f`; none for a box flattened to a line, where nothing is found.
#[derive(Debug, Clone, Copy)]
struct Turned {
    node: usize,
    end: usize,
    around: Option<usize>,
    /// From the page, or, when `apart`, from what the transformed box around it is laid out in.
    back: Option<[f64; 6]>,
    /// Its parts among all (`TurnedBoxes::parts`), for a box the columns broke: `back` is then the one about the whole of it.
    parts: (usize, usize),
    /// It, or a box around it, is drawn in parts: a point goes back through one box after the other.
    apart: bool,
}

/// A part of a transformed box the columns broke (`Document::parts`): its fragment, and what takes a point back through the
/// transformation about it.
#[derive(Debug, Clone, Copy)]
struct TurnedPart {
    fragment: Rect64,
    back: Option<[f64; 6]>,
}

/// A rectangle as the core has it: x, y, width, height.
type Rect64 = [f64; 4];

/// A point through a map (`Turned::back`).
fn through([a, b, c, d, e, f]: [f64; 6], (x, y): (f64, f64)) -> (f64, f64) {
    (a * x + c * y + e, b * x + d * y + f)
}

/// A box of the page painted from a whole device pixel (`Style::settles`): its node, the last node of its subtree, the
/// nearest such box it is in (its place among them), and how much further than where it is laid out it is painted.
#[derive(Debug, Clone, Copy)]
struct Settled {
    node: usize,
    end: usize,
    around: Option<usize>,
    by: (f64, f64),
}

/// The page's transformed boxes in tree order, those on whole device pixels, and the runs of the scene's items in the
/// outermost ones.
#[derive(Debug, Default)]
struct TurnedBoxes {
    boxes: Vec<Turned>,
    parts: Vec<TurnedPart>,
    settled: Vec<Settled>,
    runs: Vec<std::ops::Range<usize>>,
    /// The boxes with columns in no other such box, each with the last node of its subtree: no box out of them is in fragments,
    /// and the core is asked of none.
    columns: Vec<(usize, usize)>,
}

impl TurnedBoxes {
    /// Whether `n` is in a box with columns.
    fn in_columns(&self, n: usize) -> bool {
        let before = self.columns.partition_point(|&(container, _)| container < n);
        before > 0 && n <= self.columns[before - 1].1
    }
}

/// What the places of the page's boxes hold for: the document's revision, its scroll containers' offsets', its scene's, how
/// many nodes it has and its scale (`places_key`).
type PlacesKey = (u64, u64, u64, usize, u64);

/// What `found_at` answers for: the places of the boxes, what is fixed or clips, the page and the frame last drawn.
type FoundKey = (PlacesKey, u64, u64, u64);

/// A point of the page (its coordinates' bits), whether it was looked for among the boxes fixed in the window, and what was
/// there.
type Found = ((u32, u32, bool), Option<usize>);

/// What draws the page's boxes elsewhere than where they are laid out, which is all the scene knows: the boxes that
/// scroll and the transformed ones.
pub(crate) struct Moved {
    scrolled: Vec<Scrolled>,
    turned: std::rc::Rc<TurnedBoxes>,
    /// What `back` answered so far, for each transformed box and point of the page (its coordinates' bits): what is in one box
    /// is looked at one after the other, and a box in others goes on from the answer of the one around it.
    asked: std::cell::RefCell<std::collections::HashMap<(usize, u64, u64), Places>>,
}

/// Where a point of the page is in a transformed box (`Moved::back`).
type Places = std::rc::Rc<[(f64, f64)]>;

/// The most places a point of the page has in a transformed box: fragments drawn over one another, in boxes that are too.
const MOST_PLACES: usize = 64;

/// The most answers `Moved::back` keeps: past them it starts again with none.
const MOST_ASKED: usize = 4096;

impl Moved {
    /// The nearest transformed box `n` is or is in.
    fn around(&self, n: usize) -> Option<&Turned> {
        let boxes = &self.turned.boxes;
        let mut at = boxes.partition_point(|t| t.node <= n).checked_sub(1);
        while let Some(t) = at.map(|i| &boxes[i]) {
            if n <= t.end {
                return Some(t);
            }
            at = t.around;
        }
        None
    }

    /// Where a point of the page is in what `turned` holds, as laid out: one place in a box drawn at once, none where it is flattened.
    /// In one drawn in parts, or in another that is, a place in each part drawn there, from the last, then beside the nearest, for
    /// what goes over its edge.
    fn back(&self, turned: &Turned, at: (f64, f64)) -> Places {
        let key = |turned: &Turned| (turned.node, at.0.to_bits(), at.1.to_bits());
        let mut asked = self.asked.borrow_mut();
        // The boxes from it out to one whose answer is known, or to the page.
        let mut chain = Vec::new();
        let mut places = None;
        let mut next = Some(turned);
        while let Some(turned) = next {
            places = asked.get(&key(turned)).cloned();
            if places.is_some() {
                break;
            }
            chain.push(turned);
            next = turned.around.filter(|_| turned.apart).map(|around| &self.turned.boxes[around]);
        }
        let mut places = places.unwrap_or_else(|| [at].into());
        for turned in chain.into_iter().rev() {
            places = self.places_in(turned, &places).into();
            if asked.len() >= MOST_ASKED {
                asked.clear();
            }
            asked.insert(key(turned), places.clone());
        }
        places
    }

    /// Where the points `around` of what `turned` is in are in what it holds (`back`), no more than `MOST_PLACES`.
    fn places_in(&self, turned: &Turned, around: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let parts = &self.turned.parts[turned.parts.0..turned.parts.1];
        if parts.is_empty() {
            return turned.back.map_or_else(Vec::new, |back| around.iter().map(|&at| through(back, at)).collect());
        }
        let on = |[left, top, width, height]: Rect64, (x, y): (f64, f64)| {
            #[cfg(test)]
            PARTS_ASKED.with(|asked| asked.set(asked.get() + 1));
            x >= left && y >= top && x < left + width && y < top + height
        };
        let beside = |[left, top, width, height]: Rect64, (x, y): (f64, f64)| {
            let (dx, dy) = ((left - x).max(x - left - width).max(0.0), (top - y).max(y - top - height).max(0.0));
            dx * dx + dy * dy
        };
        let mut inner = Vec::new();
        for &at in around {
            if inner.len() >= MOST_PLACES {
                break;
            }
            let spots = || parts.iter().rev().filter_map(|part| part.back.map(|back| (part.fragment, through(back, at))));
            inner.extend(spots().filter(|&(fragment, at)| on(fragment, at)).map(|(_, at)| at));
            // (On none of the others: that part does not draw what is there.)
            let mut nearest: Option<(f64, (f64, f64))> = None;
            for (fragment, at) in spots() {
                let off = beside(fragment, at);
                if nearest.is_none_or(|(least, _)| off.total_cmp(&least).is_lt()) && !parts.iter().any(|part| on(part.fragment, at)) {
                    nearest = Some((off, at));
                }
            }
            inner.extend(nearest.map(|(_, at)| at));
        }
        inner.truncate(MOST_PLACES);
        inner
    }

    /// Whether `n` is in columns.
    fn in_columns(&self, n: usize) -> bool {
        self.turned.in_columns(n)
    }

    /// Whether `n` is drawn in parts, or in another box that is.
    fn apart(&self, n: usize) -> bool {
        self.around(n).is_some_and(|turned| turned.apart)
    }

    /// How much further than where it is laid out `n` is painted, for the boxes on whole device pixels it is or is in.
    fn settled(&self, n: usize) -> (f64, f64) {
        let boxes = &self.turned.settled;
        let mut at = boxes.partition_point(|s| s.node <= n).checked_sub(1);
        while let Some(s) = at.map(|i| &boxes[i]) {
            if n <= s.end {
                return s.by;
            }
            at = s.around;
        }
        (0.0, 0.0)
    }

    /// Whether the scene's item `i` is drawn where it is laid out, without a look at whose box it is.
    fn leaves(&self, i: usize) -> bool {
        let runs = &self.turned.runs;
        self.scrolled.is_empty() && runs[..runs.partition_point(|r| r.start <= i)].last().is_none_or(|r| r.end <= i)
    }
}

/// Whether a point is in a box.
fn holds(b: &core::SceneItem, (x, y): (f64, f64)) -> bool {
    x >= b.x && y >= b.y && x < b.x + b.width && y < b.y + b.height
}

/// One level of a node's place in the paint order (`View::paint_level`): its phase (0 positioned with a negative
/// z-index, 1 in flow, 2 positioned with z-index auto or 0, 3 with a positive one), z-index and place in tree order, and
/// the level after it; None is less than any.
type PaintLevel = (Option<(u8, i32, usize)>, Option<(u8, i32, usize)>);

/// The paint order planned for a display list: the list's revision and the document's order revision it stands at, its
/// commands' nodes and kinds (a list read again of the same shape keeps it), and the steps.
pub(crate) struct Plan {
    pub(crate) valid: bool,
    pub(crate) revision: u64,
    order: u64,
    owners: Vec<Option<usize>>,
    kinds: Vec<u8>,
    raw_kinds: Vec<u32>,
    steps: Vec<crate::paint_order::Step>,
    /// Where each clip of `steps` closes (`paint_order::clip_steps`).
    clip_steps: Vec<paint_order::ClipStep>,
}

/// Some of a page's nodes: a bit each. Asked about each node at each frame (`shift`), and made again whenever what is
/// fixed or clips may have changed (a hover's restyle): hashing them was a tenth of a frame of a page of chat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NodeSet {
    bits: Vec<u64>,
}

impl NodeSet {
    fn insert(&mut self, n: usize) {
        let at = n / 64;
        if at >= self.bits.len() {
            self.bits.resize(at + 1, 0);
        }
        self.bits[at] |= 1 << (n % 64);
    }

    pub(crate) fn contains(&self, n: &usize) -> bool {
        self.bits.get(n / 64).is_some_and(|word| word >> (n % 64) & 1 != 0)
    }

    pub(crate) fn is_empty(&self) -> bool {
        // (A word is only ever added with a node in it.)
        self.bits.iter().all(|&word| word == 0)
    }
}

/// A page compiled again (its scripts changed it): the previous page's animations, this page's nodes to the previous
/// page's (an element's, its text leaves in their order), and how those were drawn.
struct Adoption {
    animations: crate::motion::Animations,
    before: HashMap<usize, usize>,
    was: HashMap<usize, Drawn>,
}

/// How a node was drawn before a change: its colours, transformation, lengths and font, its group opacity, its
/// transformation's functions (what its transitions start from), its visibility (`Node::visibility`).
type Drawn = (crate::motion::Values, Option<f64>, Option<Box<lilyframe_compiler::compiler::transform::TransformSource>>, [u8; 2]);

impl View {
    /// Focuses a node a script focused (`element.focus()`; `visible`: it matches `:focus-visible`): now, or, on a page compiled again that has not
    /// been laid out yet (its new document has no boxes before then), right after that layout, as the element focused
    /// before the page was compiled again is (`refocus`). Chromium lays the page out first (Element::focus updates its
    /// style and layout). Before, the focus read past the end of the new document's nodes: a panic in Claude's
    /// claude.ai window.
    pub fn focus_for_script(&mut self, n: usize, visible: bool) {
        self.seen = None;
        if self.doc.has_laid_out(n) {
            self.doc.focus_node(n, visible);
        } else {
            self.refocus = Some((n, visible));
        }
    }

    /// The focus taken from what has it, by a script (`element.blur()`): the page's `:focus` and `:focus-within` leave
    /// with it, and what was to be focused after the next layout is not.
    pub fn blur_for_script(&mut self) {
        self.seen = None;
        self.refocus = None;
        self.doc.focus(&self.page, None, false);
    }

    /// The page compiled again (its scripts changed its DOM): a new document for it with the same fonts (and the faces
    /// `faces` adds), the window, the scroll and the options kept.
    pub fn replace_page(&mut self, page: Page, faces: &[(String, String)]) -> Result<(), String> {
        let mut fonts = self.doc.take_fonts();
        for (face, file) in faces.iter().filter(|f| !f.0.is_empty()) {
            fonts.faces.entry(face.clone()).or_insert_with(|| file.clone());
        }
        let doc = Document::new(fonts, page.nodes.len()).map_err(|e| e.0)?;
        let options = self.options.clone();
        let mut old = std::mem::replace(self, View::new(page, doc, options));
        let hands = old.let_go();
        // Every field by its name and no `..`: a new one does not compile here before someone has said whether it goes on.
        // One that is a right, an origin, a limit or the page's place does. Two left out without a word, who it asks as and
        // its sandbox, had an iframe's page compiled again ask as the window's own.
        #[rustfmt::skip]
        let View {
            // Who the page is, and what it may: its origin, who it asks as, its sandbox, what the user granted it, the caps it shares.
            origin, asker, sandboxed, opens_pages, settles_pictures, film, wanted_pictures, froglet_worlds, math_budget, math_budget_key, media_wanted,
            // Its place among the pages around it and its iframes, what each is told of the others, their messages.
            parent_origin, ancestors, within, framed, referrer, frame_withheld, frame_place, top_view, drawn_left, siblings, outer, far, goes, joint, frames_went,
            frame_list,
            frame_serials, frames_ahead, frame_posts, frame_messages, scripted, turns, focus_here, takes_focus, tab_left, tab_out, frame_site, worlds, nested, retired_frames,
            // Its window: size, scale, zoom, scroll, pointer, title.
            bounds, screen_bounds, screen, pixel_ratio, zoom, scroll_x, scroll_y, states_at, cursor, cursor_point, app_window, document_title, document_icons,
            // What its next frame brings in view: what has the focus goes on with it.
            seen,
            // Whether its page failed: what is compiled again is the page that says so.
            failed, failure_told, full_said, says,
            // Its clock, and what goes on on its elements' new nodes.
            frames, motion_epoch, svg_motion_epoch, motion_virtual_clock, motion_clock, transitions, mut animations, mut shadow_textures,
            mut canvases, mut media, videos, retired_videos, transition, rasters_let_go, page_serial, lazy,
            // Its nodes, for what `adopt` matches.
            page: mut replaced,
            // What the user is in the middle of: where the window is scrolled to and still going, a gesture, a press, a drag.
            read_again, motion, scrolled_for_frame, bar, hbar, drag_start_x, drag_start_scroll_x, arrow_pressed_x, arrow_repeated_x, drag_start_y, drag_start_scroll,
            arrow_pressed, arrow_repeated, axis_lock, window_scrolled, scrolled_down, precise_phase, stretch, stretch_raw,
            bounce, momentum_absorbed, last_precise, pinch, window_pointer, pointer_mods, ctrl, swallow_text, dom_release, ticks, page_pressed, pointer_lock,
            selecting, held, presses, down_at, down_point, drag_point, press_edits, field_selecting, field_presses, field_down_at,
            field_down_point, pointer_left_for_frame, menu_asked, dom_slides, date_part, date_pressed_part, date_text_rgba, date_typing,
            // And on which of its elements: taken already (`let_go`).
            fields: _, field_scroll: _, field_scroll_y: _, dormant_scrolls: _, script_box_scrolls: _, box_bars: _, box_drag: _,
            scroll_latch: _, keys_scroll_from: _, pressed: _, states_active: _, slider_held: _, clicks: _, form_inputs: _, field_inputs: _,
            editing: _, edit_caret: _, edit_host: _, selection: _, pressed_text: _, selection_told: _, pointer_frame: _, hover_frame: _, dates_touched: _,
            date_node: _, date_picker: _,
            // Made anew (`View::new`): what is laid out and drawn of the page.
            inspect_id: _, doc: _, options: _, moved_by_window: _, glyph_buf: _, moving_texts: _, quad_buf: _, canvas_at: _, dormant_key: _, pictures_seen: _, media_coming: _, pictures_next: _, ahead: _, pictures_soon: _, pictures_brought: _, pictures_looked: _, fonts_since: _, late_texts_shown: _,
            pending_element_places: _, content_height: _, content_width: _, content_start: _, fixed: _, clipped: _,
            outlined: _, hovered: _, states_hover: _, states_drawn: _, svg_lately: _, svg_loose: _, svg_reaches: _, svg_drawn: _, svg_cursor: _, states_key: _, states_looked: _,
            scrolled_at: _, scrolled_y: _, scrolled_boxes: _, plan: _, initial_plan: _, plans: _, plans_ms: _, states_width: _,
            least_height: _,
            states_ratio: _, states_less_motion: _, states_height: _, recompile_wanted: _, restyled_at_rest: _, refusal_said: _,
            refocus: _, focus_watch: _, caret_shown: _, reveal_caret: _, hold: _, scrollports: _, clip_commands: _, planes: _, turned: _, plane_places: _, lately_found: _, dark_bars: _,
            box_looks: _, page_bar: _, box_geometry: _, clip_textures: _, cut_sides: _, squashed: _, shape_parts: _, strokes: _, line_ends: _, clip_texts: _, media_nodes: _, ellipsis_lines: _, ellipsis_clips: _,
            native_gutter: _, rest_look: _, cursor_key: _, cursor_generation: _,
            frames_listed: _, wake: _, snapping: _, fonts_for_faces: _, height_for: _,
            subtrees_version: _, region_nodes: _, anchored: _, anchor_nodes: _, view_anchored: _, anchor_written: _, core_anchors: _, on_paths: _,
            sticky_for: _, sticky_at: _, sticky_boxes: _, sticky_of: _, sticky_offsets: _, iframes: _, iframe_nodes: _, own_fonts: _, fonts_changed: _,
            animations_started: _, clocks_set: _, late_moments: _, motion_stale: _, motion_stale_lays: _, motion_core_transformed: _, frame_step: _,
            text_corrected: _, mut shown_rasters, mut twin_rasters, new_rasters: _, mut gradient_bands, bands_drawn: _, mut gradients_waited, gradients_moving: _, changing: _, rasters_gone, rasters_pending: _, painted: _, late_svgs: _,
            images_decoding: _, previous: _, adoption: _, window_border: _, apart: _,
        } = old;
        (self.transition, self.rasters_let_go) = (transition, rasters_let_go);
        // (Their nodes are others now: what the page compiled again shows of them is its own, the rest goes.)
        self.rasters_gone = rasters_gone;
        let gone = (shown_rasters.take_gone(|_| None), twin_rasters.take_gone(|_| None), take_bands(&mut gradient_bands, |_| None));
        self.rasters_went(gone.0.into_iter().chain(gone.1).chain(gone.2), frames);
        self.gradients_waited = gradients_waited.given_back();
        (self.origin, self.asker, self.sandboxed, self.opens_pages) = (origin, asker, sandboxed, opens_pages);
        (self.settles_pictures, self.film, self.wanted_pictures) = (settles_pictures, film, wanted_pictures);
        self.froglet_worlds = froglet_worlds;
        (self.math_budget, self.math_budget_key) = (math_budget, math_budget_key);
        (self.full_said, self.says) = (full_said, says);
        self.media_wanted = media_wanted;
        (self.parent_origin, self.ancestors, self.referrer) = (parent_origin, ancestors, referrer);
        (self.within, self.framed) = (within, framed);
        (self.frame_withheld, self.frame_place, self.top_view, self.drawn_left) = (frame_withheld, frame_place, top_view, drawn_left);
        (self.siblings, self.outer, self.far) = (siblings, outer, far);
        (self.goes, self.joint, self.frames_went) = (goes, joint, frames_went);
        (self.frame_list, self.frame_serials, self.frames_ahead) = (frame_list, frame_serials, frames_ahead);
        (self.frame_posts, self.frame_messages) = (frame_posts, frame_messages);
        (self.scripted, self.turns, self.focus_here, self.takes_focus) = (scripted, turns, focus_here, takes_focus);
        (self.tab_left, self.tab_out) = (tab_left, tab_out);
        // (Those gone before this in the same call of a script: their worlds freed here, inside it, V8 ended the process.)
        self.retired_frames = retired_frames;
        (self.frame_site, self.worlds, self.nested) = (frame_site, worlds, nested);
        (self.app_window, self.screen) = (app_window, screen);
        (self.document_title, self.document_icons) = (document_title, document_icons);
        (self.failed, self.failure_told) = (failed, failure_told);
        // The shadows' textures and script canvases' bitmaps go on with the page compiled again (`Scripts::recompile`
        // remaps `canvas_at` to the new page's nodes right after).
        std::mem::swap(&mut self.shadow_textures, &mut shadow_textures);
        std::mem::swap(&mut self.canvases, &mut canvases);
        std::mem::swap(&mut self.media, &mut media);
        self.media.at.clear();
        self.retired_videos.extend(videos.into_values().chain(retired_videos));
        // (Its lazy images are looked for anew: they were placed by the old page's nodes. Those asked for that its scripts
        // have not been told of are the same elements.)
        self.lazy = lazy.of_the_page_again();
        // The same clock (its frames, a capture's virtual one), and what ran on the previous page until `adopt` matches it.
        // (Its svgs' animations too: counted from the new page's first frame, they began again.)
        (self.frames, self.motion_epoch, self.svg_motion_epoch) = (frames, motion_epoch, svg_motion_epoch);
        (self.motion_virtual_clock, self.motion_clock) = (motion_virtual_clock, motion_clock);
        // (The scripts' animations go on in this page's runner at once: their scripts find their elements again.)
        self.animations.carry_scripts(&mut animations);
        self.previous = Some(Box::new(Previous { nodes: std::mem::take(&mut replaced.nodes), transitions, animations, hands }));
        // The gesture, the press and the drag go on: Chromium's outlive any change of style. (A wheel's turn stopped short,
        // a pinch went back to the page's own size and a selection dragged ended where the page was compiled again.)
        (self.read_again, self.motion, self.scrolled_for_frame, self.axis_lock) = (read_again, motion, scrolled_for_frame, axis_lock);
        (self.window_scrolled, self.scrolled_down, self.precise_phase) = (window_scrolled, scrolled_down, precise_phase);
        (self.stretch, self.stretch_raw, self.bounce) = (stretch, stretch_raw, bounce);
        (self.momentum_absorbed, self.last_precise, self.pinch) = (momentum_absorbed, last_precise, pinch);
        for (bar, was) in [(&mut self.bar, bar), (&mut self.hbar, hbar)] {
            let style = std::mem::replace(bar, was).style;
            bar.style = style;
        }
        (self.drag_start_x, self.drag_start_scroll_x, self.drag_start_y, self.drag_start_scroll) = (drag_start_x, drag_start_scroll_x, drag_start_y, drag_start_scroll);
        (self.arrow_pressed, self.arrow_repeated, self.arrow_pressed_x, self.arrow_repeated_x) = (arrow_pressed, arrow_repeated, arrow_pressed_x, arrow_repeated_x);
        (self.window_pointer, self.pointer_mods, self.ctrl, self.swallow_text) = (window_pointer, pointer_mods, ctrl, swallow_text);
        (self.dom_release, self.page_pressed, self.pointer_left_for_frame, self.dom_slides) = (dom_release, page_pressed, pointer_left_for_frame, dom_slides);
        self.ticks = ticks;
        self.pointer_lock = pointer_lock;
        (self.selecting, self.held, self.presses, self.press_edits) = (selecting, held, presses, press_edits);
        self.menu_asked = menu_asked;
        (self.down_at, self.down_point, self.drag_point) = (down_at, down_point, drag_point);
        (self.date_part, self.date_pressed_part, self.date_text_rgba, self.date_typing) = (date_part, date_pressed_part, date_text_rgba, date_typing);
        (self.field_selecting, self.field_presses, self.field_down_at, self.field_down_point) = (field_selecting, field_presses, field_down_at, field_down_point);
        (self.bounds, self.screen_bounds) = (bounds, screen_bounds);
        // (Not 1 until the next frame: scripts running before it were told of another screen, read `devicePixelRatio` 1
        // there and loaded the pictures of one.)
        self.pixel_ratio = pixel_ratio;
        (self.scroll_x, self.scroll_y) = (scroll_x, scroll_y);
        self.page_serial = page_serial + 1;
        self.seen = seen;
        // (The zoom too: a page compiled again, its media queries answered anew, is shown at the zoom it had, a phone's
        // desktop-scaled fit or a Ctrl + kept, as Chromium keeps a tab's zoom over a reload.)
        self.set_zoom(zoom);
        // The pointer is where it was: what it is over is looked for again in the new page, its cursor too (at the first
        // frame, `update_cursor`: a stylesheet a script added shows its cursor without another move, as in Chromium).
        self.states_at = states_at;
        (self.cursor, self.cursor_point) = (cursor, cursor_point);
        Ok(())
    }

    /// What the user is in the middle of on the page's nodes, taken out of the view before they change.
    fn let_go(&mut self) -> Hands {
        use std::mem::take;
        let offsets: HashMap<usize, (f64, f64)> = self.doc.scroll_offsets().map(|(n, x, y)| (n, (x, y))).collect();
        // (One put back already and moved since is where it was moved to. As it was put here says nothing of the next nodes,
        // laid out anew: kept, two compilations in one turn of a script left every box at its start.)
        let still = |s: PutBack| {
            let now = offsets.get(&s.node).copied().unwrap_or_default();
            PutBack { to: if s.put.is_some_and(|put| put != now) { now } else { s.to }, put: None, ..s }
        };
        let dormant_scrolls: Vec<PutBack> = take(&mut self.dormant_scrolls).into_iter().map(still).collect();
        let waits: HashSet<usize> = dormant_scrolls.iter().map(|s| s.node).collect();
        let scrolls = self.doc.scroll_offsets().filter(|o| !waits.contains(&o.0)).map(|(node, x, y)| PutBack { node, to: (x, y), put: None }).collect();
        let dates = self.dates_touched.drain(..).filter_map(|n| Some((n, self.page.nodes.get(n)?.date_input.clone()?))).collect();
        let selected = (self.selection.anchor, self.selection.focus);
        self.selection.reset();
        Hands {
            fields: take(&mut self.fields),
            field_scroll: take(&mut self.field_scroll),
            field_scroll_y: take(&mut self.field_scroll_y),
            scrolls,
            dormant_scrolls,
            script_box_scrolls: take(&mut self.script_box_scrolls),
            box_bars: take(&mut self.box_bars),
            box_drag: self.box_drag.take(),
            scroll_latch: self.scroll_latch.take(),
            keys_scroll_from: self.keys_scroll_from.take(),
            pressed: self.pressed.take(),
            states_active: self.states_active.take(),
            slider_held: self.slider_held.take(),
            clicks: take(&mut self.clicks),
            form_inputs: take(&mut self.form_inputs),
            field_inputs: take(&mut self.field_inputs),
            editing: self.editing.take(),
            edit_caret: self.edit_caret.take(),
            edit_host: self.edit_host.take(),
            selected,
            selection_told: take(&mut self.selection_told),
            pointer_frame: self.pointer_frame.take(),
            hover_frame: self.hover_frame.take(),
            dates,
            date_node: self.date_node.take(),
            date_picker: self.date_picker.take(),
        }
    }

    /// It goes on, each thing on its node's new place (`place`); what was on a node that went ends.
    fn take_hands(&mut self, hands: Hands, place: &dyn Fn(usize) -> Option<usize>) {
        // Every field by its name, as in `replace_page`.
        let Hands {
            fields, mut field_scroll, mut field_scroll_y, scrolls, dormant_scrolls, mut script_box_scrolls, mut box_bars, box_drag,
            scroll_latch, keys_scroll_from, pressed, states_active, slider_held, mut clicks, mut form_inputs, mut field_inputs, editing,
            edit_caret, edit_host, selected, selection_told, pointer_frame, hover_frame, dates, date_node, date_picker,
        } = hands;
        // (Put back once the page is laid out: `lay_out`.)
        let waiting = scrolls.into_iter().chain(dormant_scrolls);
        self.dormant_scrolls.extend(waiting.filter_map(|s| place(s.node).map(|node| PutBack { node, ..s })));
        script_box_scrolls.retain_mut(|s| place(s.0).map(|n| s.0 = n).is_some());
        self.script_box_scrolls.extend(script_box_scrolls);
        remap_in_place(&mut field_scroll, place);
        remap_in_place(&mut field_scroll_y, place);
        (self.field_scroll, self.field_scroll_y) = (field_scroll, field_scroll_y);
        // The boxes that scroll: their bars and the thumb dragged; what a trackpad's gesture and the keys scroll.
        remap_in_place(&mut box_bars, place);
        self.box_bars = box_bars;
        self.box_drag = box_drag.and_then(|(n, across, from, scroll)| place(n).map(|n| (n, across, from, scroll)));
        self.scroll_latch = scroll_latch.and_then(|l| match l {
            crate::input::ScrollLatch::Window => Some(l),
            crate::input::ScrollLatch::Field(n) => place(n).map(crate::input::ScrollLatch::Field),
        });
        self.keys_scroll_from = keys_scroll_from.and_then(place);
        // The press, and what it holds.
        (self.pressed, self.states_active) = (pressed.and_then(place), states_active.and_then(place));
        self.slider_held = slider_held.and_then(|(n, before)| place(n).map(|n| (n, before)));
        (self.pointer_frame, self.hover_frame) = (pointer_frame.and_then(place), hover_frame.and_then(place));
        remap_in_place(&mut clicks, place);
        self.clicks = clicks;
        // What was typed and is still to be told.
        for (told, now) in [(&mut form_inputs, &mut self.form_inputs), (&mut field_inputs, &mut self.field_inputs)] {
            told.retain_mut(|t| place(t.0).map(|n| t.0 = n).is_some());
            now.append(told);
        }
        // The selection, the caret.
        let ends = |(a, f): SelectionEnds| {
            let moved = |p: Option<crate::selection::Place>| p.and_then(|p| place(p.leaf).map(|leaf| crate::selection::Place { leaf, ..p }));
            moved(a).zip(moved(f)).unzip()
        };
        ((self.selection.anchor, self.selection.focus), self.selection_told) = (ends(selected), ends(selection_told));
        self.edit_caret = edit_caret.and_then(|c| c.spot.moved(place).map(|spot| crate::editing::EditCaret { spot, ..c }));
        self.edit_host = edit_host.and_then(place);
        self.editing = editing.and_then(place);
        // The fields: what was typed, its caret and what it undoes, in its page's look now (its text leaf's node among it).
        // One left as its page gave it has the value the page gives it now.
        for (o, mut f) in fields {
            let Some(n) = place(o) else { continue };
            let Some(spec) = self.page.nodes[n].field.as_deref() else { continue };
            let left = f.value_string() == Field::new(f.spec.clone()).value_string();
            if left && f.spec.value != spec.value {
                self.fields.insert(n, Field::new(spec.clone()));
                continue;
            }
            f.spec = spec.clone();
            self.fields.insert(n, f);
            // (Its text leaf shows it, or the placeholder, in its new colours: a field shown again after `visibility: hidden`.)
            self.show_field_text(n);
        }
        self.editing = self.editing.filter(|n| self.fields.contains_key(n));
        // The dates, part by part (a day typed before its month makes no value yet).
        for (o, date) in dates {
            let Some(n) = place(o) else { continue };
            let Some(now) = self.page.nodes[n].date_input.as_deref_mut() else { continue };
            self.dates_touched.push(n);
            // (Its value is its scripts' to change: what was typed stands while it makes the value the page has.)
            let theirs = now.value != date.value && !self.read_again && self.form_inputs.iter().all(|i| i.0 != n);
            if !theirs && now.ty == date.ty && now.fields.len() == date.fields.len() {
                for (field, was) in now.fields.iter_mut().zip(date.fields) {
                    field.value = was.value;
                }
                now.value = date.value;
            }
        }
        self.date_node = date_node.and_then(place).filter(|&n| self.page.nodes[n].date_input.is_some());
        self.date_picker = date_picker.and_then(|p| p.moved(place)).filter(|_| self.date_node.is_some());
        if !self.dates_touched.is_empty() {
            self.redo_dates();
        }
    }

    /// A page without scripts read again from its file (`read_again`): its boxes checked and options chosen as the user left
    /// them, its counters' labels as they said.
    fn controls_as_left(&mut self, old: &[crate::page::Node], now: &dyn Fn(usize) -> Option<usize>) {
        for (o, node) in old.iter().enumerate() {
            let Some(n) = now(o).filter(|_| node.is_toggle() || node.control == Control::ListOption || node.counter.is_some()) else { continue };
            if self.page.nodes[n].control == node.control {
                self.page.nodes[n].checked = node.checked;
            }
            let label = |node: &crate::page::Node| node.counter.as_ref().and_then(|c| c.label);
            if self.clicks.contains_key(&n)
                && let (Some(was), Some(label)) = (label(node), label(&self.page.nodes[n]))
            {
                self.page.nodes[label].text = old[was].text.clone();
                self.doc.text_changed(&self.page, label);
            }
        }
    }

    /// The scroll containers where they were before the page's nodes changed (`dormant_scrolls`), now that it is laid out.
    /// A page compiled again keeps them until its first frame: laid out for a script before, its states are not applied yet
    /// and may give a box less to scroll. One moved since goes no more. No scroll event: nothing moved for the scripts.
    pub(crate) fn put_scrolls_back(&mut self) {
        let mut scrolls = std::mem::take(&mut self.dormant_scrolls);
        // (Found once for them all: a page of 40,000 boxes scrolled is compiled again too.)
        let offsets: HashMap<usize, (f64, f64)> = self.doc.scroll_offsets().map(|(n, x, y)| (n, (x, y))).collect();
        let at = |n: usize| offsets.get(&n).copied().unwrap_or_default();
        scrolls.retain(|s| s.put.is_none_or(|put| put == at(s.node)));
        let away: Vec<(usize, f64, f64)> = scrolls.iter().filter(|s| at(s.node) != s.to).map(|s| (s.node, s.to.0, s.to.1)).collect();
        let mut put = self.doc.scroll_back(&away).into_iter();
        for s in &mut scrolls {
            let now = at(s.node);
            s.put = Some(if now == s.to { now } else { put.next().flatten().unwrap_or(now) });
        }
        if self.adoption.is_some() {
            self.dormant_scrolls = scrolls;
        }
    }

    /// The page compiled again (`replace_page`) matched with the one it replaced, `now` giving each previous element's
    /// node its new one (CSS Animations 1 §3, CSS Transitions 1 §3): its transitions go on on their elements' new nodes
    /// now; on the first frame, after the states, its animations go on where their elements still list their names (the
    /// others start, or are cancelled), and what the change restyles moves over the transitions its elements now have.
    pub fn adopt(&mut self, now: &dyn Fn(usize) -> Option<usize>) {
        let Some(previous) = self.previous.take() else { return };
        let Previous { nodes: old, mut transitions, animations, hands } = *previous;
        // (A text's: as it is among those of its element, when it still says the same.)
        fn texts(nodes: &[crate::page::Node], parent: usize) -> impl Iterator<Item = usize> + '_ {
            let children = nodes.get(parent).map_or(&[][..], |p| &p.children);
            children.iter().copied().filter(|&c| nodes.get(c).is_some_and(|n| n.text.is_some()))
        }
        let leaf = |nodes: &[crate::page::Node], o: usize| {
            let (text, parent) = (old.get(o)?.text.as_ref()?, old[o].parent?);
            let rank = texts(&old, parent).position(|c| c == o)?;
            texts(nodes, now(parent)?).nth(rank).filter(|&n| nodes[n].text.as_ref() == Some(text))
        };
        let places: HashMap<usize, usize> =
            hands.nodes().filter_map(|o| now(o).or_else(|| leaf(&self.page.nodes, o)).map(|n| (o, n))).collect();
        self.take_hands(hands, &|o| places.get(&o).copied());
        if self.read_again {
            self.controls_as_left(&old, now);
        }
        let (mut before, mut was) = (HashMap::new(), HashMap::new());
        let mut add = |new: usize, prev: usize, before: &mut HashMap<usize, usize>| {
            before.insert(new, prev);
            let n = &old[prev];
            let mut values = crate::motion::Values::of(&n.style, n.text_style.rgba);
            values.font = crate::motion::font_of(&n.text_style);
            was.insert(new, (values, n.group_opacity, n.transform_source.clone(), n.visibility));
        };
        for (prev, node) in old.iter().enumerate() {
            if node.text.is_some() {
                continue;
            }
            let Some(new) = now(prev).filter(|&n| n < self.page.nodes.len() && self.page.nodes[n].text.is_none()) else { continue };
            add(new, prev, &mut before);
            // Its text leaves, in their order, when it has as many (a colour's transition is theirs).
            let leaves = |nodes: &[crate::page::Node], n: usize| -> Vec<usize> {
                nodes[n].children.iter().copied().filter(|&c| nodes[c].text.is_some()).collect()
            };
            let (now_leaves, were) = (leaves(&self.page.nodes, new), leaves(&old, prev));
            if now_leaves.len() == were.len() {
                for (a, b) in now_leaves.into_iter().zip(were) {
                    add(a, b, &mut before);
                }
            }
        }
        let after: HashMap<usize, usize> = before.iter().map(|(&n, &o)| (o, n)).collect();
        let parents: Vec<Option<usize>> = self.page.nodes.iter().map(|n| n.parent).collect();
        transitions.remap(&|o| after.get(&o).copied(), &|n| parents.get(n).copied().flatten());
        self.transitions = transitions;
        self.animations_started = true;
        self.adoption = Some(Box::new(Adoption { animations, before, was }));
    }

    // Whether the first frame of a page compiled again still has to compare a node with what was drawn of it (`adopted`): what
    // changes it before that frame moves from there, and starts nothing of its own. (Started, it wrote its first values in the
    // page: compared with them, nothing had changed, its transition ended there and the element stayed at its start.)
    fn adopts(&self, n: usize) -> bool {
        self.adoption.as_ref().is_some_and(|a| a.was.contains_key(&n))
    }

    // The first frame of a page compiled again, its states applied: the animations carried on and written, then each
    // element's colours, transformation and lengths compared with its previous node's as drawn, over its transitions.
    fn adopted(&mut self, adoption: Adoption) {
        let now = self.motion_now();
        let Adoption { animations, before, was } = adoption;
        self.animations.continue_from(now, animations, &self.page, &before);
        for (n, fields, _) in self.animations.advance(now, &mut self.page) {
            self.send_motion(n, fields);
        }
        self.restyled_over_transitions(now, was);
    }

    // What a transition or an animation changed of a node, sent to the core (a text leaf's colour as a recolouring, its
    // font as its text measured again).
    fn send_motion(&mut self, n: usize, fields: u32) {
        use crate::style::field;
        self.motion_stale.remove(&n);
        self.motion_core_transformed.remove(&n);
        if self.page.nodes[n].text.is_some() {
            if fields & field::CONTENT != 0 {
                self.doc.text_changed(&self.page, n);
            } else if fields & field::TEXT_RGBA != 0 {
                self.doc.text_recoloured(n);
            }
            return;
        }
        let rest = fields & !field::TEXT_RGBA;
        if rest != 0 {
            self.doc.restyle(&self.page, n, rest, 0);
        }
    }

    // A text leaf going from `current` (its colour and font before) to its text style now, over its element's
    // transitions: given its colour and font of this moment; its element's strut held with it. The document is told.
    fn intercept_text(&mut self, now: f64, n: usize, current: &crate::motion::Values) {
        let parent = self.page.nodes[n].parent;
        let specs = parent.and_then(|p| self.page.nodes[p].motion.as_ref().and_then(|m| m.transitions.clone()));
        if specs.is_none() && !self.transitions.moves(n) {
            return;
        }
        let target_style = self.page.nodes[n].text_style.clone();
        let target = crate::motion::Values::of_text(&target_style);
        let fixed = self.page.nodes[n].line_height_fixed;
        let shown = self.transitions.intercept_text(now, n, parent, specs.as_deref(), fixed, current, &target);
        if shown != target {
            let t = &mut self.page.nodes[n].text_style;
            (t.rgba, t.font_size, t.line_height, t.letter_spacing) = (shown.text_rgba, shown.font[0], shown.font[1], shown.font[2]);
            if shown.font != target.font {
                self.doc.text_changed(&self.page, n);
            } else {
                self.doc.text_recoloured(n);
            }
        }
        if let Some(p) = parent
            && crate::motion::align_strut(&mut self.page, n, &target_style)
        {
            self.doc.restyle(&self.page, p, crate::style::field::CONTENT, 0);
        }
    }

    // A node after a change (`before`: its visibility then, as drawn and as computed; `current`: its colours then): its
    // colours given at once where its visibility as drawn changed (its compiler fades them out when it is not visible:
    // they must not move over a transition, as a browser's do not); an element's visibility over its transition
    // (`Transitions::intercept_visibility`) where it named it or runs one, and no animation gives it.
    fn intercept_visibility(&mut self, now: f64, n: usize, current: &mut crate::motion::Values, before: [u8; 2]) {
        let node = &self.page.nodes[n];
        let visibility = node.visibility;
        if visibility[0] != before[0] {
            let mut target = crate::motion::Values::of(&node.style, node.text_style.rgba);
            if node.text.is_none() {
                target.text_rgba = current.text_rgba;
            }
            self.transitions.switch_colours(now, n, current, &target);
        }
        if node.text.is_none() && !self.animations.gives_visibility(n) && (visibility[0] != visibility[1] || before != visibility) {
            let specs = node.motion.as_ref().and_then(|m| m.transitions.clone());
            self.transitions.intercept_visibility(now, n, specs.as_deref(), visibility);
        }
    }

    // A box's box-shadow after a change (`before`: as it was drawn), over its transition (`Transitions::intercept_shadows`):
    // the shadows of this moment drawn while one runs.
    fn intercept_shadows(&mut self, now: f64, n: usize, before: Option<&[lilyframe_compiler::node::Shadow]>) {
        let node = &self.page.nodes[n];
        if node.text.is_some() {
            return;
        }
        let after = node.shadows.as_deref().cloned().unwrap_or_default();
        let specs = node.motion.as_ref().and_then(|m| m.transitions.clone());
        if let Some(list) = self.transitions.intercept_shadows(now, n, specs.as_deref(), before.unwrap_or(&[]), &after) {
            self.page.nodes[n].shadows = (!list.is_empty()).then(|| Box::new(list));
        }
    }

    // A box's outline colour after a change (`before`: as it was drawn, None without an outline), over its transition
    // (`Transitions::intercept_outline`): the colour of this moment drawn while one runs. An outline that appears or goes
    // (its style none, or 0 wide) has no colour to move from or to (its colour is the target's at once), nor do the
    // inset, outset, groove and ridge styles, whose sides' shades the compiler gives (not interpolated).
    fn intercept_outline(&mut self, now: f64, n: usize, before: Option<u32>) {
        let node = &self.page.nodes[n];
        let after = node.outline.as_deref().filter(|o| o.sides.is_none()).map(|o| o.rgba);
        let specs = match (before, after) {
            (Some(_), Some(_)) if node.text.is_none() => node.motion.as_ref().and_then(|m| m.transitions.clone()),
            _ => None,
        };
        let shown = self.transitions.intercept_outline(now, n, specs.as_deref(), before.unwrap_or(0), after.unwrap_or(0));
        if let (Some(rgba), Some(outline)) = (shown.filter(|_| after.is_some()), self.page.nodes[n].outline.as_deref_mut()) {
            outline.rgba = rgba;
        }
    }

    // A grid container's track lists after a change (`before`: as they were drawn; None when its grid did not change),
    // over their transitions (`Transitions::intercept_tracks`): the lists of this moment laid out while one runs.
    fn intercept_tracks(&mut self, now: f64, n: usize, before: Option<&[String; 2]>) {
        let Some(before) = before else { return };
        let node = &self.page.nodes[n];
        let specs = node.motion.as_ref().and_then(|m| m.transitions.clone());
        if node.text.is_some() || (specs.is_none() && !self.transitions.moves(n)) {
            return;
        }
        for (axis, before) in before.iter().enumerate() {
            let after = self.page.nodes[n].grid.as_deref().map_or(String::new(), |g| g[axis].clone());
            if let Some(tracks) = self.transitions.intercept_tracks(now, n, specs.as_deref(), axis, before, &after)
                && let Some(grid) = self.page.nodes[n].grid.as_deref_mut()
            {
                grid[axis] = tracks;
            }
        }
    }

    /// A grid container's track list on an axis (0 columns, 1 rows) as a transition lays it out this moment, in its grid
    /// strings; None while none moves it (getComputedStyle then reads the compiler's).
    pub(crate) fn tracks_in_transition(&self, n: usize, axis: usize) -> Option<&str> {
        let grid = self.page.nodes.get(n)?.grid.as_deref()?;
        self.transitions.moves_tracks(n, axis).then(|| grid[axis].as_str())
    }

    // An element's group opacity going from `current` to what it has now, over its opacity transition; the paint order
    // planned again when it gains or loses one.
    fn intercept_opacity(&mut self, now: f64, n: usize, current: Option<f64>) {
        let target = self.page.nodes[n].group_opacity;
        let specs = self.page.nodes[n].motion.as_ref().and_then(|m| m.transitions.clone());
        let shown = self.transitions.intercept_opacity(now, n, specs.as_deref(), current, target);
        let toggled = current.is_none() != shown.is_none() || target.is_none() != shown.is_none();
        self.page.nodes[n].group_opacity = shown;
        if toggled {
            self.layers_changed();
        }
    }

    /// Some boxes became or stopped being drawn as one picture.
    fn layers_changed(&mut self) {
        self.invalidate_plan();
        if self.doc.is_deep() {
            self.doc.tell_depths(&self.page);
        }
    }

    fn invalidate_plan(&mut self) {
        if let Some(plan) = self.plan.as_mut() {
            plan.valid = false;
        }
    }

    /// The clock the page's scripts run on in a capture (its transitions' and animations', a 60th of a second a frame,
    /// as LilyFrameDesktop draws at the screen's rate); None for the system's.
    pub fn script_clock(&self) -> Option<f64> {
        self.motion_virtual_clock.then(|| self.motion_now())
    }

    /// The events the page's CSS animations and transitions gave since the last time (for its scripts, in their order:
    /// the animations', then the transitions').
    pub fn take_css_events(&mut self) -> Vec<crate::motion::CssEvent> {
        if !self.animations.events.any() && !self.transitions.events.any() {
            return Vec::new();
        }
        let mut events = self.animations.events.take();
        events.extend(self.transitions.events.take());
        crate::motion::in_order(&mut events);
        events
    }

    /// Whether its page failed: what it shows is not the site's.
    pub fn has_failed(&self) -> bool {
        self.failed > 0
    }

    /// Whether its page failed since this was last asked: what else its host kept of that page is to be let go, and its
    /// program told (`failed::tell`).
    pub fn just_failed(&mut self) -> bool {
        self.failure_untold() && !std::mem::replace(&mut self.failure_told, true)
    }

    /// Whether `just_failed` would say so.
    pub fn failure_untold(&self) -> bool {
        self.has_failed() && !self.failure_told
    }

    pub fn new(page: Page, doc: Document, options: ViewOptions) -> View {
        let now = Instant::now();
        let media_nodes = page.nodes.iter().enumerate().filter(|(_, n)| n.media.is_some()).map(|(i, _)| i).collect();
        let mut fields = HashMap::new();
        for (n, node) in page.nodes.iter().enumerate() {
            if let Some(spec) = &node.field {
                fields.insert(n, Field::new((**spec).clone()));
            }
        }
        static NEXT_VIEW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        View {
            inspect_id: NEXT_VIEW.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            bar: Scrollbar::new(options.scrollbar.clone()),
            hbar: Scrollbar::new_horizontal(options.scrollbar.clone()),
            drag_start_x: 0.0,
            drag_start_scroll_x: 0.0,
            arrow_pressed_x: now,
            arrow_repeated_x: now,
            page,
            doc,
            options,
            bounds: Rect::default(),
            fields,
            scroll_y: 0.0,
            motion: ScrollAnimation::default(),
            scrolled_for_frame: false,
            selection: TextSelection::default(),
            glyph_buf: Vec::new(),
            moving_texts: HashMap::new(),
            quad_buf: Vec::new(),
            canvases: HashMap::new(),
            canvas_at: HashMap::new(),
            media: Default::default(),
            dormant_key: None,
            dormant_scrolls: Vec::new(),
            pictures_seen: 0,
            lazy: Default::default(),
            media_wanted: Default::default(),
            media_coming: false,
            pictures_next: std::time::Instant::now(),
            pictures_soon: std::time::Instant::now(),
            pictures_brought: None,
            pictures_looked: std::cell::Cell::new((0, false, std::time::Instant::now())),
            ahead: ahead::Ahead::new(),
            fonts_since: None,
            late_texts_shown: false,
            pending_element_places: None,
            content_height: 0.0,
            scroll_x: 0.0,
            content_width: 0.0,
            content_start: [0.0; 2],
            axis_lock: None,
            fixed: std::cell::OnceCell::new(),
            clipped: None,
            outlined: None,
            hovered: None,
            pressed: None,
            dom_release: false,
            ticks: Default::default(),
            clicks: HashMap::new(),
            states_at: None,
            states_active: None,
            states_hover: None,
            states_drawn: [None; 2],
            svg_lately: Default::default(),
            svg_loose: Default::default(),
            svg_reaches: Default::default(),
            svg_drawn: HashMap::new(),
            svg_cursor: Default::default(),
            states_key: (None, -1.0, u64::MAX, u64::MAX),
            states_looked: None,
            scrolled_at: None,
            scrolled_y: 0.0,
            scrolled_boxes: 0,
            plan: None,
            initial_plan: None,
            plans: 0,
            plans_ms: 0.0,
            least_height: None,
            states_width: -1.0,
            states_ratio: lilyframe_compiler::device::get().pixel_ratio,
            states_less_motion: lilyframe_compiler::motion_preference::reduced_motion(),
            states_height: -1.0,
            recompile_wanted: false,
            read_again: false,
            restyled_at_rest: false,
            refusal_said: false,
            full_said: false,
            says: Vec::new(),
            app_window: None,
            opens_pages: false,
            settles_pictures: false,
            film: None,
            wanted_pictures: Vec::new(),
            document_title: None,
            document_icons: None,
            screen: None,
            refocus: None,
            focus_watch: None,
            seen: None,
            page_serial: 0,
            failed: 0,
            failure_told: false,
            selecting: false,
            held: false,
            presses: 0,
            pressed_text: None,
            down_at: now - Duration::from_secs(10),
            down_point: (0.0, 0.0),
            drag_point: (0.0, 0.0),
            drag_start_y: 0.0,
            drag_start_scroll: 0.0,
            arrow_pressed: now,
            arrow_repeated: now,
            date_node: None,
            date_part: 0,
            date_pressed_part: None,
            date_text_rgba: 0,
            date_typing: Default::default(),
            form_inputs: Vec::new(),
            field_inputs: Vec::new(),
            slider_held: None,
            dom_slides: false,
            dates_touched: Vec::new(),
            date_picker: None,
            editing: None,
            caret_shown: now,
            reveal_caret: false,
            edit_caret: None,
            edit_host: None,
            press_edits: false,
            selection_told: (None, None),
            field_scroll: HashMap::new(),
            field_scroll_y: HashMap::new(),
            script_box_scrolls: Vec::new(),
            scroll_latch: None,
            window_scrolled: None,
            scrolled_down: true,
            hold: None,
            box_bars: HashMap::new(),
            scrollports: HashMap::new(),
            clip_commands: Vec::new(),
            planes: crate::planes::Planes::default(),
            turned: Default::default(),
            plane_places: Default::default(),
            lately_found: Default::default(),
            dark_bars: None,
            box_looks: Vec::new(),
            page_bar: false,
            box_geometry: Vec::new(),
            clip_textures: std::collections::VecDeque::new(),
            cut_sides: Default::default(),
            squashed: Default::default(),
            shape_parts: Vec::new(),
            strokes: Default::default(),
            line_ends: ([true; 2], 0.0),
            clip_texts: Default::default(),
            shadow_textures: crate::shadow::Cache::default(),
            media_nodes,
            videos: HashMap::new(),
            retired_videos: Vec::new(),
            transition: None,
            apart: None,
            rasters_let_go: Vec::new(),
            ellipsis_lines: HashMap::new(),
            ellipsis_clips: HashMap::new(),
            box_drag: None,
            keys_scroll_from: None,
            precise_phase: (0, 0),
            stretch: 0.0,
            stretch_raw: 0.0,
            bounce: None,
            momentum_absorbed: false,
            last_precise: None,
            zoom: 1.0,
            native_gutter: None,
            pinch: crate::pinch::Pinch::default(),
            window_pointer: (0.0, 0.0),
            rest_look: HashMap::new(),
            field_selecting: false,
            field_presses: 0,
            field_down_at: now - Duration::from_secs(10),
            field_down_point: (0.0, 0.0),
            swallow_text: false,
            ctrl: false,
            cursor: CursorShape::Default,
            cursor_point: None,
            cursor_key: None,
            cursor_generation: 0,
            frame_place: None,
            top_view: None,
            drawn_left: 0.0,
            frame_withheld: false,
            moved_by_window: false,
            frame_posts: HashMap::new(),
            frame_messages: Vec::new(),
            scripted: false,
            turns: 0,
            focus_here: None,
            takes_focus: false,
            tab_left: None,
            tab_out: None,
            frame_list: Default::default(),
            frame_serials: HashMap::new(),
            frames_listed: false,
            siblings: None,
            origin: "null".to_owned(),
            parent_origin: None,
            ancestors: Vec::new(),
            within: Vec::new(),
            framed: Default::default(),
            outer: Vec::new(),
            far: Default::default(),
            goes: Vec::new(),
            joint: Default::default(),
            frames_went: Vec::new(),
            frames_ahead: Default::default(),
            referrer: String::new(),
            asker: Default::default(),
            sandboxed: Default::default(),
            screen_bounds: Rect::default(),
            pixel_ratio: lilyframe_compiler::device::get().pixel_ratio as f32,
            frames: 0,
            wake: None,
            snapping: Default::default(),
            fonts_for_faces: HashMap::new(),
            height_for: None,
            subtrees_version: 0,
            region_nodes: Default::default(),
            anchored: None,
            anchor_nodes: Vec::new(),
            view_anchored: Vec::new(),
            anchor_written: HashMap::new(),
            core_anchors: core_anchors(),
            on_paths: Vec::new(),
            sticky_for: (u64::MAX, u64::MAX),
            sticky_at: (0, 0, u64::MAX, u64::MAX),
            sticky_boxes: Vec::new(),
            sticky_of: HashMap::new(),
            sticky_offsets: HashMap::new(),
            frame_site: None,
            worlds: None,
            froglet_worlds: None,
            math_budget: lilyframe_compiler::compiler::MathBudget::new(),
            math_budget_key: 0,
            iframes: HashMap::new(),
            retired_frames: Vec::new(),
            iframe_nodes: None,
            pointer_frame: None,
            hover_frame: None,
            pointer_left_for_frame: false,
            menu_asked: None,
            page_pressed: false,
            pointer_lock: false,
            pointer_mods: 0,
            nested: false,
            own_fonts: Vec::new(),
            fonts_changed: false,
            transitions: Default::default(),
            animations: Default::default(),
            animations_started: false,
            clocks_set: false,
            late_moments: 0,
            motion_epoch: now,
            svg_motion_epoch: None,
            motion_stale: HashMap::new(),
            motion_stale_lays: false,
            motion_core_transformed: HashMap::new(),
            motion_virtual_clock: false,
            frame_step: None,
            motion_clock: None,
            text_corrected: None,
            shown_rasters: NodeRasters::default(),
            twin_rasters: NodeRasters::default(),
            new_rasters: HashMap::new(),
            gradient_bands: HashMap::new(),
            bands_drawn: Vec::new(),
            gradients_waited: Default::default(),
            gradients_moving: Default::default(),
            changing: Default::default(),
            rasters_gone: Default::default(),
            rasters_pending: false,
            painted: painted::PaintedPictures::default(),
            late_svgs: HashMap::new(),
            images_decoding: false,
            previous: None,
            adoption: None,
            window_border: Default::default(),
        }
    }

    /// A script's animation set (Web Animations: `Element.animate`; its effect's keyframes, timing or target changed):
    /// its keyframes compiled for its element's node (`Page::script_effect`, as the page's `@keyframes` are), run with
    /// the page's animations, over them.
    #[allow(clippy::too_many_arguments)]
    pub fn set_script_animation(
        &mut self,
        uid: &str,
        element: i32,
        node: Option<usize>,
        keyframes: Vec<lilyframe_compiler::motion::ScriptKeyframe>,
        timing: lilyframe_compiler::motion::ScriptTiming,
        clock: crate::motion::ScriptClock,
    ) {
        let effect = node.filter(|&n| n < self.page.nodes.len()).map(|n| {
            self.page.script_effect(n, &keyframes, &timing).unwrap_or_else(|why| {
                eprintln!("console.warn: a script's animation draws nothing: {why}");
                Default::default()
            })
        });
        self.animations.set_script(uid, element, node, keyframes, timing, effect, clock);
    }

    /// A script animation's time changed (played, paused, sought, reversed, finished, its rate updated).
    pub fn script_animation_clock(&mut self, uid: &str, clock: crate::motion::ScriptClock) {
        self.animations.script_clock(uid, clock);
    }

    /// A script animation cancelled, or removed (replaced): its values taken away.
    pub fn cancel_script_animation(&mut self, uid: &str) {
        self.animations.cancel_script(uid);
    }

    /// The page's CSS transitions and animations as its scripts are told of them (the bridge's `anim.list`, their
    /// `CSSTransition`s and `CSSAnimation`s), their times on the motion clock.
    pub fn css_animation_list(&self) -> Vec<crate::motion::CssListed> {
        let mut list = self.transitions.list();
        list.extend(self.animations.list(&self.page));
        list
    }

    /// A CSS animation's (`a<uid>`) or transition's (`t<uid>`, `t<uid>.<i>`) time as a script set it (neither a start
    /// nor a time held: cancelled). False: no such one.
    pub fn control_css_animation(&mut self, uid: &str, clock: crate::motion::ScriptClock) -> bool {
        let now = self.motion_now();
        match css_uid(uid) {
            Some(('a', n)) => self.animations.control_css(n, clock, now),
            Some(('t', n)) => self.transitions.control(n, clock, now),
            _ => false,
        }
    }

    /// A CSS animation or transition cancelled by a script (`cancel()`). False: no such one.
    pub fn cancel_css_animation(&mut self, uid: &str) -> bool {
        let now = self.motion_now();
        match css_uid(uid) {
            Some(('a', n)) => self.animations.cancel_css(n, now),
            Some(('t', n)) => self.transitions.cancel(n, now),
            _ => false,
        }
    }

    /// The scripts' animations' elements found again by the scripts (their page's tree changed, or it was compiled again).
    pub fn rebind_script_animations(&mut self, node_of: &dyn Fn(i32) -> Option<usize>) {
        self.animations.rebind_scripts(node_of);
    }

    /// The pictures its scripts asked for ahead since the last time: what they call each, and the address it is drawn by.
    pub fn take_wanted_pictures(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.wanted_pictures)
    }

    /// The page's clock led from outside: at `ms` until it is led again (frames given one by one: froglight's give_frames.rs).
    pub fn lead_clock(&mut self, ms: f64) {
        self.motion_clock = Some(ms);
    }

    /// The transitions' and animations' clock, in milliseconds.
    pub fn motion_now(&self) -> f64 {
        if let Some(parent) = self.motion_clock {
            return parent;
        }
        if self.motion_virtual_clock {
            self.frames as f64 * (1000.0 / 60.0)
        } else {
            self.motion_epoch.elapsed().as_secs_f64() * 1000.0
        }
    }

    /// The page laid out with its animations and transitions at this moment, as the next frame shows it, without drawing
    /// it: its first frame's when none was drawn.
    pub fn lay_out_in_motion(&mut self, viewport_w: f64, viewport_h: f64) -> Result<(), CoreError> {
        self.lay_out_as_shown(viewport_w, viewport_h)?;
        if self.advance_motion() {
            self.lay_out_as_shown(viewport_w, viewport_h)?;
        }
        self.lay_out_near_pictures(viewport_w, viewport_h)?;
        // Its scroll containers where they rest (`snap`), the window's too.
        if self.snaps() {
            self.bounds = Rect::new(0.0, 0.0, viewport_w as f32, viewport_h as f32);
            self.doc.refresh_scene()?;
            self.clipped = Some(self.clipped_nodes());
            if self.holds_scroll() {
                self.find_content_extent();
            }
            self.snap();
        }
        Ok(())
    }

    /// A node's box where the window shows it, through the transformations and the scrolls (its left, top, width and
    /// height), around its content where it has none of its own (`culled.rs`); None without one.
    pub fn box_shown(&mut self, n: usize) -> Option<[f64; 4]> {
        let (b, _) = self.read_box(n)?;
        let up = self.shift(Some(n)) as f64;
        Some([b.drawn_x - self.across(n) as f64, b.drawn_y + up, b.drawn_width, b.drawn_height])
    }

    /// The page's animations started with its first frame, then the animated nodes and those transitions move given their
    /// values of this moment, sent to the core (the C# host's frame). Whether one was given another.
    fn advance_motion(&mut self) -> bool {
        self.start_declared();
        let now = self.motion_now();
        // A page compiled again carries on its previous page's (`adopted`, after its states).
        if !self.animations_started {
            self.animations_started = true;
            self.previous = None;
            if self.adoption.is_none() {
                self.animations.start(now, &self.page);
            }
        }
        // The scripts' animations whose keyframes are to be compiled for their nodes (set, moved, restyled).
        if self.animations.scripts_stale() {
            let page = &mut self.page;
            self.animations.compile_scripts(&mut |node, keyframes, timing| {
                page.script_effect(node, keyframes, timing).unwrap_or_else(|why| {
                    eprintln!("console.warn: a script's animation draws nothing: {why}");
                    Default::default()
                })
            });
        }
        // (Each kept by its node as it comes, `hold_motion`: what follows may give the page another tree, where nodes go by
        // other numbers.)
        let mut any = false;
        if self.animations.active() || self.animations.due(now) || self.animations.held_back {
            let moved = self.advance_animations(now);
            any |= self.hold_motion(moved);
        }
        // What the animations drive, no transition draws (CSS Transitions 1 §3).
        if self.transitions.masked != self.animations.driven {
            self.transitions.masked.clone_from(&self.animations.driven);
        }
        if self.transitions.active() || self.transitions.due(now) {
            let moved = self.transitions.advance(now, &mut self.page);
            any |= self.hold_motion(moved);
        }
        // What draws nothing asks for no frame: the page is woken for its next event.
        if let Some(at) = [self.animations.next_report(), self.transitions.next_report()].into_iter().flatten().min_by(f64::total_cmp) {
            // (A clock of frames, a capture's, or a parent's: it moves only as frames are drawn.)
            let ahead = if self.motion_virtual_clock || self.motion_clock.is_some() { 0.0 } else { (at - now).max(0.0) };
            let when = Instant::now() + std::time::Duration::from_secs_f64(ahead / 1000.0);
            self.wake = Some(self.wake.map_or(when, |w| w.min(when)));
        }
        // A transition an animation drives ended under it: its end is the animations' own value, written over again.
        if std::mem::take(&mut self.transitions.ended_under_animation) {
            self.animations.rewrite();
            let moved = self.advance_animations(now);
            any |= self.hold_motion(moved);
        }
        // An element drawn with another visibility is compiled again: the animations' values of this moment written
        // over what that restyled (its own values, under them), not drawn for a frame without them.
        let shown = self.draw_visibility_wanted();
        if shown {
            self.animations.rewrite();
            let moved = self.advance_animations(now);
            any |= self.hold_motion(moved);
        }
        // An element given other declarations by an animation (its discrete properties) is compiled again: the same, the
        // animations' values written over what that restyled.
        let declared = self.draw_declarations_wanted();
        if declared {
            self.animations.rewrite();
            let moved = self.advance_animations(now);
            any |= self.hold_motion(moved);
        }
        // A box that gained or lost a group opacity: a stacking context more or less, the paint order planned again.
        if std::mem::take(&mut self.animations.layers_changed) | std::mem::take(&mut self.transitions.layers_changed) {
            self.layers_changed();
        }
        any |= shown || declared;
        if self.motion_stale.is_empty() {
            return any;
        }
        // Sent now what is in or near the window; the rest waits until it comes near it (nothing of it is seen meanwhile).
        let near: Vec<(usize, u32)> = self.motion_stale.iter().filter(|(n, _)| self.near_window(**n)).map(|(&n, &f)| (n, f)).collect();
        for (n, fields) in near {
            self.send_motion(n, fields);
        }
        any
    }

    /// What an animation or a transition gave nodes another value of, to be sent to the core (`motion_stale`), which follows a
    /// node wherever a change of the page puts it. Whether there was any.
    fn hold_motion(&mut self, moved: Vec<(usize, u32, bool)>) -> bool {
        let any = !moved.is_empty();
        for (n, fields, toggled) in moved {
            *self.motion_stale.entry(n).or_default() |= fields;
            self.motion_stale_lays |= fields & !MOVES_ALONE != 0;
            // Becoming transformed or no longer: until it is sent, the core still has it as it was (what the paint order
            // reads); back as the core has it, nothing to remember.
            if toggled {
                let now = self.page.nodes[n].style.transformed();
                match self.motion_core_transformed.get(&n) {
                    Some(&core) if core == now => {
                        self.motion_core_transformed.remove(&n);
                    }
                    Some(_) => {}
                    None => {
                        self.motion_core_transformed.insert(n, !now);
                    }
                }
            }
        }
        any
    }

    /// The elements whose visibility a transition or an animation has otherwise than they are drawn
    /// (`Transitions::visibility_wanted`, `Animations::visibility_wanted`, the animations' last: they override the
    /// transitions): drawn so by their page's compilation (`Page::animate_visibility`), what that restyles told the
    /// document; whether one was. A change that gives the page another tree places its nodes again: the rest wait for
    /// the next frame, which finds them again (an animation's are asked for again then).
    fn draw_visibility_wanted(&mut self) -> bool {
        let transitions = std::mem::take(&mut self.transitions.visibility_wanted).into_iter().map(|(n, v)| (n, v, false));
        let animations = std::mem::take(&mut self.animations.visibility_wanted).into_iter().map(|(n, v)| (n, v, true));
        let mut restyled = false;
        for (n, visibility, animation) in transitions.chain(animations).collect::<Vec<_>>() {
            if n >= self.page.nodes.len() {
                continue;
            }
            let changes = self.page.animate_visibility(n, visibility, animation);
            restyled |= self.restyled(changes);
            if self.restructured() {
                if animation {
                    self.animations.rewrite();
                }
                break;
            }
        }
        restyled
    }

    /// The elements an animation gives other declarations (`Animations::declarations_wanted`, its discrete
    /// properties): restyled at once by their page's compilation (`Page::animate_declarations`), what that restyled told
    /// the document; whether one was.
    ///
    /// Those its transitions give with them (`Transitions::declarations_wanted`), but for what an animation gives too
    /// (CSS Transitions 1 §3: an animation's value is over a transition's).
    fn draw_declarations_wanted(&mut self) -> bool {
        let mut moving = self.transitions.declarations_wanted(self.motion_now());
        let mut wanted = std::mem::take(&mut self.animations.declarations_wanted);
        let told: std::collections::HashSet<usize> = wanted.iter().map(|w| w.0).collect();
        wanted.extend(moving.keys().filter(|n| !told.contains(n)).map(|&n| (n, self.animations.declarations_of(n))));
        let mut moments = Vec::with_capacity(wanted.len());
        for (node, animations) in wanted {
            if node >= self.page.nodes.len() {
                continue;
            }
            let mut transitions = match moving.remove(&node) {
                Some(list) => {
                    self.transitions.declarations_given(node, list.clone());
                    list
                }
                None => self.transitions.declarations_of(node),
            };
            transitions.retain(|(property, _)| !animations.iter().any(|(p, _)| p == property));
            moments.push(crate::live::Moment { node, animations, transitions });
        }
        if moments.is_empty() {
            return false;
        }
        let changes = self.page.animate_declarations(moments);
        self.transitions.still = true;
        let restyled = self.restyled(changes);
        self.restructured();
        self.transitions.still = false;
        restyled
    }

    /// A script that set an animation's or a transition's clock (`anim.currentTime`, `pause`, `Element.animate`) and measures
    /// in the same turn: every animation as it is now, before the page is laid out for what it asks (Chromium's
    /// `UpdateAnimationTimingIfNeeded`). `MOST_LATE`: how much of it is done between two frames; past it, a script that sets
    /// and measures thousands of them in turn reads what the last frame had.
    pub(crate) fn bring_clocks(&mut self) {
        // (A tool that stops each of a page's 600 animations at four instants and measures it: 1.6 million.)
        const MOST_LATE: usize = 1 << 22;
        if !std::mem::take(&mut self.clocks_set) || self.late_moments > MOST_LATE {
            return;
        }
        self.late_moments += 64 + self.animations.count() + self.transitions.count();
        self.advance_motion();
    }

    /// What the page's changes gave the properties the host does not move by itself (`Page::take_changes`), moved from
    /// what they were where their elements' transitions name them (`Transitions::intercept_declared`); not what an
    /// animation gives. Whether there was one.
    pub(crate) fn intercept_declared(&mut self) -> bool {
        let now = self.motion_now();
        let changes = self.page.take_changes();
        let any = !changes.is_empty();
        for (n, property, before, after) in changes {
            if n >= self.page.nodes.len()
                || self.restyled_at_rest && !self.transitions.moves(n)
                || self.animations.declarations_of(n).iter().any(|(p, _)| *p == property)
            {
                continue;
            }
            // (An element an inline svg draws has transitions of its own.)
            let specs = match lilyframe_compiler::motion::part_of(&property) {
                Some((element, _)) => self.page.live_mut().and_then(|live| live.transitions_in_svg(element)),
                None => self.page.nodes[n].motion.as_ref().and_then(|m| m.transitions.clone()),
            };
            self.transitions.intercept_declared(now, n, specs.as_deref(), &property, &before, &after);
        }
        any
    }

    /// The transitions of such properties a change of the page starts, at their first moment at once: neither the frame
    /// drawn next nor a script that measures sees their end.
    pub(crate) fn start_declared(&mut self) {
        if self.intercept_declared() && !self.transitions.still {
            self.draw_declarations_wanted();
        }
    }

    /// What an animation or a transition gives a property of the element at `node` now (`Animations::computed_value`,
    /// `Transitions::computed_value`): an animation's is over a transition's.
    pub fn value_in_motion(&self, node: usize, property: &str, size: Option<[f64; 2]>) -> Option<String> {
        self.animations.computed_value(node, property, size).or_else(|| self.transitions.computed_value(self.motion_now(), node, property, size))
    }

    /// A script animation's values at a local time, as `Animation.commitStyles` writes them (`Animations::script_values`).
    pub fn script_animation_values(&self, uid: &str, local: f64) -> Option<Vec<(String, String)>> {
        self.animations.script_values(uid, local)
    }

    /// What was not sent of the boxes that move out of view (`motion_stale`), sent before a script's question is answered:
    /// what may move other boxes and, of those that move alone (transformed, faded, coloured), what `asked` is in.
    pub(crate) fn send_held_motion(&mut self, asked: Option<usize>) {
        if self.motion_stale.is_empty() {
            return;
        }
        let mut held: Vec<(usize, u32)> = Vec::new();
        if std::mem::take(&mut self.motion_stale_lays) {
            held.extend(self.motion_stale.iter().filter(|(_, f)| **f & !MOVES_ALONE != 0).map(|(&n, &f)| (n, f)));
        }
        let mut at = asked;
        while let Some(n) = at {
            held.extend(self.motion_stale.get(&n).map(|&f| (n, f)));
            at = self.page.nodes.get(n).and_then(|node| node.parent);
        }
        for (n, fields) in held {
            self.send_motion(n, fields);
        }
    }

    /// The animations at this moment (`Animations::advance`), those that give what is in an element its colour held while none of
    /// it is near the window: each of their moments computes all of it again. Asked now and not at the last frame: the colour is
    /// right in the first picture that shows it.
    fn advance_animations(&mut self, now: f64) -> Vec<(usize, u32, bool)> {
        let givers = self.animations.colour_givers();
        self.animations.out_of_sight = givers.into_iter().filter(|&n| n < self.page.nodes.len() && !self.any_near_window(n)).collect();
        self.animations.advance(now, &mut self.page)
    }

    /// Whether the box of a node, or one of those in it, is within a screen of the window (true while none has a box).
    fn any_near_window(&self, n: usize) -> bool {
        let mut boxed = (n..=self.page.subtree_end(n)).filter(|&at| self.doc.box_of(at).is_some()).peekable();
        boxed.peek().is_none() || boxed.any(|at| self.near_window(at))
    }

    /// Whether a node's box, where it is laid out or where its transformation draws it, is within a screen of the window
    /// (true while there is no box yet).
    fn near_window(&self, n: usize) -> bool {
        let Some(b) = self.doc.box_of(n) else { return true };
        if self.bounds.h <= 0.0 {
            return true;
        }
        let margin = self.bounds.h.max(self.bounds.w) as f64;
        let dy = self.shift(Some(n)) as f64;
        let (x, y, w, h) = (b.x, b.y + dy, b.width, b.height);
        let drawn = if self.planes.around(n).is_some() { self.doc.read_box(n) } else { None };
        let t = self.page.nodes[n].style.transform();
        // Where an axis-aligned transformation draws it: x' = a x + e + ew w + eh h, y' = d y + f + fw w + fh h.
        let (tx, ty, tw, th) = if let Some((b, _)) = drawn {
            (b.drawn_x, b.drawn_y + dy, b.drawn_width, b.drawn_height)
        } else if t[1] == 0.0 && t[2] == 0.0 && t[0] > 0.0 && t[3] > 0.0 {
            (x + t[4] + t[6] * w + t[8] * h, y + t[5] + t[7] * w + t[9] * h, t[0] * w, t[3] * h)
        } else {
            (x, y, w, h)
        };
        let seen = |x: f64, y: f64, w: f64, h: f64| {
            y + h >= -margin && y <= self.bounds.h as f64 + margin && x + w >= -margin && x <= self.bounds.w as f64 + margin
        };
        seen(x, y, w, h) || seen(tx, ty, tw, th)
    }

    /// What the animations a restyle has just ended drove, by node, which its transitions may move from now on.
    fn freed_by_animations(&mut self) -> HashMap<usize, u64> {
        if self.transitions.masked == self.animations.driven {
            return HashMap::new();
        }
        let before = std::mem::replace(&mut self.transitions.masked, self.animations.driven.clone());
        let left = |n: &usize| self.animations.driven.get(n).copied().unwrap_or(0);
        before.into_iter().map(|(n, driven)| (n, driven & !left(&n))).filter(|&(_, freed)| freed != 0).collect()
    }

    /// Where a transition of `rotate`, `translate` or `scale` alone starts from, on a node whose animation of `transform` has
    /// just ended: from the node's own functions. What the animation made of `transform` is gone at once, as in a browser,
    /// where they are properties of their own; one that names `transform` starts from what is drawn.
    fn without_ended_animation(&self, freed: &HashMap<usize, u64>, n: usize, before: &mut crate::motion::Values, source: Option<&lilyframe_compiler::compiler::transform::TransformSource>) {
        let Some(source) = source.filter(|_| freed.get(&n).is_some_and(|&driven| crate::motion::moved_it(driven))) else { return };
        let named = self.page.nodes[n].motion.as_ref().and_then(|m| m.transitions.as_deref()).is_some_and(|specs| specs.iter().any(|s| s.covers("transform")));
        if !named {
            before.transform = crate::motion::drawn_by(source);
        }
    }

    /// What a change of state (or a resize) gives the nodes it restyles, where their transitions name what changed: the
    /// values of this moment, moving to the new ones over time (CSS Transitions 1 §3, the C# Patch's interception).
    fn intercept_transitions(&mut self, changes: &[crate::page::Changed]) {
        let now = self.motion_now();
        let freed = self.freed_by_animations();
        for c in changes {
            let n = c.node;
            if self.restyled_at_rest && !self.transitions.moves(n) {
                continue;
            }
            let mut before = c.before;
            self.without_ended_animation(&freed, n, &mut before, c.before_source.as_deref());
            let adopts = self.adopts(n);
            if !adopts {
                self.intercept_visibility(now, n, &mut before, c.before_visibility);
            }
            self.intercept_shadows(now, n, c.before_shadows.as_deref().map(Vec::as_slice));
            self.intercept_outline(now, n, c.before_outline);
            self.intercept_tracks(now, n, c.before_grid.as_deref());
            if adopts {
                continue;
            }
            let c = &crate::page::Changed { before, ..c.clone() };
            // Its group opacity (a state fading it) over its opacity transition.
            if let Some(was) = c.opacity {
                self.intercept_opacity(now, n, was);
            }
            if self.page.nodes[n].text.is_none() {
                let specs = self.page.nodes[n].motion.as_ref().and_then(|m| m.transitions.clone());
                if specs.is_none() && !self.transitions.moves(n) {
                    continue;
                }
                let target = crate::motion::Values::of(&self.page.nodes[n].style, 0);
                let sources = (c.before_source.as_deref(), self.page.nodes[n].transform_source.as_deref());
                let shown = self.transitions.intercept(now, n, specs.as_deref(), &c.before, &target, sources);
                if shown != target {
                    crate::motion::write(&mut self.page.nodes[n].style, &shown);
                }
                // (Sent with the transformation, which the restyle says changed.)
                self.transitions.draw_depth(now, n, &mut self.page);
            } else if c.text || c.recoloured {
                // A text leaf's colour and font move over its element's transitions (the document is told after).
                let parent = self.page.nodes[n].parent;
                let specs = parent.and_then(|p| self.page.nodes[p].motion.as_ref().and_then(|m| m.transitions.clone()));
                if specs.is_none() && !self.transitions.moves(n) {
                    continue;
                }
                let target_style = self.page.nodes[n].text_style.clone();
                let target = crate::motion::Values::of_text(&target_style);
                let fixed = self.page.nodes[n].line_height_fixed;
                let shown = self.transitions.intercept_text(now, n, parent, specs.as_deref(), fixed, &c.before, &target);
                let t = &mut self.page.nodes[n].text_style;
                (t.rgba, t.font_size, t.line_height, t.letter_spacing) = (shown.text_rgba, shown.font[0], shown.font[1], shown.font[2]);
                if let Some(p) = parent
                    && crate::motion::align_strut(&mut self.page, n, &target_style)
                {
                    self.doc.restyle(&self.page, p, crate::style::field::CONTENT, 0);
                }
            }
        }
    }

    /// The window's scrollbar in another look (the gutter the page was compiled with stays).
    pub fn bar_style(&mut self, style: ScrollbarStyle) {
        self.options.scrollbar = style.clone();
        self.hbar.style = style.clone();
        self.bar.style = style;
        self.dark_bars = None;
        self.box_looks.clear();
        self.page_bar = false;
    }

    /// The window's bars in the look the page asks for (its root's `scrollbar-color`, `scrollbar-width: thin` or
    /// `::-webkit-scrollbar`: `ScrollbarStyle::styled` over the window's style); the window's style stays the one its
    /// boxes' bars and the gutters of its compilations start from.
    pub fn page_bar_style(&mut self, look: ScrollbarStyle) {
        self.hbar.style = look.clone();
        self.bar.style = look;
        self.dark_bars = None;
        self.page_bar = true;
    }

    /// Whether an animation of the page follows a scroll (`animation-timeline`), which the scripts' world moves.
    pub fn follows_scroll(&mut self) -> bool {
        self.page.live_mut().is_some_and(|p| p.names_timeline())
    }

    /// The deepest node at a point of the window (what a script's mouse event targets).
    /// The node a pointer event at a point of the window targets, as a browser hit-tests: the core's hit test, which
    /// sees every box (a script's transparent containers among them); the painted boxes' where it says nothing, and on
    /// a scrolled page with boxes fixed in the window (drawn where the core does not place them).
    pub fn node_at(&self, x: f32, y: f32) -> Option<usize> {
        let (lx, ly) = (x - self.bounds.x, y - self.bounds.y);
        let fixed = !self.fixed_nodes().is_empty();
        if fixed && let Some(n) = self.fixed_at(lx, ly) {
            return self.over_drawings(self.over_fixed_behind(Some(n), lx, ly), lx, ly);
        }
        if ((self.scroll_x, self.scroll_y) == (0.0, 0.0) || !fixed)
            && let Some(n) = self.doc.hit_test((lx + self.scroll_x) as f64, (ly + self.scroll_y) as f64)
            && n != self.page.root()
            && !self.out_of_a_shape(n, lx, ly)
        {
            let n = self.over_by_z_index(n, lx, ly).unwrap_or(n);
            return self.over_drawings(self.over_fixed_behind(Some(n), lx, ly), lx, ly);
        }
        self.deepest_at(lx, ly)
    }

    /// Whether the point is outside the clip-path of the node the core found there, or of a box it is in: the core knows
    /// no clip-path.
    fn out_of_a_shape(&self, n: usize, x: f32, y: f32) -> bool {
        let up = |at: &usize| self.page.nodes[*at].parent;
        std::iter::successors(Some(n), up).any(|n| self.page.nodes[n].clip_path.is_some())
            && self.clipped_at(n, f64::from(x + self.scroll_x), f64::from(y + self.scroll_y), &self.moved_boxes())
    }

    /// The node the scene has at a point of the window (not in a box fixed in it) when a z-index paints it over `n`, what
    /// the core found there: the core weighs no z-index (the compiler leaves the core's at auto, the host keeping them
    /// for its paint order, `paint_order`), so a box of a higher z-index earlier in the tree was not found over a later
    /// one. Where no z-index decides, the core's answer stands (it follows rounded corners, the scene's boxes do not).
    fn over_by_z_index(&self, n: usize, x: f32, y: f32) -> Option<usize> {
        let found = self.found_at(x + self.scroll_x, y + self.scroll_y, false)?;
        if found == n {
            return None;
        }
        let mut top = Topmost::default();
        self.make_top(n, &mut top);
        let (mine, theirs) = self.paint_levels(found, &top, &mut Vec::new())?;
        let by_z_index = |level: PaintLevel| level.0.is_some_and(|(phase, _, _)| phase == 0 || phase == 3);
        (mine > theirs && mine.0 != theirs.0 && (by_z_index(mine) || by_z_index(theirs))).then_some(found)
    }

    /// The fixed box `n` is in (the outermost fixed one around it) when that box has a negative z-index: it is painted
    /// under the other content of the stacking context it is in, not over everything as the boxes fixed in the window
    /// are found (`fixed_at`).
    fn fixed_behind(&self, n: usize) -> Option<usize> {
        let fixed = self.fixed_nodes();
        let mut root = None;
        let mut at = Some(n);
        while let Some(p) = at.filter(|p| fixed.contains(p)) {
            if self.page.nodes[p].fixed {
                root = Some(p);
            }
            at = self.page.nodes[p].parent;
        }
        root.filter(|&r| self.page.nodes[r].z_index.is_some_and(|z| z < 0))
    }

    /// What is found at a point of the window in a box fixed in it of z-index auto or above (`fixed_at`), when a box of
    /// the page's scrolled content is painted over it there: that box's topmost node (`hit_test_page`), else None. The
    /// boxes fixed in the window were found before the rest, as over everything: a backdrop fixed under a dialog, of a
    /// lower z-index than the dialog's box (absolute, or relative), took every press meant for the dialog, before it
    /// in the tree or after it. Such a backdrop often closes its dialog when pressed: each press in the dialog closed
    /// it. (A fixed box of negative z-index: `over_fixed_behind`.)
    fn over_fixed(&self, n: usize, x: f32, y: f32) -> Option<usize> {
        if !self.fixed_nodes().contains(&n) {
            return None;
        }
        let other = self.found_at(x + self.scroll_x, y + self.scroll_y, false)?;
        let mut top = Topmost::default();
        self.make_top(n, &mut top);
        self.paints_over(other, &top, &mut Vec::new()).then_some(other)
    }

    /// Whether `n` is a stacking context of its own (as the paint order has it: positioned, fixed, transformed or faded
    /// as a whole, and a context: fixed, transformed, faded, or with an integer z-index), and whether it is painted as
    /// a positioned box at all.
    fn stacking(&self, n: usize) -> (bool, bool) {
        let positioned = crate::paint_order::positioned_as(&self.page, n, &self.motion_core_transformed);
        (positioned && crate::paint_order::real_context(&self.page, n, &self.motion_core_transformed), positioned)
    }

    /// What is found at a point, when it is in a fixed box of negative z-index (`fixed_behind`): the topmost other node
    /// there painted over that box, else what was found. CSS 2 Appendix E, as Chromium hit-tests a layer
    /// (`PaintLayer::HitTestLayer`, paint_layer.cc: positive z-index children, the layer's own content, its negative
    /// children, then its own background): in the box's stacking context, its in-flow content and its positioned boxes
    /// of z-index auto or above are over the box, a box of a lower z-index (or the same, before it) and the context's
    /// own background are under it; what is outside the context is left to the box. VS Code puts such a box, as large
    /// as the window, in each of its menus' context to keep the pointer from the rest of the window
    /// (`.context-view-block`: `position: fixed; z-index: -1`): it was found before the menu's own items, which never
    /// saw the pointer (no highlight, no submenu).
    ///
    /// One walk of the scene from its last item (each node in its own coordinates: the window's for a node in a fixed
    /// box, the page's scrolled ones otherwise); what each node is painted with in the context is found once per call,
    /// from its parent's (`Layer`): the cost is that of the scene and of the nodes above its items, not their product
    /// (the audit of 7bcff26, F1: 36 ms a hit at 10,000 leaves 400 deep).
    fn over_fixed_behind(&self, found: Option<usize>, x: f32, y: f32) -> Option<usize> {
        let n = found?;
        let Some(boxed) = self.fixed_behind(n) else { return self.over_fixed(n, x, y).or(found) };
        let root = self.page.root();
        // The box's stacking context: the nearest box above it that is one (the page's at the root).
        let mut context = self.page.nodes[boxed].parent;
        while let Some(p) = context {
            if p == root || self.stacking(p).0 {
                break;
            }
            context = self.page.nodes[p].parent;
        }
        let context = context.unwrap_or(root);
        let z_box = self.page.nodes[boxed].z_index.unwrap_or(0);
        let mut layers: HashMap<usize, Layer> = HashMap::new();
        let mut path: Vec<usize> = Vec::new();
        let mut layer_of = |m: usize| -> Layer {
            // Up to a node whose layer is known, the context, or the page's root (outside the context).
            path.clear();
            let mut at = Some(m);
            let mut base = Layer::Outside;
            while let Some(p) = at {
                if let Some(&known) = layers.get(&p) {
                    base = known;
                    break;
                }
                if p == context {
                    base = Layer::Background;
                    break;
                }
                path.push(p);
                at = self.page.nodes[p].parent;
            }
            for &p in path.iter().rev() {
                // (Under the context: the outermost context below it rules, a context in a positioned box of z-index
                // auto being painted by the context it is in; else the outermost positioned box; else in flow.)
                base = match base {
                    Layer::Outside => Layer::Outside,
                    Layer::Background | Layer::InFlow | Layer::Positioned(_) => match self.stacking(p) {
                        (true, _) => Layer::Context(p),
                        (false, true) if !matches!(base, Layer::Positioned(_)) => Layer::Positioned(p),
                        _ if matches!(base, Layer::Background) => Layer::InFlow,
                        _ => base,
                    },
                    Layer::Context(q) => Layer::Context(q),
                };
                layers.insert(p, base);
            }
            base
        };
        let over = |layer: Layer| match layer {
            Layer::Outside | Layer::Background => false,
            Layer::InFlow | Layer::Positioned(_) => true,
            Layer::Context(q) if q == boxed => false,
            Layer::Context(q) => {
                let z = self.page.nodes[q].z_index.unwrap_or(0);
                // (The same z-index: the later in tree order, the page's nodes being in pre-order.)
                z > z_box || z == z_box && q > boxed
            }
        };
        let fixed = self.fixed_nodes();
        let (wx, wy) = (x as f64, y as f64);
        let (px, py) = ((x + self.scroll_x) as f64, (y + self.scroll_y) as f64);
        let moved = self.moved_boxes();
        let asked = std::cell::Cell::new(0);
        for item in self.doc.scene.iter().rev() {
            let Some(m) = self.doc.node_of(item.id) else { continue };
            let (x, y) = if fixed.contains(&m) { (wx, wy) } else { (px, py) };
            if !self.stands_at(m, item, self.laid_in(m, item, (x, y), &moved, &asked), &moved, &asked) {
                continue;
            }
            if m == root || self.page.nodes[m].no_pointer || !over(layer_of(m)) || self.clipped_at(m, x, y, &moved) {
                continue;
            }
            return Some(m);
        }
        found
    }

    pub fn scroll_y(&self) -> f32 {
        self.scroll_y
    }

    /// Scrolls to `y` at once (the animation stopped).
    pub fn set_scroll_y(&mut self, y: f32) {
        self.motion.stop();
        self.move_to(y as f64);
    }

    /// The window's animated scroll goes on, for the frame that begins, before the page's scripts have their turn: what they
    /// place by it (a box kept in the window, a canvas drawn for it) is drawn with it, as in a browser. Moved after them,
    /// those were one frame behind, 30 px and more in a fast scroll.
    pub(crate) fn go_on_scrolling(&mut self) {
        if self.motion.running {
            let p = self.motion.position().clamp(self.min_scroll_y() as f64, self.max_scroll_y() as f64);
            self.move_to(p);
            self.scrolled_for_frame = true;
        }
    }

    pub(crate) fn move_to(&mut self, value: f64) {
        let scroll = if self.page_goes_back()[1] { value.min(0.0) } else { value.max(0.0) } as f32;
        if scroll != self.scroll_y {
            self.bar.touch();
        }
        self.scroll_y = scroll;
    }

    /// How far the page scrolls down: its content's height, snapped to whole pixels as Blink snaps a scroller's contents
    /// (`PaintLayerScrollableArea::ContentsSize`, `PixelSnappedContentsSize`: Chromium 158, BSD), past the window's. A
    /// page 1241.984375 px high in a window of 1000 scrolls to 242 in Edge 158, not to 241.984375: stopped 1/64 px short,
    /// a line whose baseline is at 830.484375 was drawn from 588.5 and rounded a pixel lower than Edge's (corpus
    /// materialize-starter, its second screen: six pieces of lines).
    pub fn max_scroll_y(&self) -> f32 {
        if self.page_goes_back()[1] {
            return 0.0;
        }
        ((self.content_height + 0.5).floor() - (self.bounds.h - self.bottom_gutter())).max(0.0)
    }

    /// Whether the page's content goes on to the left, and up, of where it starts: a root element whose lines or blocks start
    /// at the right, or at the bottom (its own writing mode and direction, or those the body gave it; not a flex container's
    /// order). The window scrolls from a negative offset to 0 on that axis, as a browser's (Edge 159, probed: an `html` or a
    /// `body` of `direction: rtl`, 3000 wide in a window of 961, from -2039 to 0). An ordinary page: neither.
    pub(crate) fn page_goes_back(&self) -> [bool; 2] {
        let Some(&html) = self.page.nodes.get(self.page.root()).and_then(|root| root.children.first()) else { return [false; 2] };
        let (vertical, inline_reversed, block_reversed) = self.page.nodes[html].style.axes();
        if vertical { [block_reversed, inline_reversed] } else { [inline_reversed, block_reversed] }
    }

    /// How far the window scrolls left, and up (0 or less): 0 but where the page goes that way (`page_goes_back`), whose
    /// `max_scroll_x` or `max_scroll_y` is then 0.
    pub fn min_scroll_x(&self) -> f32 {
        self.min_scroll(0)
    }

    pub fn min_scroll_y(&self) -> f32 {
        self.min_scroll(1)
    }

    fn min_scroll(&self, axis: usize) -> f32 {
        // Snapped to whole pixels, as the other way (`max_scroll_y`).
        let room = (0.5 - self.content_start[axis]).floor();
        if self.holds_scroll() && self.page_goes_back()[axis] && room >= 1.0 { -room } else { 0.0 }
    }

    /// How far the window scrolls sideways, and down, from one end to the other.
    pub(crate) fn scroll_room_x(&self) -> f32 {
        self.max_scroll_x() - self.min_scroll_x()
    }

    pub(crate) fn scroll_room_y(&self) -> f32 {
        self.max_scroll_y() - self.min_scroll_y()
    }

    /// The room a classic sideways bar takes at the bottom of the window, so that what is under it can still be
    /// scrolled to; none for an overlay bar or a page that fits sideways.
    fn bottom_gutter(&self) -> f32 {
        if self.hbar.style.gutter > 0.0 && self.scrolls() && self.scroll_room_x() > 0.0 { self.hbar.style.gutter / self.bar_zoom() } else { 0.0 }
    }

    /// How thick the sideways bar is where it is shown (0 without it).
    fn sideways_thickness(&self) -> f32 {
        if !self.scrolls() || self.scroll_room_x() <= 0.0 {
            0.0
        } else if self.hbar.style.gutter > 0.0 {
            self.hbar.style.gutter
        } else {
            self.hbar.style.width
        }
    }

    /// Whether the user scrolls the window (its wheel, its keys, its bars).
    pub(crate) fn scrolls(&self) -> bool {
        self.page.nodes[self.page.root()].style.user_scrolls()
    }

    /// Whether the window has a scroll position: with `overflow: hidden` too, where only scripts, links and snapping move
    /// it (CSS Overflow 3 §3.1), and where a page that stops its scrolls under a dialog stays.
    pub(crate) fn holds_scroll(&self) -> bool {
        self.scrolls() || self.page.nodes[self.page.root()].style.overflow_y() == crate::style::OVERFLOW_HIDDEN
    }

    /// A precise scroll (a trackpad, a Magic Mouse) as macOS gives it (the engine's window_scroll_event): `dy` pixels,
    /// positive down, applied at once and never animated, the system's momentum carrying it on after the fingers leave;
    /// `phase` and `momentum` its codes (`input::scroll_phase`). A gesture is latched to the scroller it began over,
    /// momentum included, until the next one begins. Returns whether something scrolled or took it.
    ///
    /// Past an end the window's page follows the fingers on an elastic band (more and more resistance) and springs back
    /// when they leave; a momentum that reaches an end bounces with the speed it had (macOS's rubber band).
    pub fn precise_scroll(&mut self, host: &mut dyn Host, x: f32, y: f32, dx: f32, dy: f32, phase: u8, momentum: u8) -> bool {
        use crate::input::scroll_phase::{BEGAN, CANCELLED, ENDED, MAY_BEGIN};
        if (phase == MAY_BEGIN || phase == BEGAN) && momentum == 0 {
            self.scroll_latch = None;
            self.axis_lock = None;
            self.momentum_absorbed = false;
            // Fingers that grab a band on its way back carry on from where it is.
            if self.bounce.take().is_some() {
                self.stretch_raw = crate::scroll::rubber_band_pull(self.stretch, self.bounds.h);
            }
        }
        // The fingers leave: a band let go springs back (a momentum after them, if any, is absorbed).
        if (phase == ENDED || phase == CANCELLED) && momentum == 0 && self.stretch != 0.0 {
            self.bounce = Some(crate::scroll::Bounce { from: self.stretch, velocity: 0.0, started: Instant::now() });
            self.stretch_raw = 0.0;
            self.momentum_absorbed = true;
        }
        self.precise_phase = (phase, momentum);
        // In the page's units as the screen shows them: a zoomed page moves by the fingers' points over its zoom, and over
        // a pinch's magnification. A nearly straight swipe is locked to its axis from its first movement, momentum
        // included (a Mac's).
        let k = self.zoom * self.pinch.scale();
        let (mut dx, mut dy) = (dx / k, dy / k);
        if self.axis_lock.is_none() && (dx != 0.0 || dy != 0.0) {
            self.axis_lock = Some(if dx.abs() > 2.0 * dy.abs() { 1 } else if dy.abs() > 2.0 * dx.abs() { 2 } else { 0 });
        }
        match self.axis_lock {
            Some(1) => dy = 0.0,
            Some(2) => dx = 0.0,
            _ => {}
        }
        // As with the vertical gesture, let the box under the pointer scroll
        // even when the window itself has no horizontal range.
        let across = dx != 0.0 && {
            let (px, py) = self.page_point(x, y);
            self.box_wheel((px - self.bounds.x, py - self.bounds.y), dx as f64, true, true)
        };
        if dx != 0.0 && !across && self.scrolls() {
            // Magnified by a pinch: the magnified view moves sideways first, the page with what is left.
            let (rest, _) = self.pan_magnified(dx, 0.0);
            if rest != 0.0 {
                self.set_scroll_x(self.scroll_x + rest);
            }
        }
        let handled = dy != 0.0
            && self.pointer(host, crate::input::Pointer { kind: crate::input::PointerKind::Pixels, x, y, button: 0, notches: dy, shift: false });
        self.last_precise = Some(Instant::now());
        handled || across
    }

    /// The window's page moved by a precise scroll (see `precise_scroll`): by the fingers, on the band past an end; by
    /// the momentum, up to an end, where the page bounces. A root with `overscroll-behavior-y: none` has no band: the
    /// page stops at its ends.
    pub(crate) fn scroll_pixels(&mut self, delta: f32) {
        self.snapping.directed = false;
        self.motion.stop();
        let (min, max) = (self.min_scroll_y(), self.max_scroll_y());
        // The system buttons stay in the window. Keep the page's draggable title
        // bar beside them at a scroll boundary, including in a full-height app.
        if self.page.overscroll_none || self.app_window.as_ref().is_some_and(|app| app.controls.is_some()) {
            (self.stretch, self.stretch_raw, self.bounce) = (0.0, 0.0, None);
            self.set_scroll_y((self.scroll_y + delta).clamp(min, max));
            return;
        }
        if self.precise_phase.1 == 0 {
            // The fingers: the band they pulled past an end gives back first, then the page moves.
            self.bounce = None;
            let mut d = delta;
            if self.stretch_raw != 0.0 {
                let raw = self.stretch_raw + d;
                if raw != 0.0 && raw.signum() == self.stretch_raw.signum() {
                    (self.stretch_raw, d) = (raw, 0.0);
                } else {
                    (self.stretch_raw, d) = (0.0, raw);
                }
            }
            if d != 0.0 {
                let to = self.scroll_y + d;
                if to < min {
                    self.set_scroll_y(min);
                    self.stretch_raw = to - min;
                } else if to > max {
                    self.set_scroll_y(max);
                    self.stretch_raw = to - max;
                } else {
                    self.set_scroll_y(to);
                }
            }
            self.stretch = crate::scroll::rubber_band(self.stretch_raw, self.bounds.h);
            return;
        }
        if self.momentum_absorbed {
            return;
        }
        let to = self.scroll_y + delta;
        if to < min || to > max {
            // At an end: the page bounces with the momentum's speed (from the time between its last two events).
            self.set_scroll_y(to.clamp(min, max));
            let dt = self.last_precise.map_or(1.0 / 60.0, |t| t.elapsed().as_secs_f32()).clamp(1.0 / 240.0, 1.0 / 30.0);
            let velocity = (delta / dt).clamp(-3000.0, 3000.0);
            self.bounce = Some(crate::scroll::Bounce { from: self.stretch, velocity, started: Instant::now() });
            self.momentum_absorbed = true;
        } else {
            self.set_scroll_y(to);
        }
    }

    /// Whether the window's page is drawn past an end (its elastic band stretched or springing back).
    pub fn stretched(&self) -> f32 {
        self.stretch
    }

    /// Chromium's zoom levels (Ctrl and the wheel, Ctrl + and -; Ctrl 0 back to 100 %), as the C# host's.
    pub const ZOOM_LEVELS: [f32; 17] =
        [0.25, 1.0 / 3.0, 0.5, 2.0 / 3.0, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0];

    /// The page's zoom, as a browser's (1 for 100 %). The host lays the page out for its window's size over it and
    /// draws it that much larger: FrogLight passes `frame` bounds divided by it and a pixel scale multiplied by it.
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// The page's `devicePixelRatio`: the device pixels a CSS pixel covered at the last frame (the screen's scale times
    /// the page's zoom; a pinch magnifies without changing it, as in a browser), to two decimals' precision beyond. Its
    /// scripts are told it (`Scripts::frame`): a canvas sized by it is drawn at the screen's resolution, not stretched.
    pub fn device_pixel_ratio(&self) -> f64 {
        (self.pixel_ratio as f64 * 10_000.0).round() / 10_000.0
    }

    /// Sets the page's zoom, within Chromium's levels' range (25 to 500 %).
    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(Self::ZOOM_LEVELS[0], Self::ZOOM_LEVELS[16]);
        self.doc.set_zoom(f64::from(self.zoom));
        self.apply_gutter();
    }

    /// The page's gutter for its zoom: its own width over the zoom when the bars keep their size (they are drawn in
    /// window units, `bar_zoom`), so the room the page keeps is the bar's.
    fn apply_gutter(&mut self) {
        let root = self.page.root();
        let native = *self.native_gutter.get_or_insert(self.page.nodes[root].style.scrollbar_width() as f32);
        let gutter = if self.options.scrollbar_zooms { native } else { native / self.zoom };
        if self.page.nodes[root].style.scrollbar_width() as f32 != gutter {
            self.page.nodes[root].style.set_f64(560, gutter as f64);
            self.doc.restyle(&self.page, root, crate::style::field::OVERFLOW, 0);
        }
    }

    /// How many page units the bars' own units are worth: the zoom when they keep their size over a zoomed page (they
    /// are measured and drawn in window units), 1 otherwise.
    fn bar_zoom(&self) -> f32 {
        if self.options.scrollbar_zooms { 1.0 } else { self.zoom }
    }

    /// The next zoom level up (+1) or down (-1) from the current one.
    pub fn zoom_step(&mut self, direction: i32) {
        let levels = &Self::ZOOM_LEVELS;
        let mut at = 0;
        while at < levels.len() - 1 && levels[at] < self.zoom - 0.001 {
            at += 1;
        }
        let next = if direction > 0 {
            if levels[at] > self.zoom + 0.001 { at } else { at + 1 }
        } else {
            at.saturating_sub(1)
        };
        self.set_zoom(levels[next.min(levels.len() - 1)]);
    }

    /// A trackpad's pinch (macOS) magnifies the page as a browser's does (Chromium's pinch-zoom, the C# host's
    /// `LilyFrameView.Pinch`), when the options allow it (`zoom_enabled`, `pinch_zoom`): nothing is laid out again, the
    /// page is drawn larger around the fingers (the point under them stays under them), from 1 to `pinch::MAX_SCALE`; two
    /// fingers then move the magnified view over the page before they scroll it (`pan_magnified`). `scale` what the
    /// fingers made since the last call, (`x`, `y`) where they are in the window, `phases` `input::pinch_phase` bits.
    /// Ctrl and the wheel, Ctrl + - and 0 still zoom the page itself. Returns whether the magnification changed.
    pub fn pinch(&mut self, scale: f32, x: f32, y: f32, phases: u8) -> bool {
        if !self.options.zoom_enabled || !self.options.pinch_zoom {
            return false;
        }
        let before = self.pinch;
        let at = (x - self.bounds.x * self.zoom, y - self.bounds.y * self.zoom);
        self.pinch.pinch(scale, at, self.window_size(), phases & crate::input::pinch_phase::ENDED != 0);
        self.pinch != before
    }

    /// How much a pinch magnifies the page, and the corner of the part shown in the window's units before magnification
    /// (1, 0, 0 when it does not). A host draws what `frame` lists that much larger (FrogLight: the renderer's scale
    /// times the first).
    pub fn pinch_scale(&self) -> (f32, f32, f32) {
        let (x, y) = self.pinch.offset();
        (self.pinch.scale(), x, y)
    }

    /// The magnification a host makes text and images for (FrogLight: its glyphs' scale times it): the pinch's once the
    /// fingers lifted, the one before while they move (`pinch::Pinch::raster_scale`).
    pub fn pinch_raster_scale(&self) -> f32 {
        self.pinch.raster_scale()
    }

    /// Back to the page as it is, not magnified.
    pub fn reset_pinch(&mut self) {
        self.pinch.reset();
    }

    /// The view's size in the window's units (its bounds are the page's, the zoom smaller).
    fn window_size(&self) -> (f32, f32) {
        (self.bounds.w * self.zoom, self.bounds.h * self.zoom)
    }

    /// A scroll of the window's page by (`dx`, `dy`) of the page's units as the screen shows them (the fingers' points
    /// over the zoom and the magnification): the magnified view moves over the page first, as Chromium's visual viewport
    /// does; what it cannot take is returned, in the page's units, for the page to scroll.
    pub(crate) fn pan_magnified(&mut self, dx: f32, dy: f32) -> (f32, f32) {
        if !self.pinch.magnified() {
            return (dx, dy);
        }
        let k = self.zoom * self.pinch.scale();
        let rest = self.pinch.pan((dx * k, dy * k), self.window_size());
        (rest.0 / self.zoom, rest.1 / self.zoom)
    }

    /// Scrolls by `delta` from where the motion is going, animated as the wheel or the keyboard animates.
    pub(crate) fn scroll_by(&mut self, delta: f64, wheel: bool) {
        self.snapping.directed = true;
        let from = if self.motion.running { self.motion.target() } else { self.scroll_y as f64 };
        let target = (from + delta).clamp(self.min_scroll_y() as f64, self.max_scroll_y() as f64);
        let smooth = if wheel { self.options.behavior.smooth_wheel } else { self.options.behavior.smooth_keyboard };
        if !smooth {
            self.set_scroll_y(target as f32);
            return;
        }
        // From where it is by now: the last frame showed where it was before that frame's work. (From there, a wheel turned
        // fast lost at each notch the time of a frame, all of it on a page whose scripts take one.)
        let here = if self.motion.running { self.motion.position() } else { self.scroll_y as f64 };
        let duration = if wheel { self.options.behavior.wheel_duration(target - here) } else { self.options.behavior.keyboard_duration };
        self.motion.start(here, target, duration);
    }

    /// Scrolls by `delta` at once from where the page is now (a precise scroll: a trackpad's fingers); a wheel's
    /// animation still running stops where it is.
    pub(crate) fn scroll_now(&mut self, delta: f64) {
        self.motion.stop();
        let target = (self.scroll_y as f64 + delta).clamp(self.min_scroll_y() as f64, self.max_scroll_y() as f64);
        self.set_scroll_y(target as f32);
    }

    /// What is drawn from now on moves as `n` does (a page drawn to be held).
    fn mark_held(&mut self, list: &DrawList, n: Option<usize>) {
        if self.hold.is_some() {
            let part = self.part_of(n);
            if let Some(h) = self.hold.as_mut() {
                h.mark(list, part);
            }
        }
    }

    /// How far a node's commands move up: the scroll, unless it is the window's own box or placed in the window.
    pub(crate) fn shift(&self, n: Option<usize>) -> f32 {
        match n {
            Some(n) if self.holds_scroll() && n != self.page.root() && !self.is_fixed(n) => {
                // A sticky box, and what is under it, held where its inset keeps it (place_sticky).
                if !self.sticky_of.is_empty()
                    && let Some(box_node) = self.sticky_of.get(&n)
                    && let Some(&offset) = self.sticky_offsets.get(box_node)
                {
                    return offset - self.scroll_y - self.stretch;
                }
                -self.scroll_y - self.stretch
            }
            _ => 0.0,
        }
    }

    /// How far a node is to the left of where it is read for the window scrolled sideways, which moves what is drawn once
    /// drawn: for a question about where it shows.
    pub(crate) fn across(&self, n: usize) -> f32 {
        if n == self.page.root() || self.is_fixed(n) { 0.0 } else { self.scroll_x }
    }

    /// A scroll on a whole pixel of the screen, as Blink has every one of them (Chromium 152, on screens of 1 and of 2).
    pub(crate) fn on_screen(&self, scroll: f64) -> f64 {
        let screen = self.doc.screen();
        if screen > 0.0 { (scroll * screen + 0.5).floor() / screen } else { scroll }
    }

    /// position: sticky against the window's scroll (the core places sticky boxes as at a scroll of 0, document ABI 30):
    /// each sticky box not inside another scroll container, with what is under it, kept inside the window by its top or
    /// bottom inset without leaving its containing block (the core says how far it may go: `read_sticky_room`). The C#
    /// host's PlaceSticky.
    pub(crate) fn place_sticky(&mut self) {
        use crate::style::POSITION_STICKY;
        // Which boxes are sticky and where they are: found again when boxes may have moved or what clips changed.
        let key = (self.doc.geometry_revision(), self.subtrees_version);
        if key != self.sticky_for {
            self.sticky_for = key;
            self.sticky_boxes.clear();
            self.sticky_of.clear();
            // (`overflow: clip` around it holds nothing: gitlab.com's header, in a column cut across, went with the page.)
            let sticks = (0..self.page.nodes.len()).any(|n| self.page.nodes[n].style.position() == POSITION_STICKY);
            let scrolled = if sticks { self.nodes_in(|node| node.style.scroll_container() || node.field.is_some()) } else { NodeSet::default() };
            // (The nodes are in the page's order: a sticky box's outer ones come before it.)
            let mut places: HashMap<usize, usize> = HashMap::new();
            for n in 0..self.page.nodes.len() {
                let node = &self.page.nodes[n];
                if node.style.position() != POSITION_STICKY
                    || scrolled.contains(&n)
                    || self.is_fixed(n)
                {
                    continue;
                }
                let (Some(b), Some(parent)) = (self.doc.box_of(n), node.parent) else { continue };
                let Some((y, [before, after], [top, bottom])) = self.doc.read_sticky_room(n) else { continue };
                if top.is_none() && bottom.is_none() {
                    continue;
                }
                let outer_of = |node: usize| self.sticky_of.get(&node).and_then(|of| places.get(of)).copied();
                let (outer, block_outer) = (outer_of(parent), outer_of(self.sticky_block(parent)));
                // What the core moved those by at a scroll of 0 is in where it says the box is.
                let core_moved = |outer: Option<usize>| outer.map_or(0.0, |at| self.sticky_boxes[at].scene_y - self.sticky_boxes[at].y);
                let (with, block) = (core_moved(outer), core_moved(block_outer));
                let sticky = crate::held::StickyBox {
                    node: n,
                    y: y as f32 - with,
                    scene_y: b.y as f32,
                    height: b.height as f32,
                    top: top.map(|top| top as f32),
                    bottom: bottom.map(|bottom| bottom as f32),
                    before: before as f32 - with + block,
                    after: after as f32 + with - block,
                    outer,
                    block_outer,
                };
                places.insert(n, self.sticky_boxes.len());
                self.sticky_boxes.push(sticky);
                (n..=self.page.subtree_end(n)).for_each(|under| {
                    self.sticky_of.insert(under, n);
                });
            }
        }
        self.sticky_offsets.clear();
        let offsets = crate::held::StickyBox::offsets(&self.sticky_boxes, self.scroll_y, self.bounds.h);
        self.sticky_offsets.extend(self.sticky_boxes.iter().map(|b| b.node).zip(offsets));
        self.sticky_at = (self.scroll_y.to_bits(), self.bounds.h.to_bits(), self.sticky_for.0, self.sticky_for.1);
    }

    /// The containing block of a sticky box in `parent`: the table of a row or a row group, which are not one (the core's
    /// `sticky_block`), else `parent`.
    fn sticky_block(&self, parent: usize) -> usize {
        use crate::style::{
            DISPLAY_CONTENTS, DISPLAY_INLINE_TABLE, DISPLAY_TABLE, DISPLAY_TABLE_FOOTER_GROUP, DISPLAY_TABLE_HEADER_GROUP,
            DISPLAY_TABLE_ROW, DISPLAY_TABLE_ROW_GROUP,
        };
        let mut above = Some(parent);
        while let Some(n) = above {
            match self.page.nodes[n].style.display() {
                DISPLAY_TABLE_ROW | DISPLAY_TABLE_ROW_GROUP | DISPLAY_TABLE_HEADER_GROUP | DISPLAY_TABLE_FOOTER_GROUP
                | DISPLAY_CONTENTS => above = self.page.nodes[n].parent,
                DISPLAY_TABLE | DISPLAY_INLINE_TABLE => return n,
                _ => break,
            }
        }
        parent
    }

    /// The deepest node of a sticky box held away from its place, where it is drawn (None if none is there); with
    /// `interactive`, the nearest node there that reacts to the pointer.
    fn sticky_at(&self, x: f32, y: f32, interactive: bool) -> Option<usize> {
        for b in &self.sticky_boxes {
            let Some(&offset) = self.sticky_offsets.get(&b.node).filter(|&&o| o != 0.0) else { continue };
            let under = |n: usize| self.sticky_of.get(&n) == Some(&b.node);
            let mut hit = self.hit_test_page(x + self.scroll_x, y + self.scroll_y - offset, &under);
            if interactive {
                while let Some(n) = hit.filter(|&n| !self.page.nodes[n].is_interactive()) {
                    hit = self.page.nodes[n].parent.filter(|&p| under(p));
                }
            }
            if hit.is_some() {
                return hit;
            }
        }
        None
    }

    fn subtrees(&self, test: impl Fn(usize) -> bool) -> NodeSet {
        let mut out = NodeSet::default();
        for n in 0..self.page.nodes.len() {
            if test(n) {
                let end = self.page.subtree_end(n);
                (n..=end).for_each(|n| out.insert(n));
            }
        }
        out
    }

    /// The nodes fixed in the window, with what they hold.
    pub(crate) fn fixed_nodes(&self) -> &NodeSet {
        self.fixed.get_or_init(|| self.subtrees(|n| self.page.nodes[n].fixed))
    }

    /// Whether `n` is one of them: looked for in what is around it when they are not gathered (a page that changes and asks
    /// where a box is, over and over).
    pub(crate) fn is_fixed(&self, n: usize) -> bool {
        match self.fixed.get() {
            Some(fixed) => fixed.contains(&n),
            None => std::iter::successors(Some(n), |&p| self.page.nodes.get(p)?.parent).any(|p| self.page.nodes.get(p).is_some_and(|p| p.fixed)),
        }
    }

    /// The nodes in a box that clips, other than the root: those it holds (an absolute box is held by its containing
    /// block and what is around that one, not by the boxes between them).
    fn clipped_nodes(&self) -> NodeSet {
        self.nodes_in(|node| node.style.clips() || node.field.is_some())
    }

    /// The nodes in a box, other than the root, that `holds` tells (`clipped_nodes`).
    fn nodes_in(&self, holder: impl Fn(&crate::page::Node) -> bool) -> NodeSet {
        let root = self.page.root();
        let mut out = NodeSet::default();
        // Whether each node (they are in pre-order) clips or is clipped, and what the absolute boxes in it are.
        let mut holds: Vec<(bool, bool)> = Vec::with_capacity(self.page.nodes.len());
        for (n, node) in self.page.nodes.iter().enumerate() {
            let around = node.parent.map_or((false, false), |p| holds[p]);
            let clipped = if self.is_absolute(n) { around.1 } else { around.0 };
            if clipped {
                out.insert(n);
            }
            let inside = clipped || n != root && holder(node);
            holds.push((inside, if self.contains_absolute(n) { inside } else { around.1 }));
        }
        out
    }

    /// The content's extent as the page is laid out now: walked again only when boxes may have moved or what is fixed and
    /// clipped changed. (A script reads it, or scrolls as far as it goes, before the frame that draws what it changed.)
    pub(crate) fn measure_content(&mut self) {
        let height_key = (self.doc.geometry_revision(), self.subtrees_version);
        if !self.holds_scroll() {
            (self.content_width, self.content_height, self.content_start) = (0.0, 0.0, [0.0; 2]);
            self.height_for = None;
        } else if self.height_for != Some(height_key) {
            self.fixed_nodes();
            if self.clipped.is_none() {
                self.clipped = Some(self.clipped_nodes());
            }
            self.find_content_extent();
            self.height_for = Some(height_key);
        }
    }

    /// The content's extent as the scene has it now: how far it goes right and down, and left and up (`content_start`).
    fn find_content_extent(&mut self) {
        let (start, end) = self.content_extent();
        (self.content_width, self.content_height) = end;
        self.content_start = [start.0, start.1];
    }

    fn content_extent(&self) -> ((f32, f32), (f32, f32)) {
        let (mut left, mut top) = (0f64, 0f64);
        let (mut right, mut bottom) = (0f64, 0f64);
        let (fixed, clipped) = (self.fixed_nodes(), self.clipped.as_ref().unwrap());
        for item in &self.doc.scene {
            let Some(n) = self.doc.node_of(item.id) else { continue };
            if n == self.page.root() || fixed.contains(&n) || clipped.contains(&n) {
                continue;
            }
            right = right.max(item.x + item.width);
            bottom = bottom.max(item.y + item.height);
            left = left.min(item.x);
            top = top.min(item.y);
        }
        ((left as f32, top as f32), (right as f32, bottom as f32))
    }

    /// How far the page is scrolled sideways (a page wider than its window).
    pub fn scroll_x(&self) -> f32 {
        self.scroll_x
    }

    /// How far it can scroll sideways: its content's width past the window's (0 when it fits).
    pub fn max_scroll_x(&self) -> f32 {
        if self.page_goes_back()[0] {
            return 0.0;
        }
        // Snapped to whole pixels, as the height (`max_scroll_y`).
        let room = (self.content_width + 0.5).floor() - (self.bounds.w - self.vertical_gutter());
        if self.holds_scroll() && room >= 1.0 { room } else { 0.0 }
    }

    /// The window as a scroller, in CSS pixels: what it shows of the page (less its classic bars), and the page's content
    /// (at least that, snapped to whole pixels as `max_scroll_y` counts it).
    pub(crate) fn scroller_size(&self) -> ([f32; 2], [f32; 2]) {
        let shown = [self.bounds.w - self.vertical_gutter(), self.bounds.h - self.bottom_gutter()];
        let mut content = [(self.content_width + 0.5).floor().max(shown[0]), (self.content_height + 0.5).floor().max(shown[1])];
        for (axis, _) in self.page_goes_back().into_iter().enumerate().filter(|b| b.1) {
            content[axis] = shown[axis] - self.min_scroll(axis);
        }
        (shown, content)
    }

    /// The room the vertical bar takes beside the page: its gutter while the page is taller than its view (or always,
    /// with overflow: scroll or `scrollbar-gutter: stable`, on both sides with `both-edges`); none when it fits, where the core lays the page out over the whole width (a classic bar is
    /// not shown then, as in Edge), so that a page as wide as its window does not scroll sideways by the bar's width (the
    /// C# host's 49435a85).
    fn vertical_gutter(&self) -> f32 {
        let root = &self.page.nodes[self.page.root()].style;
        let kept = root.kept_gutters();
        if kept > 0 || root.overflow_y() == crate::style::OVERFLOW_SCROLL || self.scrolls() && self.taller_than_window() {
            root.scrollbar_width() as f32 * kept.max(1) as f32
        } else {
            0.0
        }
    }

    /// Whether the page is taller than its window, on the side it scrolls to.
    fn taller_than_window(&self) -> bool {
        if self.page_goes_back()[1] { self.min_scroll_y() < 0.0 } else { self.content_height > self.bounds.h }
    }

    /// How wide and high the page's bars count its content: as far as it goes, or, where it goes back, its window and what
    /// it scrolls.
    fn bars_content(&self) -> (f32, f32) {
        let [across, down] = self.page_goes_back();
        let size = self.scroller_size().1;
        (if across { size[0] } else { self.content_width }, if down { size[1] } else { self.content_height })
    }

    /// Scrolls sideways to `x`, within the page's width.
    pub fn set_scroll_x(&mut self, x: f32) {
        let x = x.clamp(self.min_scroll_x(), self.max_scroll_x());
        if x != self.scroll_x {
            self.hbar.touch();
        }
        self.scroll_x = x;
    }

    /// A horizontal wheel (a tilting wheel, Shift and the wheel on a Mac): `notches` sideways (positive: right), at once.
    pub fn wheel_sideways(&mut self, notches: f32) {
        // Over a box that scrolls across (where the pointer last was): the box first, as the vertical wheel.
        if let Some(local) = self.states_at
            && self.box_wheel(local, notches as f64, false, true)
        {
            return;
        }
        // The page of the iframe under the pointer, as far as it goes, then this one.
        if let Some(frame) = self.hover_frame.and_then(|n| self.iframes.get_mut(&n)).and_then(|f| f.view.as_mut())
            && frame.can_scroll_sideways(notches)
        {
            frame.wheel_sideways(notches);
            return;
        }
        let delta = self.options.behavior.wheel_delta(notches as f64, self.bounds.w as f64) as f32;
        self.set_scroll_x(self.scroll_x + delta);
    }

    /// Whether a sideways wheel turn of `notches` (positive: right) scrolls this page.
    fn can_scroll_sideways(&self, notches: f32) -> bool {
        self.scrolls() && if notches > 0.0 { self.scroll_x < self.max_scroll_x() - 0.5 } else { notches < 0.0 && self.scroll_x > self.min_scroll_x() + 0.5 }
    }

    pub(crate) fn bar_geometry(&self) -> Geometry {
        Self::scaled(self.bar_geometry_in_bar_units(), 1.0 / self.bar_zoom())
    }

    /// A geometry's rectangles times `s`.
    fn scaled(g: Geometry, s: f32) -> Geometry {
        if s == 1.0 {
            return g;
        }
        let r = |r: Rect| Rect::new(r.x * s, r.y * s, r.w * s, r.h * s);
        Geometry { bar: r(g.bar), up: r(g.up), down: r(g.down), thumb: r(g.thumb), shown: g.shown }
    }

    /// The vertical bar in its own units (the window's when it keeps its size over a zoomed page), short of the corner a
    /// sideways bar takes when there is one.
    fn bar_geometry_in_bar_units(&self) -> Geometry {
        if !self.scrolls() {
            return Geometry::default();
        }
        let z = self.bar_zoom();
        let gutter = self.native_gutter.filter(|_| z != 1.0).unwrap_or(self.page.nodes[self.page.root()].style.scrollbar_width() as f32);
        let b = self.bounds;
        let bounds = Rect::new(b.x * z, b.y * z, b.w * z, b.h * z - self.sideways_thickness());
        // (Where it is counts from the page's top end: `min_scroll_y`.)
        self.bar.measure(bounds, gutter, self.bars_content().1 * z, (self.scroll_y - self.min_scroll_y()) * z, self.scroll_room_y() * z)
    }

    /// The sideways bar's parts: along the bottom of the window when the page is wider than it (a classic bar in the
    /// room it takes there, an overlay bar over the content), short of the vertical bar's corner.
    pub(crate) fn hbar_geometry(&self) -> Geometry {
        Self::scaled(self.hbar_geometry_in_bar_units(), 1.0 / self.bar_zoom())
    }

    /// The sideways bar in its own units (see `bar_geometry_in_bar_units`).
    fn hbar_geometry_in_bar_units(&self) -> Geometry {
        if !self.scrolls() || self.scroll_room_x() <= 0.0 {
            return Geometry::default();
        }
        let z = self.bar_zoom();
        let gutter = self.native_gutter.filter(|_| z != 1.0).unwrap_or(self.page.nodes[self.page.root()].style.scrollbar_width() as f32);
        let b = Rect::new(self.bounds.x * z, self.bounds.y * z, self.bounds.w * z, self.bounds.h * z);
        let vertical = self.bar.measure(b, gutter, self.bars_content().1 * z, 0.0, self.scroll_room_y() * z);
        let corner = if vertical.shown { vertical.bar.w } else { 0.0 };
        self.hbar.measure(
            Rect::new(b.x, b.y, b.w - corner, b.h),
            self.hbar.style.gutter,
            self.bars_content().0 * z,
            (self.scroll_x - self.min_scroll_x()) * z,
            self.scroll_room_x() * z,
        )
    }

    /// The topmost node at a point of the whole page, from the scene's boxes, inside every ancestor that clips; what is in
    /// a box that scrolls or is transformed where it is drawn (`laid_at`).
    pub(crate) fn hit_test_page(&self, x: f32, y: f32, include: &dyn Fn(usize) -> bool) -> Option<usize> {
        let (x, y) = (x as f64, y as f64);
        let moved = self.moved_boxes();
        if !self.planes.is_empty() {
            return self.hit_test_planes(x, y, &moved, include);
        }
        let found = self.boxes_at(x, y, &moved).filter(|&n| n != self.page.root() && include(n) && !self.page.nodes[n].no_pointer);
        self.topmost(found, |n| !self.clipped_at(n, x, y, &moved))
    }

    /// The nodes whose boxes hold a point where they are drawn, the last in tree order first.
    fn boxes_at<'a>(&'a self, x: f64, y: f64, moved: &'a Moved) -> impl Iterator<Item = usize> + 'a {
        let asked = std::cell::Cell::new(0);
        self.doc.scene.iter().enumerate().rev().filter_map(move |(i, item)| {
            if item.flags & crate::core::SCENE_UNSEEN != 0 {
                return None;
            }
            // (Most boxes are elsewhere: one that nothing moves is asked first, whosever it is.)
            let still = moved.leaves(i);
            if still && !holds(item, (x, y)) {
                return None;
            }
            let n = self.doc.node_of(item.id)?;
            self.stands_at(n, item, if still { (x, y) } else { self.laid_in(n, item, (x, y), moved, &asked) }, moved, &asked).then_some(n)
        })
    }

    /// Whether the node `n`, `item` in the scene, is at a point: its box holds it, and for a text or an inline box one of its
    /// lines does. Only the core knows them: asked `asked` times so far in this search, 256 at most (each question may be about
    /// another paragraph's lines), after which a box is where its rectangle is.
    fn stands_at(&self, n: usize, item: &core::SceneItem, at: (f64, f64), moved: &Moved, asked: &std::cell::Cell<u32>) -> bool {
        if !holds(item, at) {
            return false;
        }
        let node = &self.page.nodes[n];
        if node.text.is_none() && node.style.display() != crate::style::DISPLAY_INLINE {
            // (One the columns broke is in its fragments alone: no line to ask for.)
            return !moved.in_columns(n) || self.doc.is_at(item.id, at.0, at.1);
        }
        if asked.get() >= 256 {
            return true;
        }
        asked.set(asked.get() + 1);
        self.doc.is_at(item.id, at.0, at.1)
    }

    /// `hit_test_page` on a page with boxes seen in depth. Of those in one 3D rendering context the core knows the one at
    /// the point, by their depth; those of another are there when the bounds they are drawn in hold it.
    fn hit_test_planes(&self, x: f64, y: f64, moved: &Moved, include: &dyn Fn(usize) -> bool) -> Option<usize> {
        let nearest = self.doc.hit_test(x, y).filter(|&n| self.planes.around(n).is_some());
        let context = nearest.and_then(|n| self.planes.around(n));
        let asked = std::cell::Cell::new(0);
        let wanted = |n: usize| n != self.page.root() && include(n) && !self.page.nodes[n].no_pointer;
        let found = self.doc.scene.iter().rev().filter_map(|item| {
            // (Whether it is one to find is asked first: where it is drawn is dear.)
            let n = self.doc.node_of(item.id).filter(|&n| wanted(n))?;
            let there = match self.planes.around(n) {
                Some(plane) if Some(plane) == context => false,
                Some(_) => self.drawn_in_plane(n).is_some_and(|[left, top, width, height]| {
                    let (dx, dy) = (x - left, y - top);
                    dx >= 0.0 && dy >= 0.0 && dx < width && dy < height
                }),
                None => self.stands_at(n, item, self.laid_in(n, item, (x, y), moved, &asked), moved, &asked),
            };
            (there && !self.hidden_side(n)).then_some(n)
        });
        let found = nearest.into_iter().filter(|&n| wanted(n)).chain(found);
        // (What clips in a plane clips there: the core's.)
        self.topmost(found, |n| Some(n) == nearest || !self.clipped_at(self.planes.around(n).unwrap_or(n), x, y, moved))
    }

    /// Whether `n` is in a box seen from behind that shows nothing so (`backface-visibility: hidden`), as last drawn.
    fn hidden_side(&self, n: usize) -> bool {
        std::iter::successors(Some(n), |&p| self.page.nodes[p].parent).any(|p| {
            let node = &self.page.nodes[p];
            node.depth.as_deref().is_some_and(|d| d.hides_back)
                && (node.leaves_plane() || self.page.is_own_side(p))
                && !self.planes.is_plane(p)
        })
    }

    /// The page's boxes scrolled away from their origin: each one's node, the last node of its subtree (the page's nodes
    /// are in pre-order) and its offset. Empty when none is.
    fn scrolled_boxes(&self) -> Vec<Scrolled> {
        let mut out = Vec::new();
        for (n, x, y) in self.doc.scroll_offsets() {
            if n < self.page.nodes.len() {
                out.push(Scrolled { node: n, end: self.page.subtree_end(n), x, y });
            }
        }
        out
    }

    fn places_key(&self) -> PlacesKey {
        (self.doc.revision(), self.doc.scroll_serial(), self.doc.scene_serial(), self.page.nodes.len(), self.doc.paint_scale().to_bits())
    }

    /// The bounds a box in a plane is drawn in (`read_box`'s): the core goes up all it is in to tell them, and each move of the
    /// pointer asks them of every such box several times (animejs.com: 18 ms a move).
    fn drawn_in_plane(&self, n: usize) -> Option<[f64; 4]> {
        let key = self.places_key();
        let mut kept = self.plane_places.borrow_mut();
        if kept.0 != key {
            *kept = (key, HashMap::new());
        }
        *kept.1.entry(n).or_insert_with(|| self.doc.read_box(n).map(|(b, _)| [b.drawn_x, b.drawn_y, b.drawn_width, b.drawn_height]))
    }

    /// The topmost node at a point: of the window among the boxes fixed in it (`fixed`), of the page among the others
    /// (`hit_test_page`). A move of the pointer asks it for its hover, its cursor and the page's scripts: looked for once.
    fn found_at(&self, x: f32, y: f32, fixed: bool) -> Option<usize> {
        const KEPT: usize = 8;
        let key = (self.places_key(), self.subtrees_version, self.page_serial, self.frames);
        let at = (x.to_bits(), y.to_bits(), fixed);
        {
            let mut kept = self.lately_found.borrow_mut();
            if kept.0 != key {
                *kept = (key, Vec::new());
            }
            if let Some((_, found)) = kept.1.iter().find(|(asked, _)| *asked == at) {
                return *found;
            }
        }
        let nodes = self.fixed_nodes();
        let found = self.hit_test_page(x, y, &|n| nodes.contains(&n) == fixed);
        let mut kept = self.lately_found.borrow_mut();
        if kept.1.len() >= KEPT {
            kept.1.remove(0);
        }
        kept.1.push((at, found));
        found
    }

    /// What draws the page's boxes elsewhere than where they are laid out, now.
    pub(crate) fn moved_boxes(&self) -> Moved {
        let scrolled = self.scrolled_boxes();
        let key = self.places_key();
        let mut kept = self.turned.borrow_mut();
        if kept.0 != key {
            *kept = (key, std::rc::Rc::new(self.turned_boxes(&scrolled)));
        }
        Moved { scrolled, turned: kept.1.clone(), asked: Default::default() }
    }

    fn turned_boxes(&self, scrolled: &[Scrolled]) -> TurnedBoxes {
        let mut out = TurnedBoxes::default();
        for (n, node) in self.page.nodes.iter().enumerate() {
            if node.multicol.as_deref().is_some_and(core::Multicol::is_container) && !out.in_columns(n) {
                out.columns.push((n, self.page.subtree_end(n)));
            }
        }
        // (The scene is in tree order, as the page's nodes are.)
        let run = |n: usize, end: usize| {
            let start = self.doc.scene_position(n)?;
            let inside = |item: &core::SceneItem| self.doc.node_of(item.id).is_some_and(|m| n <= m && m <= end);
            Some(start..start + self.doc.scene[start..].iter().take_while(|item| inside(item)).count())
        };
        // The last node of the outermost box a run was made for.
        let mut covered = None;
        for (n, node) in self.page.nodes.iter().enumerate() {
            if node.style.settles() {
                let (end, by) = (self.page.subtree_end(n), self.settled(n));
                let mut around = out.settled.len().checked_sub(1);
                while let Some(i) = around.filter(|&i| out.settled[i].end < n) {
                    around = out.settled[i].around;
                }
                out.settled.push(Settled { node: n, end, around, by });
                if by != (0.0, 0.0) && covered.is_none_or(|c| c < n) {
                    out.runs.extend(run(n, end));
                    covered = Some(end);
                }
            }
            // (An inline box is not: CSS Transforms 1 §2.)
            if !node.style.transformed() || node.style.display() == crate::style::DISPLAY_INLINE {
                continue;
            }
            let Some(b) = self.doc.box_of(n) else { continue };
            let mut around = out.boxes.len().checked_sub(1);
            while let Some(i) = around.filter(|&i| out.boxes[i].end < n) {
                around = out.boxes[i].around;
            }
            let outer = around.map(|i| out.boxes[i]);
            // (Its transformation drawn about each of its fragments.)
            let parts = if out.in_columns(n) { self.doc.parts(n) } else { Vec::new() };
            let apart = !parts.is_empty() || outer.is_some_and(|outer| outer.apart);
            // Back through what it is in, down and right by what scrolls it there, then back through its own map (the
            // core's `Transform`, from its corner).
            let back = |b: Rect64| {
                let [bx, by, width, height] = b;
                let [ua, ub, uc, ud, ue, uf] = outer.filter(|_| !apart).map_or(Some([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]), |o| o.back)?;
                let (dx, dy) = self.scrolled_by(n, outer.map(|o| o.node), scrolled);
                // (What settles it is around its own map, but for what settles the box it is in.)
                let (own, within) = (self.settled(n), outer.map_or((0.0, 0.0), |o| self.settled(o.node)));
                let (dx, dy) = (dx - (own.0 - within.0), dy - (own.1 - within.1));
                let [a, b2, c, d, e, f, ew, fw, eh, fh] = node.style.transform();
                let area = a * d - b2 * c;
                if area == 0.0 || !area.is_finite() {
                    return None;
                }
                let [a, b2, c, d] = [d / area, -b2 / area, -c / area, a / area];
                let (x, y) = (ue + dx - bx - e - ew * width - eh * height, uf + dy - by - f - fw * width - fh * height);
                Some([a * ua + c * ub, b2 * ua + d * ub, a * uc + c * ud, b2 * uc + d * ud, bx + a * x + c * y, by + b2 * x + d * y])
            };
            let from = out.parts.len();
            out.parts.extend(parts.iter().map(|&fragment| TurnedPart { fragment, back: back(fragment) }));
            let (back, end) = (back([b.x, b.y, b.width, b.height]), self.page.subtree_end(n));
            out.boxes.push(Turned { node: n, end, around, back, parts: (from, out.parts.len()), apart });
            if covered.is_none_or(|c| c < n) {
                out.runs.extend(run(n, end));
                covered = Some(end);
            }
        }
        out
    }

    /// How much further than where it is laid out a node's box is painted, for those on a whole device pixel that it is or
    /// is in (`Style::settles`): the core's `UiDocument::settled`, from the outermost one in.
    fn settled(&self, n: usize) -> (f64, f64) {
        let nodes = &self.page.nodes;
        let Some(at) = std::iter::successors(Some(n), |&p| nodes[p].parent).find(|&p| nodes[p].style.settles()) else {
            return (0.0, 0.0);
        };
        let by = nodes[at].parent.map_or((0.0, 0.0), |p| self.settled(p));
        let Some(b) = self.doc.box_of(at) else { return by };
        let scale = self.doc.paint_scale();
        let whole = |v: f64| f64::from(((v as f32) * scale as f32 + 0.5).floor()) / scale;
        (whole(b.x + by.0) - b.x, whole(b.y + by.1) - b.y)
    }

    /// A node's box as `Document::box_of` gives it, but where it is painted when it is in one on a whole device pixel.
    pub(crate) fn settled_box(&self, n: usize) -> Option<core::SceneItem> {
        let b = self.doc.box_of(n)?;
        let (x, y) = self.settled(n);
        Some(core::SceneItem { x: b.x + x, y: b.y + y, ..b })
    }

    /// Where a point of the page (of the window, for what is fixed in it) is among the boxes as they are laid out, for
    /// `n`: back through its transformation and its ancestors', and where what scrolls it has it. The pointer's own hit
    /// tests went by the scene's boxes alone, which have no transformation: in a dialog centred by `translate(-50%, -50%)`,
    /// the hover, `:active`, the focus and the caret of a field were for what is laid out at the point, not for what is
    /// drawn there (a click, which the page's scripts get from the core, went to the right one).
    pub(crate) fn laid_at(&self, n: usize, at: (f64, f64), moved: &Moved) -> (f64, f64) {
        if !moved.turned.parts.is_empty() && moved.apart(n) && let Some(item) = self.doc.box_of(n) {
            return self.laid_in(n, &item, at, moved, &std::cell::Cell::new(0));
        }
        self.laid_as(n, at, moved, |_| true)
    }

    /// `laid_at` for `n`, `item` in the scene (`asked`: as `stands_at` has it): in a box drawn in parts, where `n` is at the point,
    /// in the last of them it is in there; when it is in none, in the last part drawn there.
    fn laid_in(&self, n: usize, item: &core::SceneItem, at: (f64, f64), moved: &Moved, asked: &std::cell::Cell<u32>) -> (f64, f64) {
        self.laid_as(n, at, moved, |at| self.stands_at(n, item, at, moved, asked))
    }

    fn laid_as(&self, n: usize, at: (f64, f64), moved: &Moved, there: impl Fn((f64, f64)) -> bool) -> (f64, f64) {
        let turned = moved.around(n);
        let laid = |(x, y): (f64, f64)| {
            let (dx, dy) = self.scrolled_by(n, turned.map(|t| t.node), &moved.scrolled);
            let (x, y) = (x + dx, y + dy);
            if moved.turned.settled.is_empty() {
                return (x, y);
            }
            let (own, within) = (moved.settled(n), turned.map_or((0.0, 0.0), |t| moved.settled(t.node)));
            (x - (own.0 - within.0), y - (own.1 - within.1))
        };
        let nowhere = (f64::INFINITY, f64::INFINITY);
        match turned {
            None => laid(at),
            Some(turned) if !turned.apart => turned.back.map_or(nowhere, |back| laid(through(back, at))),
            Some(turned) => {
                let places = moved.back(turned, at);
                let found = if places.len() > 1 { places.iter().map(|&at| laid(at)).find(|&at| there(at)) } else { None };
                found.or_else(|| places.first().map(|&at| laid(at))).unwrap_or(nowhere)
            }
        }
    }

    /// How far up and left of where it is laid out a node is drawn: the offsets of the boxes that scroll it, up to
    /// `within`, the transformed box it is in (that one's too), or the nearest box fixed in the window it is or is in,
    /// which none moves. The core draws and hit-tests a box's content so
    /// (`UiDocument::scrolled_by`, document ABI 18); the scene, read from it, keeps every box where it is laid out. The
    /// pointer's own hit tests (the hover, `:active`, the cursor, the focus, the wheel's box) went by the scene's boxes
    /// alone: in a box scrolled down, the pointer found the node laid out under it, drawn higher by the box's offset
    /// (scalpel v3's list of running trees, its pane scrolled: the hover lit another row than the one under the
    /// pointer, a click, which the page's scripts get from the core, went to the right one).
    fn scrolled_by(&self, n: usize, within: Option<usize>, scrolled: &[Scrolled]) -> (f64, f64) {
        if !scrolled.iter().any(|s| s.node < n && n <= s.end) {
            return (0.0, 0.0);
        }
        let (mut x, mut y) = (0.0, 0.0);
        let mut at = n;
        let mut out = self.is_absolute(n);
        while Some(at) != within {
            // (A box fixed in a transformed one is placed by that one.)
            let Some(p) = (if self.page.nodes[at].fixed { within } else { self.page.nodes[at].parent }) else { break };
            if out && !self.contains_absolute(p) {
                at = p;
                continue;
            }
            out = self.is_absolute(p);
            if let Some(s) = scrolled.iter().find(|s| s.node == p) {
                x += s.x;
                y += s.y;
            }
            at = p;
        }
        (x, y)
    }

    /// Whether a node is placed by its containing block (`position: absolute`), not by its parent.
    fn is_absolute(&self, n: usize) -> bool {
        self.page.nodes[n].style.position() == crate::style::POSITION_ABSOLUTE
    }

    /// Whether a node is the containing block of the absolute boxes in it, as the core has it (`contains_absolute` in
    /// lilyframe-ui): the boxes between such a box and its containing block neither clip nor scroll it (CSS 2 §11.1.1).
    pub(crate) fn contains_absolute(&self, n: usize) -> bool {
        n == self.page.root() || self.page.nodes[n].style.contains_absolute()
    }

    /// Of the nodes found at a point, the one painted over the others, in the order `paint_order` paints (CSS 2 Appendix
    /// E); of two it cannot tell apart, the first found.
    ///
    /// The scene is in tree order, which is not the paint order: walked from its last item, a box fixed in the window
    /// with a lower z-index but later in the tree took the pointer from the one painted over it (VS Code's README
    /// webview, placed again after the dialog asking to trust its publisher: the dialog's buttons clicked the README).
    /// Each node found is compared with the topmost so far from where their ancestries meet (`paints_over`), and only one
    /// painted over it is asked whether the point is open to it (`open`: no ancestor clips it out, a walk up the tree):
    /// siblings cost a look each, the 10,000 leaves of `many_nodes_in_the_box_cost_one_look_each` too.
    pub(crate) fn topmost(&self, found: impl Iterator<Item = usize>, open: impl Fn(usize) -> bool) -> Option<usize> {
        let mut top = Topmost::default();
        let mut below = Vec::new();
        for n in found {
            if (top.path.is_empty() || self.paints_over(n, &top, &mut below)) && open(n) {
                self.make_top(n, &mut top);
            }
        }
        top.path.last().copied()
    }

    fn make_top(&self, n: usize, top: &mut Topmost) {
        top.path.clear();
        top.index.clear();
        top.context.clear();
        top.positioned.clear();
        let mut at = Some(n);
        while let Some(p) = at {
            top.path.push(p);
            at = self.page.nodes[p].parent;
        }
        top.path.reverse();
        for (i, &p) in top.path.iter().enumerate() {
            top.index.insert(p, i);
            // (The tree's root is the page's stacking context.)
            let (real, positioned) = if i == 0 { (true, false) } else { self.stacking(p) };
            if real {
                top.context.push(i);
                top.positioned.push(None);
            } else {
                top.context.push(top.context[i - 1]);
                top.positioned.push(if positioned { Some(p) } else { top.positioned[i - 1] });
            }
        }
    }

    /// Whether `a` is painted over the topmost node so far. Where their ancestries meet (`c`), in the stacking context
    /// at or above it, each is painted as the deepest positioned box below `c` whose context that is (its phase, its
    /// z-index, its place in tree order), else as the positioned box of z-index auto it shares with the other above `c`,
    /// else as in-flow content in tree order; the context itself (its background) is under all it holds.
    fn paints_over(&self, a: usize, top: &Topmost, below: &mut Vec<usize>) -> bool {
        self.paint_levels(a, top, below).is_some_and(|(mine, theirs)| mine > theirs)
    }

    /// How `a` and the topmost node so far are painted where their ancestries meet (`paints_over`); None for nodes of
    /// two trees.
    fn paint_levels(&self, a: usize, top: &Topmost, below: &mut Vec<usize>) -> Option<(PaintLevel, PaintLevel)> {
        below.clear();
        let mut at = a;
        let met = loop {
            if let Some(&i) = top.index.get(&at) {
                break i;
            }
            below.push(at);
            at = self.page.nodes[at].parent?;
        };
        below.reverse();
        let context = top.context[met] == met;
        let shared = top.positioned[met];
        let theirs = &top.path[met + 1..];
        Some((self.paint_level(a, below, context, shared), self.paint_level(top.path[top.path.len() - 1], theirs, context, shared)))
    }

    /// How `x` is painted in the context where its ancestry meets another's (`paints_over`), from its ancestors below the
    /// meeting point (`below`, the outermost first): the entry deciding there and, when the shared positioned box stands
    /// for both, the one after it; None where its key ends (the context's own background, a box itself).
    fn paint_level(&self, x: usize, below: &[usize], context: bool, shared: Option<usize>) -> PaintLevel {
        let order = |m: usize| self.doc.scene_position(m).unwrap_or(0);
        let mut entry = None;
        for &p in below {
            let (real, positioned) = self.stacking(p);
            if positioned {
                entry = Some(p);
                // (The boxes inside a stacking context are in its own.)
                if real {
                    break;
                }
            }
        }
        if let Some(p) = entry {
            let z = self.page.nodes[p].z_index.unwrap_or(0);
            return (Some((if z < 0 { 0 } else if z == 0 { 2 } else { 3 }, z, order(p))), None);
        }
        match shared {
            Some(s) => (Some((2, 0, order(s))), (x != s).then(|| (1, 0, order(x)))),
            None if context && below.is_empty() => (None, None),
            None => (Some((1, 0, order(x))), None),
        }
    }

    /// Whether an ancestor of `n` that clips leaves the point out: those around a box fixed in the window do not hold it.
    pub(crate) fn clipped_at(&self, n: usize, x: f64, y: f64, moved: &Moved) -> bool {
        self.clipped_below(n, self.window_box(n), x, y, moved)
    }

    /// The nearest box fixed in the window that `n` is or is in, drawn from the root.
    fn window_box(&self, n: usize) -> Option<usize> {
        if !self.is_fixed(n) {
            return None;
        }
        let mut at = Some(n);
        while let Some(p) = at {
            if self.page.nodes[p].fixed && !self.fixed_suppressed(p) {
                return Some(p);
            }
            at = self.page.nodes[p].parent;
        }
        None
    }

    /// Whether an ancestor of `n` that clips leaves the point out, up to `stop` (that one included) when given; each
    /// where it is drawn (`laid_at`).
    fn clipped_below(&self, n: usize, stop: Option<usize>, x: f64, y: f64, moved: &Moved) -> bool {
        // (Outside the clip-path of a box, its own or one it is in: nothing of it is there.)
        let cut = |n: usize| {
            self.page.nodes[n].clip_path.as_deref().is_some_and(|shape| {
                self.doc.box_of(n).is_some_and(|b| {
                    let (x, y) = self.laid_at(n, (x, y), moved);
                    !shape.holds(b.width, b.height, x - b.x, y - b.y)
                })
            })
        };
        if cut(n) {
            return true;
        }
        let mut at = self.page.nodes[n].parent.filter(|_| Some(n) != stop);
        let mut out = self.is_absolute(n);
        while let Some(p) = at {
            if p == self.page.root() {
                break;
            }
            let node = &self.page.nodes[p];
            if cut(p) {
                return true;
            }
            if out && !self.contains_absolute(p) {
                if Some(p) == stop {
                    break;
                }
                at = node.parent;
                continue;
            }
            out = self.is_absolute(p);
            if (node.style.clips() || node.field.is_some())
                && let Some(b) = self.doc.box_of(p)
            {
                let at = self.laid_at(p, (x, y), moved);
                // (Each part of one drawn in parts clips to its own fragment.)
                if !holds(&b, at) || moved.apart(p) && !self.doc.is_at(b.id, at.0, at.1) {
                    return true;
                }
            }
            if Some(p) == stop {
                break;
            }
            at = node.parent;
        }
        false
    }

    /// The topmost node at a point of the window inside a fixed box drawn from the root (no transformed ancestor: none
    /// of its ancestors' clips holds it, `paint_order`), as the core's hit test, which keeps those clips, does not see
    /// it (VS Code's menus at the window's edge).
    fn fixed_at(&self, x: f32, y: f32) -> Option<usize> {
        let fixed = Some(self.fixed_nodes()).filter(|f| !f.is_empty())?;
        let (x, y) = (x as f64, y as f64);
        let moved = self.moved_boxes();
        let found = self.boxes_at(x, y, &moved).filter(|n| fixed.contains(n) && !self.page.nodes[*n].no_pointer);
        // The topmost of them as painted (`topmost`), the scene being in tree order.
        self.topmost(found, |n| self.window_box(n).is_some() && !self.clipped_at(n, x, y, &moved))
    }

    /// Whether a transformed box holds the fixed box `n` (its containing block then: not drawn from the root). No clip
    /// does, not even one with no room.
    fn fixed_suppressed(&self, n: usize) -> bool {
        let mut at = self.page.nodes[n].parent;
        while let Some(p) = at {
            if self.page.nodes[p].style.transformed() {
                return true;
            }
            at = self.page.nodes[p].parent;
        }
        false
    }

    /// The deepest node at a point of the view: a box fixed in the window where it is drawn, the rest scrolled.
    pub(crate) fn deepest_at(&self, x: f32, y: f32) -> Option<usize> {
        self.over_drawings(self.deepest_box_at(x, y), x, y)
    }

    fn deepest_box_at(&self, x: f32, y: f32) -> Option<usize> {
        if !self.fixed_nodes().is_empty()
            && let Some(still) = self.found_at(x, y, true)
        {
            return self.over_fixed_behind(Some(still), x, y);
        }
        if !self.sticky_boxes.is_empty()
            && let Some(held) = self.sticky_at(x, y, false)
        {
            return Some(held);
        }
        self.found_at(x + self.scroll_x, y + self.scroll_y, false)
    }

    /// The nearest node at a point that reacts to the pointer.
    pub(crate) fn hit_at(&self, x: f32, y: f32) -> Option<usize> {
        let interactive = |start: Option<usize>| {
            let mut at = start;
            while let Some(n) = at {
                if self.page.nodes[n].is_interactive() {
                    return Some(n);
                }
                at = self.page.nodes[n].parent;
            }
            None
        };
        // (A fixed box that does not react still covers what is under it: a dialog's backdrop, a site's own scrim.)
        if !self.fixed_nodes().is_empty()
            && let Some(still) = self.over_fixed_behind(self.found_at(x, y, true), x, y)
        {
            return interactive(Some(still));
        }
        if !self.sticky_boxes.is_empty()
            && let Some(held) = self.sticky_at(x, y, true)
        {
            return Some(held);
        }
        interactive(self.found_at(x + self.scroll_x, y + self.scroll_y, false))
    }

    pub(crate) fn focusable_at(&self, x: f32, y: f32) -> Option<usize> {
        let mut at = self.deepest_at(x, y);
        while let Some(n) = at {
            if self.page.nodes[n].is_focusable() {
                return Some(n);
            }
            at = self.page.nodes[n].parent;
        }
        None
    }

    /// Scrolls the page to the node named `id`, or to the top for `#` or `#top`.
    pub fn scroll_to_id(&mut self, id: &str) {
        self.snapping.at_once = true;
        if id.is_empty() || id.eq_ignore_ascii_case("top") {
            self.set_scroll_y(0.0);
            return;
        }
        let target = (0..self.page.nodes.len())
            .find(|&n| self.page.nodes[n].text.is_none() && self.page.nodes[n].name.as_deref() == Some(id));
        if let Some(b) = target.and_then(|n| self.doc.box_of(n)) {
            let y = (b.y as f32).clamp(self.min_scroll_y(), self.max_scroll_y());
            self.set_scroll_y(y);
        }
    }

    /// The page's states now: the node under the pointer, the pressed one, the focused one; true when they restyled.
    fn apply_states(&mut self) -> bool {
        // While the page scrolls, what is under the pointer keeps its hover until the scroll has rested 100 ms, as
        // Chromium waits (a hover would restyle and lay out the page at every scrolled frame); a pointer move updates it.
        let now = Instant::now();
        if self.scroll_y != self.scrolled_y {
            (self.scrolled_y, self.scrolled_at) = (self.scroll_y, Some(now));
        }
        // A box scrolled under the pointer (the wheel, its bar, the keys, a script): the same, from when it scrolled; then
        // the hover is found again where the pointer rests (it was kept on the node scrolled away from under it).
        let boxes = self.doc.scroll_serial();
        if boxes != self.scrolled_boxes {
            self.scrolled_boxes = boxes;
            if let Some(when) = self.doc.scrolled_when() {
                self.scrolled_at = Some(self.scrolled_at.map_or(when, |t| t.max(when)));
            }
        }
        let resting = self.scrolled_at.is_none_or(|t| now.duration_since(t) >= HOVER_AFTER_SCROLL);
        let key = (self.states_at, self.scroll_y, self.doc.revision(), boxes);
        // The page alone changed, twice in a moment: looked for again once it is over.
        let changes = (key.0, key.1, key.3) == (self.states_key.0, self.states_key.1, self.states_key.3) && key.2 != self.states_key.2;
        let soon = self.states_looked.map(|at| at + HOVER_AS_IT_CHANGES).filter(|&at| changes && key.0.is_some() && now < at);
        if let Some(at) = soon {
            self.wake = Some(self.wake.map_or(at, |w| w.min(at)));
        } else if key != self.states_key && (resting || key.0 != self.states_key.0) {
            self.states_key = key;
            self.states_looked = Some(now);
            self.states_hover = self.states_at.and_then(|(x, y)| self.deepest_at(x, y));
            self.states_drawn[0] = self.states_at.and_then(|(x, y)| self.drawn_element_at(self.states_hover, x, y));
        } else if !resting && key != self.states_key {
            let at = self.scrolled_at.unwrap() + HOVER_AFTER_SCROLL;
            self.wake = Some(self.wake.map_or(at, |w| w.min(at)));
        }
        let (focused, visible) = self.doc.focused();
        let media = self.page.state().media;
        let state =
            StateKey { hover: self.states_hover, active: self.states_active, focus: focused.map(|f| (f, visible)), media, drawn: self.states_drawn };
        self.restyle(state)
    }

    /// The focus a script just gave or took, in the page's styles before it asks what one of them is (its other states follow
    /// at the next frame).
    pub(crate) fn follow_focus(&mut self) -> bool {
        let (focused, visible) = self.doc.focused();
        let (focus, was) = (self.refocus.or(focused.map(|f| (f, visible))), self.page.state());
        focus != was.focus && self.page.is_live() && self.restyle(StateKey { focus, ..was })
    }

    fn restyle(&mut self, state: StateKey) -> bool {
        let _stage = crate::failed::stage("restyle");
        let started = Instant::now();
        let changes = self.page.set_state(state);
        let count = changes.len();
        let restyled = self.restyled(changes) | self.restructured();
        // FROG_TRACE_COMPILES=1: a change of state (the pointer's, the focus's, the viewport's) that took a while.
        if crate::trace::enabled() && started.elapsed().as_secs_f64() > 0.004 {
            eprintln!("trace: states restyled in {:.1} ms ({count} nodes changed)", started.elapsed().as_secs_f64() * 1000.0);
        }
        restyled
    }

    /// A live page whose last restyle added or took out boxes (a state or a width giving an element other boxes, the C#
    /// host's restyle exact): its new tree shown (`rebase`); if that cannot be done, the page compiled again. Whether it
    /// was.
    /// The system's theme changed (`site::platform_dark_now`): a page compiled in the process restyled for its
    /// `prefers-color-scheme` queries, as Edge restyles a page then.
    pub fn set_color_scheme(&mut self, dark: bool) {
        // An app's window frame without a theme colour follows it too (`AppWindow::frame_rgba`).
        if let Some(app) = self.app_window.as_mut() {
            app.dark = dark;
        }
        if self.page.is_live() {
            let _stage = crate::failed::stage("restyle");
            let changes = self.page.set_dark(dark);
            self.restyled(changes);
            self.restructured();
            if let Some(wb) = self.page.window_border() {
                self.window_border = wb;
            }
        }
    }

    fn restructured(&mut self) -> bool {
        let Some(change) = self.page.take_tree_change() else { return false };
        if change.count == 0 {
            self.recompile_wanted = true;
            return true;
        }
        if let Err(e) = self.rebase(&change) {
            eprintln!("froglight: a restyle's new tree cannot be shown ({e}); the page is compiled again");
            self.recompile_wanted = true;
        } else {
            self.start_declared();
        }
        true
    }

    /// The page's tree changed (its scripts' changes compiled into it, `LiveStates::restructure`): the page's nodes in
    /// their new places, the core's document told (subtrees removed, new nodes inserted, changed ones sent again: laid
    /// out again only there), and what the view keeps by node following its node (a field's text and scroll, an
    /// iframe's page, the hovered and pressed nodes, transitions and animations; the selection goes). Err: the view is
    /// then left half changed and the page must be compiled again.
    pub fn rebase(&mut self, change: &crate::live::TreeChange) -> Result<(), String> {
        let started = std::time::Instant::now();
        // Its videos by their new places (one whose node went is let go).
        if !self.videos.is_empty() {
            let (kept, gone) = crate::video::rebase_videos(std::mem::take(&mut self.videos), &|o| change.place(o));
            self.videos = kept;
            self.retired_videos.extend(gone);
        }
        // How the kept nodes sent again were drawn (their colours, transformation, lengths, font, group opacity): what
        // they move from over their transitions once restyled (as `adopted` does for a page compiled again).
        let drawn: HashMap<usize, Drawn> = change
            .records
            .iter()
            .filter_map(|&(n, _)| change.was(n).map(|o| (n, o)))
            .filter(|&(_, o)| !self.adopts(o))
            .filter_map(|(n, o)| {
                let node = self.page.nodes.get(o)?;
                let mut values = crate::motion::Values::of(&node.style, node.text_style.rgba);
                values.font = crate::motion::font_of(&node.text_style);
                Some((n, (values, node.group_opacity, node.transform_source.clone(), node.visibility)))
            })
            .collect();
        let paged = std::time::Instant::now();
        self.page.rebase(change)?;
        let paged = paged.elapsed();
        // The media nodes where they went, those made from records as they are now (no other node's content changed).
        self.media_nodes.retain_mut(|n| change.place(*n).map(|m| *n = m).is_some());
        for &(p, _) in &change.records {
            let at = self.media_nodes.binary_search(&p);
            match (self.page.nodes[p].media.is_some(), at) {
                (true, Err(i)) => self.media_nodes.insert(i, p),
                (false, Ok(i)) => {
                    self.media_nodes.remove(i);
                }
                _ => {}
            }
        }
        let recorded: HashSet<usize> = change.records.iter().map(|r| r.0).collect();
        let documented = std::time::Instant::now();
        self.doc.rebase(&self.page, change).map_err(|e| e.0)?;
        let documented = documented.elapsed();
        let place = |o: usize| change.place(o);
        // What the user is in the middle of, on its nodes' new places (a field keeps what was typed; a new one starts as its
        // page says). The boxes' scrolls stay with the document's nodes, but those still to be put back.
        let mut hands = self.let_go();
        hands.scrolls.clear();
        self.take_hands(hands, &place);
        // (A field's node names its text leaf by its place: every one is recorded at each change, `LiveStates::retree`.)
        for &(n, _) in &change.records {
            if let Some(spec) = &self.page.nodes[n].field {
                self.fields.entry(n).or_insert_with(|| Field::new((**spec).clone()));
            }
        }
        remap_in_place(&mut self.sticky_offsets, &place);
        remap_in_place(&mut self.rest_look, &place);
        remap_in_place(&mut self.motion_stale, &place);
        remap_in_place(&mut self.motion_core_transformed, &place);
        remap_in_place(&mut self.canvas_at, &place);
        remap_in_place(&mut self.media.at, &place);
        // The scripts' elements follow their nodes at their next call (`Scripts::sync_view_rebase`); several changes by
        // then, and they are found again whole.
        self.pending_element_places = Some(match self.pending_element_places.take() {
            None => ElementPlaces::Spliced { splices: change.splices.clone(), added: change.elements_added.clone() },
            Some(_) => ElementPlaces::Whole,
        });
        // (What those that went showed is given back: no node is left to do it.)
        let went = (self.shown_rasters.take_gone(&place), self.twin_rasters.take_gone(&place), take_bands(&mut self.gradient_bands, &place));
        self.rasters_went(went.0.into_iter().chain(went.1).chain(went.2), self.frames);
        self.gradients_waited.remap(&place);
        self.gradients_moving.remap(&place);
        self.changing.remap(&place);
        remap_in_place(&mut self.new_rasters, &place);
        self.bands_drawn.clear();
        remap_in_place(&mut self.late_svgs, &place);
        remap_in_place(self.svg_reaches.get_mut(), &place);
        remap_in_place(&mut self.svg_drawn, &place);
        self.painted.remap(&place);
        self.sticky_of.clear();
        self.sticky_boxes.clear();
        self.sticky_for = (u64::MAX, u64::MAX);
        self.sticky_at = (0, 0, u64::MAX, u64::MAX);
        self.hovered = self.hovered.and_then(place);
        remap_in_place(&mut self.scrollports, &place);
        self.box_geometry.clear();
        self.states_hover = self.states_hover.and_then(place);
        self.states_drawn[0] = self.states_drawn[0].filter(|_| self.states_hover.is_some());
        self.refocus = self.refocus.and_then(|(n, v)| place(n).map(|p| (p, v)));
        // A page compiled again that has not drawn a frame yet (`adopt`): what it still has to carry on from the page it
        // replaced (`adopted`, with its next frame) is by its nodes, which move here too. A node taken out carries
        // nothing on. (Left by its old places, it was read past the end of the new nodes: a page compiled again, then
        // changed in place by its scripts before its first frame, VS Code opening an extension's page.)
        if let Some(adoption) = self.adoption.as_mut() {
            remap_in_place(&mut adoption.before, &place);
            remap_in_place(&mut adoption.was, &place);
        }
        // The page's iframes still showing the same page go on in their new places.
        let frames = self.take_frames();
        if !frames.is_empty() {
            self.give_frames(frames, &place);
        }
        // (And the messages waiting for them or from them, with them.)
        self.renumber_frame_messages(&place);
        self.iframe_nodes = None;
        self.invalidate_plan();
        (self.clipped, self.outlined, self.height_for) = (None, None, None);
        self.fixed.take();
        self.subtrees_version += 1;
        // What a host keeps by node (the web view's iframes) is read again: nodes moved, and an iframe's record may
        // have changed in place (a srcdoc or src set by a script).
        self.page_serial += 1;
        // The hover found again where the pointer is (once any scroll settles).
        self.states_key = (self.states_at, -1.0, u64::MAX, u64::MAX);
        let now = self.motion_now();
        self.transitions.renumber(&place);
        self.animations.renumber(&place, now, &self.page, &recorded);
        if self.animations_started && !drawn.is_empty() {
            self.restyled_over_transitions(now, drawn);
        }
        self.fonts_changed = true;
        if crate::trace::live() {
            let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
            eprintln!(
                "trace: live: rebased in {:.2} ms (page {:.2}, document {:.2} of which the core's inserts {:.2}): {} nodes, {} records",
                ms(started.elapsed()),
                ms(paged),
                ms(documented),
                self.doc.inserts_ms,
                self.page.nodes.len(),
                change.records.len()
            );
        }
        Ok(())
    }

    // Nodes a change restyled (`drawn`: how each was drawn before): each one's colours, transformation, lengths, font and
    // group opacity moved over its transitions from there, the document told.
    fn restyled_over_transitions(&mut self, now: f64, drawn: HashMap<usize, Drawn>) {
        let freed = self.freed_by_animations();
        let mut nodes: Vec<usize> = drawn.keys().copied().collect();
        nodes.sort_unstable();
        for n in nodes {
            let Some((values, opacity, source, visibility)) = drawn.get(&n) else { continue };
            // (A node the page no longer has moves over nothing.)
            if n >= self.page.nodes.len() || self.restyled_at_rest && !self.transitions.moves(n) {
                continue;
            }
            let mut values = *values;
            self.without_ended_animation(&freed, n, &mut values, source.as_deref());
            self.intercept_visibility(now, n, &mut values, *visibility);
            let values = &values;
            if self.page.nodes[n].text.is_some() {
                self.intercept_text(now, n, values);
                continue;
            }
            if *opacity != self.page.nodes[n].group_opacity {
                self.intercept_opacity(now, n, *opacity);
            }
            let specs = self.page.nodes[n].motion.as_ref().and_then(|m| m.transitions.clone());
            if specs.is_none() && !self.transitions.moves(n) {
                continue;
            }
            let target = crate::motion::Values::of(&self.page.nodes[n].style, 0);
            let sources = (source.as_deref(), self.page.nodes[n].transform_source.as_deref());
            let shown = self.transitions.intercept(now, n, specs.as_deref(), values, &target, sources);
            let mut fields = crate::motion::changed_fields(&target, &shown) & !crate::style::field::TEXT_RGBA;
            if self.transitions.draw_depth(now, n, &mut self.page) {
                fields |= crate::style::field::POSITION;
            }
            if fields == 0 {
                continue;
            }
            crate::motion::write(&mut self.page.nodes[n].style, &shown);
            self.send_motion(n, fields);
        }
    }

    /// Tells the document what a change of states changed; whether something did.
    pub(crate) fn restyled(&mut self, changes: Vec<crate::page::Changed>) -> bool {
        if changes.is_empty() {
            return false;
        }
        let declared = self.intercept_declared() && !self.transitions.still;
        self.cursor_generation = self.cursor_generation.wrapping_add(1);
        // A state giving an element animations or taking them away (CSS Animations 1 §3): the new ones started, those
        // still listed carried on, the others cancelled (before the first frame, the page's are all started then, or carried on).
        if self.animations_started && self.adoption.is_none() {
            let now = self.motion_now();
            for c in changes.iter().filter(|c| c.animations) {
                let list = self.page.nodes[c.node].motion.as_ref().and_then(|m| m.animations.clone());
                self.animations.restyle(now, c.node, list.as_deref());
                self.animations.free(c.node, &self.page);
            }
        }
        // A script animation's neutral keyframes are its element's own values: compiled again over the restyle.
        for c in changes.iter().filter(|c| c.fields != 0 || c.animations) {
            self.animations.restyled_script_node(c.node);
        }
        self.intercept_transitions(&changes);
        const COLOURS: u32 = crate::style::field::RGBA | crate::style::field::TEXT_RGBA | crate::style::field::BORDER_RGBA;
        let mut colours_only = true;
        let mut outlines = false;
        for c in &changes {
            outlines |= c.outline;
            if c.fields != 0 || c.semantics != 0 {
                self.doc.restyle(&self.page, c.node, c.fields, c.semantics);
                if c.paint_flags {
                    self.doc.commands_changed(c.node);
                }
                if c.fields & crate::style::field::POSITION != 0 {
                    self.motion_core_transformed.remove(&c.node);
                }
            }
            if c.text && self.page.nodes[c.node].text.is_some() {
                self.doc.text_changed(&self.page, c.node);
                self.fonts_changed = true;
            } else if c.recoloured && self.page.nodes[c.node].text.is_some() {
                self.doc.text_recoloured(c.node);
            }
            colours_only &= c.fields & !COLOURS == 0 && c.semantics == 0 && !c.text && !c.host;
        }
        // Text controls the restyle gave another field (other colours: shown again after `visibility: hidden`), or a
        // field where they had none or none where they had one: what was typed kept, their text leaves show it (or the
        // placeholder) in the new colours.
        for c in &changes {
            let n = c.node;
            match self.page.nodes[n].field.as_deref() {
                Some(spec) => {
                    match self.fields.get_mut(&n) {
                        Some(f) if f.spec == *spec => continue,
                        Some(f) => f.spec = spec.clone(),
                        None => {
                            let field = Field::new(spec.clone());
                            self.fields.insert(n, field);
                        }
                    }
                    self.show_field_text(n);
                }
                None => {
                    self.fields.remove(&n);
                }
            }
        }
        // What is fixed or clips can change only with more than colours; the outlined nodes, only when an outline did
        // (gathering them walks every node).
        if !colours_only {
            self.fixed.take();
            self.clipped = None;
            self.subtrees_version += 1;
        }
        // A box that gained or lost a filter or stacking property: a stacking context more or less, the paint order planned again.
        if changes.iter().any(|c| c.filter_layer) {
            self.invalidate_plan();
        }
        if outlines {
            self.outlined = None;
        }
        // Date inputs the user changed or focused: their fields' texts and highlight back over what was restyled.
        if !self.dates_touched.is_empty() {
            self.redo_dates();
        }
        if declared {
            self.draw_declarations_wanted();
        }
        true
    }

    /// How many times the display list was read (for measures).
    pub fn paint_reads(&self) -> u64 {
        self.doc.paint_reads
    }

    /// Why the window is drawn again although nothing happened, for FROGLIGHT_TRACE_ANIMATING.
    pub fn animating_why(&self) -> String {
        let flags = [
            ("motion", self.motion.running),
            ("snapping", self.snapping.gliding),
            ("bounce", self.bounce.is_some()),
            ("arrows", self.bar.pressed_arrow != 0 || self.hbar.pressed_arrow != 0),
            ("selecting", self.select_steps()),
            ("bars", self.bars_changing()),
            ("frames", self.frames_animating()),
            ("rasters", self.rasters_pending),
            ("transitions", self.transitions.active()),
            ("animations", self.animations.active()),
            ("adoption", self.adoption.is_some()),
            ("videos", self.videos.values().any(crate::video::Video::animating)),
            ("dates", self.date_picker_settling()),
        ];
        let on: Vec<&str> = flags.iter().filter(|f| f.1).map(|f| f.0).collect();
        format!("{on:?}; transitions {}", self.transitions.describe())
    }

    /// Whether a film or a sound of the page plays (one that draws its own pictures asks for no frame: `animating`).
    pub fn playing(&self) -> bool {
        self.videos.values().any(crate::video::Video::playing)
    }

    /// Whether the window has to be drawn again although nothing happened.
    pub fn animating(&self) -> bool {
        self.motion.running
            || self.snapping.gliding
            || self.bounce.is_some()
            || self.bar.pressed_arrow != 0
            || self.hbar.pressed_arrow != 0
            || self.select_steps()
            || self.bars_changing()
            || self.frames_animating()
            || self.rasters_pending
            || self.transitions.active()
            || self.animations.active()
            || self.adoption.is_some()
            || self.videos.values().any(crate::video::Video::animating)
            || self.date_picker_settling()
    }

    /// Whether the window has to be drawn again for something other than transitions and animations (a scroll easing,
    /// a drag): what a capture waits for (it takes transitions and animations where its clock has them).
    pub fn settling(&self) -> bool {
        self.motion.running
            || self.snapping.gliding
            || self.bounce.is_some()
            || self.bar.pressed_arrow != 0
            || self.hbar.pressed_arrow != 0
            || self.selecting
            || self.field_selecting
            || (self.bar.style.hide_after > 0.0
                && self.scrolls()
                && (self.scroll_room_y() > 0.0 && self.bar.visibility() > 0.0
                    || self.scroll_room_x() > 0.0 && self.hbar.visibility() > 0.0))
            || self.frames_animating()
            || self.rasters_pending
            || self.lazy.unsettled()
            || self.videos.values().any(crate::video::Video::loading)
            || self.date_picker_settling()
    }

    /// Whether a video's first picture is still coming (for at most five seconds since it was opened): a capture waits
    /// for it in time, however many frames that takes (a frame count runs out sooner on a fast or a loaded machine).
    /// A raster image a worker is decoding too (each within `decode::MAX_TIME`, the page within its budgets).
    pub fn media_loading(&self) -> bool {
        self.videos.values().any(crate::video::Video::loading) || self.images_decoding
    }

    /// When the next frame is wanted at the latest (a caret's next blink).
    pub fn wake_at(&self) -> Option<Instant> {
        let videos = self.videos.values().filter_map(crate::video::Video::wake_at).min();
        [self.wake, self.frames_wake_at(), self.bars_held_until(), self.pictures_at(), videos].into_iter().flatten().min()
    }

    /// Which of its wake-ups are due (`wake_at`), for FROGLIGHT_TRACE_FRAMES.
    pub fn wake_why(&self) -> String {
        let videos = self.videos.values().filter_map(crate::video::Video::wake_at).min();
        let named = [("wake", self.wake), ("frames", self.frames_wake_at()), ("bars", self.bars_held_until()), ("pictures", self.pictures_at()), ("videos", videos)];
        let now = Instant::now();
        let due: Vec<&str> = named.into_iter().filter(|(_, at)| at.is_some_and(|t| now >= t)).map(|(name, _)| name).collect();
        format!("{due:?}")
    }

    /// Whether an overlay scroll bar changes on screen now: one fading out, hovered or dragged. One shown at rest before
    /// it fades changes nothing until then (`wake_at` has that moment), and one with nothing to scroll is not drawn: a
    /// view counted them as animating, so its host asked for frames that drew the same picture, as fast as it could,
    /// for the second and a quarter after a page opened or scrolled (a window's WebContentsView pages, opened while the
    /// window runs, spun a core that long).
    fn bars_changing(&self) -> bool {
        let changing = Scrollbar::fading;
        self.bar.style.hide_after > 0.0
            && self.scrolls()
            && (self.scroll_room_y() > 0.0 && changing(&self.bar) || self.scroll_room_x() > 0.0 && changing(&self.hbar))
    }

    /// When the overlay scroll bars shown at rest start to fade.
    fn bars_held_until(&self) -> Option<Instant> {
        let user = self.scrolls();
        let held = |bar: &Scrollbar, scrolls: bool| if user && scrolls { bar.held_until() } else { None };
        [held(&self.bar, self.scroll_room_y() > 0.0), held(&self.hbar, self.scroll_room_x() > 0.0)].into_iter().flatten().min()
    }

    /// One frame: the page laid out at `bounds` with its states, drawn into `list`.
    /// The page laid out now as it is, at the size it has (a script asking where something is after changing it: a
    /// forced reflow); its text's lines read again too when `lines`.
    /// Lays the page out as a frame does, without drawing it: then again with the insets and sizes its anchored
    /// elements read from their anchors (`resolve_anchors`), its boxes at their places along their offset paths
    /// (`resolve_motion_paths`). What a page's boxes are once it is shown.
    pub fn lay_out_as_shown(&mut self, viewport_w: f64, viewport_h: f64) -> Result<(), CoreError> {
        self.lay_out(viewport_w, viewport_h)?;
        self.follow_anchors(viewport_w, viewport_h)?;
        if self.resolve_motion_paths(viewport_w, viewport_h) {
            self.doc.layout(&self.page, viewport_w, viewport_h)?;
        }
        Ok(())
    }

    /// The page laid out again with what the view reads from its anchors, until none moves: an anchor may itself be placed
    /// by anchors.
    fn follow_anchors(&mut self, viewport_w: f64, viewport_h: f64) -> Result<(), CoreError> {
        for _ in 0..ANCHOR_ROUNDS {
            if !self.resolve_anchors(viewport_w, viewport_h) {
                break;
            }
            self.lay_out(viewport_w, viewport_h)?;
        }
        Ok(())
    }

    /// The page laid out at this size, what its query containers hold styled for the sizes they are laid out at (CSS
    /// Conditional 5 §2).
    pub(crate) fn lay_out(&mut self, viewport_w: f64, viewport_h: f64) -> Result<(), CoreError> {
        let _stage = crate::failed::stage("layout");
        self.doc.layout(&self.page, viewport_w, viewport_h)?;
        if self.page.live().is_some_and(|l| l.containers_unmeasured(self.doc.geometry_revision())) {
            self.measure_containers(viewport_w, viewport_h)?;
        }
        if !self.dormant_scrolls.is_empty() {
            self.put_scrolls_back();
        }
        Ok(())
    }

    /// The containers measured, and what those of another size than it was styled for hold styled and laid out again,
    /// until none is (one inside another, whose own size what changed around it gives) or `CONTAINER_ROUNDS` times. What
    /// a container measured for the first time holds starts no transition: no frame had it.
    #[cold]
    fn measure_containers(&mut self, viewport_w: f64, viewport_h: f64) -> Result<(), CoreError> {
        for round in 0..=lilyframe_compiler::compiler::CONTAINER_ROUNDS {
            let Some(live) = self.page.live_mut() else { break };
            let containers = live.containers();
            let (mut sizes, mut at) = (Vec::with_capacity(containers.len()), 0);
            self.doc.read_places(containers.iter().map(|&(place, _)| Some(place)), |b| {
                // (One without a box, or a line's, has no size to give.)
                if let Some(b) = b.filter(|b| b.flags & core::BOX_INLINE == 0) {
                    sizes.push((containers[at], b.client_width, b.client_height));
                }
                at += 1;
            });
            let mut content = Vec::with_capacity(sizes.len());
            for ((place, node), mut width, mut height) in sizes {
                if self.page.nodes[place].style.padding().iter().any(|&p| p != crate::style::Length::Points(0.0))
                    && let Some((b, _)) = self.doc.read_box(place)
                {
                    let [left, top, right, bottom] = b.padding;
                    (width, height) = ((width - left - right).max(0.0), (height - top - bottom).max(0.0));
                }
                content.push((node, width, height));
            }
            let Some(live) = self.page.live_mut() else { break };
            let [first, others] = live.measure_containers(&content, round);
            if !first && !others {
                break;
            }
            let unapplied = self.page.unapplied();
            for (moved, first) in [(first, true), (others, false)] {
                if moved {
                    self.restyled_at_rest = first;
                    let changes = self.page.restyle_contained(first);
                    self.restyled(changes);
                    self.restructured();
                }
            }
            self.restyled_at_rest = false;
            self.recompile_wanted |= self.page.unapplied() > unapplied;
            self.doc.layout(&self.page, viewport_w, viewport_h)?;
        }
        let geometry = self.doc.geometry_revision();
        if let Some(live) = self.page.live_mut() {
            live.containers_measured(geometry);
        }
        Ok(())
    }

    /// Resolves the anchored elements' rules (CSS Anchor Positioning 1) against their anchors' boxes as last laid out:
    /// each inset from its containing block's padding box (the viewport for a fixed box), each size the anchor's;
    /// with fallbacks, the first of the element's own rules and their flips that keeps it inside its containing
    /// block. The anchor a name points to is the last element in tree order by that name, outside the anchored
    /// one. The absolute ones the core places itself (`core_anchors`): their records are sent instead. Returns whether
    /// a style or a record changed (the page is laid out again).
    pub(crate) fn resolve_anchors(&mut self, viewport_w: f64, viewport_h: f64) -> bool {
        use crate::style::Length;
        // Found once, and again only when nodes moved or changed by more than colours: every frame comes through here, and
        // most pages have none (reading every node's record took 13 % of an animated page's frames).
        if self.anchored.as_ref().is_none_or(|(version, _)| *version != self.subtrees_version) {
            let anchors: Vec<usize> = (0..self.page.nodes.len())
                .filter(|&n| self.page.nodes[n].anchor.as_ref().is_some_and(|a| !a.is_empty()))
                .collect();
            let found = anchors.iter().copied().filter(|&n| self.page.nodes[n].anchor.as_ref().is_some_and(|a| a.places())).collect();
            self.anchored = Some((self.subtrees_version, found));
            self.anchor_written.retain(|n, _| anchors.binary_search(n).is_ok());
            self.anchor_nodes = anchors;
            self.on_paths = (0..self.page.nodes.len()).filter(|&n| self.page.nodes[n].on_containing_path()).collect();
        }
        let Some((_, anchored)) = &self.anchored else { return false };
        // The core places an absolute box by its anchors where its containing block lays it out (`flex::pass::anchor`),
        // (`core_places`): its record is sent, and the page laid out again
        // when one changed (`Document::sync_anchors`). The view resolves the others (`view_anchored`), found with them.
        let (mut sent, mut taken) = (false, Vec::new());
        // (A fixed box's anchors move with the window's scroll.)
        let scroll = [self.scroll_x as f64, self.scroll_y as f64];
        if self.core_anchors && !self.doc.anchors_current(self.subtrees_version, scroll) {
            let placed: Vec<(usize, bool)> =
                self.anchor_nodes.iter().map(|&n| (n, core_places(&self.page, n))).collect();
            let fixed: Vec<usize> = placed.iter().filter(|(n, core)| *core && fixed_in_window(&self.page, *n)).map(|p| p.0).collect();
            let before = std::mem::take(&mut self.view_anchored);
            self.view_anchored = anchored.iter().copied().filter(|n| placed.binary_search(&(*n, true)).is_err()).collect();
            taken = before.into_iter().filter(|n| self.view_anchored.binary_search(n).is_err()).collect();
            sent = self.doc.sync_anchors(&self.page, &placed, (&fixed, scroll), self.subtrees_version);
        }
        let anchored = if self.core_anchors { self.view_anchored.clone() } else { anchored.clone() };
        // A box the core takes over gets back what the view wrote over (its record does not read those).
        for n in taken {
            sent |= self.restore_declared(n);
        }
        if anchored.is_empty() {
            return sent;
        }
        let named = anchor_names(&self.page, &self.anchor_nodes);
        let mut changed = sent;
        for n in anchored {
            let position = self.page.nodes[n].style.position();
            if position != crate::style::POSITION_ABSOLUTE && position != crate::style::POSITION_FIXED {
                continue;
            }
            let spec = self.page.nodes[n].anchor.as_deref().cloned().unwrap_or_default();
            let Some((own, _)) = self.doc.read_box(n) else { continue };
            // The containing block's padding box.
            let cb = if position == crate::style::POSITION_FIXED {
                Some((self.scroll_x as f64, self.scroll_y as f64, viewport_w, viewport_h))
            } else {
                let mut at = self.page.nodes[n].parent;
                let mut found = None;
                while let Some(p) = at {
                    if self.page.nodes[p].style.position() != 2 {
                        // (An inline box goes from its first line's start to its last one's end, CSS 2.1 §10.1.)
                        let inline = self.page.nodes[p].style.display() == crate::style::DISPLAY_INLINE;
                        let block = if inline { self.doc.read_inline_containing_block(p) } else { None };
                        found = block.or_else(|| {
                            self.doc.read_box(p).map(|(b, _)| (b.x + b.border[0], b.y + b.border[1], b.client_width, b.client_height))
                        });
                        break;
                    }
                    at = self.page.nodes[p].parent;
                }
                found.or(Some((0.0, 0.0, viewport_w, viewport_h)))
            };
            let Some((cx, cy, cw, ch)) = cb else { continue };
            let anchor_box = |view: &mut View, name: Option<&str>, target: Option<&str>| -> Option<(f64, f64, f64, f64)> {
                let name = name.or(target)?;
                let a = anchor_named(&view.page, &named, name, n)?;
                view.doc.read_box(a).map(|(b, _)| (b.x, b.y, b.width, b.height))
            };
            let now = anchor_lengths(&self.page.nodes[n].style);
            let given = match self.anchor_written.get(&n) {
                Some(&(given, written)) if written == now => given,
                _ => now,
            };
            // The rules' values, as given and as each fallback flips them: (property, pixels).
            let mut options: Vec<Vec<(u8, f64)>> = Vec::new();
            let mut tries = spec.tries.iter();
            for flips in std::iter::once(0u8).chain(spec.fallbacks.iter().copied()) {
                let mut values = Vec::new();
                // An @position-try rule's: its rules, and the insets and sizes it gives (its margins and its alignment are
                // the core's alone).
                let tried = if flips & lilyframe_compiler::anchor::TRY != 0 { tries.next() } else { None };
                let (rules, target) = tried.map_or((&spec.rules, spec.target.as_deref()), |t| (&t.rules, t.target.as_deref()));
                for &(property, length) in tried.iter().flat_map(|t| &t.lengths).filter(|l| l.0 <= 5) {
                    let of = if matches!(property, 1 | 3 | 5) { ch } else { cw };
                    let property = match property {
                        1 | 3 if flips & 1 != 0 => 4 - property,
                        0 | 2 if flips & 2 != 0 => 2 - property,
                        _ => property,
                    };
                    if let Some([px, percent]) = length {
                        values.push((property, px + percent / 100.0 * of));
                    }
                }
                // (Those another option gives stay the box's own in this one.)
                for property in spec.tries.iter().flat_map(|t| &t.lengths).map(|l| l.0).filter(|&p| p <= 5) {
                    let own = given[property as usize];
                    if tried.is_none_or(|t| t.lengths.iter().all(|l| l.0 != property)) && !matches!(own, Length::Auto) && !values.iter().any(|v| v.0 == property) {
                        values.push((property, own.resolve(if matches!(property, 1 | 3 | 5) { ch } else { cw })));
                    }
                }
                // (`anchor-center`'s axes, 6 and 7, after the option is chosen.)
                for r in rules.iter().filter(|r| r.property <= 5) {
                    let (mut property, mut along) = (r.property, r.along);
                    if flips & 1 != 0 && (property == 1 || property == 3) {
                        (property, along) = (4 - property, 1.0 - along);
                    }
                    if flips & 2 != 0 && (property == 0 || property == 2) {
                        (property, along) = (2 - property, 1.0 - along);
                    }
                    let Some((ax, ay, aw, ah)) = anchor_box(self, r.name.as_deref(), target) else { continue };
                    let value = match property {
                        0 => ax + along * aw - cx,
                        1 => ay + along * ah - cy,
                        2 => cx + cw - (ax + along * aw),
                        3 => cy + ch - (ay + along * ah),
                        _ => {
                            if along == 0.0 { aw } else { ah }
                        }
                    } + r.offset;
                    values.retain(|v| v.0 != property);
                    values.push((property, value));
                }
                options.push(values);
            }
            // The first option whose box stays inside the containing block (the element's size as laid out).
            let fits = |values: &[(u8, f64)]| {
                let get = |p: u8| values.iter().find(|v| v.0 == p).map(|v| v.1);
                let w = get(4).unwrap_or(own.width);
                let h = get(5).unwrap_or(own.height);
                let x = get(0).or_else(|| get(2).map(|r| cw - r - w));
                let y = get(1).or_else(|| get(3).map(|b| ch - b - h));
                x.is_none_or(|x| x >= -0.5 && x + w <= cw + 0.5) && y.is_none_or(|y| y >= -0.5 && y + h <= ch + 0.5)
            };
            // (`position-try-order`: of the ones that fit, the one with the most room between its insets, the first of those.)
            let room = |values: &[(u8, f64)]| {
                let across = spec.order == 1;
                let of = if across { cw } else { ch };
                let inset = |p: u8| values.iter().find(|v| v.0 == p).map_or_else(|| given[usize::from(p)].resolve(of), |v| v.1);
                let (start, end) = if across { (0, 2) } else { (1, 3) };
                of - inset(start) - inset(end)
            };
            let fitting = options.iter().filter(|o| fits(o));
            let best = if spec.order == 0 { fitting.into_iter().next() } else { fitting.rev().max_by(|a, b| room(a).total_cmp(&room(b))) };
            let mut chosen = best.or(options.first()).cloned().unwrap_or_default();
            // Insets a rule sets in some option but not in the chosen one go back to auto.
            let mut touched: Vec<u8> = options.iter().flatten().map(|v| v.0).collect();
            // `anchor-center` (rules 6 in x, 7 in y): the margin box, as laid out, centered on the anchor's center as
            // the core places it (`flex::Pass::anchor_centered`, Chromium 152), its insets written around it.
            let centers: Vec<(usize, f64)> = spec
                .rules
                .iter()
                .filter(|r| r.property >= 6)
                .filter_map(|r| {
                    let axis = usize::from(r.property - 6);
                    let (ax, ay, aw, ah) = anchor_box(self, r.name.as_deref(), spec.target.as_deref())?;
                    Some((axis, if axis == 0 { ax + r.along * aw - cx } else { ay + r.along * ah - cy } + r.offset))
                })
                .collect();
            let at = |p: u8| [344usize, 360, 376, 392][p as usize];
            self.anchor_written.insert(n, (given, now));
            if !centers.is_empty() {
                let style = &self.page.nodes[n].style;
                let rtl = style.text_direction_rtl();
                for (axis, center) in centers {
                    let (size, outer) = if axis == 0 {
                        (cw, own.width + own.margin[0] + own.margin[2])
                    } else {
                        (ch, own.height + own.margin[1] + own.margin[3])
                    };
                    let (start, end) = (axis as u8, axis as u8 + 2);
                    let inset = |p: u8| chosen.iter().find(|v| v.0 == p).map_or_else(|| given[p as usize].resolve(size), |v| v.1);
                    let flags = style.u32_at(if axis == 0 { 508 } else { 20 });
                    let overflow = (flags & 0x100 != 0, flags & 0x200 != 0);
                    // (From the inline start, the right in a right-to-left box: the safe side, the one at the start.)
                    let from = if axis == 0 && rtl {
                        size - outer - anchor_centered(size - center, (inset(end), inset(start)), outer, size, overflow)
                    } else {
                        anchor_centered(center, (inset(start), inset(end)), outer, size, overflow)
                    };
                    chosen.retain(|v| v.0 != start && v.0 != end);
                    chosen.extend([(start, from), (end, size - from - outer)]);
                    touched.extend([start, end]);
                }
            }
            let style = &self.page.nodes[n].style;
            let current = |p: u8| if p < 4 { style.length_at(at(p)) } else if p == 4 { style.length_at(88) } else { style.length_at(104) };
            let mut writes: Vec<(u8, Length)> = Vec::new();
            for p in 0..6u8 {
                if !touched.contains(&p) {
                    continue;
                }
                let want = chosen.iter().find(|v| v.0 == p).map_or(Length::Auto, |v| Length::Points(if p >= 4 { v.1.max(0.0) } else { v.1 }));
                let same = match (current(p), want) {
                    (Length::Points(a), Length::Points(b)) => (a - b).abs() < 0.01,
                    (Length::Auto, Length::Auto) => true,
                    _ => false,
                };
                if !same {
                    writes.push((p, want));
                }
            }
            if let Some(entry) = self.anchor_written.get_mut(&n) {
                for &(p, length) in &writes {
                    entry.1[p as usize] = length;
                }
            }
            if writes.is_empty() {
                continue;
            }
            self.write_anchor_lengths(n, &writes);
            changed = true;
        }
        changed
    }

    /// Writes an anchored box's lengths (`anchor_lengths`' order: left, top, right, bottom, width, height) into its style.
    fn write_anchor_lengths(&mut self, n: usize, writes: &[(u8, crate::style::Length)]) {
        use crate::style::field;
        let mut fields = 0;
        let style = &mut self.page.nodes[n].style;
        for &(p, length) in writes {
            match p {
                0..=3 => {
                    style.set_length([344usize, 360, 376, 392][p as usize], length);
                    fields |= field::INSET;
                }
                4 => {
                    style.set_width(length);
                    fields |= field::WIDTH;
                }
                _ => {
                    style.set_height(length);
                    fields |= field::HEIGHT;
                }
            }
        }
        self.doc.restyle(&self.page, n, fields, 0);
    }

    /// Gives a box the view placed by its anchors back the lengths it was given, where its style still holds the view's
    /// (`anchor_written`). Returns whether one changed.
    fn restore_declared(&mut self, n: usize) -> bool {
        let Some((given, written)) = self.anchor_written.remove(&n) else { return false };
        let Some(node) = self.page.nodes.get(n) else { return false };
        if anchor_lengths(&node.style) != written || given == written {
            return false;
        }
        let writes: Vec<(u8, crate::style::Length)> =
            (0..6u8).filter(|&p| given[p as usize] != written[p as usize]).map(|p| (p, given[p as usize])).collect();
        self.write_anchor_lengths(n, &writes);
        true
    }

    /// Puts each box on an offset path of its containing block's (CSS Motion Path 1: a ray, a basic shape, a coordinate
    /// box) where that is, now that both are laid out: its transformation, which moves no other box. After
    /// `resolve_anchors`, which finds them. Returns whether one changed (the page is laid out again).
    fn resolve_motion_paths(&mut self, viewport_w: f64, viewport_h: f64) -> bool {
        use crate::style::{field, DISPLAY_CONTENTS, DISPLAY_INLINE, POSITION_ABSOLUTE, POSITION_FIXED, POSITION_STATIC};
        use lilyframe_compiler::compiler::motion_path::Containing;
        let mut changed = false;
        for n in std::mem::take(&mut self.on_paths) {
            self.on_paths.push(n);
            let Some((own, _)) = self.doc.read_box(n) else { continue };
            // Its containing block: around an absolute box the nearest that is positioned or transformed, else the
            // nearest that is not inline.
            let position = self.page.nodes[n].style.position();
            let mut at = if position == POSITION_FIXED { None } else { self.page.nodes[n].parent };
            while let Some(p) = at {
                let style = &self.page.nodes[p].style;
                let holds = match position {
                    POSITION_ABSOLUTE => style.position() != POSITION_STATIC || style.transformed(),
                    _ => !matches!(style.display(), DISPLAY_INLINE | DISPLAY_CONTENTS),
                };
                if holds {
                    break;
                }
                at = self.page.nodes[p].parent;
            }
            let block = at.and_then(|p| self.doc.read_box(p).map(|(b, _)| (p, b)));
            let block = match block {
                Some((p, b)) => {
                    let (rx, ry) = self.page.nodes[p].radii_xy(b.width, b.height);
                    Containing {
                        width: b.width,
                        height: b.height,
                        border: b.border,
                        padding: b.padding,
                        radii: std::array::from_fn(|i| if i % 2 == 0 { rx[i / 2] } else { ry[i / 2] }),
                        at: (own.x - b.x + b.scroll_x, own.y - b.y + b.scroll_y),
                        size: (own.width, own.height),
                    }
                }
                None => Containing {
                    width: viewport_w,
                    height: viewport_h,
                    at: (own.x - self.scroll_x as f64, own.y - self.scroll_y as f64),
                    size: (own.width, own.height),
                    ..Default::default()
                },
            };
            let node = &mut self.page.nodes[n];
            let Some(source) = node.transform_source.as_deref_mut() else { continue };
            if let Some(offset) = &mut source.offset {
                offset.place(&block);
            }
            let Some(matrix) = source.matrix().map(|m| m.to_ui()) else { continue };
            let there = [matrix.a, matrix.b, matrix.c, matrix.d, matrix.e, matrix.f, matrix.ew, matrix.fw, matrix.eh, matrix.fh];
            let factors = source.factors().map(Box::new);
            if node.style.transform().iter().zip(&there).any(|(a, b)| (a - b).abs() > 1e-6) || node.factors != factors {
                node.style.set_transform(&there);
                node.factors = factors;
                self.doc.restyle(&self.page, n, field::POSITION, 0);
                changed = true;
            }
        }
        changed
    }

    pub fn reflow(&mut self) {
        let (w, h) = (self.bounds.w as f64, self.bounds.h as f64);
        let laid_out = {
            let _bb = crate::blackbox::span(crate::blackbox::scripts(), c"reflow: layout");
            w > 0.0 && h > 0.0 && self.lay_out(w, h).is_ok()
        };
        if !laid_out {
            return;
        }
        let _bb = crate::blackbox::span(crate::blackbox::scripts(), c"reflow: scene");
        let _ = self.doc.refresh_scene();
    }

    /// The band of the page the core paints: the window's, two windows above it and two below (a long page's rows
    /// off screen are neither painted nor walked at each frame), moved when the page is scrolled within half a window
    /// of its edge, the list then read again; three ahead and one behind while its window moves it (`moved_by_window`).
    /// FROGLIGHT_PAINT_WINDOW=0 paints the whole page.
    fn follow_paint_window(&mut self) {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ENABLED.get_or_init(|| std::env::var("FROGLIGHT_PAINT_WINDOW").map_or(true, |v| v != "0")) {
            return;
        }
        // A selection, its drag, a field being edited: their lines are the whole page's (`measure_lines`).
        if !self.selection.is_empty() || self.selecting || self.editing.is_some() || self.field_selecting {
            self.doc.set_paint_window(None);
            return;
        }
        let h = (self.bounds.h as f64).max(1.0);
        let y = self.scroll_y as f64;
        // (As much for one its window moves, but further ahead: what of it is held, while its scripts run, goes no further than
        // this, and the fingers went past it in a script of 0.4 s.)
        let (least, most) = if self.moved_by_window { ((0.5, 1.5), (1.0, 3.0)) } else { ((0.5, 0.5), (2.0, 2.0)) };
        let around = |(behind, ahead): (f64, f64)| {
            let (above, below) = if self.scrolled_down { (behind, ahead) } else { (ahead, behind) };
            (y - h * above, y + h * (1.0 + below))
        };
        let (near, far) = (around(least), around(most));
        if let Some((top, bottom)) = self.doc.paint_window()
            && top <= near.0
            && bottom >= near.1
        {
            return;
        }
        self.doc.set_paint_window(Some(far));
    }

    pub fn use_prepared_plan(&mut self, store: crate::prepared::Cache) {
        if store.enabled(crate::prepared::Part::Render) {
            self.initial_plan = Some(store);
        }
    }

    /// Offline preparation on a disposable view, without running the site's scripts or using a GPU.
    pub fn prepare_plan(&mut self, width: f64, height: f64) -> Result<(), CoreError> {
        let Some(store) = self.initial_plan.take() else { return Ok(()) };
        self.bounds = Rect::new(0.0, 0.0, width as f32, height as f32);
        self.lay_out(width, height)?;
        self.doc.refresh_scene()?;
        self.follow_paint_window();
        self.doc.refresh_paint()?;
        let owners: Vec<_> = self.doc.paint.iter().map(|c| self.doc.node_of(c.node)).collect();
        let kinds: Vec<_> = self.doc.paint.iter().map(|c| c.kind).collect();
        paint_order::first_plan(&store, &self.page, &owners, &kinds, &self.motion_core_transformed, &mut Vec::new());
        Ok(())
    }

    /// The text's lines (`selection.lines`) as the page is drawn now, its display list read again if it changed: for a
    /// script's text ranges.
    pub fn measure_current_lines(&mut self) {
        if self.doc.refresh_paint().is_ok() {
            self.measure_lines();
        }
    }

    /// The view is going for good: the textures it had the host make (its shadows', and its iframes' pages' that
    /// went before it) are given back. A host that keeps its window after a view (another page opened in it) calls this
    /// before dropping the view; an iframe's view needs no call (its page's next frame gives its textures back).
    pub fn release(&mut self, host: &mut dyn Host) {
        self.iframes.clear();
        self.shadow_textures.release(host);
    }

    /// Releases transient shadow textures and redundant style storage at rest.
    pub fn trim_idle(&mut self, host: &mut dyn Host) {
        // (A view transition's pictures are drawn with them, whatever the page shows now.)
        if self.transition.is_none() {
            self.shadow_textures.release(host);
        }
        self.page.trim_styles();
        self.doc.trim_idle();
        crate::images::put_web_images_away();
    }

    /// The host is about to let go of all it made on the graphics device, for a page nobody sees: the textures the view
    /// knows by number, its shadows', are given back, those of its iframes' pages too. (Every other it asks for by name.)
    pub fn forget_graphics(&mut self, host: &mut dyn Host) {
        for view in self.iframes.values_mut().filter_map(|frame| frame.view.as_mut()) {
            view.forget_graphics(host);
        }
        self.videos.values_mut().for_each(crate::video::Video::forget_graphics);
        self.shadow_textures.release(host);
    }

    /// `trim_idle`'s part for a page that moves without rest: only what no frame makes again (the fetched pictures' files
    /// are the caller's, `images::put_web_images_away`, for a thread of its own).
    pub fn trim_styles(&mut self) {
        self.page.trim_styles();
    }

    /// The same of the layout core's: the room its last batches and layouts worked in.
    pub fn trim_layout(&mut self) {
        self.doc.trim_idle();
    }

    /// The memory budget's releaser: the shadow textures the last frame did not draw given back (made again when
    /// drawn); returns their pixels.
    pub fn release_undrawn_shadows(&mut self, host: &mut dyn Host) -> u64 {
        if self.transition.is_some() {
            return 0;
        }
        self.shadow_textures.release_undrawn(host)
    }

    /// The shadows' textures kept and their pixels, and the names waiting to be given back to the host.
    pub fn shadow_textures_held(&self) -> (usize, u64, usize) {
        let (count, pixels) = self.shadow_textures.held();
        (count, pixels, self.shadow_textures.waiting())
    }

    /// A page compiled in the process refused after it was shown (its selectors' matching past its budget in a restyle or
    /// a compilation of its scripts' changes, `Page::refused`): nothing of it drawn, the reason given as the core's
    /// refusals are (the audit of 2026-11-25, N-4).
    fn refused(&self, list: &mut DrawList) -> Result<(), CoreError> {
        match self.page.refused() {
            Some(why) => {
                list.clear();
                Err(CoreError(format!("The page is refused: {why}.")))
            }
            None => Ok(()),
        }
    }

    /// The device pixels a CSS pixel covers as the page's styles are to know them: the screen's, its zoom (an iframe's its
    /// page's) times them, as its scripts have it (`device_pixel_ratio`).
    fn styled_ratio(&self) -> f64 {
        let ratio = lilyframe_compiler::device::get().pixel_ratio;
        let zoom = self.doc.zoom();
        if zoom == 1.0 { ratio } else { (ratio * zoom * 10_000.0).round() / 10_000.0 }
    }

    /// A page compiled in the process follows the window's size (its media queries and viewport units restyled before
    /// it is laid out, as LilyFrameView does); a bundle's, the width ranges it was compiled for.
    fn fit_states(&mut self, width: f32, height: f32) {
        if self.options.states && self.page.is_live() {
            // The window went to a screen of another density, or the page was zoomed: as a browser's page then (its
            // `resolution` queries, as its scripts' own answer already; its srcsets).
            let ratio = self.styled_ratio();
            if self.states_ratio != ratio {
                self.states_ratio = ratio;
                self.wake_all_asleep();
                let changes = self.page.set_pixel_ratio(ratio);
                self.restyled(changes);
                self.restructured();
            }
            // The user asked the system for less motion, or no longer does.
            let less_motion = lilyframe_compiler::motion_preference::reduced_motion();
            if self.states_less_motion != less_motion {
                self.states_less_motion = less_motion;
                self.wake_all_asleep();
                let changes = self.page.set_less_motion(less_motion);
                self.restyled(changes);
                self.restructured();
            }
            if (self.states_width, self.states_height) != (width, height) && width > 0.0 && height > 0.0 {
                (self.states_width, self.states_height) = (width, height);
                // (What slept was laid out in the window as it was: woken to be laid out in this one.)
                self.wake_all_asleep();
                let unapplied = self.page.unapplied();
                let changes = self.page.resize(width as f64, height as f64);
                self.restyled(changes);
                self.restructured();
                self.recompile_wanted |= self.page.unapplied() > unapplied;
            }
        } else if self.options.states && self.states_width != width && width > 0.0 {
            self.states_width = width;
            let media = self.page.media_for(width as f64);
            if media != self.page.state().media {
                let state = StateKey { media, ..self.page.state() };
                self.restyle(state);
            }
        }
    }

    /// The window resized, said to the page's scripts before its next frame (`Scripts::viewport`): the page restyled
    /// and laid out for the new size at once, as a browser's is before its resize event, so that what the event and the
    /// animation frame after it ask of the layout (a `clientWidth`, a box) is the new size's, not the last frame's. (The
    /// scalpel lays its panes out from #tiling's clientWidth on resize: they kept the previous size, a resize late.)
    pub fn resize_viewport(&mut self, width: f64, height: f64) {
        self.prepare_viewport(width, height);
        self.ensure_viewport_layout();
    }

    /// Native pages often write every pane's bounds in their resize handler.
    /// Apply media changes now and let those writes share the next layout.
    pub(crate) fn prepare_viewport(&mut self, width: f64, height: f64) {
        let (w, h) = (width as f32, height as f32);
        let same_screen = self.states_ratio == self.styled_ratio();
        if !(w > 0.0 && h > 0.0) || (self.bounds.w, self.bounds.h) == (w, h) && same_screen {
            return;
        }
        (self.bounds.w, self.bounds.h) = (w, h);
        self.fit_states(w, h);
    }

    pub(crate) fn ensure_viewport_layout(&mut self) {
        if !self.doc.has_viewport(self.bounds.w as f64, self.bounds.h as f64) && self.page.refused().is_none() {
            self.fit_screen();
            self.reflow();
        }
        self.follow_sticky();
    }

    /// The sticky boxes where the scroll and the layout have them now, for a script that asks where a box is: they were where
    /// the last frame had them, and one it followed through a scroll was measured as far off as the page had just moved
    /// (animejs.com's drawings, placed from there at each step of a scroll, shook), an answer the page keeps.
    fn follow_sticky(&mut self) {
        let at = (self.scroll_y.to_bits(), self.bounds.h.to_bits(), self.doc.geometry_revision(), self.subtrees_version);
        // (A node put in or taken out empties the list of them, not where they were held.)
        if at != self.sticky_at && !(self.sticky_boxes.is_empty() && self.sticky_offsets.is_empty()) {
            self.place_sticky();
        }
    }

    pub fn frame(&mut self, host: &mut dyn Host, list: &mut DrawList, bounds: Rect, pixel_scale: f32) -> Result<(), CoreError> {
        if self.failed > 1 {
            return Ok(());
        }
        let _stage = crate::failed::stage("frame");
        // What it draws is its own in the list's paint attribution (an iframe's view drawn in it, its own in turn).
        let before = list.owner_view_enter(self.inspect_id);
        let drawn = self.frame_drawn(host, list, bounds, pixel_scale);
        list.owner_view_leave(before);
        drawn
    }

    /// `frame`, for a page that is at least `least` high once laid out: a shorter one is not drawn. Whether it was.
    pub fn frame_filling(&mut self, host: &mut dyn Host, list: &mut DrawList, bounds: Rect, pixel_scale: f32, least: f32) -> Result<bool, CoreError> {
        self.least_height = Some(least);
        let drawn = self.frame(host, list, bounds, pixel_scale);
        self.least_height = None;
        drawn.map(|()| !self.is_under(least))
    }

    /// Whether the page is under `least` high in its window.
    fn is_under(&self, least: f32) -> bool {
        self.max_scroll_y() + self.bounds.h < least
    }

    fn frame_drawn(&mut self, host: &mut dyn Host, list: &mut DrawList, bounds: Rect, pixel_scale: f32) -> Result<(), CoreError> {
        // (Outside every script's call: their worlds can go now.)
        for mut frame in std::mem::take(&mut self.retired_frames) {
            if let Some(view) = frame.view.as_mut() {
                let left = view.take_rasters();
                self.rasters_went(left, self.frames);
            }
        }
        self.late_moments = 0;
        // The textures of the canvases let go (their views gone, those of the frames just dropped too) given back.
        // (Not while a view transition shows what was drawn with them.)
        if self.transition.is_none() {
            let retired = RETIRED_CANVAS_TEXTURES.lock().map(|mut keys| std::mem::take(&mut *keys)).unwrap_or_default();
            for key in retired {
                host.forget_texture(&key);
            }
            for raster in std::mem::take(&mut self.rasters_let_go) {
                host.forget_image(&raster);
            }
            let (shown, twins, bands) = (&self.shown_rasters, &self.twin_rasters, &self.gradient_bands);
            let marks = || {
                let bands = bands.values().flatten().flat_map(|(key, bands, _)| bands.iter().map(|&b| gone::mark(&band_name(key, b))));
                shown.marks().chain(twins.marks()).chain(bands).collect()
            };
            for raster in self.rasters_gone.past(self.frames, marks) {
                host.forget_image(&raster);
            }
        }
        self.bounds = bounds;
        self.screen_bounds = list.on_screen(bounds);
        // The shadow textures no frame drew for long, or past their pixels, given back.
        if self.transition.is_none() {
            self.shadow_textures.begin_frame(host);
        }
        list.round_shapes = host.round_shapes();
        list.cut_shapes = list.round_shapes && host.cut_shapes();
        list.turned_cuts = list.cut_shapes && host.turned_cuts();
        list.fine_shapes = list.round_shapes && host.fine_shapes();
        list.round_clips = host.round_clips();
        list.pixel_scale = if pixel_scale.is_finite() && pixel_scale > 0.0 { pixel_scale } else { 1.0 };
        self.pixel_ratio = list.pixel_scale;
        self.doc.set_paint_scale(f64::from(self.pixel_ratio));
        // Magnified by a pinch: the part shown kept within a window that may have been resized since.
        self.pinch.fit(self.window_size());
        self.rasters_pending = false;
        self.images_decoding = false;
        self.forget_bare_boxes();
        self.let_go_of_older(host);
        self.painted.begin_frame(self.frames);
        self.wake = None;
        self.fit_states(bounds.w, bounds.h);
        self.refused(list)?;
        self.advance_motion();
        // The inline svgs' animations at this frame's moment (counted from the page's first animations).
        let now = self.motion_now();
        let epoch = *self.svg_motion_epoch.get_or_insert(now);
        host.svg_motion_time(now - epoch);
        self.look_ahead(std::time::Instant::now());
        self.update_videos(host);
        self.fit_screen();
        self.ask_near_pictures();
        self.bring_in_pictures();
        let mark = if self.frames == 0 { crate::trace::mark } else { |_: &str| {} };
        mark("page's styles fitted to its window");
        let owed = self.doc.owes_layout();
        if let Err(e) = self.lay_out(bounds.w as f64, bounds.h as f64) {
            // (Changes the core took in cannot be laid out: the page as a whole, compiled again, may be.)
            self.recompile_wanted |= owed;
            return Err(e);
        }
        self.pictures_laid_out();
        if let Some((n, visible)) = self.refocus.take() {
            self.doc.focus_node(n, visible);
        }
        if self.options.states && self.page.has_states && self.apply_states() {
            self.refused(list)?;
            self.lay_out(bounds.w as f64, bounds.h as f64)?;
        }
        // Anchor positioning: the insets and sizes read from anchors, now laid out; the page laid out again with them.
        self.follow_anchors(bounds.w as f64, bounds.h as f64)?;
        if self.resolve_motion_paths(bounds.w as f64, bounds.h as f64) {
            self.doc.layout(&self.page, bounds.w as f64, bounds.h as f64)?;
        }
        // A page shown no more (a restyle or its scripts' changes gave an element past the core's depth what flattening
        // would lose): nothing drawn, not the image before (the audit's counter-check of 2026-11-25, M-1).
        if let Some(why) = self.page.refusal() {
            if !self.refusal_said {
                eprintln!("the page is shown no more: {why}");
                self.refusal_said = true;
            }
            return Ok(());
        }
        // The first frame of a page compiled again, its states applied: what the previous page had running carried on.
        if let Some(adoption) = self.adoption.take() {
            self.adopted(*adoption);
            self.doc.layout(&self.page, bounds.w as f64, bounds.h as f64)?;
        }
        if !self.dormant_scrolls.is_empty() {
            self.put_scrolls_back();
        }
        mark("page laid out");
        self.doc.refresh_scene()?;
        // Elements asleep that come near the screen woken before it is drawn (`dormant`).
        if self.wake_near() {
            self.lay_out(bounds.w as f64, bounds.h as f64)?;
            self.doc.refresh_scene()?;
        }
        if self.focus_watch.take().is_some_and(|node| !node.is_some_and(|n| self.shows(n))) {
            self.wake_now();
        }
        self.fixed_nodes();
        if self.clipped.is_none() {
            self.clipped = Some(self.clipped_nodes());
        }
        self.measure_content();
        // (Already where it is for this frame when the page's scripts had their turn: `go_on_scrolling`.)
        if !std::mem::take(&mut self.scrolled_for_frame) && self.motion.running {
            let p = self.motion.position();
            self.move_to(p);
        }
        if let Some(b) = self.bounce {
            match b.at(Instant::now()) {
                Some(x) => self.stretch = x,
                None => (self.stretch, self.bounce) = (0.0, None),
            }
        }
        self.scroll_y = self.scroll_y.clamp(self.min_scroll_y(), self.max_scroll_y());
        self.scroll_x = self.scroll_x.clamp(self.min_scroll_x(), self.max_scroll_x());
        if self.least_height.is_some_and(|least| self.is_under(least)) {
            return Ok(());
        }
        self.snapping.at_once |= !self.script_box_scrolls.is_empty();
        // Initial scrolls report the clamped offsets. Single-axis writes
        // behave like the bridge's scroll operation without an echo event.
        for (n, x, y) in self.script_box_scrolls.drain(..) {
            if let (Some(x), Some(y)) = (x, y) {
                self.doc.scroll(n, x, y);
            } else if let Some(state) = self.doc.scroll_state(n) {
                self.doc.scroll(n, x.unwrap_or(state.x), y.unwrap_or(state.y));
                self.doc.scrolled.retain(|&m| m != n);
            }
        }
        self.show_what_asked();
        self.snap();
        self.place_sticky();
        self.select_step();

        self.follow_paint_window();
        self.doc.refresh_paint()?;
        // The text's lines, read from the display list only while something uses them: a selection, a field being edited,
        // a drag (input reads them on its own when it needs them): a page laid out again need not measure every line.
        if !self.selection.is_empty() || self.selecting {
            self.measure_lines();
        } else if self.editing.is_some() || self.field_selecting {
            if let Some(leaf) = self.editing.and_then(|e| self.fields.get(&e)).and_then(|f| f.spec.leaf) {
                let origin = (self.bounds.x, self.bounds.y);
                let dy = self.shift(Some(leaf));
                self.selection.measure_leaf(&self.page, &mut self.doc, origin, leaf, dy);
            }
        }
        self.sync_field_focus();
        self.reveal_caret_now();
        mark("page's display list read");
        if self.transition.is_some() {
            self.paint_transition(host, list, bounds, pixel_scale);
        } else {
            self.paint_page(host, list, bounds, pixel_scale);
        }
        mark("page's quads made");
        if list.item_budget == 0 && !self.full_said {
            self.full_said = true;
            let says = format!("This page asks for more than {} shapes in one picture: those past them are not drawn.", crate::draw::MOST_ITEMS);
            eprintln!("console.warn: {says}");
            self.says.push(says);
        }
        // The iframes not drawn: loaded as Edge loads them; the fonts their pages draw with reported with the page's.
        if self.iframe_nodes.as_ref().is_none_or(|n| !n.is_empty()) {
            self.load_undrawn_frames(pixel_scale * self.pinch.raster_scale());
        }
        self.find_near_pictures();
        if !self.nested && self.transition.is_none() && self.take_frame_fonts_changed() {
            host.fonts_in_use(&self.all_fonts());
        }
        // The page laid out and drawn (its iframes' pages too): the cursor where the pointer rests, if what is under it
        // changed (Chromium's EventHandler::ScheduleCursorUpdate, after LayoutObject::StyleDidChange).
        self.update_cursor();
        // An animated image drawn: the window drawn again when its next frame comes (not at every frame between).
        if let Some(at) = host.images_next_change() {
            let now = self.motion_now();
            let ahead = (at - (now - self.svg_motion_epoch.unwrap_or(now))).max(0.0);
            // (A clock of frames, a capture's, or a parent's: it moves only as frames are drawn.)
            let ahead = if self.motion_virtual_clock || self.motion_clock.is_some() { 0.0 } else { ahead };
            let when = Instant::now() + std::time::Duration::from_secs_f64(ahead / 1000.0);
            self.wake = Some(self.wake.map_or(when, |w| w.min(when)));
        }
        self.frames += 1;
        Ok(())
    }

    /// The page's picture from its display list as last read, in the window at its scroll: what `frame` draws, and what a
    /// picture held to be scrolled is made of (`held`: the page then drawn above and below the window too, what moves
    /// with the scroll noted).
    pub(crate) fn paint_page(&mut self, host: &mut dyn Host, list: &mut DrawList, bounds: Rect, pixel_scale: f32) {
        // (The folders of its pictures are asked of the system once a drawing, not once a picture.)
        let _checking = lilyframe_compiler::site::checking();
        let commands = std::mem::take(&mut self.doc.paint);
        // The paint order, made again only when the display list changed (not while the page only scrolls).
        let (revision, order) = (self.doc.paint_read(), self.doc.order_revision());
        let mut planned = false;
        let Plan { owners, kinds, raw_kinds, steps, clip_steps, .. } = match self.plan.take() {
            Some(plan) if plan.valid && plan.revision == revision => plan,
            // A list read again whose commands are the same boxes' and kinds' as the plan's, and no batch that may reorder
            // the page since (a transformation only turning, a hover's colour): the plan holds (the C# host's a0c04e7e:
            // the cheatsheet's spinners planned the whole page every frame). Its fonts are those of the list read now.
            Some(plan) if plan.valid && plan.order == order && self.same_shape(&commands, &plan) => {
                self.report_fonts(host, &commands, &plan.owners);
                Plan { valid: true, revision, ..plan }
            }
            prev => {
                let mut owners = prev.as_ref().map_or(0, |p| p.owners.capacity());
                let _ = &mut owners;
                let (mut owners, mut kinds, mut raw_kinds, mut steps) = match prev {
                    Some(mut p) => {
                        p.owners.clear();
                        p.kinds.clear();
                        p.raw_kinds.clear();
                        p.steps.clear();
                        (p.owners, p.kinds, p.raw_kinds, p.steps)
                    }
                    None => (
                        Vec::with_capacity(commands.len()),
                        Vec::with_capacity(commands.len()),
                        Vec::with_capacity(commands.len()),
                        Vec::with_capacity(commands.len() + 16),
                    ),
                };
                owners.extend(commands.iter().map(|c| self.doc.node_of(c.node)));
                raw_kinds.extend(commands.iter().map(|c| c.kind));
                kinds.extend(raw_kinds.iter().map(|&k| k.min(255) as u8));
                let planning = Instant::now();
                planned = true;
                self.isolate_blends();
                if let Some(store) = self.initial_plan.take() {
                    paint_order::first_plan(&store, &self.page, &owners, &raw_kinds, &self.motion_core_transformed, &mut steps);
                } else {
                    paint_order::plan_into(&self.page, &owners, &raw_kinds, &self.motion_core_transformed, &mut steps);
                }
                (self.plans, self.plans_ms) = (self.plans + 1, self.plans_ms + planning.elapsed().as_secs_f64() * 1000.0);
                self.report_fonts(host, &commands, &owners);
                let clip_steps = paint_order::clip_steps(&steps, &raw_kinds, &owners);
                Plan { valid: true, revision, order, owners, kinds, raw_kinds, steps, clip_steps }
            }
        };
        // The image trace's account of each picture a node names (`trace_named`).
        if crate::images::trace_images() {
            self.trace_named(&commands, &owners);
        }
        // text-overflow: ellipsis: each ellipsizing block's line ends, by baseline (the C# host's EllipsisCut, 6453d461).
        self.ellipsis_lines.clear();
        self.ellipsis_clips.clear();
        // (Such a block clips: only the clips' boxes are asked, not the page's nodes, each a miss of the cache.)
        let ellipsizes = |k: usize| owners[k].is_some_and(|o| self.page.nodes.get(o).is_some_and(|n| n.text_overflow));
        if (0..commands.len()).any(|k| raw_kinds[k] == core::PAINT_PUSH_CLIP && ellipsizes(k)) {
            for (k, c) in commands.iter().enumerate() {
                // The block's clip, where it is painted: under a scale the core bakes in, its box is not (`ellipsis_cut`).
                if c.kind == core::PAINT_PUSH_CLIP
                    && let Some(o) = owners[k]
                    && self.page.nodes.get(o).is_some_and(|n| n.text_overflow)
                {
                    self.ellipsis_clips.entry(o).or_insert((c.rect.x, c.rect.width));
                    continue;
                }
                if c.kind != core::PAINT_TEXT {
                    continue;
                }
                if let Some(block) = self.ellipsis_block(owners[k]) {
                    let known = self.ellipsis_lines.entry((block, c.baseline.to_bits())).or_insert((f32::MAX, f32::MIN));
                    *known = (known.0.min(c.rect.x), known.1.max(c.rect.x + c.rect.width));
                }
            }
        }
        // What is drawn: the commands in the window (and a margin), the clips all kept. (A page drawn to be held: further
        // above and below.)
        let (above, below) = self.hold.as_ref().map_or((CULL_MARGIN, CULL_MARGIN), |h| (h.above + CULL_MARGIN, h.below + CULL_MARGIN));
        let shown = |r: &Rect| {
            r.y + r.h >= bounds.y - above
                && r.y <= bounds.y + bounds.h + below
                && r.x + r.w >= bounds.x - CULL_MARGIN
                && r.x <= bounds.x + bounds.w + CULL_MARGIN
        };
        // The glyphs of a list planned now that this frame draws: a page's first picture has some hundreds of them, drawn
        // on several cores rather than one after the other as the texts below come to them.
        if planned {
            for (c, &owner) in commands.iter().zip(&owners) {
                if c.kind != core::PAINT_TEXT || c.font_size <= 0.0 {
                    continue;
                }
                let rect = Rect::new(bounds.x + c.rect.x, bounds.y + c.rect.y + self.shift(owner), c.rect.width, c.rect.height);
                let Some(node) = owner.filter(|_| shown(&rect)).and_then(|n| self.page.nodes.get(n)) else { continue };
                let (face, smooth) = (node.text_style.face.clone(), !node.text_style.unsmoothed);
                let file = self.font_file(&face);
                let size = text_size(self.doc.font_size_of(c.font), c.font_size as f64, self.doc.measured_screen());
                host.text_ahead(&file, size, self.doc.glyphs_of(c), bounds.x + self.field_offset(owner), smooth);
            }
            host.draw_texts_ahead();
        }
        // Boxes seen in depth: those of a 3D rendering context from the farthest to the nearest (`planes`), as they lie now.
        let deep = if self.doc.is_deep() { crate::planes::sorted(&steps, &commands) } else { None };
        if deep.is_some() || !self.planes.is_empty() {
            let page = &self.page;
            self.planes = deep.as_ref().map(|d| crate::planes::Planes::of(d, &owners, |n| page.subtree_end(n))).unwrap_or_default();
        }
        let deep_clips = deep.as_ref().map(|d| paint_order::clip_steps(&d.steps, &raw_kinds, &owners));
        let (drawn_steps, clip_ends) = match (&deep, &deep_clips) {
            (Some(d), Some(clips)) => (&d.steps, clips),
            _ => (&steps, &clip_steps),
        };
        // The planes pushed: how many matrices were, the first one of the context each is in, and what that one is in.
        let mut planes: Vec<(usize, usize, u32)> = Vec::new();
        let (mut clips, mut matrices, mut layers) = (0usize, 0usize, 0usize);
        // For each clip pushed, whether it is a rounded one (its corners' mask opened as what is drawn reaches them).
        let mut clip_masks: Vec<ClipMask> = Vec::new();
        // How many layers each open box pushed (two for a clip-path: its mask layer, then the box inside it).
        let mut layer_pushes: Vec<usize> = Vec::new();
        // Magnified by a pinch, the host draws the list that much larger: text and images are made for the pixels they
        // will cover once the fingers lifted (sharp, as a browser's), for those before while they move (`raster_scale`).
        let scale = pixel_scale * self.pinch.raster_scale();
        let first_matrix = list.matrices.len();
        // Scrolled sideways: what scrolls is moved left once drawn, on whole device pixels; what is fixed in the window
        // (and the window's own box, the scrollbar) stays (`Aside`).
        let sideways = if self.holds_scroll() { round(self.scroll_x * scale) / scale } else { 0.0 };
        let (first_item, first_clip) = (list.items.len(), list.clips.len());
        let mut aside = Aside { by: sideways, first: (first_item, first_clip), ..Aside::default() };
        if sideways != 0.0 {
            aside.around.extend(list.move_clip(sideways));
        }
        self.box_geometry.clear();
        self.begin_apart(list, bounds, &mut aside);
        // Each scrolling box's bars where its clip closes for the last time: over the positioned boxes it clips too.
        let mut clip_commands = std::mem::take(&mut self.clip_commands);
        clip_commands.clear();
        let mut next = 0;
        while let Some(&step) = drawn_steps.get(next) {
            let k = next;
            next += 1;
            // A box faded as a whole (its group opacity): what it draws, one picture at its opacity.
            if let Some(faded) = step.layer {
                self.mark_held(list, Some(faded));
                if step.layer_end {
                    for _ in 0..layer_pushes.pop().unwrap_or(1) {
                        if layers > 0 {
                            list.pop_layer();
                            layers -= 1;
                        }
                    }
                    self.turn_apart(list, faded, true, matrices, bounds, &mut aside);
                } else {
                    self.turn_apart(list, faded, false, matrices, bounds, &mut aside);
                    let node = &self.page.nodes[faded];
                    if !node.has_effects() {
                        // (What blends in it, two pictures of a view transition too, blends in a picture of its own.)
                        if node.isolated {
                            list.push_isolated_layer(1.0, None);
                            layers += 1;
                        }
                        layer_pushes.push(usize::from(node.isolated));
                        continue;
                    }
                    let (alpha, filter, blend) = (node.group_opacity.unwrap_or(1.0) as f32, node.filter.clone(), node.blend);
                    let (shape, backdrop) = (node.clip_path.clone(), node.backdrop.clone());
                    let border_shape = node.border_shape.clone().filter(|shape| !shape.is_corners());
                    let laid = self.settled_box(faded).map(|b| {
                        Rect::new(bounds.x + b.x as f32, bounds.y + b.y as f32 + self.shift(Some(faded)), b.width as f32, b.height as f32)
                    });
                    if traces_layers() {
                        let n = &self.page.nodes[faded];
                        eprintln!(
                            "[layer] node {faded} <{}> name {:?} label {:?} box {:?} alpha {:?} filter {} clip-path {} blend {} backdrop {}",
                            n.tag.as_deref().unwrap_or("?"), n.name, n.label,
                            laid.map(|b| (b.w, b.h)), n.group_opacity,
                            n.filter.is_some(), n.clip_path.is_some(), n.blend, n.backdrop.is_some()
                        );
                    }
                    // Where the box is drawn: one moved or scaled by a transform (no matrix pushed: the core moves its commands)
                    // is cut there, not where its layout put it.
                    let drawn_box = laid.filter(|_| shape.is_some() || border_shape.is_some()).map(|laid| {
                        let drawn = if matrices > 0 { None } else { self.drawn_offset(faded) };
                        drawn.map_or(laid, |(x, y, w, h)| Rect::new(bounds.x + x, bounds.y + y + self.shift(Some(faded)), w, h))
                    });
                    if let (Some(shape), Some(clip_box), Some(laid)) = (shape, drawn_box, laid) {
                        // A clip-path: the box, and all it holds, one picture (an isolated layer) seen only through the
                        // shape's coverage in its border box (a mask layer around it; the C# host's 9f49e900).
                        list.push_mask_layer();
                        self.paint_clip_shape(host, list, faded, &shape, clip_box, (laid.w, laid.h), scale);
                        list.begin_masked_content();
                        list.push_isolated_layer(alpha, filter.as_ref());
                        layers += 2;
                        layer_pushes.push(2);
                    } else if let (Some(shape), Some(clip_box)) = (border_shape, drawn_box) {
                        // A border-shape: its outer shadows cast by the shape, under it (CSS Borders 4 §7.5.2); then the
                        // box, and all it holds, seen only through the shape and its stroke (its background fills the
                        // shape, its content is cut by it; §7.5.3), as a clip-path.
                        self.paint_shape_shadows(host, list, faded, &shape, clip_box, scale, false);
                        list.push_mask_layer();
                        self.paint_border_shape(host, list, faded, &shape, clip_box, scale, false);
                        list.begin_masked_content();
                        list.push_isolated_layer(alpha, filter.as_ref());
                        layers += 2;
                        layer_pushes.push(2);
                    } else if let (true, Some(laid)) = (self.page.nodes[faded].masks_all(), laid) {
                        // A mask over more than its background: the box, and all it holds, one picture seen through it.
                        // Where the box is drawn, as its backdrop's below.
                        let drawn = if matrices > 0 { None } else { self.drawn_offset(faded) };
                        let at = drawn.map_or(laid, |(x, y, w, h)| Rect::new(bounds.x + x, bounds.y + y + self.shift(Some(faded)), w, h));
                        let at = if matrices > 0 { at } else { snap(at, scale) };
                        let radii = {
                            let node = &self.page.nodes[faded];
                            if node.radii_have_percent() { node.radii_in(at.w as f64, at.h as f64) } else { node.style.radii() }
                        };
                        let oval = self.oval_corners(list, Some(faded), at.w as f64, at.h as f64);
                        list.push_mask_layer();
                        self.paint_mask(host, list, faded, at, std::array::from_fn(|i| radii[i] as f32), oval, scale);
                        list.begin_masked_content();
                        list.push_isolated_layer(alpha, filter.as_ref());
                        layers += 2;
                        layer_pushes.push(2);
                    } else if blend != 0 {
                        // A mix-blend-mode: the box, and all it holds, one picture blended with what is under it (75fb4adb).
                        list.push_blend_layer(alpha, filter.as_ref(), blend);
                        layers += 1;
                        layer_pushes.push(1);
                    } else {
                        list.push_layer_filtered(alpha, filter.as_ref());
                        layers += 1;
                        layer_pushes.push(1);
                    }
                    // A backdrop-filter: what is under its border box, filtered, the first thing in its layer (its corners
                    // rounded as its own; db85b9ba). Where the box is drawn: a translated or scaled box (no matrix pushed, the
                    // core moves its commands) has its backdrop under its drawn box, not where its layout put it
                    // (parite-web); a turned one's matrix is the list's already.
                    if let (Some(_), Some(laid)) = (backdrop, laid) {
                        // (Under a matrix, the box is placed by it: as laid out.)
                        let drawn = if matrices > 0 { None } else { self.drawn_offset(faded) };
                        let under = drawn.map_or(laid, |(x, y, w, h)| Rect::new(bounds.x + x, bounds.y + y + self.shift(Some(faded)), w, h));
                        self.add_node_backdrop(list, faded, under);
                    }
                }
                continue;
            }
            if step.pop {
                if clips > 0 {
                    self.mark_held(list, clip_commands.last().and_then(|&c| owners[c]));
                    // A scrolling box's bars inside its own clip, before it closes (`bars_at_close`).
                    let (items_before, clips_before) = (list.items.len(), list.clips.len());
                    let closing = clip_commands.last().copied();
                    if let Some(n) = self.bars_at_close(host, list, closing, clip_ends[k].last, &owners, scale)
                        && sideways != 0.0
                        && self.is_fixed(n)
                    {
                        aside.still.push((items_before, list.items.len(), clips_before, list.clips.len()));
                    }
                    close_clip(list, &mut clip_masks);
                    clips -= 1;
                    clip_commands.pop();
                }
                continue;
            }
            let c = &commands[step.command];
            let owner = owners[step.command];
            list.mark_owner(owner);
            self.mark_held(list, owner);
            let dy = self.shift(owner);
            // A rotated, skewed or flipped box (document ABI 37): what follows drawn through its matrix, which maps the page
            // as laid out to where it is drawn; about the view's origin and the page's scroll, as the rectangles are.
            if c.kind == core::PAINT_PUSH_TRANSFORM && !step.clip {
                let (a, b, cc, d, e, f) = (c.radii[0], c.radii[1], c.radii[2], c.radii[3], c.rect.x, c.rect.y);
                let (ox, oy) = (bounds.x, bounds.y + dy);
                if c.flags & core::PAINT_PLANE != 0 {
                    // Its map is from what its context is in, not from the planes of it pushed around it.
                    let first = deep.as_ref().map_or(step.command, |d| d.first(step.command));
                    let around = planes.iter().rev().find(|p| p.1 == first).map_or(list.matrix_now(), |p| p.2);
                    let middle = owner.and_then(|n| self.doc.box_of(n)).map_or((ox, oy), |b| {
                        (ox + (b.x + b.width / 2.0) as f32, oy + (b.y + b.height / 2.0) as f32)
                    });
                    planes.push((matrices, first, around));
                    list.push_plane(&crate::planes::map_of(c, (ox, oy)), around, middle);
                    matrices += 1;
                    continue;
                }
                let m = crate::draw::multiply(&crate::draw::multiply(&[1.0, 0.0, 0.0, 1.0, -ox, -oy], &[a, b, cc, d, e, f]), &[1.0, 0.0, 0.0, 1.0, ox, oy]);
                list.push_matrix(m);
                matrices += 1;
                continue;
            }
            if c.kind == core::PAINT_POP_TRANSFORM && !step.clip {
                if matrices > 0 {
                    list.pop_matrix();
                    matrices -= 1;
                    if planes.last().is_some_and(|p| p.0 == matrices) {
                        planes.pop();
                    }
                }
                continue;
            }
            let mut rect = Rect::new(bounds.x + c.rect.x, bounds.y + c.rect.y + dy, c.rect.width, c.rect.height);
            // Offset the fieldset before snapping its edges. Two half-pixel
            // offsets can otherwise turn a one-pixel border into two faint lines.
            let mut legend_gap = None;
            if matches!(c.kind, core::PAINT_FILL | core::PAINT_BORDER)
                && let Some((frame, gap)) = owner.and_then(|n| self.fieldset_frame(n, rect))
            {
                rect = frame;
                legend_gap = Some(if matrices == 0 { snap(gap, scale) } else { gap });
            }
            // A list item's marker keeps its place between pixels (a circle's ring stroked about its square's edge, as
            // Chromium), but one that is a gradient, a picture as another.
            let marker = owner.is_some_and(|n| {
                self.page.nodes.get(n).is_some_and(|node| {
                    node.name.as_deref() == Some("::marker") && !node.background.as_ref().is_some_and(|b| lilyframe_compiler::gradient::is_gradient(&b.address))
                })
            });
            if (step.clip || matches!(c.kind, core::PAINT_FILL | core::PAINT_BORDER | core::PAINT_COLUMN_RULE)) && matrices == 0 && !marker {
                let raw = rect;
                rect = snap(rect, scale);
                // A box with a picture shrunk under half a pixel by a scale keeps its size: snapped to nothing, its picture
                // went with it (Tadpole's wires, an svg of 1×1 px whose overflow is visible, vanished below a 50 % zoom).
                if c.kind == core::PAINT_FILL
                    && (rect.w <= 0.0 || rect.h <= 0.0)
                    && raw.w > 0.0
                    && raw.h > 0.0
                    && owner.is_some_and(|n| self.page.nodes[n].image.is_some())
                {
                    rect = Rect::new(rect.x, rect.y, raw.w, raw.h);
                }
            }
            let windows = sideways != 0.0 && owner.is_none_or(|n| n == self.page.root());
            let fixed_here = windows || sideways != 0.0 && owner.is_some_and(|n| self.is_fixed(n));
            list.clip_for(&aside.around, fixed_here);
            let (items_before, clips_before) = (list.items.len(), list.clips.len());
            // A clip far from all that shows (a row of a list scrolled away, its picture's rounded corners): nothing it
            // holds can be seen, all passed over to where it closes. (As `shown`, a margin kept for the pictures about
            // to come in.)
            if (step.clip || c.kind == core::PAINT_PUSH_CLIP)
                && matrices == 0
                && sideways == 0.0
                && clip_ends[k].closed_at != paint_order::ClipStep::NONE
                && !(shown(&rect) && list.reaches(rect, CULL_MARGIN, (above, below)))
            {
                if !step.clip && let Some(n) = owner.filter(|&n| self.user_scrolls(n)) {
                    self.scrollports.insert(n, (rect, rect));
                }
                let closed = clip_ends[k].closed_at as usize;
                if self.ahead.looks() {
                    let walk = ahead::Walk { steps: drawn_steps, ends: clip_ends, commands: &commands, owners: &owners };
                    self.note_clip_ahead(&walk, &clip_commands, scale, k, closed);
                }
                next = closed + 1;
                continue;
            }
            if step.clip {
                let masked = self.push_clip_shaped(host, list, c, owner, rect, matrices == 0, scale);
                clip_masks.push(masked);
                clip_commands.push(step.command);
                clips += 1;
                if fixed_here {
                    aside.still.push((items_before, list.items.len(), clips_before, list.clips.len()));
                }
                if windows {
                    aside.around.extend(list.move_clip(sideways));
                }
                continue;
            }
            let mut seen = if sideways != 0.0 && !fixed_here { Rect::new(rect.x - sideways, rect.y, rect.w, rect.h) } else { rect };
            // The window and its margin where this command's rectangles are (moved by the sideways scroll): what a dashed
            // or dotted side draws of itself (security audit E1). Inside a transformation, None: drawn whole, capped.
            let view = (matrices == 0).then(|| {
                let shift = rect.x - seen.x;
                Rect::new(bounds.x - CULL_MARGIN + shift, bounds.y - above, bounds.w + 2.0 * CULL_MARGIN, bounds.h + above + below)
            });
            list.seen = view;
            // A box with shadows can show from further away (256 px, as the C# host's InView).
            if c.kind == core::PAINT_FILL && owner.is_some_and(|n| self.page.nodes[n].shadows.is_some()) {
                const SHADOW_REACH: f32 = 256.0 - CULL_MARGIN;
                seen = Rect::new(seen.x - SHADOW_REACH, seen.y - SHADOW_REACH, seen.w + 2.0 * SHADOW_REACH, seen.h + 2.0 * SHADOW_REACH);
            }
            match c.kind {
                // Inside a transformation the rectangles are not where they are drawn: all of them are drawn.
                core::PAINT_FILL | core::PAINT_BORDER | core::PAINT_TEXT if matrices == 0 && !shown(&seen) => {
                    if c.kind == core::PAINT_FILL && self.ahead.looks() && sideways == 0.0 {
                        let walk = ahead::Walk { steps: drawn_steps, ends: clip_ends, commands: &commands, owners: &owners };
                        self.note_ahead(step.command, owner, rect, |view| view.clip_of(&walk, &clip_commands));
                    }
                }
                // The corners of a corner-shape: the box's shadows, then its background and its picture seen through them.
                core::PAINT_FILL if owner.is_some_and(|n| self.has_shaped_corners(n)) => {
                    if let Some((n, shape)) = owner.and_then(|n| Some((n, self.page.nodes[n].border_shape.clone()?))) {
                        self.paint_shape_shadows(host, list, n, &shape, rect, scale, false);
                        list.push_mask_layer();
                        self.paint_border_shape(host, list, n, &shape, rect, scale, false);
                        list.begin_masked_content();
                        list.push_isolated_layer(1.0, None);
                        self.paint_fill(host, list, c, owner, rect, scale, view, &commands);
                        list.pop_layer();
                        list.pop_layer();
                    }
                }
                core::PAINT_FILL => {
                    self.paint_fill(host, list, c, owner, rect, scale, view, &commands);
                    if let Some(n) = owner.filter(|&n| self.page.nodes[n].gap_rules.as_deref().is_some_and(|rules| rules.gap.is_none())) {
                        let whole = Rect::new(bounds.x + c.rect.x, bounds.y + c.rect.y + dy, c.rect.width, c.rect.height);
                        self.paint_gap_rules(list, n, whole, matrices == 0, scale, view);
                    }
                }
                // A border-shape's border: the shape's stroke instead of the box's sides (CSS Borders 4 §7.2).
                core::PAINT_BORDER if owner.is_some_and(|n| self.page.nodes[n].border_shape.is_some()) => {
                    if let Some(shape) = owner.and_then(|n| self.page.nodes[n].border_shape.clone()) {
                        self.paint_border_shape(host, list, owner.unwrap_or(0), &shape, rect, scale, true);
                    }
                }
                // A border-image in place of the border's styles, which show while its picture is not there (CSS
                // Backgrounds 3 §6.1).
                core::PAINT_BORDER
                    if owner.and_then(|n| self.page.nodes[n].border_image.as_deref()).is_some_and(|b| {
                        lilyframe_compiler::gradient::is_gradient(&b.image.address) || host.has_image(&b.image.address)
                    }) =>
                {
                    if let Some(n) = owner {
                        self.paint_border_image(host, list, n, rect, c.border, scale);
                    }
                }
                core::PAINT_BORDER => {
                    if let Some(gap) = legend_gap {
                        for clip in fieldset_clips(rect, gap) {
                            if clip.w > 0.0 && clip.h > 0.0 {
                                list.push_clip(clip);
                                self.paint_border(host, list, c, owner, rect, scale, view);
                                list.pop_clip();
                            }
                        }
                    } else {
                        self.paint_border(host, list, c, owner, rect, scale, view);
                    }
                }
                core::PAINT_TEXT => {
                    // A single-line field's text, and its selection, within the field (`field_text_clip`).
                    let clip = self.field_text_clip(owner, c);
                    if let Some(clip) = clip {
                        list.push_clip(clip);
                    }
                    if let Some((n, inset)) = owner.and_then(|n| Some((n, *self.page.nodes[n].text_style.inset.as_deref()?))) {
                        let is_text = |c: &&core::PaintCommand| c.kind == core::PAINT_TEXT && c.font_size > 0.0;
                        // The first of its own text's lines and the last; with `each`, those of the box's on every line.
                        let of = std::iter::successors(Some(n), |&n| self.page.nodes[n].parent).nth(usize::from(inset.up)).unwrap_or(n);
                        let within = of..=self.page.subtree_end(of);
                        let on_it = |found: &core::PaintCommand| (found.baseline - c.baseline).abs() < 1.0 && self.doc.node_of(found.node).is_some_and(|n| within.contains(&n));
                        let same = |found: Option<&core::PaintCommand>| found.is_some_and(|found| if inset.each { on_it(found) } else { found.node == c.node });
                        let ends = [!same(commands[..step.command].iter().rev().find(is_text)), !same(commands[step.command + 1..].iter().find(is_text))];
                        // (How wide the box's lines are together, or that one, where a share of it is cut.)
                        let mut whole = 0.0;
                        if inset.cut.iter().flatten().any(|part| part[1] != 0.0) {
                            let of_it = |c: &&core::PaintCommand| if inset.each { on_it(c) } else { self.doc.node_of(c.node).is_some_and(|n| within.contains(&n)) };
                            whole = commands.iter().filter(is_text).filter(of_it).map(|c| c.rect.width).sum();
                        }
                        self.line_ends = (ends, whole);
                    }
                    self.paint_glyphs(host, list, c, owner, dy, step.command, false);
                    if clip.is_some() {
                        list.pop_clip();
                    }
                }
                // A rule between two columns (document ABI 44), right after its container's background and border.
                // (Those of a list, or with rows: all of them at the first.)
                core::PAINT_COLUMN_RULE if owner.is_some_and(|n| self.page.nodes[n].gap_rules.is_some()) => {
                    let of_it = |k: usize| commands.get(k).is_some_and(|o| o.kind == c.kind && o.node == c.node);
                    if let Some(n) = owner.filter(|_| step.command == 0 || !of_it(step.command - 1)) {
                        let (dx, dy) = (bounds.x, bounds.y + dy);
                        let plain: Vec<Rect> = (step.command..).take_while(|&k| of_it(k)).map(|k| &commands[k].rect).map(|r| Rect::new(dx + r.x, dy + r.y, r.width, r.height)).collect();
                        self.paint_gaps_of_columns(list, n, &plain, matrices == 0, scale, view);
                    }
                }
                core::PAINT_COLUMN_RULE => paint_column_rule(list, c.rgba, c.content, rect, true, view),
                // Its outline, where Chromium paints it (document ABI 43): `rect` is its border box as drawn.
                core::PAINT_OUTLINE => {
                    if let Some(n) = owner {
                        self.paint_outline(list, n, rect, scale, view);
                    }
                }
                core::PAINT_PUSH_CLIP => {
                    let masked = self.push_clip_shaped(host, list, c, owner, rect, matrices == 0, scale);
                    clip_masks.push(masked);
                    clip_commands.push(step.command);
                    clips += 1;
                    // A box that scrolls: its scrollport, where its bars go once its content is drawn.
                    if let Some(n) = owner.filter(|&n| self.user_scrolls(n)) {
                        self.scrollports.insert(n, (rect, seen));
                    }
                }
                core::PAINT_POP_CLIP if clips > 0 => {
                    self.bars_at_close(host, list, clip_commands.last().copied(), clip_ends[k].last, &owners, scale);
                    close_clip(list, &mut clip_masks);
                    clips -= 1;
                    clip_commands.pop();
                }
                _ => {}
            }
            if fixed_here {
                aside.still.push((items_before, list.items.len(), clips_before, list.clips.len()));
            }
            if windows && c.kind == core::PAINT_PUSH_CLIP {
                aside.around.extend(list.move_clip(sideways));
            }
        }
        for _ in 0..clips {
            close_clip(list, &mut clip_masks);
        }
        self.clip_commands = clip_commands;
        list.seen = None;
        for _ in 0..matrices {
            list.pop_matrix();
        }
        for _ in 0..layers {
            list.pop_layer();
        }
        list.close_masks();
        self.end_apart(list, &mut aside);
        self.ready_ahead(host, list, &owners, &commands, scale);
        self.doc.paint = commands;
        self.plan = Some(Plan { valid: true, revision, order, owners, kinds, raw_kinds, steps, clip_steps });
        list.mark_owner(None);
        self.mark_held(list, self.editing);
        list.clip_for(&aside.around, false);
        self.paint_caret(list, scale);
        self.mark_held(list, None);
        let (bar_items, bar_clips) = (list.items.len(), list.clips.len());
        list.clip_for(&aside.around, true);
        if let Some(h) = self.hold.as_mut() {
            h.mark(list, crate::held::Part::Bar);
        }
        self.paint_scrollbar(host, list, scale);
        self.mark_held(list, None);
        list.clip_for(&aside.around, false);
        let (bar_items_end, bar_clips_end) = (list.items.len(), list.clips.len());
        if let Some(h) = self.hold.as_mut() {
            h.bar = (bar_items, bar_items_end);
        }
        if sideways != 0.0 {
            aside.still.push((bar_items, bar_items_end, bar_clips, bar_clips_end));
        }
        self.paint_outlines(list, scale);
        // A page without states of its own: the host's ring on what the keyboard focused.
        if !(self.options.states && self.page.has_states) {
            let (focused, visible) = self.doc.focused();
            if let Some(f) = focused.filter(|_| visible) {
                self.mark_held(list, Some(f));
                let node = &self.page.nodes[f];
                if node.field.is_none()
                    && node.control == Control::None
                    && node.outline.is_none()
                    && let Some(b) = self.settled_box(f)
                {
                    const GAP: f32 = 2.0;
                    const WIDTH: f32 = 2.0;
                    let ring = Rect::new(
                        bounds.x + b.x as f32 - GAP - WIDTH,
                        bounds.y + b.y as f32 + self.shift(Some(f)) - GAP - WIDTH,
                        b.width as f32 + 2.0 * (GAP + WIDTH),
                        b.height as f32 + 2.0 * (GAP + WIDTH),
                    );
                    let radius = node.corner_radius.max(node.style.radii()[0] as f32);
                    list.ring(ring, self.options.focus_ring_rgba, WIDTH, if radius > 0.0 { radius + GAP + WIDTH } else { 0.0 });
                }
            }
        }
        // An open date picker over everything.
        self.mark_held(list, None);
        let (picker_items, picker_clips) = (list.items.len(), list.clips.len());
        list.clip_for(&aside.around, true);
        self.paint_date_picker(host, list, scale);
        if sideways != 0.0 {
            // (It is where it shows: it keeps to the window.)
            aside.still.push((picker_items, list.items.len(), picker_clips, list.clips.len()));
            std::mem::take(&mut aside).moved(list);
        }
        // Magnified by a pinch: what the page drew moves by the part shown's corner (the host draws the list the
        // magnification larger, from the window's corner), what is drawn through a matrix by its matrix; the window's
        // bars stay where they are (drawn at their own size, see paint_scrollbar).
        if self.pinch.magnified() {
            let (s, (ox, oy)) = (self.pinch.scale(), self.pinch.offset());
            // On whole device pixels (`scale` of them a page unit here): the glyphs the host snapped to its grid land on
            // the screen's pixels (less than a pixel from the exact corner, which the pointer reads).
            let device = |t: f32| round(t * scale) / scale;
            let (tx, ty) = (device(bounds.x * (1.0 - 1.0 / s) + ox / self.zoom), device(bounds.y * (1.0 - 1.0 / s) + oy / self.zoom));
            let mut shifted_shape = vec![false; list.shapes.len()];
            for (i, item) in list.items.iter_mut().enumerate().skip(first_item) {
                if item.matrix == 0 && !(bar_items..bar_items_end).contains(&i) {
                    (item.rect.x, item.rect.y) = (item.rect.x - tx, item.rect.y - ty);
                    if item.kind == crate::draw::ItemKind::Shape
                        && let Some(idx) = (item.texture as usize).checked_sub(1)
                        && idx < shifted_shape.len()
                        && !shifted_shape[idx]
                    {
                        shifted_shape[idx] = true;
                        let shape = &mut list.shapes[idx];
                        if shape.cut != [0.0; 4] {
                            (shape.cut[0], shape.cut[1]) = (shape.cut[0] - tx, shape.cut[1] - ty);
                        }
                        if !shape.image_rect.is_empty() {
                            (shape.image_rect.x, shape.image_rect.y) = (shape.image_rect.x - tx, shape.image_rect.y - ty);
                        }
                        if !shape.part.is_empty() {
                            (shape.part.x, shape.part.y) = (shape.part.x - tx, shape.part.y - ty);
                        }
                    }
                }
            }
            let end = list.matrices.len();
            crate::draw::move_matrices(&mut list.matrices, &mut list.tilts, first_matrix..end, (-tx, -ty));
            for (i, clip) in list.clips.iter_mut().enumerate().skip(first_clip) {
                if !(bar_clips..bar_clips_end).contains(&i) {
                    (clip.x, clip.y) = (clip.x - tx, clip.y - ty);
                    if let Some(round) = list.clip_rounds.get_mut(i) && round.is_round() {
                        (round.rect.x, round.rect.y) = (round.rect.x - tx, round.rect.y - ty);
                    }
                }
            }
        }
        // An app's window buttons on its Window Controls Overlay, over everything the page drew (not magnified).
        if let Some(app) = self.app_window.as_ref().filter(|_| !self.nested) {
            list.push_matrix([1.0, 0.0, 0.0, 1.0, bounds.x, bounds.y]);
            app.draw(list, bounds.w);
            list.pop_matrix();
        }
    }

    /// A leaf's line block when it ellipsizes: its nearest ancestor that is not an inline box (the C# host's
    /// EllipsisBlock).
    fn ellipsis_block(&self, leaf: Option<usize>) -> Option<usize> {
        let mut block = leaf.and_then(|l| self.page.nodes.get(l)).and_then(|n| n.parent);
        while let Some(b) = block {
            let n = &self.page.nodes[b];
            if n.text_overflow || n.style.display() != crate::style::DISPLAY_INLINE {
                break;
            }
            block = n.parent;
        }
        block.filter(|&b| self.page.nodes[b].text_overflow)
    }

    /// The x (in the view) past which a text run's glyphs give way to an ellipsis (CSS Overflow 4 §4, text-overflow): its
    /// line block's content edge less the ellipsis's width, when that block ellipsizes and the line, all of the block's
    /// runs on this baseline, passes the edge; and the node whose style the ellipsis takes (the block's own text leaf, else
    /// the run's). None otherwise (the C# host's EllipsisCut). In a right-to-left block (`direction: rtl`) the line ends
    /// at the left: the cut is the content's left edge plus the ellipsis's width, the glyphs that start before it give
    /// way, and the third value is that width (Blink: LineTruncator::TruncateLine walks the line from its end in its
    /// block's direction, PlaceEllipsisNextTo puts the ellipsis at `InlineOffset() - ellipsis_width_`,
    /// third_party/blink/renderer/core/layout/inline/line_truncator.cc).
    fn ellipsis_cut(&self, leaf: Option<usize>, c: &core::PaintCommand) -> Option<(f32, Option<usize>, Option<f32>)> {
        let block = self.ellipsis_block(leaf)?;
        let b = self.doc.box_of(block)?;
        let node = &self.page.nodes[block];
        let basis = node.parent.and_then(|p| self.doc.box_of(p)).map_or(b.width, |p| p.width);
        let padding_right = match node.style.padding()[2] {
            crate::style::Length::Percent(p) => p * basis / 100.0,
            crate::style::Length::Points(v) => v,
            crate::style::Length::Auto => 0.0,
        };
        let content_right = (b.x + b.width - node.style.border()[2] - padding_right) as f32;
        let rtl = node.style.text_direction_rtl();
        let content_left = match node.style.padding()[0] {
            crate::style::Length::Percent(p) => p * basis / 100.0,
            crate::style::Length::Points(v) => v,
            crate::style::Length::Auto => 0.0,
        };
        let content_left = (b.x + node.style.border()[0] + content_left) as f32;
        // The runs are where they are painted, the box where it is laid out: under a scale or a translation the core
        // bakes into the commands (an ancestor's `transform`, Tadpole's zoomed graph) they part, and a title that fits
        // was cut whole. The block's clip, painted, maps one onto the other.
        let mut sx = 1.0f32;
        let (content_left, content_right) = match self.ellipsis_clips.get(&block) {
            Some(&(clip_x, clip_w)) => {
                let left = (b.x + node.style.border()[0]) as f32;
                let width = (b.width - node.style.border()[0] - node.style.border()[2]) as f32;
                if width > 0.0 && clip_w > 0.0 {
                    sx = clip_w / width;
                }
                let at = |x: f32| clip_x + (x - left) * sx;
                (at(content_left), at(content_right))
            }
            None => (content_left, content_right),
        };
        let (line_left, line_right) = *self.ellipsis_lines.get(&(block, c.baseline.to_bits()))?;
        if if rtl { line_left >= content_left - 0.01 } else { line_right <= content_right + 0.01 } {
            return None;
        }
        // In the block's style: its own text's (a text leaf of its own), else this run's; its width as text is measured.
        let style = node.children.iter().copied().find(|&k| self.page.nodes[k].text.is_some()).or(leaf);
        let t = style.map(|s| &self.page.nodes[s].text_style);
        let dots = t
            .and_then(|t| lilyframe_compiler::site::text_width(&t.face, t.font_size, "\u{2026}"))
            .unwrap_or_else(|| t.map_or(16.0, |t| t.font_size));
        let dots = dots * f64::from(sx);
        if rtl {
            return Some((self.bounds.x + content_left + dots as f32, style, Some(dots as f32)));
        }
        Some((self.bounds.x + content_right - dots as f32, style, None))
    }

    /// A clip-path's coverage drawn in `b` (logical pixels) as white, its alpha the coverage: the shape as an SVG image on
    /// the box's pixels (from the pixel its left and top edges fall in), rasterized at twice its size under a million
    /// pixels and averaged (the SVG renderer samples five times down each row), kept as a texture (the last 48). The C#
    /// host's LilyClipPainter (9f49e900). A rectangle, its corners round or not (`inset()`, which pages animate), is drawn
    /// as one, without an image.
    ///
    /// The box is `size` large, and drawn in `b`; the shape may go past it, and shows what overflows there.
    #[allow(clippy::too_many_arguments)]
    fn paint_clip_shape(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, shape: &lilyframe_compiler::clip_path::ClipPath, b: Rect, size: (f32, f32), scale: f32) {
        let (width, height) = (f64::from(size.0), f64::from(size.1));
        let (kx, ky) = (b.w / size.0, b.h / size.1);
        if !(kx > 0.0 && ky > 0.0 && kx.is_finite() && ky.is_finite()) {
            return;
        }
        let on_page = |[x0, y0, x1, y1]: [f64; 4]| Rect::new(b.x + x0 as f32 * kx, b.y + y0 as f32 * ky, (x1 - x0) as f32 * kx, (y1 - y0) as f32 * ky);
        if !list.has_matrix()
            && let Some((edges, rx, ry)) = shape.rectangle(width, height)
        {
            let at = on_page(edges);
            if at.w > 0.0 && at.h > 0.0 {
                list.rect_corners_xy(at, 0xFFFF_FFFF, rx.map(|r| r as f32 * kx), ry.map(|r| r as f32 * ky), scale);
            }
            return;
        }
        // (A circle and an ellipse as one shape too: one that grows had its image made again for each picture.)
        if !list.has_matrix()
            && list.fine_shapes
            && let Some(around) = shape.oval(width, height)
        {
            let at = on_page(around);
            if at.w > 0.0 && at.h > 0.0 {
                list.oval(at, 0xFFFF_FFFF);
            }
            return;
        }
        let path = || shape.outline(width, height).and_then(|d| lilyframe_svg::path_reach(&d)).map(|r| r.map(f64::from));
        let whole = on_page(shape.reach(width, height).or_else(path).unwrap_or([0.0, 0.0, width, height]));
        let mut area = whole;
        // One far larger than the window: what of it shows, and what a picture held to be scrolled shows past it.
        let window = self.bounds;
        if area.w * area.h > 4.0 * window.w * window.h {
            let (above, below) = self.hold.as_ref().map_or((0.0, 0.0), |h| (h.above, h.below));
            let around = if list.has_matrix() { window.w.max(window.h) } else { 64.0 };
            area = area.intersect(&Rect::new(window.x - around, window.y - around - above, window.w + 2.0 * around, window.h + 2.0 * around + above + below));
        }
        self.paint_shape(host, list, n, b, (area, whole), size, scale, 0xFFFF_FFFF, &|w, h, view| shape.svg(w, h, Some(view)));
    }

    /// A border-shape (CSS Borders 4 §7) in its border box `b`: its coverage, the shape filled and stroked, as a
    /// clip-path's (`stroke` false: what its element is drawn through), or its border, the shape's stroke in its colour.
    #[allow(clippy::too_many_arguments)]
    fn paint_border_shape(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, shape: &lilyframe_compiler::clip_path::BorderShape, b: Rect, scale: f32, stroke: bool) {
        if stroke && (shape.width <= 0.0 || shape.rgba & 0xFF == 0) {
            return;
        }
        let tint = if stroke { shape.rgba } else { 0xFFFF_FFFF };
        self.paint_shape(host, list, n, b, (b, b), (b.w, b.h), scale, tint, &|w, h, view| shape.svg(w, h, Some(view), stroke));
    }

    /// A border-shape's box-shadows (`inset` or outer ones) for its border box `b`: each one an SVG picture of the shape
    /// moved, grown or shrunk and blurred (`BorderShape::shadow_svg`), in the shadow's colour, the first on top.
    #[allow(clippy::too_many_arguments)]
    fn paint_shape_shadows(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, shape: &lilyframe_compiler::clip_path::BorderShape, b: Rect, scale: f32, inset: bool) {
        let Some(shadows) = self.page.nodes[n].shadows.clone() else { return };
        for sh in shadows.iter().rev().filter(|s| s.inset == inset) {
            let rgba = sh.rgba.unwrap_or(0x0000_00FF);
            if rgba & 0xFF == 0 {
                continue;
            }
            let m = (sh.blur.max(0.0) + sh.spread.max(0.0) + sh.x.abs().max(sh.y.abs()) + 1.0).ceil();
            if !m.is_finite() || m > 2048.0 {
                continue;
            }
            let mf = m as f32;
            let grown = Rect::new(b.x - mf, b.y - mf, b.w + 2.0 * mf, b.h + 2.0 * mf);
            let (x, y, blur, spread) = (sh.x, sh.y, sh.blur, sh.spread);
            self.paint_shape(host, list, n, grown, (grown, grown), (grown.w, grown.h), scale, rgba, &|w, h, view| {
                shape.shadow_svg(w - 2.0 * m, h - 2.0 * m, m, Some(view), x, y, blur, spread, inset)
            });
        }
    }

    /// An SVG image of a box of `n`, `size` large, drawn in `b` (`svg`, given the box's size and its view on the window's pixels),
    /// white, tinted by `tint`, as much of it as `area` holds, of the `whole` of it: rasterized as `paint_clip_shape` tells.
    ///
    /// Its raster is on the window's pixels, so another fraction of a pixel is another raster, and a page scrolled by its
    /// trackpad is at another one at each frame: the same shape was made and sent again each time, 21 MB of it for one larger
    /// than the window, and the last 48 kept. A large one is drawn in parts, its flat squares as rectangles and its outline alone
    /// as pixels (`plain::parts`: the same picture to the bit). A smaller one that moves (`size_moves`) keeps one raster, on its
    /// box's own pixels, drawn where the box is; and is on the window's again once it stands still.
    #[allow(clippy::too_many_arguments)]
    fn paint_shape(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, b: Rect, (area, whole): (Rect, Rect), size: (f32, f32), scale: f32, tint: u32, svg: &dyn Fn(f64, f64, (f64, f64, f64, f64)) -> String) {
        const LARGEST: f64 = 8192.0;
        if b.w <= 0.0 || b.h <= 0.0 || area.w <= 0.0 || area.h <= 0.0 || scale <= 0.0 {
            return;
        }
        let s = f64::from(scale);
        // In the box's own pixels: the raster starts a fraction of a pixel left of and above the area.
        let (kx, ky) = (s * f64::from(b.w / size.0), s * f64::from(b.h / size.1));
        let corner = (f64::from(b.x * scale), f64::from(b.y * scale));
        let drawn = |from: (f64, f64), wide: f64, high: f64| {
            let view = ((from.0 - corner.0) / kx, (from.1 - corner.1) / ky, wide / kx, high / ky);
            svg(f64::from(size.0), f64::from(size.1), view)
        };
        let mut from = (f64::from(area.x * scale).floor(), f64::from(area.y * scale).floor());
        let mut wide = f64::from(area.right() * scale).ceil() - from.0;
        let mut high = f64::from(area.bottom() * scale).ceil() - from.1;
        let fits = |wide: f64, high: f64| wide >= 1.0 && high >= 1.0 && wide <= LARGEST && high <= LARGEST;
        if !fits(wide, high) {
            return;
        }
        let name = shape_name(n, tint, &svg(f64::from(size.0), f64::from(size.1), (0.0, 0.0, 1.0, 1.0)));
        if wide * high > FINE_SHAPE && !list.has_matrix() && self.paint_shape_parts(host, list, name, drawn(from, wide, high), from, (wide as u32, high as u32), s, tint) {
            return;
        }
        if let Some(until) = self.size_moves(name, shape_phase(corner)) {
            // (What the window shows of a larger one, by steps of the box's own pixels: the same raster for a while.)
            const STEP: f64 = 512.0;
            let from_corner = |r: Rect| {
                [f64::from((r.x - b.x) * scale).floor(), f64::from((r.y - b.y) * scale).floor(), f64::from((r.right() - b.x) * scale).ceil(), f64::from((r.bottom() - b.y) * scale).ceil()]
            };
            let (mut part, all) = (from_corner(area), from_corner(whole));
            if area != whole {
                part = [(part[0] / STEP).floor() * STEP, (part[1] / STEP).floor() * STEP, (part[2] / STEP).ceil() * STEP, (part[3] / STEP).ceil() * STEP];
                part = [part[0].max(all[0]), part[1].max(all[1]), part[2].min(all[2]), part[3].min(all[3])];
            }
            if fits(part[2] - part[0], part[3] - part[1]) {
                (from, wide, high) = ((corner.0 + part[0], corner.1 + part[1]), part[2] - part[0], part[3] - part[1]);
                self.wake = Some(self.wake.map_or(until, |wake| wake.min(until)));
            }
        }
        let text = drawn(from, wide, high);
        let (w, h) = (wide as u32, high as u32);
        let texture = self.shape_texture(host, format!("clip-path:{w}x{h}:{text}"), w, h, &mut || {
            if crate::trace::enabled() {
                eprintln!("trace: shape made: {w}x{h} at {},{}{}: {}", b.x, b.y, if list.has_matrix() { " under a matrix" } else { "" }, text.chars().take(200).collect::<String>());
            }
            white_raster(&text, w, h)
        });
        if texture == 0 {
            return;
        }
        let r = Rect::new((from.0 / s) as f32, (from.1 / s) as f32, (wide / s) as f32, (high / s) as f32);
        list.image(texture, r, Rect::new(0.0, 0.0, 1.0, 1.0), tint);
    }

    /// The texture of a border's side cut aslant, kept with the last ones and with all those this frame or the last one drew.
    fn cut_side(&self, host: &mut dyn Host, side: paint::CutSide) -> u32 {
        const KEPT: usize = 64;
        let (key, (w, h), frame) = (side.key(), side.size(), self.frames);
        let texture = host.texture(&key, w, h, &mut || side.pixels());
        let mut kept = self.cut_sides.borrow_mut();
        let known = kept.iter().position(|(k, _)| *k == key).and_then(|at| kept.remove(at));
        kept.push_back((key, frame));
        while known.is_none() && kept.len() > KEPT && kept.front().is_some_and(|&(_, drawn)| drawn + 1 < frame) {
            if let Some((old, _)) = kept.pop_front() {
                host.forget_texture(&old);
            }
        }
        texture
    }

    /// The texture of a shape by its name, made when it is not there, and kept with the last ones and with all those this frame
    /// or the last one drew. (The oldest of 48 was let go of whenever another came: of 60 shapes, 12 in the frame that drew them.) The last
    /// ones, for so many pixels: a large shape is another at each step of a scroll, and the last 48 of froglet.run's were 36 MB, for as
    /// long as its page was open.
    fn shape_texture(&mut self, host: &mut dyn Host, key: String, w: u32, h: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        const KEPT: usize = 48;
        const MOST_PIXELS: u64 = 1 << 20;
        let texture = host.texture(&key, w, h, make);
        let frame = self.frames;
        let known = self.clip_textures.iter().position(|(k, ..)| *k == key).and_then(|at| self.clip_textures.remove(at));
        self.clip_textures.push_back((key, frame, u64::from(w) * u64::from(h)));
        if known.is_some() {
            return texture;
        }
        let mut pixels: u64 = self.clip_textures.iter().map(|t| t.2).sum();
        while (self.clip_textures.len() > KEPT || pixels > MOST_PIXELS) && self.clip_textures.front().is_some_and(|&(_, drawn, _)| drawn + 1 < frame) {
            if let Some((old, _, size)) = self.clip_textures.pop_front() {
                pixels -= size;
                host.forget_texture(&old);
            }
        }
        texture
    }

    /// The shape `name`, `text` as this frame has it, `size` pixels large from the window's pixel `from`, in parts; false when it
    /// is not mostly flat.
    #[allow(clippy::too_many_arguments)]
    fn paint_shape_parts(&mut self, host: &mut dyn Host, list: &mut DrawList, name: u64, text: String, from: (f64, f64), size: (u32, u32), scale: f64, tint: u32) -> bool {
        // (One a shape: a page at rest asks for the same at each frame, one that scrolls for the next.)
        const KEPT: usize = 8;
        let key = format!("clip-path parts:{}x{}:{text}", size.0, size.1);
        let known = self.shape_parts.iter().position(|p| p.name == name).map(|at| self.shape_parts.swap_remove(at));
        let shape = match known {
            // (Not mostly flat once: nor at the next step.)
            Some(known) if known.key == key || known.parts.is_none() => known,
            _ => {
                let parts = crate::svg::plain::parts(&text, size.0, size.1, 0.0, 0.0).filter(|parts| parts.flat.iter().all(|&(_, rgba)| rgba == 0xFFFF_FFFF));
                ShapeParts { name, key, parts }
            }
        };
        let shown = shape.parts.as_ref().is_some_and(|parts| {
            let texture = if parts.crossed.is_empty() { 0 } else { self.shape_texture(host, shape.key.clone(), parts.width, parts.height, &mut || parts.pixels.clone()) };
            if texture == 0 && !parts.crossed.is_empty() {
                return false;
            }
            let place = |[x, y, w, h]: [u32; 4]| {
                Rect::new(((from.0 + f64::from(x)) / scale) as f32, ((from.1 + f64::from(y)) / scale) as f32, (f64::from(w) / scale) as f32, (f64::from(h) / scale) as f32)
            };
            for &(r, _) in &parts.flat {
                list.rect(place(r), tint, 0.0, None);
            }
            let (tw, th) = (parts.width as f32, parts.height as f32);
            for &(r, [left, top]) in &parts.crossed {
                list.image(texture, place(r), Rect::new(left as f32 / tw, top as f32 / th, r[2] as f32 / tw, r[3] as f32 / th), tint);
            }
            true
        });
        if self.shape_parts.len() >= KEPT {
            self.shape_parts.remove(0);
        }
        self.shape_parts.push(shape);
        shown
    }

    /// A box's corner radii in its border box `rect` (top-left, top-right, bottom-right, bottom-left): its percentages
    /// resolved with its pixels when it has any, else the core's.
    fn corners(&self, c: &core::PaintCommand, owner: Option<usize>, rect: Rect) -> Corners {
        match owner {
            Some(n) if self.page.nodes[n].radii_have_percent() => {
                self.page.nodes[n].radii_in(rect.w as f64, rect.h as f64).map(|r| r as f32)
            }
            _ => c.radii,
        }
    }

    /// A node's border box where it is drawn (document ABI 46: moved and scaled by its and its ancestors' axis-aligned
    /// transformations), as `box_of`'s are given: `(x, y, width, height)` from the view's origin, before its shift.
    fn drawn_offset(&mut self, n: usize) -> Option<(f32, f32, f32, f32)> {
        let (b, _) = self.doc.read_box(n)?;
        let (x, y) = self.settled(n);
        Some(((b.drawn_x + x) as f32, (b.drawn_y + y) as f32, b.drawn_width as f32, b.drawn_height as f32))
    }

    /// A box's backdrop-filter (`DrawList::add_backdrop`): what is under `under`, its border box as laid out, through the
    /// matrix the list holds now (the box's own transform, pushed just before when it has one), filtered, its corners
    /// rounded as its own: circles, or with round shapes each corner's two radii (an ellipse for `border-radius: 50%`).
    fn add_node_backdrop(&self, list: &mut DrawList, faded: usize, under: Rect) {
        let node = &self.page.nodes[faded];
        let Some(backdrop) = node.backdrop.as_ref() else { return };
        let k = if node.radii_have_percent() { node.radii_in(under.w as f64, under.h as f64) } else { node.style.radii() };
        let (top, bottom) = (k[0] as f32, k[3] as f32);
        list.add_backdrop(under, &backdrop.filter, backdrop.opacity as f32, top, (bottom != top).then_some(bottom));
        if list.round_shapes {
            let (rx, ry) = node.radii_xy(under.w as f64, under.h as f64);
            list.round_last_backdrop(rx.map(|r| r as f32), ry.map(|r| r as f32));
        }
    }

    /// A box's corners as ellipses, each corner's horizontal and vertical radius in its border box of `width` by
    /// `height` (`Node::radii_xy`): when its radii have percentages (which the host resolves: `border-radius: 50%` of a
    /// box that is not square is an ellipse, as Edge draws it), the renderer draws shapes (they alone take two radii a
    /// corner), and they are not circles. None otherwise: `corners`, circular. Its shadows take the same ellipses
    /// (`shadow::paint_outer_xy`, `paint_inset_xy`).
    fn oval_corners(&self, list: &DrawList, owner: Option<usize>, width: f64, height: f64) -> Option<(Corners, Corners)> {
        let node = &self.page.nodes[owner?];
        if !list.round_shapes {
            return None;
        }
        let (rx, ry) = node.radii_xy(width, height);
        oval((rx.map(|r| r as f32), ry.map(|r| r as f32)))
    }

    /// A FILL, BORDER or PUSH_CLIP command's corners as ellipses: its box's percentages, which the host resolves
    /// (`oval_corners`, in a box of `width` by `height`), when it has any; else the core's two radii a corner (document
    /// ABI 45: `radii` across and `radii_y` down, from `border-radius: 40px / 20px`, fitted to the box and scaled with it
    /// already; a corner with a radius of zero either way is square). None for circles and without shapes, as
    /// `oval_corners`.
    fn command_oval(&self, list: &DrawList, c: &core::PaintCommand, owner: Option<usize>, width: f64, height: f64) -> Option<(Corners, Corners)> {
        if owner.is_some_and(|n| self.page.nodes.get(n).is_some_and(|node| node.radii_have_percent())) {
            return self.oval_corners(list, owner, width, height);
        }
        if !list.round_shapes {
            return None;
        }
        oval((c.radii, c.radii_y))
    }

    /// Whether the corners of `n` are those of a `corner-shape`.
    fn has_shaped_corners(&self, n: usize) -> bool {
        self.page.nodes[n].border_shape.as_deref().is_some_and(|shape| shape.is_corners())
    }

    /// `push_clip_rounded`, or the inside of a box's corners where a `corner-shape` gives them.
    #[allow(clippy::too_many_arguments)]
    fn push_clip_shaped(&mut self, host: &mut dyn Host, list: &mut DrawList, c: &core::PaintCommand, owner: Option<usize>, rect: Rect, straight: bool, scale: f32) -> ClipMask {
        let Some(n) = owner.filter(|&n| self.has_shaped_corners(n)) else {
            return if self.push_clip_rounded(list, c, owner, rect, straight, scale) { ClipMask::Rounded } else { ClipMask::None };
        };
        let node = &self.page.nodes[n];
        let Some(shape) = node.border_shape.clone() else { return ClipMask::None };
        let [left, top, right, bottom] = node.style.border().map(|w| w as f32);
        let border = Rect::new(rect.x - left, rect.y - top, rect.w + left + right, rect.h + top + bottom);
        list.push_clip(rect);
        list.push_mask_layer();
        self.paint_shape(host, list, n, border, (border, border), (border.w, border.h), scale, 0xFFFF_FFFF, &|w, h, view| shape.inner_svg(w, h, Some(view)));
        list.begin_masked_content();
        list.push_isolated_layer(1.0, None);
        ClipMask::Shaped
    }

    /// Pushes a clip command's clip (its padding box `rect`), its corners rounded when it has any (on whole device
    /// pixels where nothing turns it, so that its mask's parts meet without a seam); whether a mask layer was opened.
    fn push_clip_rounded(&self, list: &mut DrawList, c: &core::PaintCommand, owner: Option<usize>, rect: Rect, straight: bool, scale: f32) -> bool {
        // Elliptical corners: the border box's, each radius less the border beside it (the horizontal one) or above or
        // below it (the vertical one), as CSS shapes a padding box (Backgrounds 3 §5.2).
        if let Some(n) = owner
            && self.page.nodes[n].has_radii()
            && let Some(b) = self.doc.box_of(n)
            && let Some((rx, ry)) = self.oval_corners(list, owner, b.width, b.height)
        {
            let [left, top, right, bottom] = self.page.nodes[n].style.border().map(|w| w as f32);
            let (beside, above) = ([left, right, right, left], [top, top, bottom, bottom]);
            let inner_x: Corners = std::array::from_fn(|i| (rx[i] - beside[i]).max(0.0));
            let inner_y: Corners = std::array::from_fn(|i| (ry[i] - above[i]).max(0.0));
            if (0..4).any(|i| inner_x[i] > 0.0 && inner_y[i] > 0.0) {
                return list.push_rounded_clip_xy(if straight { snap(rect, scale) } else { rect }, inner_x, inner_y, scale);
            }
        }
        // (No percentage: the core's clip radii, each axis its own, exact since document ABI 45: the border box's less
        // the border beside, above or below. They may be longer than the clip's sides: the shape is the ellipse cut by
        // the box.)
        let percent = owner.is_some_and(|n| self.page.nodes.get(n).is_some_and(|node| node.radii_have_percent()));
        if !percent && let Some((rx, ry)) = self.command_oval(list, c, owner, rect.w as f64, rect.h as f64) {
            return list.push_rounded_clip_xy(if straight { snap(rect, scale) } else { rect }, rx, ry, scale);
        }
        let radii = self.clip_corners(c, owner);
        if !radii.iter().any(|&r| r > 0.0) {
            list.push_clip(rect);
            return false;
        }
        list.push_rounded_clip(if straight { snap(rect, scale) } else { rect }, radii, scale)
    }

    /// A clip's corners: its padding box's, each radius less the wider border beside it, as the core gives them; those of
    /// a box whose radii have percentages (which the core does not see) resolved in its border box first.
    fn clip_corners(&self, c: &core::PaintCommand, owner: Option<usize>) -> Corners {
        let Some(n) = owner.filter(|&n| self.page.nodes.get(n).is_some_and(|node| node.radii_have_percent())) else {
            return c.radii;
        };
        let Some(b) = self.doc.box_of(n) else { return c.radii };
        let k = self.page.nodes[n].radii_in(b.width, b.height);
        let [left, top, right, bottom] = self.page.nodes[n].style.border();
        let less = |r: f64, a: f64, b: f64| (r - a.max(b)).max(0.0) as f32;
        [less(k[0], left, top), less(k[1], right, top), less(k[2], right, bottom), less(k[3], left, bottom)]
    }

    /// The compiler puts the rendered legend in its own first row. Its
    /// margin box reserves a band, but only the legend's border box cuts
    /// the frame. Use laid-out coordinates so wrapping and auto margins
    /// are resolved before the cut is made.
    fn fieldset_frame(&self, n: usize, rect: Rect) -> Option<(Rect, Rect)> {
        let group = &self.page.nodes[n];
        if group.tag.as_deref() != Some("fieldset") {
            return None;
        }
        let &row = group.children.first()?;
        let heading = &self.page.nodes[row];
        if heading.tag.is_some() || heading.name.as_deref() != Some("#fieldset-legend") {
            return None;
        }
        let layout = self.doc.box_of(n)?;
        let band = self.doc.box_of(row)?;
        let legend = self.doc.box_of(*heading.children.first()?)?;
        if layout.width <= 0.0 || layout.height <= 0.0 {
            return None;
        }
        let sx = rect.w / layout.width as f32;
        let sy = rect.h / layout.height as f32;
        // Half of what the band has more than the border is out of the frame, at the block axis's start.
        let border = group.style.border();
        let beyond = |band: f64, border: f64| ((band - border).max(0.0) * 0.5) as f32;
        use lilyframe_compiler::ui::UiWritingMode;
        let frame = match UiWritingMode(group.style.writing_mode()) {
            UiWritingMode::HorizontalTb => {
                let shift = beyond(band.height, border[1]) * sy;
                Rect::new(rect.x, rect.y + shift, rect.w, (rect.h - shift).max(0.0))
            }
            UiWritingMode::VerticalRl | UiWritingMode::SidewaysRl => Rect::new(rect.x, rect.y, (rect.w - beyond(band.width, border[2]) * sx).max(0.0), rect.h),
            _ => {
                let shift = beyond(band.width, border[0]) * sx;
                Rect::new(rect.x + shift, rect.y, (rect.w - shift).max(0.0), rect.h)
            }
        };
        let gap = Rect::new(
            rect.x + (legend.x - layout.x) as f32 * sx,
            rect.y + (legend.y - layout.y) as f32 * sy,
            legend.width as f32 * sx,
            legend.height as f32 * sy,
        );
        Some((frame, gap))
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_fill(
        &mut self,
        host: &mut dyn Host,
        list: &mut DrawList,
        c: &core::PaintCommand,
        owner: Option<usize>,
        rect: Rect,
        scale: f32,
        view: Option<Rect>,
        commands: &[core::PaintCommand],
    ) {
        // `visibility: hidden`, as drawn: nothing of the box. (Its compiler fades its colours out; what the host draws itself
        // has none it knows: an iframe's page, a canvas's picture, a player, a checkbox, a gauge stayed on the screen.)
        if let Some(n) = owner.filter(|&n| self.page.nodes[n].visibility[0] != lilyframe_compiler::node::VISIBLE) {
            // (Its page goes on, unseen.)
            if self.native_frame(n) {
                self.paint_iframe(host, list, n, rect, scale);
            }
            return;
        }
        if c.rgba == FILL_MARKER && owner.is_some_and(|n| {
            let node = &self.page.nodes[n];
            node.tag.is_none() && node.name.as_deref() == Some("#broken-image-icon")
        }) {
            Self::paint_broken_image(host, list, rect, scale);
            return;
        }
        let radii = self.corners(c, owner, rect);
        let oval = self.command_oval(list, c, owner, rect.w as f64, rect.h as f64);
        // Its outer shadows, under its background (box-shadow; the C# host's LilyShadowPainter.Paint), left out of the box
        // when its background colour is not opaque, as Blink decides it (by the colour alone: a white menu whose
        // background stops at its padding keeps the shadow under its translucent border, as Edge 158 shows it).
        if let Some(n) = owner
            && self.page.nodes[n].border_shape.is_none()
            && let Some(shadows) = self.page.nodes[n].shadows.as_deref()
        {
            let covered = c.rgba != FILL_MARKER && self.doc.fill_rgba(c) & 0xFF == 0xFF;
            // A shadow waiting for its texture (past the frame's budget): another frame wanted.
            // (Its corners as its background has them: ellipses when it has any.)
            let (across, down) = oval.unwrap_or((radii, radii));
            self.rasters_pending |= crate::shadow::paint_outer_xy(&mut self.shadow_textures, host, list, rect, across, down, shadows, 0x0000_00FF, scale, !covered);
        }
        let mut fill = if owner == Some(self.page.root()) && radii == [0.0; 4] {
            Rect::new(rect.x - 1.0, rect.y - 1.0, rect.w + 2.0, rect.h + 2.0)
        } else {
            rect
        };
        // Its background inside its border, or inside its padding too (background-clip), its corners rounded inside them
        // (CSS Backgrounds 3 §5.2: the outer radius less the border; the C# host's 89a4d633).
        let clipped = owner.filter(|&n| matches!(self.page.nodes[n].background_clip, 1 | 2));
        // background-clip: text: its background (colour and images, its border box) seen only through the glyphs of its
        // text and its descendants' (a mask layer: the glyphs, then the background times them; the C# host's 3fd9d1de).
        // (A picture, an image's or an svg's, has no text: nothing of its background is seen, and it is drawn whole.
        // Chromium 152, dreamnetwork.cloud's icons.)
        let (bare, text_clip) = match owner.filter(|&n| self.page.nodes[n].background_clip == 3 && self.page.nodes[n].control == Control::None) {
            Some(n) if self.page.nodes[n].image.is_some() => (true, None),
            other => (false, other),
        };
        if let Some(n) = text_clip {
            list.push_mask_layer();
            self.paint_text_mask(host, list, n, commands);
            list.begin_masked_content();
            // One picture multiplied by the mask once: a gradient's or an image's transparent texels must clear it (they
            // are not drawn: the mask showed there, white), and two of them are not each multiplied by the other. (A
            // colour alone is drawn into the mask itself: the renderer folds the layer.)
            list.push_isolated_layer(1.0, None);
        }
        // A mask (mask-image): its picture's alpha first, then its background shown only through it (the C# host's
        // 188d523e).
        let masked = owner.filter(|&n| {
            text_clip.is_none() && self.page.nodes[n].mask.is_some() && !self.page.nodes[n].masks_all()
        });
        if let Some(n) = masked {
            list.push_mask_layer();
            self.paint_mask(host, list, n, rect, radii, oval, scale);
            list.begin_masked_content();
            list.push_isolated_layer(1.0, None);
        }
        // background-clip: border-area: its background seen only where its border is, whatever colours that has (a mask
        // layer: the border in white, then the background times it). Its layers with boxes of their own have a mask each.
        let boxed = owner.is_some_and(|n| {
            !bare
                && self.page.nodes[self.page.root()].children.first() != Some(&n)
                && self.page.nodes[n].background.as_deref().is_some_and(|b| b.layers().len() == self.page.nodes[n].background_boxes.len())
        });
        let area = owner.filter(|&n| self.page.nodes[n].background_clip == 4 && self.page.nodes[n].control == Control::None);
        let borders = owner.filter(|&n| area.is_some() || boxed && self.page.nodes[n].background_boxes.iter().any(|b| b[1] == 4)).map(|n| {
            BorderArea { widths: self.borders_of_part(n, c, commands), radii, oval, view }
        });
        if let (Some(n), Some(borders)) = (area, &borders) {
            self.begin_border_area(list, n, rect, borders, scale);
        }
        let mut fill_radii = radii;
        let mut fill_oval = oval;
        if area.is_some() {
            // (The border's outer edge cuts it.)
            (fill_radii, fill_oval) = ([0.0; 4], None);
        }
        if let Some(n) = clipped {
            let (b, [left, top, right, bottom]) = self.clip_background(n, rect);
            fill = b;
            // Each corner less the wider of the two insets beside it.
            let less = |r: f32, a: f32, b: f32| (r - a.max(b)).max(0.0);
            fill_radii = [less(radii[0], left, top), less(radii[1], right, top), less(radii[2], right, bottom), less(radii[3], left, bottom)];
            // (An ellipse's: its horizontal radius less the inset beside it, its vertical one less the one above or below.)
            fill_oval = oval.map(|(rx, ry)| {
                let (beside, above) = ([left, right, right, left], [top, top, bottom, bottom]);
                (std::array::from_fn(|i| (rx[i] - beside[i]).max(0.0)), std::array::from_fn(|i| (ry[i] - above[i]).max(0.0)))
            });
        }
        match owner {
            // (One with appearance: none is the page's box: its background, drawn as any element's below.)
            Some(n) if self.page.nodes[n].is_toggle() && !self.page.nodes[n].page_look => {
                self.paint_toggle(host, list, rect, n, scale);
                let round = self.page.nodes[n].control == Control::Radio;
                self.paint_default_ring(list, rect, n, if round { rect.w.max(rect.h) * 0.5 } else { CONTROL_RADIUS });
            }
            Some(n)
                if matches!(self.page.nodes[n].control, Control::Range | Control::ColorWell | Control::Progress | Control::Meter)
                    && self.page.nodes[n].gauge.is_some() =>
            {
                if c.rgba != FILL_MARKER {
                    let rgba = self.doc.fill_rgba(c);
                    // (A color well is a button's face and frame around its swatch.)
                    if self.page.nodes[n].control == Control::ColorWell && !uses_page_frame(&self.page.nodes[n]) {
                        self.paint_control_face(list, rect, n, rgba);
                    } else {
                        list.rect_corners(fill, rgba, fill_radii, scale);
                    }
                }
                // (A slider's thumb is over the background the page gives it.)
                if self.page.nodes[n].background.is_none() {
                    self.paint_gauge(list, rect, n, scale);
                }
                if self.page.nodes[n].control == Control::Range {
                    self.paint_default_ring(list, rect, n, CONTROL_RADIUS);
                }
            }
            Some(n) if is_file_button(&self.page.nodes[n]) => {
                self.paint_control_face(list, rect, n, 0);
                self.paint_control_frame(list, rect, n, scale);
            }
            Some(n) if self.page.nodes[n].control != Control::None
                && !(self.page.nodes[n].is_toggle() && self.page.nodes[n].page_look)
                && !uses_page_frame(&self.page.nodes[n]) => {
                let rgba = self.doc.fill_rgba(c);
                self.paint_control_face(list, rect, n, rgba)
            }
            _ if bare => {}
            _ if c.rgba != FILL_MARKER => match fill_oval {
                Some((rx, ry)) => list.rect_corners_xy(fill, self.doc.fill_rgba(c), rx, ry, scale),
                None => list.rect_corners(fill, self.doc.fill_rgba(c), fill_radii, scale),
            },
            _ => {}
        }
        if area.is_some() && boxed {
            list.pop_layer();
            list.pop_layer();
        }
        // Its images (a background's within its clip).
        if let Some(n) = owner
            && (self.page.nodes[n].background.is_some() || self.page.nodes[n].image.is_some())
        {
            // Within its background's box, its corners rounded as its background's: a background image or gradient is cut
            // at them (a mask layer, `push_rounded_clip`), and so is a picture whose corners differ (one rounds itself
            // alike). Not the canvas's background, painted over the whole window.
            let canvas = self.page.nodes[self.page.root()].children.first() == Some(&n);
            // Layers with boxes of their own (BACKGROUND_BOXES): each from its origin box, cut at its clip box with its
            // corners (a gradient border: a padding-box layer over a border-box one).
            if boxed {
                let (fill, fill_radii, fill_oval) = (rect, radii, oval);
                let rounded = fill_radii.iter().any(|&r| r > 0.0);
                let layered = if rounded {
                    let at = if list.has_matrix() { fill } else { snap(fill, scale) };
                    match fill_oval {
                        Some((rx, ry)) => list.push_rounded_clip_xy(at, rx, ry, scale),
                        None => list.push_rounded_clip(at, fill_radii, scale),
                    }
                } else {
                    list.push_clip(fill);
                    false
                };
                self.paint_boxed_layers(host, list, n, rect, radii, oval, scale, borders.as_ref());
                list.pop_rounded_clip(layered);
            }
            let alike = fill_oval.is_none() && fill_radii.iter().all(|&r| r == fill_radii[0]);
            let rounded = !canvas
                && fill_radii.iter().any(|&r| r > 0.0)
                && ((self.page.nodes[n].background.is_some() && !bare) || !alike);
            let layered = if boxed { false } else { match (clipped.is_some(), rounded) {
                (_, true) => {
                    let at = if list.has_matrix() { fill } else { snap(fill, scale) };
                    match fill_oval {
                        Some((rx, ry)) => list.push_rounded_clip_xy(at, rx, ry, scale),
                        None => list.push_rounded_clip(at, fill_radii, scale),
                    }
                }
                (true, false) => {
                    list.push_clip(fill);
                    false
                }
                _ => false,
            } };
            if !boxed {
                self.paint_images(host, list, n, rect, fill_radii[0], scale, !bare);
            } else if self.page.nodes[n].image.is_some() {
                // (Its picture, over them.)
                self.paint_images(host, list, n, rect, fill_radii[0], scale, false);
            }
            if !boxed && (clipped.is_some() || rounded) {
                list.pop_rounded_clip(layered);
            }
        }
        if area.is_some() && !boxed {
            list.pop_layer();
            list.pop_layer();
        }
        if let Some(n) = owner.filter(|&n| self.page.nodes[n].background.is_some() && self.page.nodes[n].gauge.is_some()) {
            self.paint_gauge(list, rect, n, scale);
        }
        if text_clip.is_some() || masked.is_some() {
            list.pop_layer();
            list.pop_layer();
        }
        // Its inset shadows, over its background and images, inside its padding box (its corners the outer radius less
        // its widest top or left border, as the C# host rounds them).
        // A border-shape's inset shadows: inside its shape (CSS Borders 4 §7.5.2).
        if let Some(n) = owner
            && self.page.nodes[n].shadows.as_deref().is_some_and(|s| s.iter().any(|s| s.inset))
            && let Some(shape) = self.page.nodes[n].border_shape.clone()
        {
            self.paint_shape_shadows(host, list, n, &shape, rect, scale, true);
        }
        if let Some(n) = owner
            && self.page.nodes[n].border_shape.is_none()
            && let Some(shadows) = self.page.nodes[n].shadows.as_deref()
            && shadows.iter().any(|s| s.inset)
        {
            let [left, border_top, right, border_bottom] = self.page.nodes[n].style.border();
            let padding = Rect::new(
                rect.x + left as f32,
                rect.y + border_top as f32,
                rect.w - (left + right) as f32,
                rect.h - (border_top + border_bottom) as f32,
            );
            let less = |r: f32, a: f64, b: f64| (r - a.max(b) as f32).max(0.0);
            let inner = [
                less(radii[0], left, border_top),
                less(radii[1], right, border_top),
                less(radii[2], right, border_bottom),
                less(radii[3], left, border_bottom),
            ];
            // Elliptical corners: each radius less the border beside it (across) or above or below it (down), as the
            // padding box's curve runs.
            match oval {
                Some((rx, ry)) => {
                    let (l, t, r, b) = (left as f32, border_top as f32, right as f32, border_bottom as f32);
                    let inner_x = [(rx[0] - l).max(0.0), (rx[1] - r).max(0.0), (rx[2] - r).max(0.0), (rx[3] - l).max(0.0)];
                    let inner_y = [(ry[0] - t).max(0.0), (ry[1] - t).max(0.0), (ry[2] - b).max(0.0), (ry[3] - b).max(0.0)];
                    self.rasters_pending |= crate::shadow::paint_inset_xy(&mut self.shadow_textures, host, list, padding, inner_x, inner_y, shadows, scale);
                }
                None => self.rasters_pending |= crate::shadow::paint_inset(&mut self.shadow_textures, host, list, padding, inner, shadows, scale),
            }
        }
        // A video's picture and controls.
        if let Some(n) = owner
            && self.page.nodes[n].media.is_some()
        {
            let cut = self.push_content_corners(list, n, rect, radii, oval, scale);
            self.paint_video(host, list, n, rect, scale);
            list.pop_rounded_clip(cut);
        }
        // A box of a view transition: the picture of what it shows.
        if self.transition.is_some() && owner.is_some_and(|n| self.paint_transition_picture(list, n, rect, radii, scale)) {
            return;
        }
        // A canvas: what its page's scripts drew, in its content box (scaled to it, as a browser shows its bitmap).
        if let Some(n) = owner
            && let Some(&id) = self.canvas_at.get(&n)
        {
            let cut = self.push_content_corners(list, n, rect, radii, oval, scale);
            self.paint_canvas(host, list, n, id, rect);
            list.pop_rounded_clip(cut);
        }
        // An iframe showing a page of ours: its page in the content box, where the page paints the iframe.
        if let Some(n) = owner
            && self.native_frame(n)
        {
            let cut = self.push_content_corners(list, n, rect, radii, oval, scale);
            self.paint_iframe(host, list, n, rect, scale);
            list.pop_rounded_clip(cut);
            return;
        }
        // An iframe the host shows itself: its picture in the content box, where the page paints the iframe.
        if let Some(n) = owner
            && self.page.nodes[n].tag.as_deref() == Some("iframe")
        {
            let content = self.content_box(rect, n);
            if content.w > 0.0
                && content.h > 0.0
                && let Some(picture) = host.frame_texture(n, content, scale)
            {
                let cut = self.push_content_corners(list, n, rect, radii, oval, scale);
                list.image(picture.texture, content, Rect::new(0.0, 0.0, 1.0, 1.0), 0xFFFFFFFF);
                list.pop_rounded_clip(cut);
            }
        }
    }

    /// Clips to `n`'s content box in its border box `rect`, its corners round as its border's less the insets beside them (CSS
    /// Backgrounds 3 §5.2): what an iframe, a canvas or a film shows is cut there, whatever its `overflow`. (An iframe's page had
    /// square corners over its own round ones.) `DrawList::pop_rounded_clip` takes what it gives.
    fn push_content_corners(&self, list: &mut DrawList, n: usize, rect: Rect, radii: Corners, oval: Option<(Corners, Corners)>, scale: f32) -> bool {
        let (content, [left, top, right, bottom]) = self.background_box(n, rect, 2);
        let content = if list.has_matrix() { content } else { snap(content, scale) };
        let (rx, ry) = oval.unwrap_or((radii, radii));
        let (beside, above) = ([left, right, right, left], [top, top, bottom, bottom]);
        let less = |r: Corners, inset: Corners| std::array::from_fn(|c| (r[c] - inset[c]).max(0.0));
        list.push_rounded_clip_xy(content, less(rx, beside), less(ry, above), scale)
    }

    /// Opens what is to play, takes each video's new picture, sizes a video by its metadata; before the page is laid out
    /// (the C# `UpdateMedia`).
    fn update_videos(&mut self, host: &mut dyn Host) {
        // Videos whose node went: their textures given back.
        for v in std::mem::take(&mut self.retired_videos) {
            v.forget(host);
        }
        // A video whose node is no longer a video, or whose address changed, is let go (F7: its player played on).
        let gone: Vec<usize> = self
            .videos
            .iter()
            .filter(|(n, v)| self.page.nodes.get(**n).is_none_or(|node| {
                (node.tag.as_deref() == Some("audio")) != v.audio || node.media.as_deref().is_none_or(|m| v.element.is_none() && m.address != v.address)
            }) || v.element != self.media.shown_at(**n) && (v.element.is_some() || self.media.scripted))
            .map(|(n, _)| *n)
            .collect();
        for n in gone {
            if let Some(v) = self.videos.remove(&n) {
                v.forget(host);
            }
        }
        // The folder a video may play from: the site's, or the bundle's (`frame_site`); none, none plays.
        let root = self.frame_site.as_ref().map(|s| s.root.clone());
        for i in 0..self.media_nodes.len() {
            let n = self.media_nodes[i];
            let Some(media) = self.page.nodes.get(n).and_then(|node| node.media.as_deref()) else { continue };
            let audio = self.page.nodes[n].tag.as_deref() == Some("audio");
            let element = self.media.shown_at(n);
            if element.is_none() && (media.address.is_empty() || self.media.scripted) {
                continue;
            }
            if let Some(id) = element.filter(|_| !self.videos.contains_key(&n)) {
                if !self.near_view(n, crate::video::OPEN_DISTANCE) {
                    continue;
                }
                let (Some(film), Some(slot)) = (self.media.film(id), crate::video::Slot::acquire()) else { continue };
                let mut video = crate::video::Video::new(Some(Box::new(film)), "", Some(slot));
                (video.audio, video.element) = (audio, element);
                self.videos.insert(n, video);
            } else if !self.videos.contains_key(&n) {
                // Near the view only, and a place in the process's cap (E3, N2: the views and their iframes together).
                if !self.near_view(n, crate::video::OPEN_DISTANCE) {
                    continue;
                }
                // One of the web, asked for now (`electron::picture_file`), if this host plays any; one that waits to be
                // played (`preload="none"`), once it has been pressed.
                let wanted = self.media_wanted.contains(&media.address);
                let mut address = std::borrow::Cow::Borrowed(media.address.as_str());
                if crate::electron::web_address(&address) {
                    if !host.plays_media() || media.on_play && !wanted {
                        continue;
                    }
                    match crate::electron::picture_file(&address) {
                        lilyframe_compiler::site::PictureAnswer::Coming => {
                            self.media_coming = true;
                            continue;
                        }
                        lilyframe_compiler::site::PictureAnswer::Known(file) => address = std::borrow::Cow::Owned(file.unwrap_or_default()),
                    }
                }
                let validate = match (crate::media::element::platform().is_some(), audio) {
                    (true, _) => crate::video::readable,
                    (false, true) => crate::video::playable_audio,
                    (false, false) => crate::video::playable,
                };
                let player = match root.as_deref().map(|r| validate(&address, r)) {
                    Some(Ok(file)) => {
                        let Some(slot) = crate::video::Slot::acquire() else { continue };
                        let file = file.to_string_lossy();
                        let player = if audio {
                            host.open_audio(&file, media.muted, media.looping, wanted || media.autoplay && media.muted)
                        } else {
                            host.open_video(&file, media.muted, media.looping, wanted || media.autoplay)
                        };
                        player.map(|p| (p, slot))
                    }
                    Some(Err(why)) => {
                        eprintln!("video: {} not played: {why}", media.address);
                        None
                    }
                    None => None,
                };
                let (player, slot) = player.map_or((None, None), |(p, s)| (Some(p), Some(s)));
                let mut video = crate::video::Video::new(player, &media.address, slot);
                video.audio = audio;
                self.videos.insert(n, video);
            }
            let near = self.near_view(n, 64.0);
            let Some(video) = self.videos.get_mut(&n) else { continue };
            video.near = near;
            if video.element.is_none() && video.stalled() {
                eprintln!("video: {} gave nothing in the time waited: let go", media.address);
                video.close();
                continue;
            }
            if audio {
                continue;
            }
            if let Some(size) = video.metadata() {
                // Its pictures within the process's budget, or it is let go.
                if !video.reserve(u64::from(size.0) * u64::from(size.1) * 4) {
                    eprintln!("video: {} not played: its pictures would take the process past {} MB", media.address, crate::video::PICTURE_BUDGET >> 20);
                    video.close();
                    continue;
                }
                let media = media.clone();
                let fields = crate::video::size_by_metadata(&mut self.page.nodes[n], &media, size);
                if fields != 0 {
                    self.doc.restyle(&self.page, n, fields, 0);
                }
            }
            if near && video.take_frame(host) {
                // Playing: the poster gives way to the pictures.
                self.page.nodes[n].image = None;
            }
        }
    }

    /// Whether node `n`'s box is within `distance` of the view (above, below or beside it). A node not laid out yet (the
    /// page's first frame) or not shown is not: its player waits for its box.
    fn near_view(&self, n: usize, distance: f32) -> bool {
        let Some(b) = self.doc.box_of(n) else { return false };
        let v = self.bounds;
        let (x, y) = (v.x + b.x as f32, v.y + b.y as f32 + self.shift(Some(n)));
        let (w, h) = (b.width as f32, b.height as f32);
        let away = (v.y - (y + h)).max(y - (v.y + v.h)).max((v.x - (x + w)).max(x - (v.x + v.w)));
        away <= distance
    }

    /// A press on an audio or a video that waits to be played (`MediaSpec::on_play`): asked for, and played once it is
    /// there. False for any other node.
    pub(crate) fn play_wanted(&mut self, n: usize) -> bool {
        let Some(media) = self.page.nodes[n].media.as_deref().filter(|m| m.on_play) else { return false };
        self.media_wanted.insert(media.address.clone())
    }

    /// The pointer moved over node `over`: a video's controls are seen again.
    pub(crate) fn video_pointed(&mut self, over: Option<usize>) {
        if !self.videos.is_empty()
            && let Some(video) = over.and_then(|n| self.audio_player(n))
        {
            video.pointed();
            self.wake = Some(Instant::now());
        }
    }

    pub(crate) fn audio_player(&mut self, n: usize) -> Option<&mut crate::video::Video> {
        let node = self.page.nodes.get(n)?;
        let player = self.videos.get_mut(&n)?;
        let controls = node.audio_controls() && player.audio || node.video_controls() && !player.audio;
        (controls && (player.element.is_some() || node.media.as_ref()?.address == player.address)).then_some(player)
    }

    /// A video's picture and controls in its content box (its border and padding in pixels left out, as the C#
    /// `ContentBox`).
    fn paint_video(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, rect: Rect, scale: f32) {
        let node = &self.page.nodes[n];
        let Some(media) = node.media.as_deref() else { return };
        let b = node.style.border();
        let px = |l: crate::style::Length| if let crate::style::Length::Points(p) = l { p } else { 0.0 };
        let p = node.style.padding();
        let (kx, ky) = self.painted_scale(n);
        let (left, top) = (((b[0] + px(p[0])) * kx) as f32, ((b[1] + px(p[1])) * ky) as f32);
        let (right, bottom) = (((b[2] + px(p[2])) * kx) as f32, ((b[3] + px(p[3])) * ky) as f32);
        let content = Rect::new(rect.x + left, rect.y + top, (rect.w - left - right).max(0.0), (rect.h - top - bottom).max(0.0));
        if node.tag.as_deref() == Some("audio") {
            if media.controls && !content.is_empty() {
                let face = self.doc.fonts.metrics("arial");
                let file = self.doc.fonts.file_of("arial");
                let (focus, visible) = self.doc.focused();
                crate::video::paint_audio(host, list, self.videos.get_mut(&n), content, scale,
                    face.as_deref().map(|f| (file, f)), node.control_dark, !media.no_playback_rate, focus == Some(n));
                if focus == Some(n) && visible && node.outline.is_none() {
                    list.ring(content, if node.control_dark { 0xA8C7FAFF } else { 0x0B57D0FF }, 2.0, content.h / 2.0);
                }
            }
            return;
        }
        let has_poster = node.image.is_some();
        let Some(video) = self.videos.get_mut(&n) else { return };
        let face = self.doc.fonts.metrics(crate::video::TIME_FACE_NAME);
        let file = self.doc.fonts.file_of(crate::video::TIME_FACE_NAME);
        video.paint(host, list, media, has_poster, content, scale, face.as_deref().map(|f| (file, f)));
    }

    /// A node's content box from its border box `rect`: less its borders and padding (whatever the padding's units, as
    /// the C# host reads them).
    // A background's box inside the border box (background-clip: padding-box, content-box), and by how much its corners
    // shrink: its border, its padding too where it is in pixels (a percentage of padding is left in it).
    fn clip_background(&self, n: usize, rect: Rect) -> (Rect, [f32; 4]) {
        self.background_box(n, rect, self.page.nodes[n].background_clip)
    }

    /// One of its boxes, from its border box `rect`: its border box (0, and 3: text), padding box (1) or content box (2),
    /// and the insets from its border box.
    fn background_box(&self, n: usize, rect: Rect, which: u8) -> (Rect, [f32; 4]) {
        let node = &self.page.nodes[n];
        if !matches!(which, 1 | 2) {
            return (rect, [0.0; 4]);
        }
        let [mut left, mut top, mut right, mut bottom] = node.style.border();
        if which == 2 {
            let px = |l: crate::style::Length| if let crate::style::Length::Points(p) = l { p } else { 0.0 };
            let p = node.style.padding();
            (left, top, right, bottom) = (left + px(p[0]), top + px(p[1]), right + px(p[2]), bottom + px(p[3]));
        }
        let (kx, ky) = self.painted_scale(n);
        (left, top, right, bottom) = (left * kx, top * ky, right * kx, bottom * ky);
        let (w, h) = ((rect.w - (left + right) as f32).max(0.0), (rect.h - (top + bottom) as f32).max(0.0));
        (Rect::new(rect.x + left as f32, rect.y + top as f32, w, h), [left as f32, top as f32, right as f32, bottom as f32])
    }

    /// The content box of `n` in its border box `rect` as it is painted.
    pub(crate) fn content_box(&self, rect: Rect, n: usize) -> Rect {
        self.content_box_in(rect, n, self.painted_scale(n))
    }

    /// The same in a border box its size as laid out times `kx` and `ky`.
    pub(crate) fn content_box_in(&self, rect: Rect, n: usize, (kx, ky): (f64, f64)) -> Rect {
        let node = &self.page.nodes[n];
        let b = node.style.border();
        let p: [f64; 4] = [0, 1, 2, 3].map(|i| node.style.f64_at(216 + 16 * i + 8));
        Rect::new(
            rect.x + ((b[0] + p[0]) * kx) as f32,
            rect.y + ((b[1] + p[1]) * ky) as f32,
            rect.w - ((b[0] + b[2] + p[0] + p[2]) * kx) as f32,
            rect.h - ((b[1] + b[3] + p[1] + p[3]) * ky) as f32,
        )
    }

    /// The rules in the gaps of the grid or the flex box `n` (`gap_rules`), its border box at `border`, over its background. Its
    /// tracks are asked of the core the first time: they show from the next frame on.
    fn paint_gap_rules(&mut self, list: &mut DrawList, n: usize, border: Rect, snaps: bool, scale: f32, view: Option<Rect>) {
        let Some(rules) = self.page.nodes[n].gap_rules.clone() else { return };
        let Some(told) = self.doc.told_tracks(n) else {
            self.doc.tell_tracks(n, true);
            self.wake_now();
            return;
        };
        let (vertical, _, _) = self.page.nodes[n].style.axes();
        let inside = self.content_box(border, n);
        let drawn = match told.flex {
            None => rules.of_grid(&told.axes, &told.items.iter().map(|item| item.lines).collect::<Vec<_>>()),
            Some([rows, ..]) => {
                let mut gaps = vec![Vec::new(); told.axes[1].len()];
                for (k, gaps) in gaps.iter_mut().enumerate() {
                    let line: Vec<_> = told.items.iter().filter(|item| item.lines[1][0] as usize == k).collect();
                    for pair in line.windows(2) {
                        // (Back from the box of the one that follows, its margin left out: Edge's place for it.)
                        gaps.push(if pair[1].along[0] >= pair[0].along[1] {
                            [pair[0].along[1] + pair[1].margins[0], pair[1].along[0] + pair[1].margins[0]]
                        } else {
                            [pair[1].along[1] - pair[1].margins[1], pair[0].along[0] - pair[1].margins[1]]
                        });
                    }
                }
                let length = f64::from(if rows != vertical { inside.w } else { inside.h });
                rules.of_flex(&told.axes[1], &gaps, length, rows)
            }
        };
        // (What scrolls in it takes its rules along, and is cut at its padding.)
        let scrolls = self.page.nodes[n].style.clips();
        if scrolls {
            let b = self.page.nodes[n].style.border().map(|v| v as f32);
            list.push_clip(Rect::new(border.x + b[0], border.y + b[1], border.w - b[0] - b[2], border.h - b[1] - b[3]));
        }
        let by = scrolls.then(|| self.doc.read_box(n)).flatten().map_or((0.0, 0.0), |(b, _)| (b.scroll_x as f32, b.scroll_y as f32));
        self.paint_rules(list, n, Rect::new(inside.x - by.0, inside.y - by.1, inside.w, inside.h), &drawn, snaps, scale, view);
        if scrolls {
            list.pop_clip();
        }
    }

    /// The rules of a list between the columns of `n`, or its rows', where the core has its plain ones (`plain`).
    fn paint_gaps_of_columns(&mut self, list: &mut DrawList, n: usize, plain: &[Rect], snaps: bool, scale: f32, view: Option<Rect>) {
        let Some(rules) = self.page.nodes[n].gap_rules.clone() else { return };
        let Some((laid, _)) = self.doc.read_box(n) else { return };
        let (vertical, back, rows_back) = self.page.nodes[n].style.axes();
        // (The content box: where the page draws it, from where its box is laid out.)
        let border = Rect::new(laid.x as f32 + self.bounds.x, laid.y as f32 + self.bounds.y + self.shift(Some(n)), laid.width as f32, laid.height as f32);
        let inside = self.content_box(border, n);
        let (along, across) = if vertical { (inside.h, inside.w) } else { (inside.w, inside.h) };
        // Each rule as its middle along the lines and where it is down the box.
        let read = |r: &Rect| {
            let (middle, from, to) = if vertical { (r.y + r.h / 2.0 - inside.y, r.x - inside.x, r.right() - inside.x) } else { (r.x + r.w / 2.0 - inside.x, r.y - inside.y, r.bottom() - inside.y) };
            let middle = if back { along - middle } else { middle };
            let (from, to) = if vertical && rows_back { (across - to, across - from) } else { (from, to) };
            (f64::from(middle), [f64::from(from), f64::from(to)])
        };
        let mut rows: Vec<([f64; 2], usize)> = Vec::new();
        let mut middles: Vec<f64> = Vec::new();
        for (middle, row) in plain.iter().map(read) {
            match rows.last_mut().filter(|last| last.0 == row) {
                Some(last) => last.1 += 1,
                None => rows.push((row, 1)),
            }
            if rows.len() == 1 {
                middles.push(middle);
            }
        }
        let Some(&first) = middles.first() else { return };
        // (The ones past the last column with something in it: as far apart as the others.)
        let gap = rules.gap.unwrap_or(0.0);
        let pitch = middles.get(1).map_or(first + gap / 2.0, |second| second - first);
        let count = ((f64::from(along) + gap) / pitch).round().clamp(1.0, 1000.0) as usize - 1;
        let gaps: Vec<[f64; 2]> = (0..count.max(middles.len())).map(|k| first + k as f64 * pitch).map(|m| [m, m]).collect();
        let drawn = rules.of_columns(&rows, &gaps, f64::from(along));
        self.paint_rules(list, n, inside, &drawn, snaps, scale, view);
    }

    /// Rules (`gap_rules::Drawn`) in the content box `inside` of `n`, from where its lines and its blocks start.
    #[allow(clippy::too_many_arguments)]
    fn paint_rules(&self, list: &mut DrawList, n: usize, inside: Rect, drawn: &[lilyframe_compiler::gap_rules::Drawn], snaps: bool, scale: f32, view: Option<Rect>) {
        let (vertical, back, rows_back) = self.page.nodes[n].style.axes();
        let (along, across) = if vertical { (inside.h, inside.w) } else { (inside.w, inside.h) };
        for rule in drawn {
            let half = (rule.width / 2.0) as f32;
            let (middle, from, to) = (rule.middle as f32, rule.along[0] as f32, rule.along[1] as f32);
            let (mut lines, mut blocks) = if rule.columns { ([middle - half, middle + half], [from, to]) } else { ([from, to], [middle - half, middle + half]) };
            if back {
                lines = [along - lines[1], along - lines[0]];
            }
            if rows_back {
                blocks = [across - blocks[1], across - blocks[0]];
            }
            let [xs, ys] = if vertical { [blocks, lines] } else { [lines, blocks] };
            let rect = Rect::new(inside.x + xs[0], inside.y + ys[0], xs[1] - xs[0], ys[1] - ys[0]);
            let rect = if snaps { snap(rect, scale) } else { rect };
            paint_column_rule(list, rule.rgba, u64::from(rule.style), rect, rule.columns != vertical, view);
        }
    }

    /// An element's border-image: its picture's parts (`border_image::parts`) over the border box `rect`, whose border is
    /// `border` wide (left, top, right, bottom).
    fn paint_border_image(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, rect: Rect, border: [f32; 4], scale: f32) {
        let Some(b) = self.page.nodes[n].border_image.as_deref().cloned() else { return };
        let [left, top, right, bottom] = border;
        let widths = [top, right, bottom, left];
        let area = crate::border_image::area(rect, widths, &b.outset);
        let alpha = round(255.0 * b.image.alpha.clamp(0.0, 1.0) as f32) as u32;
        let address = b.image.address.as_str();
        let gradient = lilyframe_compiler::gradient::is_gradient(address);
        if alpha == 0 || area.w <= 0.0 || area.h <= 0.0 {
            return;
        }
        let density = scale.max(1.0);
        let mut key = address.to_owned();
        let (mut natural, mut moves) = (None, false);
        if gradient {
            // Drawn at the area's size, as an image without one of its own; along an axis, a strip one pixel thick. No
            // finer than a long side needs: it has no detail, and only its edges are seen.
            let Some(parsed) = gradient_of(address) else { return };
            let pixels = |v: f32| round(v * density).clamp(1.0, 2048.0) as u32;
            let (mut pw, mut ph) = (pixels(area.w), pixels(area.h));
            match parsed.axis_aligned() {
                Some(true) => pw = 1,
                Some(false) => ph = 1,
                None => {}
            }
            let pixels = u64::from(pw) * u64::from(ph);
            if parsed.axis_aligned().is_none() && pixels >= crate::images::WORKER_PIXELS
                && let Some(most) = host.gradients_at_once(false)
                && let Some(less) = self.gradients_moving.smaller(n, moving::BORDER, address, pixels, self.frames, most)
            {
                let side = |p: u32| ((f64::from(p) * less) as u32).max(1);
                (pw, ph, moves) = (side(pw), side(ph), true);
                self.rasters_pending = true;
            }
            key = format!("{address}|{pw}x{ph}|{}x{}", area.w, area.h);
        } else {
            let Some((w, h)) = host.image_size_in(address, area.w, area.h).or_else(|| host.image_size(address).map(|(w, h)| (w as f32, h as f32))) else { return };
            natural = Some((w, h));
            if host.is_svg(address) {
                let at_size = format!("{address}|{}x{}|{w}x{h}", round(w * density).max(1.0) as u32, round(h * density).max(1.0) as u32);
                if host.has_image(&at_size) {
                    key = at_size;
                }
            }
        }
        let (nw, nh) = natural.unwrap_or((area.w, area.h));
        // (An SVG is drawn at the pixels' density, a picture at its own.)
        let texel = if gradient { 0.0 } else if key != address { 1.0 / density } else { 1.0 };
        let shown = (nw * density, nh * density);
        let tracked = format!("{address}|border");
        if moves {
            host.gradients_at_once(true);
        }
        let mut texture = host.image(&key, None, shown);
        if moves {
            host.gradients_at_once(false);
        }
        if texture.is_none() && host.image_pending(&key) {
            // Not made yet: the size it was last drawn at, stretched (`paint_image_list`), and another frame wanted.
            self.rasters_pending = true;
            self.images_decoding |= !gradient;
            if gradient {
                self.gradients_waited.ask(n, Some(&key), self.frames);
            }
            let other = self.shown_rasters.get(n, &tracked).filter(|o| **o != key).cloned();
            let other = other.or_else(|| self.gradients_moving.last(n, moving::BORDER).filter(|_| gradient).map(str::to_owned));
            texture = other.and_then(|other| host.image(&other, None, shown));
        } else if texture.is_some() && key != address {
            self.show_raster(host, n, &tracked, &key);
            if gradient && let Some((tracked, _)) = self.gradients_moving.shows(n, moving::BORDER, &tracked, &key) {
                self.let_go_of_shown(host, n, &tracked);
            }
        }
        let Some(texture) = texture.filter(|t| t.texture != 0) else { return };
        let matrix = list.has_matrix();
        let snap = |v: f32| if matrix { v } else { round(v * density) / density };
        for (at, uv) in crate::border_image::parts(area, widths, natural, texel, &b, &snap) {
            list.image(texture.texture, at, uv, 0xFFFF_FF00 | alpha);
        }
    }

    /// The boxes the blends of the page stop at: what blends in a stacking context blends with what is in it, not with what
    /// is under it (Compositing and Blending 1 §3.4.1), but for the page's own.
    fn isolate_blends(&mut self) {
        let mut holders = Vec::new();
        let page_box = self.page.nodes[self.page.root()].children.first().copied();
        for (n, node) in self.page.nodes.iter().enumerate().filter(|(_, node)| node.blend != 0) {
            let mut at = node.parent;
            while let Some(p) = at.filter(|&p| p != self.page.root() && Some(p) != page_box) {
                if paint_order::positioned_as(&self.page, p, &self.motion_core_transformed) && paint_order::real_context(&self.page, p, &self.motion_core_transformed) {
                    holders.push(p);
                    break;
                }
                at = self.page.nodes[p].parent;
            }
            debug_assert!(n > 0);
        }
        // (Only those that were: writing to a rare member makes a box for the node that has none, on every node of every page.)
        for node in self.page.nodes.iter_mut().filter(|node| node.isolated) {
            node.isolated = false;
        }
        for p in holders {
            self.page.nodes[p].isolated = true;
        }
    }

    fn paint_border(
        &self,
        host: &mut dyn Host,
        list: &mut DrawList,
        c: &core::PaintCommand,
        owner: Option<usize>,
        rect: Rect,
        scale: f32,
        view: Option<Rect>,
    ) {
        let [left, top, right, bottom] = c.border;
        if owner.is_some_and(|n| self.page.nodes[n].visibility[0] != lilyframe_compiler::node::VISIBLE) {
            return;
        }
        if let Some(n) = owner {
            let node = &self.page.nodes[n];
            if node.control == Control::Select && !node.page_look {
                let colour = node.children.first().map_or(0x000000FF, |&leaf| self.page.nodes[leaf].text_style.rgba);
                let (vertical, back) = node.style.line_axis();
                let inset = match (vertical, back) {
                    (false, false) => right,
                    (false, true) => left,
                    (true, false) => bottom,
                    (true, true) => top,
                };
                self.paint_chevron(host, list, rect, colour, scale, n, inset);
                self.paint_default_ring(list, rect, n, c.radii[0].max(CONTROL_RADIUS));
            }
            if node.control != Control::None && !node.page_look && !uses_page_frame(node) {
                self.paint_control_frame(list, rect, n, scale);
                return;
            }
            if let Some(sides) = &self.page.nodes[n].border_sides {
                // Rounded corners: the ring rasterized, its sides cut on the corners as Chromium cuts them.
                let node = &self.page.nodes[n];
                let radii = if node.radii_have_percent() {
                    node.radii_in(rect.w as f64, rect.h as f64).map(|r| r as f32)
                } else {
                    c.radii
                };
                let oval = self.command_oval(list, c, owner, rect.w as f64, rect.h as f64);
                if radii != [0.0; 4] {
                    // Shapes where the renderer draws them (a colour and a band of the ring each). Elsewhere its corners
                    // square, as a box without radii: straight bands, dashes and dots within the frame's budget, nothing
                    // rasterized, nothing kept, no other frame asked for (the counter-check of 345a2f2, É1 and M1: the
                    // rasterizer this fell back on cost 0.1 to 0.9 s a frame once a page had more borders than its
                    // cache, and asked for frames without end).
                    let widths = [top, right, bottom, left];
                    if !border_shapes(list, rect, widths, radii, oval, sides, scale) {
                        paint::border_sides_cut(list, rect, widths, sides, view, &mut |side| self.cut_side(host, side));
                    }
                } else {
                    paint::border_sides_cut(list, rect, [top, right, bottom, left], sides, view, &mut |side| self.cut_side(host, side));
                }
                return;
            }
        }
        let radii = self.corners(c, owner, rect);
        let oval = self.command_oval(list, c, owner, rect.w as f64, rect.h as f64);
        if left == top && left == right && left == bottom {
            match oval {
                Some((rx, ry)) => list.ring_corners_xy(rect, c.rgba, left, rx, ry, scale),
                None => list.ring_corners(rect, c.rgba, left, radii, scale),
            }
            return;
        }
        // Sides of different widths around rounded corners: one shape where the renderer draws them, its corners cut
        // between its sides as borders of different colours are. Without shapes, the four bands below with square
        // corners, as before: the ring rasterized had no budget (a box of 4,000 px took 14 s, one of 1e6 px never ended).
        if radii.iter().any(|&r| r > 0.0) {
            let side = crate::page::BorderSide { line: crate::page::BorderLine::Solid, rgba: c.rgba, inner_rgba: c.rgba };
            if border_shapes(list, rect, [top, right, bottom, left], radii, oval, &[side; 4], scale) {
                return;
            }
        }
        if top > 0.0 {
            list.rect(Rect::new(rect.x, rect.y, rect.w, top), c.rgba, 0.0, None);
        }
        if bottom > 0.0 {
            list.rect(Rect::new(rect.x, rect.y + rect.h - bottom, rect.w, bottom), c.rgba, 0.0, None);
        }
        let inner = rect.h - top - bottom;
        if left > 0.0 && inner > 0.0 {
            list.rect(Rect::new(rect.x, rect.y + top, left, inner), c.rgba, 0.0, None);
        }
        if right > 0.0 && inner > 0.0 {
            list.rect(Rect::new(rect.x + rect.w - right, rect.y + top, right, inner), c.rgba, 0.0, None);
        }
    }

    /// The node's images over its background and under its children: a picture in its content box, a background
    /// sized, placed and repeated in its padding box, clipped to its border box.
    /// A canvas's pixels (`set_canvas`) uploaded when they changed, drawn over its content box.
    fn paint_canvas(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, id: i32, border: Rect) {
        let parent = self.page.nodes[n].parent.unwrap_or(n);
        let width = self.doc.box_of(parent).map(|b| b.width).unwrap_or(border.w as f64);
        let (laid, painted) = laid_and_painted(border, self.painted_scale(n));
        let area = painted(paint::inset(laid, &self.page.nodes[n].style, width, true));
        let Some(picture) = self.canvases.get_mut(&id) else { return };
        if area.w <= 0.0 || area.h <= 0.0 || picture.width == 0 || picture.height == 0 {
            return;
        }
        let texture = if let Some(texture) = &picture.texture {
            let changed = std::mem::replace(&mut picture.uploaded, picture.version) != picture.version;
            host.shared_texture(&picture.key, picture.width, picture.height, texture, changed)
        } else if picture.uploaded != picture.version {
            picture.uploaded = picture.version;
            let texture = host.replace_texture(&picture.key, picture.width, picture.height, &picture.rgba);
            if texture != 0 && host.keeps_textures() {
                picture.rgba = Vec::new();
            }
            texture
        } else {
            host.texture(&picture.key, picture.width, picture.height, &mut || picture.rgba.clone())
        };
        if texture != 0 {
            list.image(texture, area, Rect::new(0.0, 0.0, 1.0, 1.0), 0xFFFFFFFF);
        }
    }

    /// What a page's script drew into a canvas (its element's id, its node now when drawn, its bitmap's size and RGBA
    /// pixels): shown at the next frame (and once its box appears if the element had none yet).
    pub fn set_canvas(&mut self, id: i32, node: Option<usize>, width: u32, height: u32, rgba: Vec<u8>) {
        self.show_canvas(id, node, |picture| (picture.width, picture.height, picture.rgba, picture.texture) = (width, height, rgba, None));
    }

    /// `set_canvas`, its picture in a texture that another graphics device of the process shares
    /// (`lilyframe_webgl::shared`): drawn from there.
    pub fn set_canvas_texture(&mut self, id: i32, node: Option<usize>, width: u32, height: u32, texture: SharedTexture) {
        self.show_canvas(id, node, |picture| (picture.width, picture.height, picture.rgba, picture.texture) = (width, height, Vec::new(), Some(texture)));
    }

    fn show_canvas(&mut self, id: i32, node: Option<usize>, set: impl FnOnce(&mut CanvasPicture)) {
        let picture = self.canvases.entry(id).or_default();
        set(picture);
        picture.version += 1;
        self.canvas_at.retain(|_, &mut existing| existing != id);
        if let Some(n) = node {
            self.canvas_at.insert(n, id);
        }
        self.wake = Some(Instant::now());
    }

    /// The canvas element `id` left the page: its pixels go, and its texture at the next frame.
    pub fn forget_canvas(&mut self, id: i32) {
        if self.canvases.remove(&id).is_some() {
            self.canvas_at.retain(|_, &mut existing| existing != id);
        }
    }

    /// Marks wheel/trackpad scroll activity handled by the page's scripts so `:hover` waits for scrolling to settle
    /// (`HOVER_AFTER_SCROLL`, as Chromium suppresses hover recalculations while scrolling).
    pub fn note_scroll_activity(&mut self) {
        self.scrolled_at = Some(Instant::now());
    }

    pub fn wake_now(&mut self) {
        self.wake = Some(Instant::now());
    }

    /// A size `w`×`h` painted in node `n`'s box as it is laid out, in CSS pixels: less the scale of the axis-aligned
    /// transforms of the node and its ancestors, which the core bakes into the rectangles it paints, up to the nearest
    /// one that turns or is seen in depth (that one, and what is above it, a matrix the draw list applies: `paint_node`). Rounded to a
    /// 1/1000th, the key's text stable. (Not from the laid-out box against the painted one: a box of 1×1 px is snapped
    /// to a pixel either way.)
    fn laid_out_size(&self, n: usize, w: f32, h: f32) -> (f32, f32) {
        let (sx, sy) = self.painted_scale(n);
        if (sx - 1.0).abs() < 1e-6 && (sy - 1.0).abs() < 1e-6 {
            return (w, h);
        }
        let less = |v: f32, s: f64| ((f64::from(v) / s * 1000.0).round() / 1000.0) as f32;
        (less(w, sx), less(h, sy))
    }

    /// Whether `p`, scaled by `x` and `y`, is drawn through a matrix all the same, a text in it being scaled more one way than the
    /// other (the core's `UiDocument::is_mapped`): the rectangles in it are as laid out. Looked for once a frame.
    fn squashes_a_text(&self, p: usize, (x, y): (f64, f64)) -> bool {
        if (x - y).abs() <= 1e-4 * x.max(y) {
            return false;
        }
        let mut known = self.squashed.borrow_mut();
        if known.0 != self.frames {
            *known = (self.frames, HashMap::new());
        }
        *known.1.entry(p).or_insert_with(|| {
            let mut left = self.page.nodes[p].children.clone();
            while let Some(at) = left.pop() {
                if self.page.nodes[at].text.is_some() {
                    return true;
                }
                left.extend(&self.page.nodes[at].children);
            }
            false
        })
    }

    /// How many times larger than it is laid out node `n` is painted, along x and y (`laid_out_size`): what the lengths its
    /// style gives in pixels are multiplied by in the rectangles it is painted in.
    pub(crate) fn painted_scale(&self, n: usize) -> (f64, f64) {
        let (mut sx, mut sy) = (1.0f64, 1.0f64);
        let mut at = Some(n);
        while let Some(p) = at.filter(|&p| !self.planes.is_plane(p)) {
            let style = &self.page.nodes[p].style;
            if style.transformed() {
                let t = style.transform();
                if t[1] != 0.0 || t[2] != 0.0 || t[0] <= 0.0 || t[3] <= 0.0 || self.squashes_a_text(p, (t[0], t[3])) {
                    break;
                }
                (sx, sy) = (sx * t[0], sy * t[3]);
            }
            at = self.page.nodes[p].parent;
        }
        if (sx - 1.0).abs() < 1e-6 && (sy - 1.0).abs() < 1e-6 { (1.0, 1.0) } else { (sx, sy) }
    }

    /// A node's mask in its border box `rect`, white where the element shows: each layer's picture in its clip box, put
    /// with the ones under it (`mask::parts`), what a plain layer leaves of another drawn as a ring.
    #[allow(clippy::too_many_arguments)]
    fn paint_mask(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, rect: Rect, radii: Corners, oval: Option<(Corners, Corners)>, scale: f32) {
        const WHITE: u32 = 0xFFFF_FFFF;
        let Some(mask) = self.page.nodes[n].mask.as_deref() else { return };
        let boxes = &self.page.nodes[n].mask_layers;
        // (One read by its light is of its picture's size, which may come later.)
        let stays = boxes.iter().all(|b| b[2] & lilyframe_compiler::node::MASK_LUMINANCE == 0);
        let painted::MaskLayers { images, layers } = self.painted.mask_layers(n, self.frames, mask, boxes, stays, || read_mask(host, mask, boxes));
        let empty = |a: u8, b: u8| self.background_box(n, rect, a).0 == self.background_box(n, rect, b).0;
        let empty = [empty(0, 1), empty(1, 2)];
        let (rx, ry) = oval.unwrap_or((radii, radii));
        for part in crate::mask::parts(&layers, empty) {
            let (outer, [left, top, right, bottom]) = self.background_box(n, rect, part.outer);
            let (beside, above) = ([left, right, right, left], [top, top, bottom, bottom]);
            let rx: Corners = std::array::from_fn(|c| (rx[c] - beside[c]).max(0.0));
            let ry: Corners = std::array::from_fn(|c| (ry[c] - above[c]).max(0.0));
            let whole = part.inner > 2;
            let widths = if whole {
                [0.0; 4]
            } else {
                let [l, t, r, b] = self.background_box(n, rect, part.inner).1;
                [t - top, r - right, b - bottom, l - left]
            };
            let shown = match part.shown {
                crate::mask::Shown::All if whole => {
                    list.rect_corners_xy(outer, WHITE, rx, ry, scale);
                    continue;
                }
                crate::mask::Shown::All => {
                    list.ring_widths(outer, WHITE, widths, rx, ry, scale);
                    continue;
                }
                shown => shown,
            };
            // A picture: in its box alone when nothing is left out of it, else through the ring.
            if whole {
                let clipped = outer != rect;
                if clipped {
                    list.push_clip(outer);
                }
                self.paint_shown(host, list, n, &images, &shown, rect, scale);
                if clipped {
                    list.pop_clip();
                }
            } else {
                list.push_mask_layer();
                list.ring_widths(outer, WHITE, widths, rx, ry, scale);
                list.begin_masked_content();
                list.push_isolated_layer(1.0, None);
                self.paint_shown(host, list, n, &images, &shown, rect, scale);
                list.pop_layer();
                list.pop_layer();
            }
        }
    }

    /// What a part of a mask shows (`mask::Shown`), its pictures in white.
    #[allow(clippy::too_many_arguments)]
    fn paint_shown(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, images: &[crate::page::Image], shown: &crate::mask::Shown, rect: Rect, scale: f32) {
        use crate::mask::Shown;
        match shown {
            Shown::Nothing => {}
            Shown::All => list.rect(rect, 0xFFFF_FFFF, 0.0, None),
            Shown::Layer(i) => {
                self.paint_mask_layer(host, list, n, *i, images, rect, scale);
            }
            Shown::Either(a, b) => {
                self.paint_shown(host, list, n, images, b, rect, scale);
                self.paint_shown(host, list, n, images, a, rect, scale);
            }
            Shown::Through(a, b) => {
                list.push_mask_layer();
                self.paint_shown(host, list, n, images, b, rect, scale);
                list.begin_masked_content();
                list.push_isolated_layer(1.0, None);
                self.paint_shown(host, list, n, images, a, rect, scale);
                list.pop_layer();
                list.pop_layer();
            }
        }
    }

    /// The borders of the part of a box a fill command is of (left, top, right, bottom): a box cut between lines has its
    /// first and last ones at its two ends.
    fn borders_of_part(&self, n: usize, c: &core::PaintCommand, commands: &[core::PaintCommand]) -> [f32; 4] {
        let node = &self.page.nodes[n];
        let mut widths = node.style.border().map(|w| w as f32);
        if node.style.display() == crate::style::DISPLAY_INLINE {
            let mut parts = commands.iter().filter(|o| o.kind == core::PAINT_FILL && o.node == c.node);
            let first = parts.next().is_none_or(|first| std::ptr::eq(first, c));
            let last = parts.next_back().is_none_or(|last| std::ptr::eq(last, c));
            let (left, right) = if node.style.text_direction_rtl() { (last, first) } else { (first, last) };
            widths = [if left { widths[0] } else { 0.0 }, widths[1], if right { widths[2] } else { 0.0 }, widths[3]];
        }
        widths
    }

    /// Opens the layers of a background seen only where its box's border is (`background-clip: border-area`), its lines
    /// drawn, not its colours: what follows, up to two `pop_layer`.
    fn begin_border_area(&self, list: &mut DrawList, n: usize, rect: Rect, borders: &BorderArea, scale: f32) {
        const WHITE: u32 = 0xFFFF_FFFF;
        let [left, top, right, bottom] = borders.widths;
        let widths = [top, right, bottom, left];
        let sides: crate::page::BorderSides = std::array::from_fn(|i| {
            let line = self.page.nodes[n].border_sides.as_ref().map_or(crate::page::BorderLine::Solid, |sides| sides[i].line);
            // (A groove's two halves are one here.)
            let line = if line == crate::page::BorderLine::TwoTone { crate::page::BorderLine::Solid } else { line };
            crate::page::BorderSide { line, rgba: WHITE, inner_rgba: WHITE }
        });
        list.push_mask_layer();
        if borders.radii == [0.0; 4] || !border_shapes(list, rect, widths, borders.radii, borders.oval, &sides, scale) {
            paint::border_sides(list, rect, widths, &sides, borders.view);
        }
        list.begin_masked_content();
        list.push_isolated_layer(1.0, None);
    }

    /// Its background layers that have boxes of their own (`background_boxes`), the lowest first: each from its origin
    /// box, cut at its clip box, its corners the border box's less the insets beside them (CSS Backgrounds 3 §5.2).
    #[allow(clippy::too_many_arguments)]
    fn paint_boxed_layers(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, rect: Rect, radii: Corners, oval: Option<(Corners, Corners)>, scale: f32, borders: Option<&BorderArea>) {
        let Some(background) = self.page.nodes[n].background.as_deref() else { return };
        let layers: Vec<crate::page::Image> = background.layers().into_iter().map(|l| crate::page::Image { under: None, ..l.clone() }).collect();
        let boxes = self.page.nodes[n].background_boxes.clone();
        let (tile_width, tile_height) =
            lilyframe_compiler::gradient::raster_tiles(round(self.bounds.w * scale) as i32, round(self.bounds.h * scale) as i32);
        let placement = Placement { x: -self.bounds.x, y: -self.bounds.y - self.shift(Some(n)), tile_width, tile_height };
        let count = layers.len();
        for (i, mut layer) in layers.into_iter().enumerate() {
            // (The boxes list the top layer first.)
            let [origin, clip] = boxes[count - 1 - i];
            layer.origin = origin;
            if let Some(borders) = borders.filter(|_| clip == 4) {
                self.begin_border_area(list, n, rect, borders, scale);
                self.paint_image_list(host, list, n, std::slice::from_ref(&layer), rect, 0.0, scale, false, Some(placement), None);
                list.pop_layer();
                list.pop_layer();
                continue;
            }
            let (at, [left, top, right, bottom]) = self.background_box(n, rect, clip);
            let less = |r: f32, a: f32, b: f32| (r - a.max(b)).max(0.0);
            let corners = [less(radii[0], left, top), less(radii[1], right, top), less(radii[2], right, bottom), less(radii[3], left, bottom)];
            let layered = if at == rect {
                false
            } else if let Some((rx, ry)) = oval {
                let (beside, above) = ([left, right, right, left], [top, top, bottom, bottom]);
                let rx: Corners = std::array::from_fn(|c| (rx[c] - beside[c]).max(0.0));
                let ry: Corners = std::array::from_fn(|c| (ry[c] - above[c]).max(0.0));
                list.push_rounded_clip_xy(if list.has_matrix() { at } else { snap(at, scale) }, rx, ry, scale)
            } else if corners.iter().any(|&r| r > 0.0) {
                list.push_rounded_clip(if list.has_matrix() { at } else { snap(at, scale) }, corners, scale)
            } else {
                list.push_clip(at);
                false
            };
            self.paint_image_list(host, list, n, std::slice::from_ref(&layer), rect, corners[0], scale, false, Some(placement), None);
            if at != rect {
                list.pop_rounded_clip(layered);
            }
        }
    }

    /// The image trace's (`images::trace_images`) account of each picture a node names, a line each time what would draw
    /// it changes (`named_state`): whether the core gave its box a fill command (what its pictures are drawn at: none for a
    /// box compiled hidden or faded out), its fill, its opacities, its visibility and its box. A picture a page names that
    /// the view never asks its store for (no line of the view's own: drawn, unknown, unsized…) shows here why.
    fn trace_named(&self, commands: &[core::PaintCommand], owners: &[Option<usize>]) {
        let filled: HashSet<usize> =
            commands.iter().zip(owners).filter(|(c, _)| c.kind == core::PAINT_FILL).filter_map(|(_, o)| *o).collect();
        let view = (self.bounds.w, self.bounds.h);
        for (n, node) in self.page.nodes.iter().enumerate() {
            let mut named: Vec<&crate::page::Image> = node.background.as_deref().map(|b| b.layers()).unwrap_or_default();
            named.extend(node.image.as_deref());
            for image in named {
                if lilyframe_compiler::gradient::is_gradient(&image.address) {
                    continue;
                }
                let laid = self.doc.box_of(n).map(|b| (b.x, b.y, b.width, b.height));
                let state = NamedState {
                    tag: node.tag.as_deref(),
                    node: n,
                    filled: filled.contains(&n),
                    rgba: node.style.rgba(),
                    alpha: image.alpha,
                    group: node.group_opacity,
                    visibility: node.visibility,
                    size: laid.map(|(_, _, w, h)| (w, h)),
                    view,
                }
                .to_string();
                let at = laid.map_or_else(String::new, |(x, y, _, _)| format!(" at {x:.0},{y:.0}"));
                crate::images::trace_image!(
                    "named",
                    format!("{} {state}", image.address),
                    "{}: named by {state}{at}",
                    crate::images::traced(&image.address)
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_images(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, border: Rect, radius: f32, scale: f32, backgrounds: bool) {
        // Its gradients dithered at their place on the page (the document's coordinates: less the view's corner and the
        // box's scroll shift), on the tiles Edge would cut a view this size into (the C# host's PaintImages, 4baaf022).
        let (tile_width, tile_height) =
            lilyframe_compiler::gradient::raster_tiles(round(self.bounds.w * scale) as i32, round(self.bounds.h * scale) as i32);
        let placement = Placement { x: -self.bounds.x, y: -self.bounds.y - self.shift(Some(n)), tile_width, tile_height };
        // The root element's background images (its own, or the body's the compiler moved to it) are the canvas's: painted
        // over all of it that is seen, the window's area where the page has scrolled to (the C# host's d3979b61).
        let canvas = (self.page.nodes[self.page.root()].children.first() == Some(&n)).then(|| {
            let sideways = if self.holds_scroll() { round(self.scroll_x * scale) / scale } else { 0.0 };
            Rect::new(self.bounds.x + sideways, self.bounds.y, self.bounds.w, self.bounds.h)
        });
        // As they were drawn in the last frame, when nothing they come from changed (not the canvas's, which are the
        // window's; and each is looked at when the pictures are traced).
        let place = (canvas.is_none() && !crate::images::trace_images()).then(|| self.painted_place(list, n, border, radius, scale));
        if let Some(place) = &place
            && self.paint_again(host, list, n, place, backgrounds, placement)
        {
            return;
        }
        // Its background layers, the lowest first (`Image::under`), then its picture.
        let mut images: Vec<crate::page::Image> = Vec::new();
        if backgrounds && let Some(background) = self.page.nodes[n].background.as_deref() {
            images.extend(background.layers().into_iter().map(|l| crate::page::Image { under: None, ..l.clone() }));
        }
        if let Some(picture) = self.page.nodes[n].image.as_deref() {
            images.push(picture.clone());
        }
        let pictures = self.paint_image_list(host, list, n, &images, border, radius, scale, false, Some(placement), canvas);
        if let Some(place) = place {
            self.keep_painted(n, images, place, pictures);
        }
    }

    /// A node's images drawn in its border box; with `mask`, a mask's picture in white (its alpha the coverage the mask
    /// layer multiplies the background by), without the grey of a picture not there yet. With `placement`, its gradients
    /// dithered as Edge's GPU raster dithers them (not a mask's). The root element's background images are painted over
    /// `canvas` (the canvas, as much of it as is seen), positioned in its box all the same (CSS Backgrounds 3 §2.11.1).
    /// Gives what it drew, when the same is to be drawn as long as nothing of it changes (`view_painted`); None when one
    /// of them is still to come, moves, or is drawn by the part of it the window shows.
    #[allow(clippy::too_many_arguments)]
    fn paint_image_list(
        &mut self,
        host: &mut dyn Host,
        list: &mut DrawList,
        n: usize,
        images: &[crate::page::Image],
        border: Rect,
        radius: f32,
        scale: f32,
        mask: bool,
        placement: Option<Placement>,
        canvas: Option<Rect>,
    ) -> Option<Vec<painted::DrawnPicture>> {
        let mut drawn_as = Vec::new();
        let mut stays = true;
        let unit = self.painted_scale(n);
        for (layer, image) in images.iter().enumerate() {
            // A gradient: drawn at the size it is shown at, as an image without a natural size (its area's).
            let gradient = lilyframe_compiler::gradient::is_gradient(&image.address)
                .then(|| gradient_of(&image.address))
                .flatten();
            if lilyframe_compiler::gradient::is_gradient(&image.address) && gradient.is_none() {
                continue;
            }
            // (An svg a script changes at each frame: what it is depends on its picture before, none of it read here.)
            let mut before = if gradient.is_none() && !mask && !image.is_background && radius <= 0.5 { self.svg_before(host, n, &image.address) } else { None };
            if image.alpha <= 0.0 || (gradient.is_none() && before.is_none() && !host.has_image(&image.address)) {
                stays &= image.alpha <= 0.0;
                if gradient.is_none() && image.alpha <= 0.0 {
                    crate::images::trace_image!("transparent", image.address, "{}: named by the page, at opacity 0 (nothing drawn)", crate::images::traced(&image.address));
                } else if gradient.is_none() {
                    crate::images::trace_image!("unknown", image.address, "{}: named by the page, not in its image store (nothing drawn)", crate::images::traced(&image.address));
                }
                continue;
            }
            let parent = self.page.nodes[n].parent.unwrap_or(n);
            let width = self.doc.box_of(parent).map(|b| b.width).unwrap_or(border.w as f64);
            // Its borders, its size and its place are lengths of the page: measured in its box as it is laid out, then put where
            // the box is painted. (Under a scaled parent they kept their full size, a mask too.)
            let (laid, painted) = laid_and_painted(border, unit);
            let own = match (image.is_background, image.origin) {
                (true, 0) => laid,
                (true, 2) => paint::inset(laid, &self.page.nodes[n].style, width, true),
                (background, _) => paint::inset(laid, &self.page.nodes[n].style, width, !background),
            };
            let area = painted(own);
            let mut clip = if image.is_background { canvas.unwrap_or(border) } else { area };
            let alpha = round(255.0 * image.alpha.clamp(0.0, 1.0) as f32) as u32;
            if area.w <= 0.0 || area.h <= 0.0 {
                if gradient.is_none() {
                    crate::images::trace_image!("empty", image.address, "{}: its box is empty, {}x{} (nothing drawn)", crate::images::traced(&image.address), area.w, area.h);
                }
                continue;
            }
            let natural = match &before {
                _ if gradient.is_some() => Some((own.w, own.h)),
                Some(b) => Some((b.natural.0 as f32, b.natural.1 as f32)),
                None => host.image_size(&image.address).map(|(w, h)| (w as f32, h as f32)),
            };
            let Some(natural) = natural else {
                stays = false;
                crate::images::trace_image!("unsized", image.address, "{}: no natural size (a grey box drawn in its place)", crate::images::traced(&image.address));
                if !mask {
                    list.rect(clip, (if image.is_background { 0x5A5A5A00 } else { 0xDDDDDD00 }) | alpha, 0.0, None);
                }
                continue;
            };
            let (nw, nh) = natural;
            let (nw, nh) = if image.is_background && gradient.is_none() {
                host.image_size_in(&image.address, own.w, own.h).unwrap_or((nw, nh))
            } else {
                (nw, nh)
            };
            if nw <= 0.0 || nh <= 0.0 {
                continue;
            }
            let (sw, sh) = paint::image_size(&image.size, own, nw, nh);
            if sw <= 0.0 || sh <= 0.0 {
                continue;
            }
            let (x, y) = paint::image_position(&image.position, own, sw, sh);
            let Rect { mut x, mut y, mut w, mut h } = painted(Rect::new(x, y, sw, sh));
            let repeat: Vec<&str> = image.repeat.split(' ').filter(|s| !s.is_empty()).collect();
            let rx = |s: &str| matches!(s, "repeat" | "repeat-x" | "space" | "round");
            let ry = |s: &str| matches!(s, "repeat" | "repeat-y" | "space" | "round");
            let mut repeat_x = repeat.first().is_some_and(|&s| rx(s));
            let mut repeat_y = !repeat.is_empty() && ry(if repeat.len() > 1 { repeat[1] } else { repeat[0] });
            if repeat.len() == 1 && repeat[0] == "repeat-x" {
                repeat_y = false;
            }
            if repeat.len() == 1 && repeat[0] == "repeat-y" {
                (repeat_x, repeat_y) = (false, true);
            }
            let density = scale.max(1.0);
            let halves = painted::halves([x, y, x + w, y + h], density);
            if !repeat_x && !repeat_y {
                (x, y, w, h) = paint::snap_image(x, y, w, h, density);
            }
            let mut key = image.address.clone();
            // A large slanted or round gradient drawn small, to be stretched while its pixels are being made.
            let mut meanwhile = None;
            // One that changes at each frame (`moving`).
            let mut moves = false;
            let mut sized = false;
            let mut start_x = if repeat_x { x - ((x - clip.x) / w).ceil() * w } else { x };
            let mut start_y = if repeat_y { y - ((y - clip.y) / h).ceil() * h } else { y };
            let mut end_x = if repeat_x { clip.x + clip.w } else { start_x + w };
            let mut end_y = if repeat_y { clip.y + clip.h } else { start_y + h };
            // A small tile repeated many times is drawn by blocks of copies of it, made once: a page's dots every 4 px are
            // tens of images, not 88 000 (and there are at most `MOST_TILES` of them: the rest was left out).
            let turned = list.is_turned();
            let copies = if turned && (repeat_x || repeat_y) {
                // Turned, each tile has edges of its own, smoothed: the page showed between them. One picture of them all, as
                // far as a texture goes.
                let count = |repeated: bool, from: f32, to: f32, size: f32| if repeated { ((to - from) / size - 0.001).ceil().max(1.0) } else { 1.0 };
                let natural = if gradient.is_some() { (1.0, 1.0) } else { (nw, nh) };
                let of = |count: f32, natural: f32, drawn: f32| count.min((2048.0 / natural.max(drawn * density).ceil()).floor()).clamp(1.0, 256.0) as u32;
                Some((of(count(repeat_x, start_x, end_x, w), natural.0, w), of(count(repeat_y, start_y, end_y, h), natural.1, h))).filter(|&n| n != (1, 1))
            } else if image.is_background || mask {
                let whole = |v: f32| (v - round(v)).abs() < 0.01 && round(v) >= 1.0;
                let count = |repeated: bool, from: f32, to: f32, size: f32| if repeated { ((to - from) / size).ceil() } else { 1.0 };
                let many = count(repeat_x, start_x, end_x, w) * count(repeat_y, start_y, end_y, h) > 64.0;
                let (across, down) = (w * density, h * density);
                let of = |repeated: bool, natural: f32, drawn: f32| if repeated { (256.0 / natural.max(drawn).ceil()).floor().max(1.0) as u32 } else { 1 };
                let natural = if gradient.is_some() { (1.0, 1.0) } else { (nw, nh) };
                Some((of(repeat_x, natural.0, across), of(repeat_y, natural.1, down)))
                    .filter(|&n| many && n != (1, 1) && (!repeat_x || whole(across)) && (!repeat_y || whole(down)))
            } else {
                None
            };
            // (Not of a tile as long as its page likes: a column 9 px wide and 1e9 tall, by blocks of 28, was 33 GB.)
            let copies = copies.filter(|&(across, down)| w * density * across as f32 * h * density * down as f32 <= MOST_PAST_PIXELS);
            // A dithered gradient's strip: a band of whole dither-table periods across (its width), drawn in runs.
            let (mut band, mut band_vertical, mut local) = (0i32, false, false);
            // (Where one that moves is, for the pointer: `reaches`.)
            if !image.is_background && !mask && crate::svg_pointer::moves(&image.address) {
                let (cw, ch) = self.laid_out_size(n, w, h);
                let area = host.svg_overflow(&image.address, cw, ch).unwrap_or([0.0, 0.0, f64::from(cw), f64::from(ch)]);
                self.svg_drawn.insert(n, area.map(|v| v as f32));
            }
            if !repeat_x && !repeat_y && gradient.is_none() && !mask && !image.is_background && alpha == 255 && radius <= 0.5
                && self.paint_svg_parts(host, list, n, &image.address, Rect::new(x, y, w, h), clip, scale)
            {
                stays = false;
                continue;
            }
            let mut dither = None;
            let mut late = None;
            if let Some(b) = before.take().filter(|_| !repeat_x && !repeat_y) {
                let (pw, ph) = (round(w * density).max(1.0) as u32, round(h * density).max(1.0) as u32);
                let (cw, ch) = self.laid_out_size(n, w, h);
                late = self.svg_late(host, n, &image.address, &format!("|{pw}x{ph}|{cw}x{ch}"), &b);
            }
            stays &= late.is_none();
            if late.is_some() {
                // (Shown below, at its box.)
            } else if let Some(gradient) = &gradient {
                sized = true;
                // (Its stops may be lengths of the page: worked out in its size as it is laid out.)
                let css = (w / unit.0 as f32, h / unit.1 as f32);
                // At the screen's density, a pixel for a pixel; along an axis, a strip one pixel thick stretched across.
                let (mut pw, mut ph) = (round(w * density).max(1.0) as u32, round(h * density).max(1.0) as u32);
                let strip = if copies.is_some() { None } else { gradient.axis_aligned() };
                let mut phase = String::new();
                // (Not turned: its strip is drawn in runs, whose edges would show.)
                if let Some(place) = placement.filter(|_| gradient_dithers() && !mask && !turned) {
                    use lilyframe_compiler::gradient::dither_phase;
                    let text = |(s, n, t): (i32, i32, i32)| format!("{s}.{n}.{t}");
                    // Dithered as Edge's GPU raster dithers it, at its place on the page's tiles; a background repeated
                    // over more than one tile is a picture of its own (Blink's tiled image), dithered from its corner.
                    local = ((end_x - start_x) / w - 0.001).ceil() * ((end_y - start_y) / h - 0.001).ceil() > 1.0;
                    let (ox, oy) = if local { (0, 0) } else { (round((x + place.x) * density) as i32, round((y + place.y) * density) as i32) };
                    let (tw, th) = if local { (0, 0) } else { (place.tile_width, place.tile_height) };
                    match strip {
                        Some(vertical) if image.is_background => {
                            band = ((if vertical { pw } else { ph }) as i32 + 14) / 8 * 8;
                            band = band.clamp(8, 32);
                            band_vertical = vertical;
                            if vertical {
                                pw = band as u32;
                            } else {
                                ph = band as u32;
                            }
                            phase = if local {
                                "|dL".to_owned()
                            } else if vertical {
                                format!("|dV{}", text(dither_phase(oy, ph as i32, th)))
                            } else {
                                format!("|dH{}", text(dither_phase(ox, pw as i32, tw)))
                            };
                        }
                        _ => {
                            phase = if local {
                                "|dL".to_owned()
                            } else {
                                format!("|dF{},{}", text(dither_phase(ox, pw as i32, tw)), text(dither_phase(oy, ph as i32, th)))
                            };
                        }
                    }
                    if !local {
                        // (Of a band, the place along it is found where it is drawn: `add_band`.)
                        let (across, down) = ((pw as i32, dither_phase(ox, pw as i32, tw)), (ph as i32, dither_phase(oy, ph as i32, th)));
                        dither = Some(painted::Dither {
                            at: (x, y),
                            across: (band == 0 || !band_vertical).then_some(across),
                            down: (band == 0 || band_vertical).then_some(down),
                        });
                    }
                } else {
                    match strip {
                        Some(true) => pw = 1,
                        Some(false) => ph = 1,
                        None => {}
                    }
                }
                let coarse = if strip.is_none() && copies.is_none() { gradient.coarse_size(css.0.into(), css.1.into(), pw, ph) } else { None };
                if let Some((small_w, small_h)) = coarse {
                    if u64::from(pw) * u64::from(ph) > MOST_GRADIENT_PIXELS {
                        // Small for good: one of 5120 by 5120 pixels (a rounded wave across a page) took 104 MB and a
                        // worker's time, nothing in its place meanwhile.
                        (pw, ph) = (small_w, small_h);
                        phase.clear();
                        dither = None;
                    } else {
                        meanwhile = Some(format!("{}|{small_w}x{small_h}|{}x{}", image.address, css.0, css.1));
                    }
                }
                // (Repeated, its box holding one tile of it, as a background is unless told otherwise.)
                let alone = ((end_x - start_x) / w - 0.001).ceil() * ((end_y - start_y) / h - 0.001).ceil() <= 1.0 && !(mask || list.has_matrix());
                let mut by_bands = alone && strip.is_none() && copies.is_none() && u64::from(pw) * u64::from(ph) > MOST_GRADIENT_PIXELS;
                if !by_bands && (pw.max(ph) > LONGEST_RASTER || u64::from(pw) * u64::from(ph) > 16 * MOST_GRADIENT_PIXELS) {
                    // A length no texture has: a box 1e9 px tall was a strip of 4 GB. One that goes down is drawn by its rows
                    // too, those the window shows, dithered as it was; else no larger than a texture, stretched.
                    by_bands = alone && strip == Some(true);
                    if !by_bands {
                        (band, dither) = (0, None);
                        phase.clear();
                        match strip {
                            Some(true) => pw = 1,
                            Some(false) => ph = 1,
                            None => {
                                let over = (f64::from(pw) * f64::from(ph) / (16 * MOST_GRADIENT_PIXELS) as f64).sqrt().max(1.0);
                                (pw, ph) = ((f64::from(pw) / over).max(1.0) as u32, (f64::from(ph) / over).max(1.0) as u32);
                            }
                        }
                        ph = ph.min(LONGEST_RASTER);
                    }
                }
                pw = pw.min(LONGEST_RASTER);
                if strip.is_none() && copies.is_none() && u64::from(pw) * u64::from(ph) >= crate::images::WORKER_PIXELS
                    && let Some(most) = host.gradients_at_once(false)
                {
                    // (Small, it is the same to a level, when it has no edge.)
                    let (fine_w, fine_h) = coarse.unwrap_or((pw, ph));
                    let pixels = u64::from(fine_w) * u64::from(fine_h);
                    if let Some(less) = self.gradients_moving.smaller(n, moving::place(layer, mask), &image.address, pixels, self.frames, most) {
                        let side = |p: u32| ((f64::from(p) * less) as u32).max(1);
                        (pw, ph) = (side(fine_w), side(fine_h));
                        // (Its dither, a level at most, is not seen of what moves.)
                        phase.clear();
                        (band, dither, meanwhile) = (0, None, None);
                        (by_bands, moves, stays) = (false, true, false);
                        // (Its own pixels, once it stands still.)
                        self.rasters_pending = true;
                    }
                }
                key = format!("{}|{pw}x{ph}|{}x{}{phase}", image.address, css.0, css.1);
                if dither.is_some()
                    && (band, by_bands) == (0, false)
                    && let Some(made) = self.gradients_moving.carried(n, moving::place(layer, mask), &key, self.frames)
                {
                    (key, dither, stays) = (made, None, false);
                    // (Dithered for where it is, once it rests.)
                    self.rasters_pending = true;
                }
                if by_bands {
                    stays = false;
                    list.push_clip(clip);
                    let across = placement.filter(|_| band > 0).map(|place| (band, place));
                    self.paint_gradient_bands(host, list, n, &image.address, &key, (pw, ph), css, across, Rect::new(start_x, start_y, w, h), clip, alpha, density);
                    list.pop_clip();
                    continue;
                }
            } else if host.is_svg(&image.address) {
                let (pw, ph) = (round(w * density).max(1.0) as u32, round(h * density).max(1.0) as u32);
                // Its pixels and the CSS size of the box it fills: an svg with no view box nor size is drawn in that box, a
                // user unit to a CSS pixel. That size is the box's as laid out: an ancestor's scale (an axis-aligned
                // transform, which the core bakes into the rectangles it paints) changes its pixels, not its user units
                // (Tadpole's graph, scaled by its zoom, drew its wires at full size and cut).
                let (cw, ch) = self.laid_out_size(n, w, h);
                let mut at_size = format!("{}|{pw}x{ph}|{cw}x{ch}", image.address);
                // Where its user space's origin is painted, and how many pixels of the page a user unit covers.
                let (ox, oy, kx, ky) = (x, y, w / cw, h / ch);
                // The part of its user space it draws: its box, or with its overflow visible what it draws past it.
                let mut drawn = [0.0, 0.0, f64::from(cw), f64::from(ch)];
                let mut is_past = false;
                // An inline svg whose overflow is visible (the compiler writes it on its root): what it draws past its box
                // drawn too, its raster covering that area and not cut at the box (Tadpole's graph draws its wires in an
                // svg of 1×1 px). Its ancestors' clips still cut it.
                if !image.is_background
                    && !mask
                    && !repeat_x
                    && !repeat_y
                    && let Some(a) = host.svg_overflow(&image.address, cw, ch)
                {
                    (drawn, is_past) = (a, true);
                    let (ax, ay) = (x + a[0] as f32 * kx, y + a[1] as f32 * ky);
                    let (aw, ah) = ((a[2] - a[0]) as f32 * kx, (a[3] - a[1]) as f32 * ky);
                    let (apw, aph) = (round(aw * density).max(1.0) as u32, round(ah * density).max(1.0) as u32);
                    let past = format!("{}|{apw}x{aph}|{cw}x{ch}|@{},{},{},{}", image.address, a[0], a[1], a[2], a[3]);
                    // (Past `MOST_PAST_PIXELS`: what of it is in the window, below; under a turn, where that is not known, a few
                    // times more, or its box alone.)
                    let most = if list.has_matrix() { 4.0 * MOST_PAST_PIXELS } else { MOST_PAST_PIXELS };
                    if apw <= 8192 && aph <= 8192 && apw as f32 * aph as f32 <= most && host.has_image(&past) {
                        at_size = past;
                        (x, y, w, h) = (ax, ay, aw, ah);
                        (start_x, start_y, end_x, end_y) = (ax, ay, ax + aw, ay + ah);
                        clip = Rect::new(ax, ay, aw, ah);
                    }
                }
                // Too large for one texture (8192 px a side, Direct3D 11 at feature level 10's; Tadpole's Files view draws
                // its call lines in one svg of 1012×11409 px, which was not drawn at all): only what of it is in the
                // window, an area of its user space on a grid of 512 units (a pan draws it again only past a step).
                const LARGEST: f32 = 8192.0;
                const STEP: f64 = 512.0;
                let (full_w, full_h) = ((drawn[2] - drawn[0]) as f32 * kx * density, (drawn[3] - drawn[1]) as f32 * ky * density);
                if (full_w > LARGEST || full_h > LARGEST || is_past && full_w * full_h > MOST_PAST_PIXELS)
                    && !image.is_background
                    && !mask
                    && !repeat_x
                    && !repeat_y
                    && !list.has_matrix()
                    && kx > 0.0
                    && ky > 0.0
                {
                    stays = false;
                    let view = self.bounds;
                    let unit = |p: f32, o: f32, k: f32| f64::from((p - o) / k);
                    // (A drawing that moves out of its box is drawn again at each of its moments: no more than is seen.)
                    let (step, around) = if is_past { (STEP / 4.0, 0.0) } else { (STEP, STEP) };
                    let a = [
                        drawn[0].max((unit(view.x, ox, kx) / step).floor() * step - around),
                        drawn[1].max((unit(view.y, oy, ky) / step).floor() * step - around),
                        drawn[2].min((unit(view.x + view.w, ox, kx) / step).ceil() * step + around),
                        drawn[3].min((unit(view.y + view.h, oy, ky) / step).ceil() * step + around),
                    ];
                    let (ax, ay) = (ox + a[0] as f32 * kx, oy + a[1] as f32 * ky);
                    let (aw, ah) = ((a[2] - a[0]) as f32 * kx, (a[3] - a[1]) as f32 * ky);
                    let (apw, aph) = (round(aw * density).max(1.0) as u32, round(ah * density).max(1.0) as u32);
                    let part = format!("{}|{apw}x{aph}|{cw}x{ch}|@{},{},{},{}", image.address, a[0], a[1], a[2], a[3]);                    if a[2] > a[0] && a[3] > a[1] && (apw as f32) <= LARGEST && (aph as f32) <= LARGEST && host.has_image(&part) {
                        at_size = part;
                        (x, y, w, h) = (ax, ay, aw, ah);
                        (start_x, start_y, end_x, end_y) = (ax, ay, ax + aw, ay + ah);
                        clip = Rect::new(ax, ay, aw, ah);
                    }
                }
                if host.has_image(&at_size) {
                    (key, sized) = (at_size, true);
                }
            }
            let inner = if image.is_background || mask { 0.0 } else { (radius - (area.x - border.x).max(area.y - border.y)).max(0.0) };
            let shown = (w * density, h * density);
            // A picture that is not its box (`object-fit`): the box's corners cut it where it reaches them, not its own.
            // (An svg drawn past its box is cut by none.)
            let own = clip == area;
            let fills = |a: f32, b: f32| (a - b).abs() * density <= 1.01;
            let cut = (own && inner > 0.5 && !(fills(x, area.x) && fills(y, area.y) && fills(x + w, area.x + area.w) && fills(y + h, area.y + area.h)))
                .then_some((area, inner));
            let inner = if own && cut.is_none() { inner } else { 0.0 };
            // A mask: its picture in white (the host's store keys it so), its raster tracked apart from a background's.
            let mut tracked = if mask { format!("{}|mask", image.address) } else { image.address.clone() };
            // (The same picture in two layers of the box, each at its size: neither is the size the other was. Each let the
            // other's go, and both were made and sent to the GPU again at every frame.)
            let same = images[..layer].iter().filter(|i| i.address == image.address).count();
            if same > 0 {
                tracked.push_str(&format!("|{same}"));
            }
            if let Some((across, down)) = copies {
                key.push_str(&format!("|*{across}x{down}"));
            }
            if mask {
                key.push_str("|mask");
            }
            if moves {
                host.gradients_at_once(true);
            }
            // (A photograph, or any picture a worker opens: not one drawn here, a gradient or an svg.)
            let opened = gradient.is_none() && !sized && late.is_none() && !self.changing.standing;
            let of = moving::place(layer, mask);
            if opened {
                self.changing.wants(n, of, &image.address);
            }
            let mut texture = match late {
                Some(shown) => Some(shown),
                None if inner > 0.5 => host.image(&key, Some((area.w, area.h, inner)), shown),
                None => host.image(&key, None, shown),
            };
            if moves {
                host.gradients_at_once(false);
            }
            let stamp = host.image_stays().filter(|_| texture.is_some());
            stays &= stamp.is_some();
            if gradient.is_some() && texture.is_none() && host.image_pending(&key) {
                // Not made yet (a large gradient on a worker, or one whose size has not stood still: a window resized
                // live): the size a pixel away, else the size it was last drawn at, stretched to this one. (Only the
                // first was drawn: a box whose size changed by more than a pixel lost its gradient until its worker was
                // done, a blink at every size of a window being resized.)
                self.rasters_pending = true;
                self.gradients_waited.ask(n, Some(&key), self.frames);
                let other = self.twin_rasters.get(n, &tracked).or_else(|| self.shown_rasters.get(n, &tracked)).filter(|o| **o != key).cloned();
                // (Else the gradient it was before: late by a frame or two, not gone.)
                let other = other.or_else(|| self.gradients_moving.last(n, moving::place(layer, mask)).map(str::to_owned));
                texture = other.and_then(|other| host.image(&other, None, shown));
                // (Nothing of it drawn yet: a small one, made at once, stretched.)
                if texture.is_none()
                    && let Some(mut small) = meanwhile.take()
                {
                    if mask {
                        small.push_str("|mask");
                    }
                    texture = host.image(&small, None, shown);
                    if texture.is_some() {
                        self.show_raster(host, n, &tracked, &small);
                    }
                }
            } else if texture.is_none() {
                if host.image_pending(&key) {
                    // A raster image a worker is decoding: drawn at a later frame.
                    self.rasters_pending = true;
                    self.images_decoding = true;
                }
                // (One it had at another size is stretched until then: a background that grew with the scroll was gone for the
                // time of a decode at each of its sizes, a flash of what is under it.)
                texture = host.image_meanwhile(&key);
                // (Another picture than the box had: that one until then, placed and sized as it was.)
                if texture.is_none() && opened {
                    if !host.image_pending(&key) {
                        self.changing.fails(n, of);
                    } else if let Some(address) = self.stand_in(host, n, of) {
                        stays = false;
                        let former = crate::page::Image { address, under: None, ..image.clone() };
                        self.changing.standing = true;
                        self.paint_image_list(host, list, n, std::slice::from_ref(&former), border, radius, scale, mask, placement, canvas);
                        self.changing.standing = false;
                        continue;
                    }
                }
            } else if sized && texture.is_some() {
                if gradient.is_some() {
                    self.gradients_waited.ask(n, None, self.frames);
                }
                self.show_raster(host, n, &tracked, &key);
                if gradient.is_some()
                    && let Some((tracked, _)) = self.gradients_moving.shows(n, moving::place(layer, mask), &tracked, &key)
                {
                    self.let_go_of_shown(host, n, &tracked);
                }
            }
            if opened && texture.is_some_and(|t| t.texture != 0) {
                self.changing.shows(n, of);
            }
            let Some(texture) = texture.filter(|t| t.texture != 0) else {
                if host.image_refused(&key) {
                    self.lazy.refused.push(((!image.is_background).then_some(n), image.address.to_string()));
                }
                if crate::images::trace_images() && !host.image_pending(&key) {
                    crate::images::trace_image!("textureless", key, "{}: sized, but no texture and none on its way (nothing drawn)", crate::images::traced(&image.address));
                }
                continue;
            };
            crate::images::trace_image!(
                "drawn",
                key,
                "{}: drawn first at {x:.0},{y:.0} {w:.0}x{h:.0} (clip {:.0},{:.0} {:.0}x{:.0}, alpha {alpha})",
                crate::images::traced(&image.address),
                clip.x,
                clip.y,
                clip.w,
                clip.h
            );
            if traces_images() {
                eprintln!(
                    "image {key} {}x{} at {x},{y} {w}x{h} clip {clip:?} area {area:?} repeat {repeat:?} size {} pos {}",
                    texture.width, texture.height, image.size, image.position
                );
            }
            let layered = cut.map(|(area, r)| painted::push_cut(list, area, r, scale));
            list.push_clip(clip);
            if let Some((across, down)) = copies {
                (w, h) = (w * across as f32, h * down as f32);
            }
            // (More than that: only those that can show, where that is known. A tile that covers no whole number of pixels is drawn
            // one by one, and the first 16,384 of them began a window above the window: a page's dots every 10 px, at 125 %,
            // were gone once it had scrolled.)
            const MOST_TILES: u32 = 1 << 18;
            if let Some(seen) = list.seen.filter(|_| ((end_x - start_x) / w).ceil() * ((end_y - start_y) / h).ceil() > 1024.0) {
                stays = false;
                let near = |start: f32, end: f32, size: f32, from: f32, to: f32| (start + ((from - start) / size).floor().max(0.0) * size, end.min(to));
                (start_x, end_x) = near(start_x, end_x, w, seen.x, seen.right());
                (start_y, end_y) = near(start_y, end_y, h, seen.y, seen.bottom());
            }
            let mut picture = painted::DrawnPicture {
                clip,
                cut,
                texture: texture.texture,
                stays: stamp.unwrap_or(0),
                alpha,
                band,
                band_vertical,
                placed: !local && placement.is_some(),
                dither,
                halves,
                tiles: Vec::new(),
            };
            let place = placement.unwrap_or(Placement { x: 0.0, y: 0.0, tile_width: 0, tile_height: 0 });
            let mut tiles = 0;
            let mut ty = start_y;
            while ty < end_y && tiles < MOST_TILES {
                let mut tx = start_x;
                while tx < end_x && tiles < MOST_TILES {
                    let tile = Rect::new(tx, ty, w, h);
                    painted::draw_tile(list, &picture, tile, clip, place, density);
                    if stays && painted::kept_tiles(picture.tiles.len() + 1) {
                        picture.tiles.push(tile);
                    }
                    tx += w;
                    tiles += 1;
                }
                ty += h;
            }
            list.pop_clip();
            if let Some(layered) = layered {
                list.pop_rounded_clip(layered);
            }
            stays &= picture.tiles.len() == tiles as usize;
            if stays {
                drawn_as.push(picture);
            }
        }
        stays.then_some(drawn_as)
    }

    /// A gradient too large to be drawn whole and that a small picture would not give (an edge, a turn: `coarse_size`), of
    /// `pw`×`ph` pixels at `at`: by bands of its rows, those the window shows. (One of 2560 by 2071 pixels, its first 300
    /// rows on screen, took 20 MB.) A strip that goes down, longer than a texture, too: `across`, how many columns of its dither
    /// it has, and its place. A band not made yet shows the gradient small, stretched, for the frame or two it takes.
    #[allow(clippy::too_many_arguments)]
    fn paint_gradient_bands(
        &mut self,
        host: &mut dyn Host,
        list: &mut DrawList,
        n: usize,
        address: &str,
        key: &str,
        (pw, ph): (u32, u32),
        css: (f32, f32),
        across: Option<(i32, Placement)>,
        at: Rect,
        clip: Rect,
        alpha: u32,
        density: f32,
    ) {
        const ROWS: u32 = BAND_ROWS;
        /// Those this far from the window's are kept, for the way back; at rest, the host lets go of what is not drawn.
        const NEAR: u32 = 4;
        // On whole pixels, a row to a row: resampled, each band's edge would mix with its other end's.
        let from = round(at.y * density) / density;
        let row = |y: f32| ((y - from) * density).clamp(0.0, ph as f32);
        let (above, below) = self.hold.as_ref().map_or((0.0, 0.0), |h| (h.above, h.below));
        let top = row((self.bounds.y - above).max(clip.y)).floor() as u32;
        let bottom = row((self.bounds.y + self.bounds.h + below).min(clip.y + clip.h)).ceil() as u32;
        let shown = if bottom > top { top / ROWS..(bottom - 1) / ROWS + 1 } else { 0..0 };
        let name = |band: u32| band_name(key, band);
        let mut late = Vec::new();
        for band in shown.clone() {
            let (first, rows) = (band * ROWS, ROWS.min(ph - band * ROWS));
            let y = from + first as f32 / density;
            let end = if first + rows == ph { at.y + at.h } else { y + rows as f32 / density };
            let place = Rect::new(at.x, y, at.w, end - y);
            match host.image(&name(band), None, (at.w * density, rows as f32)).filter(|t| t.texture != 0) {
                Some(t) => match across {
                    // (A dithered strip: some columns of it, drawn side by side as many times as it takes.)
                    Some((wide, placement)) => add_band(list, t.texture, place, wide, true, Some(placement), density, 0xFFFF_FF00 | alpha),
                    None => list.image(t.texture, place, Rect::new(0.0, 0.0, 1.0, 1.0), 0xFFFF_FF00 | alpha),
                },
                None => {
                    self.rasters_pending |= host.image_pending(&name(band));
                    late.push((place, first, rows));
                }
            }
        }
        // (The next one ahead of a scroll, for it not to be seen small.)
        let mut ahead = None;
        if late.is_empty() && !shown.is_empty() && self.hold.is_none() && self.window_scrolled.is_some_and(|t| t.elapsed() < Duration::from_millis(300)) {
            let next = if self.scrolled_down { Some(shown.end) } else { shown.start.checked_sub(1) };
            if let Some(next) = next.filter(|b| b * ROWS < ph) {
                host.image(&name(next), None, (at.w * density, ROWS as f32));
                ahead = Some(next);
            }
        }
        // (After the bands are asked for: a picture of another size drawn already would have them wait.)
        // (What it was drawn as while it moved, finer.)
        let finer = self.shown_rasters.get(n, address).filter(|r| raster_pixels(address, r) > 16_000).cloned();
        if late.is_empty() && finer.is_some() {
            self.let_go_of_shown(host, n, address);
        }
        if !late.is_empty() {
            let less = (f64::from(pw) * f64::from(ph) / 16_000.0).sqrt();
            let small = |pixels: u32| ((f64::from(pixels) / less) as u32).clamp(1, LONGEST_RASTER);
            let small = finer.unwrap_or_else(|| format!("{address}|{}x{}|{}x{}", small(pw), small(ph), css.0, css.1));
            if let Some(t) = host.image(&small, None, (at.w * density, at.h * density)).filter(|t| t.texture != 0) {
                for (place, first, rows) in late {
                    let part = Rect::new(0.0, first as f32 / ph as f32, 1.0, rows as f32 / ph as f32);
                    list.image(t.texture, place, part, 0xFFFF_FF00 | alpha);
                }
                self.show_raster(host, n, address, &small);
            }
        }
        let of = self.gradient_bands.entry(n).or_default();
        let mut gone = Vec::new();
        // (The bands of its other sizes go with the first of this one.)
        of.retain(|(k, bands, _)| {
            let other = k != key && k.starts_with(address) && k.as_bytes().get(address.len()) == Some(&b'|');
            if other {
                gone.extend(bands.iter().map(|&b| band_name(k, b)));
            }
            !other
        });
        if !of.iter().any(|(k, ..)| k == key) {
            of.push((key.to_owned(), Vec::new(), 0));
        }
        if self.bands_drawn.last() != Some(&n) {
            self.bands_drawn.push(n);
        }
        if let Some((_, bands, drawn)) = of.iter_mut().find(|(k, ..)| k == key) {
            *drawn = self.frames;
            bands.extend(shown.start.saturating_sub(1)..(shown.end + 1).min(ph.div_ceil(ROWS)));
            bands.sort_unstable();
            bands.dedup();
            let near = shown.start.saturating_sub(NEAR)..shown.end + NEAR;
            bands.retain(|b| {
                let kept = near.contains(b);
                if !kept {
                    gone.push(name(*b));
                } else if !shown.contains(b) && ahead != Some(*b) {
                    host.raster_unwanted(&name(*b));
                }
                kept
            });
        }
        // (Another node may show the same picture: it has its bands made again.)
        for raster in gone {
            self.let_go_of_raster(host, &raster);
        }
    }

    /// An inline svg as large as a window and made of plain shapes, drawn in `at` by its parts, pixel for pixel: the squares of
    /// one colour as rectangles, the others from their texture. Whether it was.
    #[allow(clippy::too_many_arguments)]
    fn paint_svg_parts(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, address: &str, at: Rect, clip: Rect, scale: f32) -> bool {
        const LEAST: f32 = 512.0 * 512.0;
        let pixels = [at.x * scale, at.y * scale, at.w * scale, at.h * scale];
        // (Turned, zoomed out under a pixel a unit, or between two pixels: its squares would show.)
        if scale < 1.0 || pixels[2] * pixels[3] < LEAST || list.has_matrix() || svg_root(address).is_none_or(|root| root.contains("overflow")) || pixels.iter().any(|v| (v - v.round()).abs() > 0.002) {
            return false;
        }
        let (cw, ch) = self.laid_out_size(n, at.w, at.h);
        let key = format!("{address}|{}x{}|{cw}x{ch}", pixels[2].round() as u32, pixels[3].round() as u32);
        if !host.has_image(&key) {
            return false;
        }
        let Some(parts) = host.svg_parts(n, &key) else { return false };
        let place = |[x, y, w, h]: [u32; 4]| Rect::new(at.x + x as f32 / scale, at.y + y as f32 / scale, w as f32 / scale, h as f32 / scale);
        list.push_clip(clip);
        for &(r, rgba) in &parts.flat {
            list.rect(place(r), rgba, 0.0, None);
        }
        let (tw, th) = (parts.size.0 as f32, parts.size.1 as f32);
        for &(r, [left, top]) in &parts.crossed {
            let uv = Rect::new(left as f32 / tw, top as f32 / th, r[2] as f32 / tw, r[3] as f32 / th);
            list.image(parts.texture, place(r), uv, 0xFFFF_FFFF);
        }
        list.pop_clip();
        true
    }

    /// The picture an inline svg's node showed last, when `address` is that svg changed by a script (the same root
    /// element, its `overflow` hidden) and the host draws such on other threads.
    fn svg_before(&self, host: &dyn Host, n: usize, address: &str) -> Option<SvgBefore> {
        let root = svg_root(address)?;
        let (shown, raster) = self.shown_rasters.last(n)?;
        if shown == address || svg_root(shown) != Some(root) || root.contains("overflow") {
            return None;
        }
        let t = host.late_raster(raster)?;
        Some(SvgBefore { address: shown.len(), raster: raster.clone(), natural: (t.width, t.height) })
    }

    /// The texture to show now for `address` at `size` (a key's end), drawn on another thread while the node shows the one
    /// it had (`svg_before`); None when it is to be drawn at once (its size changed, no picture before).
    fn svg_late(&mut self, host: &mut dyn Host, n: usize, address: &str, size: &str, before: &SvgBefore) -> Option<ImageTexture> {
        let flying = self.late_svgs.remove(&n).filter(|k| k.ends_with(size) && svg_root(k) == svg_root(address));
        if before.raster.get(before.address..) != Some(size) {
            return None;
        }
        let late = host.svg_late(&format!("{address}{size}"), flying.as_deref(), &before.raster)?;
        if let Some(raster) = late.drawn {
            let of = raster[..raster.len() - size.len()].to_owned();
            self.shown_rasters.show(n, &of, &raster, self.frames);
            // (The ones it was are let go: a texture, not eight, for a picture that changes at each frame.)
            for (a, r) in self.shown_rasters.take_older(n, self.frames, |a| svg_root(a) == svg_root(&of)) {
                let twin = self.twin_rasters.remove(n, &a);
                for raster in std::iter::once(r).chain(twin) {
                    self.drop_raster(host, &raster);
                }
            }
        }
        if let Some(key) = late.flying {
            self.late_svgs.insert(n, key);
            self.rasters_pending = true;
            self.images_decoding = true;
        }
        Some(late.texture)
    }

    /// Notes the raster `n` shows `address` at (the C# host's LilyImagePainter.Show). The size it showed it at before (a
    /// window resized, a page zoomed) is let go, here and on the GPU, once no other node shows it: resizing does not pile
    /// rasters up. A size a pixel away is kept beside it instead: a scroll by a fraction of a pixel moves the snapped edges
    /// of a picture (403×373, then 403×372), and dropping the other size made it again at each move.
    fn show_raster(&mut self, host: &mut dyn Host, n: usize, address: &str, key: &str) {
        let before = self.shown_rasters.show(n, address, key, self.frames);
        if before.is_none() {
            self.new_rasters.insert(n, self.frames);
        }
        // (A large one, changed by a script again: the ones it was go at once. Eight of a window's size were 125 MB.)
        if before.is_none()
            && raster_pixels(address, key) > LARGE_RASTER
            && let Some(root) = svg_root(address)
        {
            for (a, r) in self.shown_rasters.take_older(n, self.frames, |a| svg_root(a) == Some(root)) {
                let twin = self.twin_rasters.remove(n, &a);
                for raster in std::iter::once(r).chain(twin) {
                    self.drop_raster(host, &raster);
                }
            }
        }
        let Some(before) = before.filter(|b| b != key) else { return };
        let twin = self.twin_rasters.get(n, address).cloned();
        if pixel_apart(&before, key, address) {
            self.twin_rasters.show(n, address, &before, self.frames);
            if let Some(t) = twin.filter(|t| t != key && *t != before) {
                self.drop_raster(host, &t);
            }
            return;
        }
        self.twin_rasters.remove(n, address);
        self.drop_raster(host, &before);
        if let Some(t) = twin.filter(|t| t != key) {
            self.drop_raster(host, &t);
        }
    }

    /// The pictures the nodes that showed another in the last frame had before it (one a script changes at each frame, an
    /// animated icon): the last `NodeRasters::KEPT` stay, and all those that frame drew, however many. (Let go of as each new
    /// one was shown, a box of 26 gradients gave back the first 18 of the frame being made: they were drawn white, or as what
    /// their textures had become, and made again at each frame.)
    fn let_go_of_older(&mut self, host: &mut dyn Host) {
        for key in self.gradients_waited.given_up() {
            host.raster_unwanted(&key);
        }
        // (A node that drew a large gradient by bands, and another in the last frame: those of the one before.)
        let mut went = Vec::new();
        for n in std::mem::take(&mut self.bands_drawn) {
            let Some(of) = self.gradient_bands.get_mut(&n) else { continue };
            let last = of.iter().map(|o| o.2).max().unwrap_or(0);
            for (key, bands, _) in of.extract_if(.., |o| o.2 < last) {
                went.extend(bands.iter().map(|&b| (gone::mark(&band_name(&key, b)), band_name(&key, b), band_pixels(&key))));
            }
        }
        self.rasters_went(went, self.frames);
        for (n, frame) in std::mem::take(&mut self.new_rasters) {
            for (address, raster) in self.shown_rasters.take_past(n, frame) {
                let twin = self.twin_rasters.remove(n, &address);
                for raster in std::iter::once(raster).chain(twin) {
                    self.drop_raster(host, &raster);
                }
            }
        }
    }

    /// What `n` showed `address` at, which it shows no more, let go.
    fn let_go_of_shown(&mut self, host: &mut dyn Host, n: usize, address: &str) {
        let (raster, twin) = (self.shown_rasters.remove(n, address), self.twin_rasters.remove(n, address));
        for raster in raster.into_iter().chain(twin) {
            self.drop_raster(host, &raster);
        }
    }

    // A raster let go once no node shows it, as its last size or the one beside it.
    fn drop_raster(&mut self, host: &mut dyn Host, raster: &str) {
        if !self.shown_rasters.shows(raster) && !self.twin_rasters.shows(raster) {
            self.let_go_of_raster(host, raster);
        }
    }

    /// Rasters no node is known to show any more, noted: given back after a frame without them (`gone::Gone`).
    fn rasters_went(&mut self, rasters: impl IntoIterator<Item = (u64, String, u64)>, frame: u64) {
        for (mark, name, pixels) in rasters {
            self.rasters_gone.add(mark, name, pixels, frame);
        }
    }

    /// The rasters an iframe's page leaves with its host, which draws the page around it: for that one to give them back.
    fn take_rasters(&mut self) -> Vec<(u64, String, u64)> {
        let mut all = self.shown_rasters.take_gone(|_| None);
        all.extend(self.twin_rasters.take_gone(|_| None));
        all.extend(take_bands(&mut self.gradient_bands, |_| None));
        all.extend(self.rasters_gone.take());
        for view in self.iframes.values_mut().filter_map(|f| f.view.as_mut()) {
            all.extend(view.take_rasters());
        }
        all
    }

    /// A raster forgotten, or once the view transition that is on is over: the pictures it keeps may show it.
    fn let_go_of_raster(&mut self, host: &mut dyn Host, raster: &str) {
        if self.transition.is_some() || self.apart.is_some() {
            self.rasters_let_go.push(raster.to_string());
        } else {
            host.forget_image(raster);
        }
    }

    /// Tells the host which fonts this display list draws its text with (as `paint_glyphs` asks for them).
    /// How much finer turned text is rasterized: twice its size when the engine draws text corrected (its coverage looked
    /// up by its colour after sampling keeps Edge's weight there: within 0.5 to 6% of Edge's ink against 4 to 12% at three
    /// times), three times otherwise; LILY_TURNED_TEXT_SCALE overrides (the C# host's f8936d9f).
    fn turned_text_scale(&mut self, host: &mut dyn Host, font_file: &str, size: f32) -> f32 {
        static OVERRIDE: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
        if let Some(scale) = *OVERRIDE.get_or_init(|| {
            std::env::var("LILY_TURNED_TEXT_SCALE").ok().and_then(|v| v.trim().parse::<f32>().ok()).filter(|&s| s >= 1.0)
        }) {
            return scale;
        }
        let corrected = *self.text_corrected.get_or_insert_with(|| host.text_corrected(font_file, size));
        if corrected { 2.0 } else { 3.0 }
    }

    // Whether a display list's commands are, one by one, the same nodes' and kinds' as those a plan was made for.
    fn same_shape(&self, commands: &[core::PaintCommand], plan: &Plan) -> bool {
        commands.len() == plan.owners.len()
            && commands.iter().zip(&plan.kinds).all(|(c, &k)| u32::from(k) == c.kind)
            && commands.iter().zip(&plan.owners).all(|(c, &o)| self.doc.node_of(c.node) == o)
    }

    fn report_fonts(&mut self, host: &mut dyn Host, commands: &[core::PaintCommand], owners: &[Option<usize>]) {
        // Each face, font and drawn size (a scaled box's text comes at its drawn size, document ABI 36).
        let mut faces_and_fonts: Vec<(String, u32, f32, bool)> = Vec::new();
        {
            // (A page has a few of them, and a text most often the one before's: looked for from the last found.)
            let mut seen: Vec<(&str, u32, u32, bool)> = Vec::new();
            let mut last = 0;
            // Inside a non-translation transformation (document ABI 37) a text is rasterized at three times its size.
            let mut turn_stack: Vec<bool> = Vec::new();
            for (c, owner) in commands.iter().zip(owners) {
                match c.kind {
                    core::PAINT_PUSH_TRANSFORM => {
                        let non_translate = c.flags & core::PAINT_PLANE != 0
                            || (c.radii[0] - 1.0).abs() > 1e-4
                            || c.radii[1].abs() > 1e-4
                            || c.radii[2].abs() > 1e-4
                            || (c.radii[3] - 1.0).abs() > 1e-4;
                        let prev = turn_stack.last().copied().unwrap_or(false);
                        turn_stack.push(prev || non_translate);
                    }
                    core::PAINT_POP_TRANSFORM => {
                        turn_stack.pop();
                    }
                    // A text at size 0 draws nothing: no font for it.
                    core::PAINT_TEXT if c.font_size > 0.0 => {
                        let face = owner.map_or("", |n| self.page.nodes[n].text_style.face.as_str());
                        let is_turned = turn_stack.last().copied().unwrap_or(false);
                        let used = (face, c.font, c.font_size.to_bits(), is_turned);
                        if seen.get(last) != Some(&used) {
                            last = seen.iter().position(|s| *s == used).unwrap_or(seen.len());
                            if last == seen.len() {
                                seen.push(used);
                                faces_and_fonts.push((face.to_owned(), c.font, c.font_size, is_turned));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut fonts: Vec<(String, f32)> = Vec::new();
        for (face, font, drawn, turned) in faces_and_fonts {
            let own = self.doc.font_size_of(font);
            let drawn = drawn as f64;
            let base = text_size(own, drawn, self.doc.measured_screen());
            let file = self.font_file(&face);
            let used = if turned {
                let k = self.turned_text_scale(host, &file, base);
                (file, turned_raster_size(base, k))
            } else {
                // (And the step it is drawn from while its size moves: `moving_raster`.)
                let scale = self.pixel_ratio * self.pinch.raster_scale();
                let physical = crate::document::platform_size(drawn, self.doc.measured_screen()) as f32 * scale;
                if (drawn - own).abs() > 0.001 && physical >= MOVING_TEXT {
                    let step = (file.clone(), moving_step(physical) / scale);
                    if !fonts.contains(&step) {
                        fonts.push(step);
                    }
                }
                (file, base)
            };
            if !fonts.contains(&used) {
                fonts.push(used);
            }
        }
        self.own_fonts = fonts;
        // An iframe's page: reported by the page around it, with its own.
        if self.nested {
            self.fonts_changed = true;
            return;
        }
        let all = self.all_fonts();
        // (Those of what a view transition still shows stay: told again once it is over, the order made again.)
        if self.transition.is_none() && self.apart.is_none() {
            host.fonts_in_use(&all);
        }
    }

    pub(crate) fn font_file(&mut self, face: &str) -> String {
        if let Some(f) = self.fonts_for_faces.get(face) {
            return f.clone();
        }
        let file = self.doc.fonts.file_of(face).to_owned();
        self.fonts_for_faces.insert(face.to_owned(), file.clone());
        file
    }

    /// A text line: each glyph the core placed, the host's rasterized glyph on the pixel grid at its pen.
    /// The text's lines, read from the display list as drawn now (nothing to do when they already are).
    pub(crate) fn measure_lines(&mut self) {
        // The text's lines are the whole page's, not those of the band painted around the window (a selection made
        // across more than it, a caret moved line by line past it): the whole page is painted while they are used.
        if self.doc.paint_window().is_some() {
            self.doc.set_paint_window(None);
            let _ = self.doc.refresh_paint();
        }
        let origin = (self.bounds.x, self.bounds.y);
        let shifts: Vec<f32> = (0..self.page.nodes.len()).map(|n| self.shift(Some(n))).collect();
        self.selection.measure(&self.page, &mut self.doc, origin, &|n| shifts[n]);
    }

    /// The lines a key typed in the field `n` needs: that field's own, where no text of the page is selected; the whole
    /// page's otherwise. (Each key read every line of the page: 9 000 words, 90 ms.)
    pub(crate) fn measure_edited(&mut self, n: Option<usize>) {
        let leaf = n.filter(|_| self.selection.is_empty() && !self.selecting).and_then(|n| self.fields.get(&n)).and_then(|f| f.spec.leaf);
        if let Some(leaf) = leaf {
            let origin = (self.bounds.x, self.bounds.y);
            let dy = self.shift(Some(leaf));
            self.selection.measure_leaf(&self.page, &mut self.doc, origin, leaf, dy);
            // (None: an empty field, or one out of the band painted around the window.)
            if !self.selection.lines_of(leaf).is_empty() {
                return;
            }
        }
        self.measure_lines();
    }

    /// background-clip: text: the glyphs of an element's text and of its descendants', as the mask of its background
    /// (`DrawList::push_mask_layer`), placed as they are drawn. Chromium paints the background into a layer, then the text
    /// with all its colours black into a layer over it, with destination-in: a grayscale mask through opaque black's
    /// table (the C# host's PaintTextMask).
    fn paint_text_mask(&mut self, host: &mut dyn Host, list: &mut DrawList, element: usize, commands: &[core::PaintCommand]) {
        // The texts of each such element, found once for all of them. (Each looked through all the texts of the page, up to
        // the root from each: 448 boxes, 200 000 climbs a frame.)
        let of = (self.frames, commands.as_ptr() as usize, commands.len(), self.doc.paint_read());
        if self.clip_texts.0 != of {
            let mut texts: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
            for (k, text) in commands.iter().enumerate() {
                if text.kind != core::PAINT_TEXT || text.font_size <= 0.0 {
                    continue;
                }
                let Some(leaf) = self.doc.node_of(text.node) else { continue };
                let mut at = Some(leaf);
                while let Some(n) = at {
                    if self.page.nodes[n].background_clip == 3 {
                        texts.entry(n).or_default().push((k, leaf));
                    }
                    at = self.page.nodes[n].parent;
                }
            }
            self.clip_texts = (of, texts);
        }
        let texts = std::mem::take(&mut self.clip_texts.1);
        for &(k, leaf) in texts.get(&element).into_iter().flatten() {
            let dy = self.shift(Some(leaf));
            self.paint_glyphs(host, list, &commands[k], Some(leaf), dy, k, true);
        }
        self.clip_texts.1 = texts;
    }

    /// Transparent text over a background clipped to it: the compiler gives it an alpha of 1 (of 255) so the core places
    /// it (the core paints no transparent text); it is drawn only as the mask (the C# host's ClipTextOnly).
    fn clip_text_only(&self, leaf: Option<usize>) -> bool {
        let mut at = leaf;
        while let Some(n) = at {
            if self.page.nodes[n].background_clip == 3 {
                return true;
            }
            at = self.page.nodes[n].parent;
        }
        false
    }

    /// The size (CSS pixels) the text of `owner`, scaled to `drawn`, is rasterized at while that size moves (`moving_step`);
    /// None for one that stands still, drawn at its own size: one seen for the first time does, and one that stopped is
    /// drawn again so a tenth of a second later. (A capture's frames are each drawn as if the page stood still.)
    fn moving_raster(&mut self, owner: usize, drawn: f32) -> Option<f32> {
        let scale = self.pixel_ratio * self.pinch.raster_scale();
        if self.text_time().is_none() || !(scale > 0.0) {
            return None;
        }
        let until = self.size_moves(owner as u64, drawn.to_bits())?;
        let physical = drawn * scale;
        if physical < MOVING_TEXT {
            return None;
        }
        self.wake = Some(self.wake.map_or(until, |w| w.min(until)));
        Some(moving_step(physical) / scale)
    }

    /// The moment a moving size is counted from; None where each frame is drawn as if the page stood still.
    fn text_time(&self) -> Option<Instant> {
        if !self.motion_virtual_clock && self.motion_clock.is_none() {
            return Some(Instant::now());
        }
        self.film.map(|since| since + std::time::Duration::from_secs_f64(self.motion_now().max(0.0) / 1000.0))
    }

    /// Until when the size of what `owner` shows counts as moving, `bits` that size as it is drawn now; None for one that
    /// stands still.
    fn size_moves(&mut self, owner: u64, bits: u32) -> Option<Instant> {
        let now = self.text_time()?;
        let frame = self.frames;
        if self.moving_texts.len() > 512 {
            self.moving_texts.retain(|_, text| frame.saturating_sub(text.frame) <= 30);
        }
        let text = self.moving_texts.entry(owner).or_insert(MovingText { drawn: bits, until: None, frame });
        // (Drawn no more for a while: seen as for the first time.)
        if frame.saturating_sub(text.frame) > 30 {
            text.until = None;
        } else if text.drawn != bits {
            text.until = Some(now + MOVING_TEXT_FOR);
        }
        (text.drawn, text.frame) = (bits, frame);
        let until = text.until?;
        if now >= until {
            text.until = None;
            return None;
        }
        Some(until)
    }

    /// A text command's glyphs; with `mask`, as a background-clip: text mask (`paint_text_mask`): in white, in grayscale
    /// (the renderer gives them the black text's coverage table), without selection or lines.
    #[allow(clippy::too_many_arguments)]
    fn paint_glyphs(
        &mut self,
        host: &mut dyn Host,
        list: &mut DrawList,
        c: &core::PaintCommand,
        owner: Option<usize>,
        dy: f32,
        index: usize,
        mask: bool,
    ) {
        // A text at a font size of 0 (document ABI 40: set in the face's 1 px font, scaled by 0) draws nothing (the C#
        // host's 5c5d5bcb); drawn at its font's own size it would show at 1 px.
        if c.font_size <= 0.0 {
            return;
        }
        let face = owner.map(|n| self.page.nodes[n].text_style.face.clone()).unwrap_or_default();
        let file = self.font_file(&face);
        // At the size of the font the browser makes for the text's (an h3's 18.72px is drawn at 18.71, a control's 13.333px
        // at 13.33, on a screen of one pixel a CSS pixel: document::platform_size), fractional or not, as the C# host draws it.
        // A scaled box's text (document ABI 36) comes at its drawn size in the command, its font's own size otherwise.
        let own = self.doc.font_size_of(c.font);
        let drawn = c.font_size as f64;
        let size = text_size(own, drawn, self.doc.measured_screen());
        let field_dx = self.field_offset(owner);
        let field_dy = self.field_offset_y(owner);
        // Turned, skewed or flipped (a matrix pushed, document ABI 37): rasterized finer and not on the grid, which turns
        // with it (a glyph resampled from a finer bitmap is as sharp as one rasterized at its angle), as the C# host draws
        // it: at twice its size when the engine draws text corrected, three times otherwise.
        let turned = list.is_turned();
        let (mtx, mty) = if !turned && list.has_matrix() { list.matrix_offset() } else { (0.0, 0.0) };
        let turned_scale = if turned { self.turned_text_scale(host, &file, size) } else { 1.0 };
        // One whose size moves (a box growing), from a raster a step larger, drawn at its exact size and place.
        let moving = match owner {
            Some(n) if !turned && !mask && (drawn - own).abs() > 0.001 => {
                let t = &self.page.nodes[n].text_style;
                let plain = t.shadow.is_none() && t.stroke.is_none();
                self.moving_raster(n, crate::document::platform_size(drawn, self.doc.measured_screen()) as f32).filter(|_| plain)
            }
            _ => None,
        };
        let size = if moving.is_some() { drawn as f32 } else { size };
        let loose = turned || moving.is_some();
        // On a whole pixel of the screen, the page zoomed as it is (`Document::screen`), a half rounded up as Chromium rounds
        // it: a label centred in a box of an odd height has its baseline on a half (VS Code's tabs, 31 px high), and halves to even put one line in two a pixel higher than
        // Edge's (seen by superposing: 12.5 was 12, Edge's 13; 30.5 was 30, Edge's 31).
        let baseline = if loose {
            self.bounds.y + c.baseline + dy + field_dy
        } else {
            crate::draw::round_half_up_on(self.bounds.y + c.baseline + dy + mty, self.doc.screen() as f32) - mty + field_dy
        };
        let rgba = if mask { 0xFFFF_FFFF } else { self.doc.text_rgba(c) };
        // The line along its outlines, of a mask as well (a background cut to the text is behind that too: Edge 159).
        let mut stroke = owner.and_then(|n| self.page.nodes[n].text_style.stroke.as_deref().copied());
        if let Some(stroke) = stroke.as_mut().filter(|_| mask) {
            stroke.rgba = rgba;
        }
        if !mask && rgba & 0xFF == 1 && stroke.is_none() && self.clip_text_only(owner) {
            return;
        }
        let current = !mask && self.selection.is_command_current(index, self.doc.paint_read(), (self.bounds.x, self.bounds.y));
        let line = if current { self.selection.line_of(index).cloned() } else { None };
        let selected = line.as_ref().and_then(|l| self.selection.range(&self.page, l).or_else(|| self.field_range(owner, l)));
        let mut selected_color = rgba;
        if let (Some(l), Some((start, end))) = (&line, selected) {
            let from = l.starts[start] + field_dx;
            let to = (if end < l.starts.len() { l.starts[end] } else { l.end }) + field_dx;
            let node = owner.map(|n| &self.page.nodes[n]);
            let background = node.map(|n| n.selection_rgba).filter(|&v| v > 0).unwrap_or(self.options.selection.background);
            list.rect(Rect::new(from, l.top + field_dy, to - from, l.bottom - l.top), background, 0.0, None);
            let text = node.map(|n| n.selection_text_rgba).filter(|&v| v > 0).unwrap_or(self.options.selection.text);
            if text != 0 {
                selected_color = text;
            }
        }
        let mut glyphs = std::mem::take(&mut self.glyph_buf);
        glyphs.clear();
        glyphs.extend_from_slice(self.doc.glyphs_of(c));
        // text-overflow: ellipsis: on a line that passes its block's content edge, the glyphs that end past the edge less the
        // ellipsis are not drawn, and the run where they start draws the ellipsis after its last glyph that shows (the C#
        // host's 6453d461).
        let (mut hidden_from, mut ellipsis_at, mut ellipsis_style) = (usize::MAX, None::<f32>, None::<usize>);
        // On a right-to-left line: the x before which a glyph that starts is not drawn.
        let mut hidden_before = None::<f32>;
        let cut = if !mask && field_dx == 0.0 { self.ellipsis_cut(owner, c) } else { None };
        if let Some((cut, style, Some(dots))) = cut {
            // The glyphs that start before the cut give way, and the run the cut falls in draws the ellipsis, its right
            // end at the leftmost glyph that shows (at the run's right end when none does).
            let run_start = self.bounds.x + c.rect.x;
            let starts = glyphs.iter().map(|g| self.bounds.x + g.x);
            let (hides, at) = ellipsis_right_to_left(starts, run_start, run_start + c.rect.width, cut, dots);
            (hidden_before, ellipsis_at, ellipsis_style) = (hides.then_some(cut), at, style);
        } else if let Some((cut, style, None)) = cut {
            let run_start = self.bounds.x + c.rect.x;
            let run_end = run_start + c.rect.width;
            let leaf_size = owner.map_or(f64::from(size), |n| self.page.nodes[n].text_style.font_size);
            let mut last_end = run_start;
            for (i, g) in glyphs.iter().enumerate() {
                // A glyph's end: its pen plus its advance (not the next glyph's pen: a space may lie between them).
                let start = self.bounds.x + g.x;
                let next = glyphs.get(i + 1).map_or(run_end, |n| self.bounds.x + n.x);
                let ch = g.character().filter(|&c| c <= '\u{FFFF}').unwrap_or(' ');
                let advance = lilyframe_compiler::site::text_width(&face, leaf_size, &ch.to_string()).unwrap_or(leaf_size * 0.5) as f32;
                let end = next.min(start + advance);
                if end > cut + 0.01 {
                    hidden_from = i;
                    // After the last glyph that fits, and the spaces after it that fit too.
                    if run_start <= cut + 0.5 {
                        ellipsis_at = Some(if start <= cut + 0.01 { run_start.max(start) } else { last_end });
                    }
                    break;
                }
                last_end = end;
            }
            ellipsis_style = style;
        }
        // Its lines (underline, overline, line-through), and an underlined or overlined line's glyphs where they are
        // drawn: those lines leave a gap where their ink crosses them.
        let decorated = owner
            .filter(|_| !mask)
            .map(|n| &self.page.nodes[n].text_style)
            .filter(|t| t.underline || t.overline || t.line_through)
            .cloned();
        let mut inks: Option<Vec<Rect>> = decorated.as_ref().filter(|t| t.underline || t.overline).map(|_| Vec::new());
        // Its glyphs and lines, drawn after its shadows (which need them first); a blurred text shadow's silhouette, the
        // glyphs in grayscale (Skia blurs a text shadow from its glyphs' A8 mask).
        let shadow = owner.filter(|_| !mask).and_then(|n| self.page.nodes[n].text_style.shadow.clone());
        let blurred = shadow.as_ref().is_some_and(|s| s.ops.iter().any(|op| op.sigma > 0.0)) && host.blurs_layers();
        // Each glyph's atlas, rect, texels, colour and whether it is a colour glyph (an emoji's, drawn as a picture).
        let mut quads = std::mem::take(&mut self.quad_buf);
        quads.clear();
        let mut silhouette: Option<Vec<(u32, Rect, Rect, bool)>> = (blurred && !turned).then(Vec::new);
        let unsmoothed = owner.is_some_and(|n| self.page.nodes[n].text_style.unsmoothed);
        host.smooth_text(!unsmoothed);
        // The characters of a vertical line that stand upright, drawn after the others (`paint_upright`).
        let mut upright: Vec<(u32, f32, u32)> = Vec::new();
        let (mut at, mut glyph_index) = (0usize, 0usize);
        for &placed in &glyphs {
            let character = line.as_ref().and_then(|l| l.glyphs.get(glyph_index).copied()).unwrap_or(at);
            if glyph_index >= hidden_from {
                break;
            }
            glyph_index += 1;
            at += 1;
            if hidden_before.is_some_and(|cut| self.bounds.x + placed.x < cut - 0.01) {
                continue;
            }
            // Beyond the BMP too: an emoji or a Han character of plane 2 drawn from its fallback face.
            let pen = self.bounds.x + placed.x + field_dx;
            if placed.upright() {
                let chosen = selected.is_some_and(|(s, e)| character >= s && character < e);
                upright.push((placed.code(), pen, if chosen { selected_color } else { rgba }));
                continue;
            }
            let rect = if loose {
                let raster = moving.unwrap_or_else(|| turned_raster_size(size, turned_scale));
                let glyph = match moving {
                    Some(_) => host.place_glyph_variant(&file, raster, placed.codepoint, 0.0, list.in_filtered_layer()).map(|(g, _)| g),
                    None => host.glyph(&file, raster, placed.codepoint),
                };
                let Some(g) = glyph else { continue };
                if g.width <= 0.0 || g.height <= 0.0 {
                    continue;
                }
                let (k, texture, uv) = (size / raster, g.texture, g.uv);
                let chosen = selected.is_some_and(|(s, e)| character >= s && character < e);
                let rect = Rect::new(pen + g.bearing_x * k, baseline - g.bearing_y * k, g.width * k, g.height * k);
                quads.push((texture, rect, uv, if chosen { selected_color } else { rgba }, host.texture_is_color(texture)));
                if let Some(inks) = inks.as_mut() {
                    inks.push(rect);
                }
                continue;
            } else {
                // In grayscale inside a filtered layer, as Edge draws it (subpixel text everywhere else).
                // Snap in screen space (`+ mtx`, `- mtx`) when inside a pure translation matrix so glyphs stay crisp on device pixels.
                let Some((g, x)) = host.place_glyph_variant(&file, size, placed.codepoint, pen + mtx, mask || list.in_filtered_layer()) else {
                    continue;
                };
                if g.width <= 0.0 || g.height <= 0.0 {
                    continue;
                }
                (Rect::new(x - mtx, host.snap(baseline + mty - g.bearing_y) - mty, g.width, g.height), g)
            };
            let (rect, g) = rect;
            let chosen = selected.is_some_and(|(s, e)| character >= s && character < e);
            quads.push((g.texture, rect, g.uv, if chosen { selected_color } else { rgba }, host.texture_is_color(g.texture)));
            if let Some(inks) = inks.as_mut() {
                inks.push(rect);
            }
            if let Some(silhouette) = silhouette.as_mut()
                && let Some((gray, gx)) = host.place_glyph_variant(&file, size, placed.codepoint, pen, true)
                && gray.width > 0.0
                && gray.height > 0.0
            {
                let color = host.texture_is_color(gray.texture);
                silhouette.push((gray.texture, Rect::new(gx, host.snap(baseline - gray.bearing_y), gray.width, gray.height), gray.uv, color));
            }
        }
        self.emphasis_quads(host, list, owner, &glyphs[..glyph_index], (baseline, field_dx, mty), rgba, mask, &mut quads);
        // The ellipsis (U+2026) in its block's style (the block's own text's font and colour, as Chromium draws it), right
        // after the last glyph that shows.
        if let Some(dots_at) = ellipsis_at {
            let (mut dots_file, mut dots_size, mut dots_rgba) = (file.clone(), text_size(own, drawn, self.doc.measured_screen()), rgba);
            if let Some(s) = ellipsis_style
                && Some(s) != owner
                && owner.is_some_and(|o| self.page.nodes[s].text_style != self.page.nodes[o].text_style)
            {
                let t = self.page.nodes[s].text_style.clone();
                dots_file = self.font_file(&t.face);
                dots_size = crate::document::platform_size(t.font_size, self.doc.measured_screen()).max(1.0) as f32;
                dots_rgba = t.rgba;
            }
            if let Some((d, x)) = host.place_glyph_variant(&dots_file, dots_size, 0x2026, dots_at, list.in_filtered_layer())
                && d.width > 0.0
                && d.height > 0.0
            {
                let color = host.texture_is_color(d.texture);
                quads.push((d.texture, Rect::new(x, host.snap(baseline - d.bearing_y), d.width, d.height), d.uv, dots_rgba, color));
            }
        }
        host.smooth_text(true);
        let strokes = stroke.map_or_else(Vec::new, |stroke| {
            let shown = glyphs[..glyph_index].iter().filter(|g| !g.upright() && hidden_before.is_none_or(|cut| self.bounds.x + g.x >= cut - 0.01));
            let placed: Vec<(u32, f32)> = shown.map(|g| (g.codepoint, self.bounds.x + g.x + field_dx + mtx)).collect();
            let scale = self.doc.screen() as f32 * turned_scale;
            let mut quads = self.stroke_quads(host, &file, size, &placed, baseline + mty, stroke.width, scale);
            quads.iter_mut().for_each(|(_, r)| (r.x, r.y) = (r.x - mtx, r.y - mty));
            quads
        });
        let mut lines: Vec<Rect> = Vec::new();
        let mut line_rgba = rgba;
        // Dotted, dashed, wavy or double lines (text_lines, the C# host's LilyTextLines): drawn after the glyphs; a
        // text-shadow casts none of them (as the C# host's a1e6cc76 has it).
        let mut styled: Option<(crate::text_lines::Line, Option<f32>, Option<f32>, Option<f32>)> = None;
        if let Some(t) = decorated {
            let ascent = round(self.doc.ascent_of(c.font) as f32);
            let crate::text_lines::Places { thickness, exact, under, over, through } = crate::text_lines::places(&t, baseline, ascent);
            // (Less what its ends lose, on the text's first line and on its last: `text-decoration-inset`.)
            let lost = t.inset.as_deref().map_or([0.0; 2], |inset| {
                let ([first, last], whole) = self.line_ends;
                let cut = |line: usize, side: usize| inset.cut[line][side][0] + inset.cut[line][side][1] * whole;
                [0, 1].map(|side| if first { cut(0, side) } else { 0.0 } + if last { cut(1, side) } else { 0.0 })
            });
            let origin = round(self.bounds.x + c.rect.x);
            let x = origin + lost[0];
            let width = c.rect.width - lost[0] - lost[1];
            // In the decorating box's colour (text-decoration-color), else the text's.
            if t.decoration_rgba != 0 {
                line_rgba = t.decoration_rgba;
            }
            let inks = inks.as_deref();
            if t.decoration_style == crate::text_lines::SOLID {
                if t.underline {
                    skipping_ink(&mut lines, x, width, under, thickness, inks);
                }
                if t.overline {
                    skipping_ink(&mut lines, x, width, over, thickness, inks);
                }
                if t.line_through {
                    lines.push(Rect::new(x, through, width, thickness));
                }
            } else {
                // (Made of the thickness given, to whole pixels, else of the size's own.)
                let exact = if t.decoration_thickness.is_some() { thickness } else { exact };
                let line = crate::text_lines::Line { x, origin, width, thickness, exact, style: t.decoration_style, rgba: line_rgba };
                styled = Some((line, t.underline.then_some(under), t.overline.then_some(over), t.line_through.then_some(through)));
            }
        }
        // Its text-shadow (CSS Text Decoration 3 §4; the C# host's bc2aa088), its glyphs' and lines' silhouette under them,
        // the first shadow on top, the text then drawn over them as it is: without a blur, the glyphs and lines again in
        // each shadow's colour, moved by its offset; with one, their silhouette (opaque) drawn as a layer whose picture
        // becomes its shadows (text shadow steps, UI shader mode 8); on a renderer that cannot blur, the sharp ones only.
        if let Some(shadow) = shadow.as_ref() {
            text_shadows(list, shadow, blurred, silhouette.as_deref(), &quads, &lines);
        }
        // (Its stroke, over them or under them, casts no shadow: Edge 159.)
        let stroke = |list: &mut DrawList, under: bool| {
            if let Some(stroke) = stroke.as_ref().filter(|stroke| stroke.under == under) {
                crate::text_stroke::draw(list, &strokes, stroke.rgba);
            }
        };
        stroke(list, true);
        for &(t, r, uv, rgba, color) in &quads {
            glyph_quad(list, t, r, uv, rgba, color, true);
        }
        stroke(list, false);
        if !upright.is_empty() {
            let face = face.as_str();
            let lines_of = self.doc.font_face_of(c.font);
            let lines_of = lines_of.split_once('\u{1}').map_or(lines_of, |(_, element)| element);
            let boxes = lilyframe_compiler::site::em_box(lines_of, f64::from(size)).zip(lilyframe_compiler::site::upright(face, f64::from(size)));
            if let Some(((ascent, descent, _), (_, down))) = boxes {
                let middle = baseline - (ascent - descent) as f32 / 2.0;
                self.paint_upright(host, list, &upright, (face, &file, size), (middle, down as f32), unsmoothed, shadow.as_ref().map(|s| (s, blurred)));
            }
        }
        for &l in &lines {
            list.rect(l, line_rgba, 0.0, None);
        }
        if let Some((line, under, over, through)) = styled {
            let inks = inks.as_deref();
            if let Some(y) = under {
                crate::text_lines::paint(list, &line, y, 1, inks);
            }
            if let Some(y) = over {
                crate::text_lines::paint(list, &line, y, -1, inks);
            }
            if let Some(y) = through {
                crate::text_lines::paint(list, &line, y, 0, None);
            }
        }
        if let Some(l) = &line
            && let Some(f) = self.editing.and_then(|n| self.fields.get_mut(&n)).filter(|f| owner.is_some() && f.spec.leaf == owner)
        {
            let descent = self.doc.line_metrics(&self.page.nodes[owner.unwrap()].text_style).1.abs() as f32;
            let at = |i: usize| l.starts.get(i).copied().unwrap_or(l.end) + field_dx;
            for word in f.misspelled() {
                let (from, to) = (word.start.max(l.start) - l.start, word.end.saturating_sub(l.start).min(l.characters.len()));
                if from < to {
                    crate::spelling::mark(list, at(from), at(to) - at(from), baseline, descent);
                }
            }
        }
        // (Given back for the next text; a buffer grown past a long text's is let go, not kept for every frame.)
        if glyphs.capacity() <= GLYPH_BUF_KEEP {
            self.glyph_buf = glyphs;
        }
        if quads.capacity() <= GLYPH_BUF_KEEP {
            self.quad_buf = quads;
        }
    }

    /// The characters of a text on a vertical line that stand upright (code, where its cell starts along the line, colour), the
    /// line's matrix pushed: each centred on the line's `middle`, its baseline `down` its cell, through a quarter turn back,
    /// so that they are drawn as horizontal text is.
    #[allow(clippy::too_many_arguments)]
    fn paint_upright(
        &mut self,
        host: &mut dyn Host,
        list: &mut DrawList,
        characters: &[(u32, f32, u32)],
        (face, file, size): (&str, &str, f32),
        (middle, down): (f32, f32),
        unsmoothed: bool,
        shadow: Option<(&crate::draw::NodeFilter, bool)>,
    ) {
        // (The line's frame goes down the page along x: this one's x is its y turned round, this one's y its x.)
        list.push_matrix([0.0, -1.0, 1.0, 0.0, 0.0, 0.0]);
        let level = !list.is_turned();
        let (dx, dy) = if level { list.matrix_offset() } else { (0.0, 0.0) };
        let scale = if level { 1.0 } else { self.turned_text_scale(host, file, size) };
        let mut quads: Vec<GlyphQuad> = Vec::new();
        // Where the character before starts across the line, and ends: a mark that takes no room goes there.
        let mut before = (0.0f32, f32::NAN);
        host.smooth_text(!unsmoothed);
        for &(code, along, rgba) in characters {
            let width = self.doc.glyph_width(face, f64::from(size), code) as f32;
            let (x, y) = if width == 0.0 && before.1 == along { before } else { (-middle - width / 2.0, along) };
            before = (x + width, y);
            let baseline = y + down;
            let quad = if level {
                host.place_glyph_variant(file, size, code, x + dx, list.in_filtered_layer()).map(|(g, x)| {
                    let line = crate::draw::round_half_up_on(baseline + dy, self.doc.screen() as f32);
                    (g.texture, Rect::new(x - dx, host.snap(line - g.bearing_y) - dy, g.width, g.height), g.uv)
                })
            } else {
                let raster = turned_raster_size(size, scale);
                let k = size / raster;
                host.glyph(file, raster, code).map(|g| (g.texture, Rect::new(x + g.bearing_x * k, baseline - g.bearing_y * k, g.width * k, g.height * k), g.uv))
            };
            if let Some((texture, rect, uv)) = quad.filter(|(_, rect, _)| rect.w > 0.0 && rect.h > 0.0) {
                quads.push((texture, rect, uv, rgba, host.texture_is_color(texture)));
            }
        }
        host.smooth_text(true);
        if let Some((shadow, blurred)) = shadow {
            text_shadows(list, shadow, blurred, None, &quads, &[]);
        }
        for &(texture, rect, uv, rgba, color) in &quads {
            glyph_quad(list, texture, rect, uv, rgba, color, true);
        }
        list.pop_matrix();
    }

    /// The emphasis marks of a text (CSS Text Decoration 3 §3): over each character that takes one or under it, a character
    /// half its size, its ink centred on the character's advance and its line against the text's, as Blink draws them.
    #[allow(clippy::too_many_arguments)]
    fn emphasis_quads(
        &mut self,
        host: &mut dyn Host,
        list: &DrawList,
        owner: Option<usize>,
        glyphs: &[core::PaintGlyph],
        (baseline, dx, mty): (f32, f32, f32),
        rgba: u32,
        mask: bool,
        quads: &mut Vec<GlyphQuad>,
    ) {
        let Some(leaf) = owner else { return };
        let look = &self.page.nodes[leaf].text_style;
        let Some(marks) = look.emphasis.clone() else { return };
        let (face, font_size) = (look.face.clone(), look.font_size);
        let mark_face = marks.face.as_deref().unwrap_or(&face);
        let size = crate::document::platform_size(font_size / 2.0, self.doc.measured_screen());
        let boxes = lilyframe_compiler::site::em_box(&face, font_size).zip(lilyframe_compiler::site::em_box(mark_face, size));
        let Some(((ascent, descent, em_ascent), (mark_ascent, mark_descent, _))) = boxes else { return };
        let line = match (marks.under, marks.clear) {
            (false, None) => -ascent - mark_descent,
            (true, None) => descent + mark_ascent,
            (false, Some(clear)) => -em_ascent - clear - mark_descent,
            (true, Some(clear)) => font_size - em_ascent + clear + mark_ascent,
        } as f32;
        let file = self.font_file(mark_face);
        let size = size as f32;
        let Some(shape) = host.glyph(&file, size, marks.mark as u32).filter(|g| g.width > 0.0 && g.height > 0.0) else { return };
        let rgba = if mask || marks.rgba == 0 { rgba } else { marks.rgba };
        for glyph in glyphs {
            let drawn = glyph.character();
            if drawn.is_some_and(|c| !lilyframe_compiler::compiler::emphasis::takes_mark(c)) {
                continue;
            }
            let advance = if glyph.upright() {
                lilyframe_compiler::site::upright(&face, font_size).map(|(advance, _)| advance)
            } else {
                drawn.and_then(|c| lilyframe_compiler::site::text_width(&face, font_size, c.encode_utf8(&mut [0; 4])))
            }
            .unwrap_or(font_size);
            let pen = self.bounds.x + glyph.x + dx + advance as f32 / 2.0 - shape.width / 2.0 - shape.bearing_x;
            if let Some((g, x)) = host.place_glyph_variant(&file, size, marks.mark as u32, pen, mask || list.in_filtered_layer()) {
                let y = host.snap(baseline + mty + line - g.bearing_y) - mty;
                quads.push((g.texture, Rect::new(x, y, g.width, g.height), g.uv, rgba, host.texture_is_color(g.texture)));
            }
        }
    }

    /// A box the reader scrolls: overflow auto or scroll (hidden clips and scrolls only by script; the page is the
    /// window's).
    pub(crate) fn user_scrolls(&self, n: usize) -> bool {
        n != self.page.root()
            && self.page.nodes.get(n).is_some_and(|node| node.text.is_none() && node.style.user_scrolls())
    }

    /// Whether what is behind a box's bars is dark, its HSL lightness at most a half (Chromium's choice of the overlay
    /// bars' colours, `RecalculateOverlayScrollbarColorScheme`): the first background at least half opaque from the box
    /// out (its own, its parent's...); at the root, the canvas's (the root's, else its body's: CSS Backgrounds 3
    /// §2.11.2). None at all: light.
    pub(crate) fn dark_behind(&self, n: usize) -> bool {
        let opaque = |rgba: u32| rgba & 0xFF >= 0x80;
        let dark = |rgba: u32| {
            let (r, g, b) = ((rgba >> 24) & 0xFF, (rgba >> 16) & 0xFF, (rgba >> 8) & 0xFF);
            r.max(g).max(b) + r.min(g).min(b) <= 255
        };
        let mut at = Some(n);
        while let Some(i) = at {
            let Some(node) = self.page.nodes.get(i) else { return false };
            if opaque(node.style.rgba()) {
                return dark(node.style.rgba());
            }
            if i == self.page.root() {
                let body = node.children.iter().map(|&c| &self.page.nodes[c]).find(|c| c.tag.as_deref() == Some("body"));
                return body.is_some_and(|b| opaque(b.style.rgba()) && dark(b.style.rgba()));
            }
            at = node.parent;
        }
        false
    }

    /// The bars of the box whose clip command `closed` is closing, when that is where its clip closes for the last time
    /// (`last`, `paint_order::last_clip_closes`): over all it clips, and still inside that clip (its padding
    /// box, rounded as its inner border), as Chromium clips a box's overflow controls; drawn after it, a track (one pixel
    /// longer at each end, for the window's edges) covered the box's border and its rounded corners. The box, when its
    /// bars were drawn.
    #[allow(clippy::too_many_arguments)]
    fn bars_at_close(
        &mut self,
        host: &mut dyn Host,
        list: &mut DrawList,
        closed: Option<usize>,
        last: bool,
        owners: &[Option<usize>],
        scale: f32,
    ) -> Option<usize> {
        let n = closed.filter(|_| last).and_then(|c| owners.get(c).copied().flatten()).filter(|&n| self.user_scrolls(n))?;
        let &(port, seen) = self.scrollports.get(&n)?;
        self.paint_box_bars(host, list, n, port, seen, scale);
        Some(n)
    }

    /// A scrolling box's bars in its scrollport `port`, over what it drew and under what comes after it: the vertical one
    /// when it scrolls down, the sideways one when it scrolls across (short of the corner), in the window's style; noted
    /// where they are seen (`seen`, the port moved by the page's sideways scroll) for the pointer. The C# host's
    /// `PaintBoxBars`.
    fn paint_box_bars(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, port: Rect, seen: Rect, scale: f32) {
        let Some(state) = self.doc.scroll_state(n) else { return };
        if !state.moves(true) && !state.moves(false) {
            return;
        }
        // The box's own bars: none drawn (scrollbar-width: none, ::-webkit-scrollbar not drawn), the box still scrolling.
        let spec = self.page.nodes[n].scrollbar.as_deref().copied();
        if spec.is_some_and(|s| s.hidden) {
            self.box_geometry.retain(|g| g.0 != n);
            return;
        }
        // Over a dark background, the look's dark colours (a light thumb on a dark track), as macOS and Chromium. Under
        // window bars the page styled (page_bar), from the window's style: what a box asks it asks for itself.
        let platform_dark;
        let (dark, base, hbase) = if self.page_bar {
            let dark = self.options.scrollbar.follows_background() && self.dark_behind(n);
            platform_dark = dark.then(|| self.options.scrollbar.on_dark());
            let base = platform_dark.as_ref().unwrap_or(&self.options.scrollbar);
            (dark, base, base)
        } else {
            let dark = self.bar.style.follows_background() && self.dark_behind(n);
            if dark && self.dark_bars.is_none() {
                self.dark_bars = Some((self.bar.style.on_dark(), self.hbar.style.on_dark()));
            }
            match &self.dark_bars {
                Some((s, h)) if dark => (dark, s, h),
                _ => (dark, &self.bar.style, &self.hbar.style),
            }
        };
        // Thin, coloured or the page's own (scrollbar-width, scrollbar-color, ::-webkit-scrollbar): that look, both ways.
        let own = spec.map(|spec| {
            let gutter = self.page.nodes[n].style.scrollbar_width() as f32;
            match self.box_looks.iter().position(|l| l.0 == spec && l.1 == gutter && l.2 == dark) {
                Some(at) => at,
                None => {
                    self.box_looks.push((spec, gutter, dark, base.styled(&spec, gutter)));
                    self.box_looks.len() - 1
                }
            }
        });
        let (style, hstyle) = match own {
            Some(at) => (&self.box_looks[at].3, &self.box_looks[at].3),
            None => (base, hbase),
        };
        let (down, across) =
            self.box_bars.entry(n).or_insert_with(|| (Scrollbar::new(style.clone()), Scrollbar::new_horizontal(hstyle.clone())));
        if down.style != *style {
            down.style = style.clone();
        }
        if across.style != *hstyle {
            across.style = hstyle.clone();
        }
        let thick = if down.style.gutter > 0.0 { down.style.gutter } else { down.style.width };
        let wide = if across.style.gutter > 0.0 { across.style.gutter } else { across.style.width };
        let both = state.moves(true) && state.moves(false);
        // (On its left where its lines go right to left: the sideways bar and the corner are then beside it.)
        let on_left = self.page.nodes[n].style.bar_on_left();
        // (Where the bar is counts from the start of what is scrolled, on the left and at the top.)
        let along = |across: bool| {
            let ((least, most), at) = (state.range(across), if across { state.x } else { state.y });
            ((at - least) as f32, (most - least) as f32)
        };
        let upright = if state.moves(false) {
            let (at, room) = along(false);
            // (`measure` puts it at the right end of what it is given.)
            let x = if on_left { port.x + thick - port.w } else { port.x };
            let bounds = Rect::new(x, port.y, port.w, port.h - if both { wide } else { 0.0 });
            down.measure(bounds, down.style.gutter, port.h + room, at, room)
        } else {
            Geometry::default()
        };
        let sideways = if state.moves(true) {
            let (at, room) = along(true);
            let bounds = Rect::new(port.x + if both && on_left { thick } else { 0.0 }, port.y, port.w - if both { thick } else { 0.0 }, port.h);
            across.measure(bounds, across.style.gutter, port.w + room, at, room)
        } else {
            Geometry::default()
        };
        down.paint(list, &upright, host, scale);
        across.paint(list, &sideways, host, scale);
        if both && across.style.track != 0 {
            let x = if on_left { port.x } else { port.x + port.w - thick };
            list.rect(Rect::new(x, port.y + port.h - wide, thick, wide), across.style.track, 0.0, None);
        }
        // Where they are seen this frame, for the pointer (the last drawn over a point is the one on top).
        let shift = seen.x - port.x;
        let moved = |g: Geometry| {
            let m = |r: Rect| Rect::new(r.x + shift, r.y, r.w, r.h);
            Geometry { bar: m(g.bar), up: m(g.up), down: m(g.down), thumb: m(g.thumb), shown: g.shown }
        };
        self.box_geometry.retain(|g| g.0 != n);
        self.box_geometry.push((n, moved(upright), moved(sideways), seen));
    }

    fn paint_scrollbar(&mut self, host: &mut dyn Host, list: &mut DrawList, scale: f32) {
        if self.bar.pressed_arrow != 0 {
            let now = Instant::now();
            if now.duration_since(self.arrow_pressed).as_secs_f64() > 0.35
                && now.duration_since(self.arrow_repeated).as_secs_f64() > 0.05
            {
                let step = self.bar.pressed_arrow as f64 * self.options.behavior.arrow_step;
                let to = (self.scroll_y as f64 + step).clamp(self.min_scroll_y() as f64, self.max_scroll_y() as f64);
                self.set_scroll_y(to as f32);
                self.arrow_repeated = now;
            }
        }
        // Drawn in the bars' own units (the window's over a zoomed page), then brought to the page's: the host draws the
        // page the zoom larger, so the bars come out at their own size. A pinch's magnification never scales them
        // (Chromium's): it is taken out the same way.
        let z = self.bar_zoom() * self.pinch.scale();
        let mut own = DrawList::new();
        let target: &mut DrawList = if z == 1.0 { list } else { &mut own };
        // Over a dark page, the look's dark colours (as a box's bars): swapped in while they are drawn, then back.
        let dark = self.bar.style.follows_background() && self.dark_behind(self.page.root());
        if dark {
            let (s, h) = self.dark_bars.get_or_insert_with(|| (self.bar.style.on_dark(), self.hbar.style.on_dark()));
            std::mem::swap(&mut self.bar.style, s);
            std::mem::swap(&mut self.hbar.style, h);
        }
        let g = self.bar_geometry_in_bar_units();
        self.bar.paint(target, &g, host, scale / z);
        // The sideways bar, its held arrow repeating as the vertical one's.
        if self.hbar.pressed_arrow != 0 {
            let now = Instant::now();
            if now.duration_since(self.arrow_pressed_x).as_secs_f64() > 0.35
                && now.duration_since(self.arrow_repeated_x).as_secs_f64() > 0.05
            {
                let step = self.hbar.pressed_arrow as f32 * self.options.behavior.arrow_step as f32;
                self.set_scroll_x(self.scroll_x + step);
                self.arrow_repeated_x = now;
            }
        }
        let gx = self.hbar_geometry_in_bar_units();
        self.hbar.paint(target, &gx, host, scale / z);
        // Where two classic bars meet: the corner square in the track's colour, as Windows and Chromium fill it.
        if gx.shown && g.shown && self.hbar.style.gutter > 0.0 && self.hbar.style.track != 0 {
            target.rect(Rect::new(g.bar.x, gx.bar.y, g.bar.w + 1.0, gx.bar.h + 1.0), self.hbar.style.track, 0.0, None);
        }
        if dark && let Some((s, h)) = self.dark_bars.as_mut() {
            std::mem::swap(&mut self.bar.style, s);
            std::mem::swap(&mut self.hbar.style, h);
        }
        if z != 1.0 {
            own.scale_about(0.0, 0.0, 1.0 / z);
            let clip = list.current_clip_index();
            list.items.extend(own.items.iter().map(|i| crate::draw::Item { clip, ..*i }));
        }
    }

    /// The outlines the core gives no command for, over the page's content: a page bundled before document ABI 43 (its
    /// styles without `LF_UI_PAINT_FLAG_OUTLINE`). Every other outline is drawn at its `PAINT_OUTLINE` command.
    fn paint_outlines(&mut self, list: &mut DrawList, scale: f32) {
        if self.outlined.is_none() {
            self.outlined = Some(
                (0..self.page.nodes.len())
                    .filter(|&n| self.page.nodes[n].outline.is_some() && self.page.nodes[n].style.u32_at(684) & core::PAINT_FLAG_OUTLINE == 0)
                    .collect(),
            );
        }
        for i in 0..self.outlined.as_ref().map_or(0, Vec::len) {
            let n = self.outlined.as_ref().unwrap()[i];
            let Some(b) = self.settled_box(n) else { continue };
            let border_box = Rect::new(self.bounds.x + b.x as f32, self.bounds.y + b.y as f32 + self.shift(Some(n)), b.width as f32, b.height as f32);
            self.mark_held(list, Some(n));
            self.paint_outline(list, n, border_box, scale, None);
        }
    }

    /// A node's outline (document ABI 43: at its `PAINT_OUTLINE` command, where Chromium paints it, within its ancestors'
    /// clips): a ring around its border box, outside it by the outline's offset; its width, style, colour and radii the
    /// host's. A form control's focus ring is its control's to draw. Its dashes or dots drawn where they reach `view`
    /// (all of them, capped, when None).
    fn paint_outline(&self, list: &mut DrawList, n: usize, border_box: Rect, scale: f32, view: Option<Rect>) {
        let node = &self.page.nodes[n];
        let Some(outline) = &node.outline else { return };
        if outline.auto && node.control != Control::None || outline.rgba & 0xFF == 0 {
            return;
        }
        // Its offset and width within the core's coordinates (LF_UI_MAX_COORDINATE, as the compilers bound them; a
        // bundle could say more), none at all out of any float.
        const MAX_COORDINATE: f64 = 1e9;
        if !(outline.offset.is_finite() && outline.width.is_finite()) {
            return;
        }
        let (offset, width) = (outline.offset.clamp(-MAX_COORDINATE, MAX_COORDINATE), outline.width.min(MAX_COORDINATE));
        // Narrower than a pixel, a pixel (Blink's ClampLineWidth, as the compilers round it; a bundle could say 1e-30).
        let width = if width > 0.0 && width < 1.0 { 1.0 } else { width };
        let outside = (offset + width) as f32;
        let mut ring = Rect::new(border_box.x - outside, border_box.y - outside, border_box.w + 2.0 * outside, border_box.h + 2.0 * outside);
        // A ring of no size, or one a huge offset or width puts out of any float: nothing to draw.
        if !(ring.w > 0.0 && ring.h > 0.0 && ring.x.is_finite() && ring.y.is_finite() && ring.w.is_finite() && ring.h.is_finite()) {
            return;
        }
        // Its corners follow the border box's, each grown by how far it lies outside (a square corner stays square).
        let own = if node.radii_have_percent() { node.radii_in(border_box.w as f64, border_box.h as f64) } else { node.style.radii() };
        let radii = own.map(|r| node.corner_radius.max(r as f32));
        ring = snap(ring, scale);
        let width = width as f32;
        if radii.iter().any(|&r| r > 0.0) {
            // (An ellipse's corners grow the same way, each radius by how far the ring lies outside.)
            let grown = |r: Corners| r.map(|r| if r > 0.0 { (r + outside).max(0.0) } else { 0.0 });
            match self.oval_corners(list, Some(n), border_box.w as f64, border_box.h as f64).filter(|_| node.corner_radius == 0.0) {
                Some((rx, ry)) => list.ring_corners_xy(ring, outline.rgba, width, grown(rx), grown(ry), scale),
                None => list.ring_corners(ring, outline.rgba, width, grown(radii), scale),
            }
        } else if outline.auto {
            // The focus ring of a box with square corners has round ones all the same, a little under two widths (Edge 159).
            list.ring_corners(ring, outline.rgba, width, [width * 1.75; 4], scale);
        } else if outline.line != crate::page::BorderLine::Solid || outline.sides.is_some() {
            let side = crate::page::BorderSide { line: outline.line, rgba: outline.rgba, inner_rgba: outline.rgba };
            paint::border_sides(list, ring, [width; 4], &outline.sides.unwrap_or([side; 4]), view);
        } else {
            paint::ring(list, ring, [width; 4], [outline.rgba; 4], view);
        }
    }

    pub(crate) fn is_hot(&self, node: usize, at: Option<usize>) -> bool {
        let mut a = at;
        while let Some(n) = a {
            if n == node {
                return true;
            }
            a = self.page.nodes[n].parent;
        }
        false
    }

    /// Range and progress use the CSS accent. Meters indicate regions independently of the accent. Each goes along the
    /// lines of its writing mode, from where they start. (Edge 159, measured pixel by pixel.)
    fn paint_gauge(&mut self, list: &mut DrawList, rect: Rect, n: usize, scale: f32) {
        // (A meter's bar and a slider's thumb are boxes in it, put on whole pixels from where they are laid out: not from
        // where its own box is put.)
        let laid = if list.has_matrix() || !matches!(self.page.nodes[n].control, Control::Meter | Control::Range) { None } else { self.drawn_offset(n) };
        let exact = laid.map_or(rect, |(x, y, w, h)| Rect::new(self.bounds.x + x, self.bounds.y + y + self.shift(Some(n)), w, h));
        let node = &self.page.nodes[n];
        let Some(gauge) = node.gauge.as_ref() else { return };
        if node.control == Control::ColorWell {
            let content = self.content_box(rect, n);
            let swatch = Rect::new(content.x + 2.0, content.y + 4.0, content.w - 4.0, content.h - 8.0);
            if swatch.w > 0.0 && swatch.h > 0.0 {
                list.rect(swatch, gauge.rgba, 0.0, None);
                list.ring(swatch, 0x777777FF, 1.0, 0.0);
            }
            return;
        }
        let exact = self.content_box(exact, n);
        let content = if node.control == Control::Meter { exact } else { self.content_box(rect, n) };
        let bar = matches!(node.control, Control::Meter | Control::Progress);
        let (vertical, back) = node.style.line_axis();
        let (long, thick) = if vertical { (content.h, content.w) } else { (content.w, content.h) };
        // What is `length` long `from` its start, `height` thick, in its middle.
        let part = |from: f32, length: f32, height: f32| {
            let (from, beside) = (if back { long - from - length } else { from }, (thick - height) / 2.0);
            if vertical {
                Rect::new(content.x + beside, content.y + from, height, length)
            } else {
                Rect::new(content.x + from, content.y + beside, length, height)
            }
        };
        // The corners of what fills a groove `whole` long up to `length`: the groove's where it starts, square where it ends.
        let corners = |length: f32, whole: f32, radius: f32| -> Corners {
            let end = (radius - (whole - length)).max(0.0);
            match (vertical, back) {
                (false, false) => [radius, end, end, radius],
                (false, true) => [end, radius, radius, end],
                (true, false) => [radius, radius, end, end],
                (true, true) => [end, end, radius, radius],
            }
        };
        let height = if bar { thick * 0.5 } else { 8.0 };
        if long <= 0.0 || height <= 0.0 {
            return;
        }
        let fraction = gauge.fraction() as f32;
        if node.control == Control::Meter {
            // A box of whole pixels with a border, its value inside it.
            let dark = node.control_dark;
            let track = if list.has_matrix() { part(0.0, long, height) } else { snap(part(0.0, long, height), scale) };
            let radius = height * 0.5;
            list.rect(track, if dark { 0x3B3B3BFF } else { 0xEFEFEFFF }, radius, None);
            let inside = Rect::new(track.x + 1.0, track.y + 1.0, (track.w - 2.0).max(0.0), (track.h - 2.0).max(0.0));
            let whole = if vertical { inside.h } else { inside.w };
            let length = whole * fraction;
            if length > 0.0 {
                let fill = match (gauge.region(), dark) {
                    (0, true) => 0x74B374FF,
                    (0, false) => 0x107C10FF,
                    (1, true) => 0xF2C812FF,
                    (1, false) => 0xFFB900FF,
                    (_, true) => 0xE98F6DFF,
                    (_, false) => 0xD83B01FF,
                };
                let from = if back { whole - length } else { 0.0 };
                let filled = if vertical { Rect::new(inside.x, inside.y + from, inside.w, length) } else { Rect::new(inside.x + from, inside.y, length, inside.h) };
                list.rect_corners(filled, fill, corners(length, whole, (radius - 1.0).max(0.0)), scale);
            }
            list.ring(track, if dark { 0x858585FF } else { 0xCACACAFF }, 1.0, radius);
            return;
        }
        // The scheme it is drawn in, the accent's own where that one tells too little from the groove.
        let (disabled, accent) = (node.disabled, node.control_accent);
        let dark = match accent {
            Some(accent) if !disabled => crate::svg::accent_in_dark(accent, node.control_dark, 0xEFEFEFFF),
            _ => node.control_dark,
        };
        let (groove, frame, fill) = match (dark, disabled) {
            (false, false) => (0xEFEFEFFF, 0x76767680, accent.unwrap_or(0x0075FFFF)),
            (true, false) => (0x3B3B3BFF, 0x858585FF, accent.unwrap_or(0x99C8FFFF)),
            (false, true) => (0xEFEFEF4D, 0x7676764D, 0xCBCBCBFF),
            (true, true) => (0x363636FF, 0x626262FF, 0x757575FF),
        };
        let radius = height * 0.5;
        // (A hair more: the pixels it half covers at its end are drawn as those at its start.)
        let part = |from: f32, length: f32, height: f32| {
            let r = part(from, length, height);
            Rect::new(r.x, r.y, r.w + 0.004, r.h + 0.004)
        };
        let slider = node.control == Control::Range;
        // (A slider's groove stops a pixel short of its box at both ends. One the page draws has none.)
        let short = if slider { 1.0 } else { 0.0 };
        let end = if slider { 8.0 + (long - 16.0) * fraction } else { long * fraction };
        if !node.page_look {
            let whole = long - 2.0 * short;
            let track = part(short, whole, height);
            list.rect(track, groove, radius, None);
            if end > short && !(node.control == Control::Progress && gauge.indeterminate) {
                list.rect_corners(part(short, end - short, height), fill, corners(end - short, whole, radius), scale);
            }
            list.ring(track, frame, 1.0, radius);
        }
        if slider {
            let r = part(end - 8.0, 16.0, 16.0);
            let r = Rect::new(r.x + exact.x - content.x, r.y + exact.y - content.y, 16.0, 16.0);
            let r = if list.has_matrix() { r } else { snap(r, scale) };
            list.rect(Rect::new(r.x + 0.5, r.y + 0.5, 15.0, 15.0), fill, 7.5, None);
        }
    }

    /// A dark button's colour, its face's and its frame's.
    fn dark_button_face(&self, n: usize) -> u32 {
        if self.page.nodes[n].disabled {
            DARK_FACE_DISABLED
        } else if !self.is_hot(n, self.hovered) {
            DARK_FACE
        } else if self.is_hot(n, self.pressed) {
            DARK_FACE_PRESSED
        } else {
            DARK_FACE_HOVER
        }
    }

    fn paint_control_face(&self, list: &mut DrawList, rect: Rect, n: usize, rgba: u32) {
        let node = &self.page.nodes[n];
        let button = node.control == Control::Button || is_file_button(node);
        // (Disabled, light, it stops at its frame: the page shows through both. A list box and its options are as they were.)
        let faded = node.disabled && !node.control_dark && !matches!(node.control, Control::ListBox | Control::ListOption);
        let rect = if faded { Rect::new(rect.x + 1.0, rect.y + 1.0, (rect.w - 2.0).max(0.0), (rect.h - 2.0).max(0.0)) } else { rect };
        let face = if !button {
            rgba
        } else if node.control_dark {
            self.dark_button_face(n)
        } else if node.disabled {
            BUTTON_FACE_DISABLED
        } else if self.is_hot(n, self.pressed) && self.is_hot(n, self.hovered) {
            BUTTON_FACE_PRESSED
        } else if self.is_hot(n, self.hovered) {
            BUTTON_FACE_HOVER
        } else {
            BUTTON_FACE
        };
        let radius = match node.control {
            Control::ListOption => 0.0,
            _ if faded => CONTROL_RADIUS - 1.0,
            _ => CONTROL_RADIUS,
        };
        list.rect(rect, face, radius, None);
    }

    /// A folded photo with a transparent tear. Keep the alternative text as
    /// ordinary selectable text and rasterise just the anonymous icon at device scale.
    fn paint_broken_image(host: &mut dyn Host, list: &mut DrawList, rect: Rect, scale: f32) {
        let size = (16.0 * scale).round().clamp(1.0, 256.0) as u32;
        let key = format!("lily-image-fallback|{size}");
        let texture = host.texture(&key, size, size, &mut || {
            crate::svg::render(crate::svg::BROKEN_IMAGE, size, size)
                .unwrap_or_else(|| vec![0; (size * size * 4) as usize])
        });
        list.image(texture, rect, Rect::new(0.0, 0.0, 1.0, 1.0), 0xFFFFFFFF);
    }

    /// A checkbox or radio button as Edge 158 draws it on Windows (the C# LilyTogglePainter): its SVG drawn at the
    /// drawn density (sharp at every zoom), at rest, under the pointer or pressed, checked or not, disabled or not.
    fn paint_toggle(&self, host: &mut dyn Host, list: &mut DrawList, rect: Rect, n: usize, scale: f32) {
        let node = &self.page.nodes[n];
        let (radio, checked, disabled) = (node.control == Control::Radio, node.checked, node.disabled);
        let state = if disabled {
            0
        } else if self.is_hot(n, self.pressed) && self.is_hot(n, self.hovered) {
            2
        } else if self.is_hot(n, self.hovered) {
            1
        } else {
            0
        };
        let scale = scale.max(1.0);
        // (One as large as its page likes is drawn no finer than a screen, and stretched.)
        let pixels = |v: f32| ((v * scale).round_ties_even() as i32).clamp(1, 2048) as u32;
        let (w, h) = (pixels(rect.w), pixels(rect.h));
        let (accent, dark) = (node.control_accent, node.control_dark);
        let mixed = node.mixed;
        let key = format!("lily-toggle|{mixed}|{radio}|{checked}|{state}|{disabled}|{w}x{h}|{accent:?}|{dark}");
        let texture = host.texture(&key, w, h, &mut || {
            let svg = crate::svg::styled_toggle_svg(radio, checked, state, disabled, rect.w, rect.h, accent, dark, mixed);
            crate::svg::render(&svg, w, h).unwrap_or_else(|| vec![0; (w * h * 4) as usize])
        });
        list.image(texture, rect, Rect::new(0.0, 0.0, 1.0, 1.0), 0xFFFFFFFF);
    }

    /// Centre the chevron in the 16 px native gutter at the inline end of the field `n`. It points where the next line
    /// would be: to the left in vertical-rl, to the right in vertical-lr.
    fn paint_chevron(&self, host: &mut dyn Host, list: &mut DrawList, bounds: Rect, rgba: u32, scale: f32, n: usize, border: f32) {
        use lilyframe_compiler::ui::UiWritingMode;
        let scale = scale.max(1.0);
        let style = &self.page.nodes[n].style;
        let (vertical, back) = style.line_axis();
        let long = if vertical { bounds.h } else { bounds.w };
        let inset = (8.0 + border).min(long * 0.5);
        let centre = if back { inset } else { long - inset };
        let rect = if vertical {
            Rect::new(bounds.x + (bounds.w - 6.0) * 0.5, bounds.y + centre - 5.0, 6.0, 10.0)
        } else {
            Rect::new(bounds.x + centre - 5.0, bounds.y + (bounds.h - 6.0) * 0.5, 10.0, 6.0)
        };
        let (w, h) = (((rect.w * scale).round_ties_even() as i32).max(1) as u32, ((rect.h * scale).round_ties_even() as i32).max(1) as u32);
        let left = matches!(UiWritingMode(style.writing_mode()), UiWritingMode::VerticalRl | UiWritingMode::SidewaysRl);
        let key = if vertical { format!("lily-chevron|{rgba:08x}|{w}x{h}|{left}") } else { format!("lily-chevron|{rgba:08x}|{w}x{h}") };
        let texture = host.texture(&key, w, h, &mut || {
            let (across, down) = if vertical { (h, w) } else { (w, h) };
            let Some(drawn) = crate::svg::render(&crate::svg::chevron_svg(rgba), across, down) else { return vec![0; (w * h * 4) as usize] };
            if !vertical {
                return drawn;
            }
            // A quarter turn: its top is on the right, or on the left.
            let from = |x: u32, y: u32| if left { (y, w - 1 - x) } else { (h - 1 - y, x) };
            let pixels = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| from(x, y));
            pixels.flat_map(|(x, y)| drawn[((y * across + x) * 4) as usize..][..4].to_vec()).collect()
        });
        list.image(texture, rect, Rect::new(0.0, 0.0, 1.0, 1.0), 0xFFFFFFFF);
    }

    fn paint_control_frame(&self, list: &mut DrawList, rect: Rect, n: usize, scale: f32) {
        let node = &self.page.nodes[n];
        let button = node.control == Control::Button || is_file_button(node);
        let pressed = button && self.is_hot(n, self.pressed) && self.is_hot(n, self.hovered);
        let dark = node.control_dark;
        let ring = if dark { DARK_FOCUS_RING } else { FOCUS_RING };
        // A disabled control's frame at 0.3 opacity, whatever the pointer does (Edge 158).
        let border = if dark {
            match node.control {
                _ if button => self.dark_button_face(n),
                Control::ColorWell => self.dark_button_face(n),
                Control::ListBox if node.disabled => CONTROL_BORDER_DISABLED,
                _ if node.disabled => DARK_BORDER_DISABLED,
                _ if self.is_hot(n, self.hovered) => DARK_BORDER_HOVER,
                _ => DARK_BORDER,
            }
        } else if node.disabled {
            match node.control {
                Control::ListBox => CONTROL_BORDER_DISABLED,
                _ if button => BUTTON_FRAME_DISABLED,
                Control::ColorWell => BUTTON_FRAME_DISABLED,
                _ => FIELD_FRAME_DISABLED,
            }
        } else if pressed {
            CONTROL_BORDER_PRESSED
        } else if self.is_hot(n, self.hovered) {
            CONTROL_BORDER_HOVER
        } else {
            CONTROL_BORDER
        };
        if scale <= 1.001 {
            // At the screen's own density, as Edge draws it (measured pixel by pixel on a field and a drop-down list): four
            // crisp 1 px edges, each corner's pixel left out (its 2 px rounding at that size); the C# host's 534fa760.
            list.rect(Rect::new(rect.x + 1.0, rect.y, rect.w - 2.0, 1.0), border, 0.0, None);
            list.rect(Rect::new(rect.x + 1.0, rect.y + rect.h - 1.0, rect.w - 2.0, 1.0), border, 0.0, None);
            list.rect(Rect::new(rect.x, rect.y + 1.0, 1.0, rect.h - 2.0), border, 0.0, None);
            list.rect(Rect::new(rect.x + rect.w - 1.0, rect.y + 1.0, 1.0, rect.h - 2.0), border, 0.0, None);
        } else {
            list.ring(rect, border, 1.0, CONTROL_RADIUS);
        }
        if node.control == Control::TextArea {
            let right = (rect.x + rect.w).floor() - 1.0;
            let bottom = (rect.y + rect.h).floor() - 1.0;
            for (top, pixels) in [(9.0, 7), (5.0, 3)] {
                for i in 0..pixels {
                    let (x, y) = (right - 3.0 - i as f32, bottom - top + i as f32);
                    list.rect(Rect::new(x, y, 1.0, 1.0), if dark { DARK_RESIZE_GRIP } else { RESIZE_GRIP }, 0.0, None);
                    if dark && i + 1 < pixels {
                        list.rect(Rect::new(x, y + 1.0, 1.0, 1.0), DARK_RESIZE_GRIP_EDGE, 0.0, None);
                    }
                }
            }
        }
        // A field's focus ring two pixels inside its border box, over its frame (Edge 158); a button's or a list's outside;
        // a date input's indicator's inside the indicator (outline: 2px solid, offset -2px) when it has the focus.
        if node.date_input.is_some() {
            if let Some((_, part)) = self.date_focus().filter(|&(d, _)| d == n) {
                if part >= 0 {
                    list.ring(rect, ring, 2.0, CONTROL_RADIUS);
                } else if let Some(i) = node.children.iter().copied().find(|&c| self.page.nodes[c].name.as_deref() == Some("::-webkit-calendar-picker-indicator"))
                    && let (Some(ib), Some(nb)) = (self.doc.box_of(i), self.doc.box_of(n))
                {
                    // On whole pixels (C#'s MathF.Round: half away from zero, as f32::round).
                    let (x0, y0) = ((rect.x + (ib.x - nb.x) as f32).round(), (rect.y + (ib.y - nb.y) as f32).round());
                    let (x1, y1) = ((rect.x + (ib.x - nb.x + ib.width) as f32).round(), (rect.y + (ib.y - nb.y + ib.height) as f32).round());
                    list.ring(Rect::new(x0, y0, x1 - x0, y1 - y0), ring, 2.0, 0.0);
                }
            }
        } else if Some(n) == self.editing {
            if node.field.as_ref().and_then(|f| f.focus).is_some_and(|f| f.3) && node.outline.as_deref().is_none_or(|o| o.auto) {
                list.ring(rect, ring, 2.0, CONTROL_RADIUS);
            }
        } else {
            if matches!(node.control, Control::Button | Control::ListBox | Control::ColorWell) && !node.page_look {
                self.paint_default_ring(list, rect, n, CONTROL_RADIUS);
            }
        }
    }

    /// The browser's own ring around control `n`, two pixels outside its box, where it has it.
    fn paint_default_ring(&self, list: &mut DrawList, rect: Rect, n: usize, radius: f32) {
        if self.default_ring(n) {
            let ring = if self.page.nodes[n].control_dark { DARK_FOCUS_RING } else { FOCUS_RING };
            list.ring(Rect::new(rect.x - 2.0, rect.y - 2.0, rect.w + 4.0, rect.h + 4.0), ring, 2.0, radius + 2.0);
        }
    }

    /// Whether the browser's own ring goes around control `n`: focused by the keyboard, and its outline the browser's
    /// (`auto`). A page that gives it another, or `none`, has that one alone.
    fn default_ring(&self, n: usize) -> bool {
        self.doc.focused() == (Some(n), true)
            && match self.page.nodes[n].outline.as_deref() {
                Some(outline) => outline.auto,
                // (A page without states of its own says nothing of it.)
                None => !(self.options.states && self.page.has_states),
            }
    }

    // ---- Fields: what painting needs (the rest is in input.rs) ----

    /// Whether what is typed with the focus on `n` is written there: a text control, a date's fields, the page of an
    /// iframe.
    pub(crate) fn takes_text(&self, n: usize) -> bool {
        self.field_node_of(Some(n)).is_some() || self.page.nodes[n].date_input.is_some() || self.native_frame(n)
    }

    /// Whether node `n` shows, on the page as it was last laid out: it has a box, and is visible.
    pub(crate) fn shows(&self, n: usize) -> bool {
        self.page.nodes.get(n).is_some_and(|node| node.visibility[0] == lilyframe_compiler::node::VISIBLE) && self.doc.read_box(n).is_some()
    }

    /// The field node a node is part of (itself, or its parent for the field's text leaf).
    pub(crate) fn field_node_of(&self, n: Option<usize>) -> Option<usize> {
        let n = n?;
        if self.page.nodes[n].field.is_some() {
            return Some(n);
        }
        self.page.nodes[n].parent.filter(|&p| self.page.nodes[p].field.is_some())
    }

    pub(crate) fn field_offset(&self, leaf: Option<usize>) -> f32 {
        leaf.and_then(|l| self.page.nodes[l].parent)
            .filter(|p| self.fields.contains_key(p))
            .map(|p| -self.field_scroll.get(&p).copied().unwrap_or(0.0))
            .unwrap_or(0.0)
    }

    /// Where a single-line field's text shows: across, its content box; down, its padding box. Chromium clips the text
    /// to its inner editor, which spans the field's content box (`TextControlInnerEditorElement`, overflow-x: scroll),
    /// inside the field's own `overflow: clip` at its padding box (html.css). A text area is a scroll container of its
    /// own (the core clips it at its padding box): None, as for any other text.
    ///
    /// That box is the one the run is drawn in, which a canvas zoomed or scrolled does not leave where the scene lays it
    /// out: its `run` is the text command's own rectangle, and the clip is the field's box carried onto it (Tadpole's
    /// graph at 85 %, where a block's value showed its chip's background with no text in it: the field's clip stayed at
    /// the layout's place, 35 px right and 30 px above the glyphs it held).
    pub(crate) fn field_text_clip(&self, leaf: Option<usize>, run: &core::PaintCommand) -> Option<Rect> {
        let leaf = leaf?;
        let n = self.page.nodes[leaf].parent?;
        if self.page.nodes[n].field.as_ref()?.kind == crate::page::FieldKind::TextArea {
            return None;
        }
        let (content, padding) = (self.field_inner(n, true)?, self.field_inner(n, false)?);
        let clip = Rect::new(content.x, padding.y, content.w, padding.h);
        // Where the run is drawn against where the leaf was laid out, its line's place in it by its alignment left out: none,
        // and the clip stays where it is.
        let Some(laid) = self.settled_box(leaf) else { return Some(clip) };
        let of = &self.page.nodes[leaf];
        let along = match of.style.text_align() {
            lilyframe_compiler::ui::UiTextAlign::Center => 0.5,
            lilyframe_compiler::ui::UiTextAlign::End => 1.0,
            _ => 0.0,
        };
        // (A page scaled draws its text at another size, and the field with it.)
        let size = of.text_style.font_size as f32;
        let scale = if size > 0.0 && (run.font_size - size).abs() > 0.01 { run.font_size / size } else { 1.0 };
        let (x, y) = (run.rect.x - along * (laid.width as f32 * scale - run.rect.width).max(0.0), run.rect.y);
        let (from_x, from_y) = (clip.x - laid.x as f32, clip.y - laid.y as f32);
        if scale == 1.0 && (x + from_x - clip.x).abs() <= 0.5 && (y + from_y - clip.y).abs() <= 0.5 {
            return Some(clip);
        }
        Some(Rect::new(x + from_x * scale, y + from_y * scale, clip.w * scale, clip.h * scale))
    }

    pub(crate) fn field_offset_y(&self, leaf: Option<usize>) -> f32 {
        leaf.and_then(|l| self.page.nodes[l].parent)
            .filter(|p| self.fields.get(p).is_some_and(|f| f.multiline()))
            .map(|p| -self.field_scroll_y.get(&p).copied().unwrap_or(0.0))
            .unwrap_or(0.0)
    }

    /// A field's padding box (or only inside its border) in the window.
    pub(crate) fn field_inner(&self, n: usize, padding: bool) -> Option<Rect> {
        let b = self.settled_box(n)?;
        let s = &self.page.nodes[n].style;
        let border = s.border();
        let p = s.padding();
        let pad = |i: usize| if padding { p[i].points() } else { 0.0 };
        let (left, top) = ((border[0] + pad(0)) as f32, (border[1] + pad(1)) as f32);
        let (right, bottom) = ((border[2] + pad(2)) as f32, (border[3] + pad(3)) as f32);
        Some(Rect::new(
            self.bounds.x + b.x as f32 + left,
            self.bounds.y + b.y as f32 + self.shift(Some(n)) + top,
            (b.width as f32 - left - right).max(0.0),
            (b.height as f32 - top - bottom).max(0.0),
        ))
    }

    fn field_range(&self, leaf: Option<usize>, line: &crate::selection::Line) -> Option<(usize, usize)> {
        let e = self.editing?;
        let field = self.fields.get(&e)?;
        if !field.has_selection() || field.shows_placeholder() || field.spec.leaf != leaf {
            return None;
        }
        let (start, end) = field.selection();
        let from = start.max(line.start) as isize - line.start as isize;
        let to = end.min(line.start + line.characters.len()) as isize - line.start as isize;
        (to > from).then_some((from as usize, to as usize))
    }

    /// Where the caret is drawn: its x, top and bottom.
    pub(crate) fn caret_place(&mut self, n: usize) -> Option<(f32, f32, f32)> {
        let field = self.fields.get(&n)?;
        let leaf = field.spec.leaf?;
        let lines: Vec<crate::selection::Line> = self.selection.lines_of(leaf).into_iter().cloned().collect();
        if lines.is_empty() {
            let b = self.settled_box(leaf)?;
            let top = self.bounds.y + b.y as f32 + self.shift(Some(leaf)) + self.field_offset_y(Some(leaf));
            // (Where its first letter comes: the leaf of a field aligned elsewhere is as wide as the field.)
            let (align, rtl) = (self.page.nodes[leaf].style.text_align(), self.page.nodes[n].style.text_direction_rtl());
            let along = match align {
                lilyframe_compiler::ui::UiTextAlign::Center => b.width / 2.0,
                lilyframe_compiler::ui::UiTextAlign::End => b.width - 1.0,
                // (Right to left at its line's start, the leaf has no width: at the right edge.)
                _ if rtl && b.width == 0.0 => -1.0,
                _ => 0.0,
            };
            return Some((self.bounds.x + (b.x + along) as f32, top, top + b.height as f32));
        }
        let caret = if field.shows_placeholder() { 0 } else { field.caret };
        let line = lines
            .iter()
            .find(|l| caret >= l.start && caret < l.start + l.characters.len())
            .or_else(|| lines.iter().rev().find(|l| caret >= l.start))
            .unwrap_or(&lines[0]);
        let i = caret.saturating_sub(line.start).min(line.starts.len());
        let mut x = if i < line.starts.len() { line.starts[i] } else { line.end };
        // (After a text that ends at the field's own edge, inside it as Blink's: the text does not move for its caret.)
        if !field.multiline()
            && let Some(inner) = self.field_inner(n, true)
            && *line.starts.first().unwrap_or(&line.end) >= inner.x - 0.5
            && line.end <= inner.x + inner.w + 0.5
        {
            x = x.min(inner.x + inner.w - 1.0);
        }
        let x = x - self.field_scroll.get(&n).copied().unwrap_or(0.0);
        // As high as a line of its own font, on whole pixels of the screen, as an editing host's (`caret_box`). (It was the
        // page's own font's, on whole CSS pixels: 11 px and not 12 at 10 px on a screen of 2, half a pixel off each way.)
        let style = self.page.nodes[leaf].text_style.clone();
        let (ascent, descent) = self.doc.line_metrics(&style);
        let dy = self.field_offset_y(Some(leaf));
        Some((x, line.baseline + dy - ascent.abs() as f32, line.baseline + dy + descent.abs() as f32))
    }

    /// Whether the caret is in the half of its blink where it shows; the view wakes for the other.
    pub(crate) fn caret_shows(&mut self) -> bool {
        let blink = self.options.caret_blink;
        if blink == Duration::ZERO {
            return true;
        }
        let elapsed = self.caret_shown.elapsed().as_secs_f64() * 1000.0;
        let half = blink.as_secs_f64() * 1000.0;
        let at = Instant::now() + Duration::from_secs_f64((half - elapsed % half) / 1000.0) + Duration::from_millis(1);
        // (What this frame wants sooner stays.)
        self.wake = Some(self.wake.map_or(at, |w| w.min(at)));
        (elapsed / half) as u64 % 2 == 0
    }

    fn paint_caret(&mut self, list: &mut DrawList, scale: f32) {
        let Some(n) = self.editing else { return self.paint_edit_caret(list, scale) };
        let Some(field) = self.fields.get(&n) else { return };
        if field.has_selection() && !field.shows_placeholder() || field.spec.read_only {
            return;
        }
        let rgba = field.spec.caret_rgba;
        let Some((x, top, bottom)) = self.caret_place(n) else { return };
        if !self.caret_shows() {
            return;
        }
        let s = scale.max(1.0);
        let x = (x * s).floor() / s;
        let inner = self.field_inner(n, false);
        if let Some(clip) = inner {
            list.push_clip(clip);
        }
        list.rect(Rect::new(x, top, 1.0 / s * round(s).max(1.0), bottom - top), rgba, 0.0, None);
        if inner.is_some() {
            list.pop_clip();
        }
    }

    /// The field the keyboard focus is in follows the core's focus; a field reached by Tab selects its text.
    pub(crate) fn sync_field_focus(&mut self) {
        let (focused, visible) = self.doc.focused();
        let node = self.field_node_of(focused);
        if node == self.editing {
            return;
        }
        if let Some(old) = self.editing {
            self.look(old, false);
        }
        self.editing = node.filter(|n| self.fields.contains_key(n));
        let Some(n) = self.editing else { return };
        self.look(n, true);
        if visible && let Some(f) = self.fields.get_mut(&n) {
            f.select_all();
        }
        self.show_caret();
    }

    fn look(&mut self, n: usize, focused: bool) {
        let Some(focus) = self.page.nodes[n].field.as_ref().and_then(|f| f.focus) else { return };
        if !(self.options.states && self.page.has_states) {
            if focused {
                let s = &self.page.nodes[n].style;
                self.rest_look.insert(n, (s.rgba(), s.border_rgba()));
                let (rgba, border) = (focus.0.unwrap_or(s.rgba()), focus.1.unwrap_or(s.border_rgba()));
                self.page.nodes[n].style.set_rgba(rgba);
                self.page.nodes[n].style.set_border_rgba(border);
            } else if let Some((rgba, border)) = self.rest_look.remove(&n) {
                self.page.nodes[n].style.set_rgba(rgba);
                self.page.nodes[n].style.set_border_rgba(border);
            }
            self.doc.restyle(&self.page, n, crate::style::field::RGBA | crate::style::field::BORDER_RGBA, 0);
        }
        if let (Some(text), Some(field)) = (focus.2, self.fields.get(&n))
            && let Some(leaf) = field.spec.leaf
            && !field.shows_placeholder()
        {
            let rgba = if focused { text } else { field.spec.value_rgba };
            if self.page.nodes[leaf].text_style.rgba != rgba {
                self.page.nodes[leaf].text_style.rgba = rgba;
                self.doc.text_changed(&self.page, leaf);
            }
        }
    }

    pub(crate) fn show_caret(&mut self) {
        self.caret_shown = Instant::now();
        self.reveal_caret = true;
    }

    /// What the page's scripts did to a text control the view shows as a field (`n`, its node): its value set (typed in
    /// the page's DOM, or set by a script), its selection moved (start, end: the DOM's indexes). The field shows it.
    pub fn script_field(&mut self, n: usize, value: Option<&str>, selection: Option<(usize, usize)>) {
        let Some(field) = self.fields.get_mut(&n) else { return };
        if let Some(v) = value
            && field.value_string() != v
        {
            field.set_value(v);
        }
        if let Some((start, end)) = selection {
            (field.anchor, field.caret) = (field.rank(start), field.rank(end));
        }
        self.field_changed(n);
    }

    /// A field the user edited: shown as ield_changed does, and its value kept for the page's input handlers.
    pub fn field_edited(&mut self, n: usize) {
        self.seen = Some(crate::in_view::Seen::Typed);
        self.field_changed(n);
        if let Some(value) = self.fields.get(&n).map(|f| f.value_string()) {
            if self.field_inputs.last() != Some(&(n, value.clone())) {
                self.field_inputs.push((n, value));
            }
        }
    }

    /// The text the user typed into fields since the last call, each field's node and its whole value.
    pub fn take_field_inputs(&mut self) -> Vec<(usize, String)> {
        std::mem::take(&mut self.field_inputs)
    }

    /// A field's value changed: its text leaf shows it, in its colour.
    pub(crate) fn field_changed(&mut self, n: usize) {
        self.show_field_text(n);
        self.show_caret();
    }

    /// A field's text leaf showing its value (or placeholder) in its colour.
    fn show_field_text(&mut self, n: usize) {
        let Some(field) = self.fields.get_mut(&n) else { return };
        field.changed = false;
        let Some(leaf) = field.spec.leaf else { return };
        let shown = field.shown();
        let color = if field.shows_placeholder() {
            field.spec.placeholder_rgba
        } else if Some(n) == self.editing
            && let Some(t) = field.spec.focus.and_then(|f| f.2)
        {
            t
        } else {
            field.spec.value_rgba
        };
        let node = &mut self.page.nodes[leaf];
        if node.text.as_deref() != Some(shown.as_str()) || node.text_style.rgba != color {
            node.text = Some(shown);
            node.text_style.rgba = color;
            self.doc.text_changed(&self.page, leaf);
        }
    }

    pub(crate) fn field_max_scroll_y(&self, n: usize) -> f32 {
        let Some(leaf) = self.fields.get(&n).and_then(|f| f.spec.leaf) else { return 0.0 };
        let Some(inner) = self.field_inner(n, true) else { return 0.0 };
        let bottom = self.selection.lines_of(leaf).iter().map(|l| l.bottom).fold(inner.y, f32::max);
        (bottom - (inner.y + inner.h)).max(0.0)
    }

    fn reveal_caret_now(&mut self) {
        if !self.reveal_caret {
            return;
        }
        let Some(n) = self.editing else { return };
        self.reveal_caret = false;
        // (Its lines where the page is now: read before it scrolled to the field, they sent the text of a text area out of it.)
        if let Some(leaf) = self.fields.get(&n).and_then(|f| f.spec.leaf) {
            let origin = (self.bounds.x, self.bounds.y);
            let dy = self.shift(Some(leaf));
            self.selection.measure_leaf(&self.page, &mut self.doc, origin, leaf, dy);
        }
        let multiline = self.fields.get(&n).is_some_and(|f| f.multiline());
        if multiline {
            let (Some(inner), Some(place)) = (self.field_inner(n, true), self.caret_place(n)) else { return };
            let mut scroll = self.field_scroll_y.get(&n).copied().unwrap_or(0.0);
            if place.2 > inner.y + inner.h {
                scroll += place.2 - (inner.y + inner.h);
            } else if place.1 < inner.y {
                scroll -= inner.y - place.1;
            }
            let max = self.field_max_scroll_y(n);
            self.field_scroll_y.insert(n, scroll.clamp(0.0, max));
            return;
        }
        let (Some(b), Some(caret)) = (self.settled_box(n), self.caret_place(n)) else { return };
        let s = &self.page.nodes[n].style;
        let (border, padding) = (s.border(), s.padding());
        let left = self.bounds.x + (b.x + border[0] + padding[0].points()) as f32;
        let right = self.bounds.x + (b.x + b.width - border[2] - padding[2].points()) as f32;
        let mut scroll = self.field_scroll.get(&n).copied().unwrap_or(0.0);
        let x = caret.0 + scroll;
        if x - scroll > right - 1.0 {
            scroll = x - right + 1.0;
        } else if x - scroll < left {
            scroll = x - left;
        }
        let leaf = self.fields[&n].spec.leaf;
        let end = leaf.map(|l| self.selection.lines_of(l).iter().map(|l| l.end).fold(left, f32::max)).unwrap_or(left);
        // (A text wider than its field right to left begins at the right: it goes on past the left.)
        let start = leaf.map(|l| self.selection.lines_of(l).iter().flat_map(|l| l.starts.iter().copied()).fold(left, f32::min)).unwrap_or(left);
        // (One that fits its field does not move, for its caret either.)
        let scroll = if end - start <= right - left + 0.5 { 0.0 } else { scroll.clamp((start - left).min(0.0), (end + 1.0 - right).max(0.0)) };
        self.field_scroll.insert(n, scroll);
    }
}

/// The size a text is drawn at: its font's own, as the browser makes the font for it (`document::platform_size`); in a
/// scaled box (document ABI 36: the command carries the size it is drawn at), that size to the nearest quarter pixel. A
/// box whose scale is animated (a pane carried, scaled down, then landing in scalpel's window) gives its text another
/// size at every frame, and frames never fall at the same moments twice: each size was a face of its own, its atlas and
/// glyph textures made for one frame and kept ten seconds (1,100 faces and 47,000 glyphs held after 30 pane moves, the
/// GPU driver's write-combined memory grown from 23 MB to 217 MB after 200). On quarter pixels every move draws from the
/// same few faces; a glyph is an eighth of a pixel larger or smaller at most.
pub(crate) fn text_size(own: f64, drawn: f64, screen: f64) -> f32 {
    if (drawn - own).abs() > 0.001 && drawn > 0.0 {
        ((crate::document::platform_size(drawn, screen).max(1.0) * 4.0).round() / 4.0) as f32
    } else {
        crate::document::platform_size(own, screen).max(1.0) as f32
    }
}

/// The size a turned text (a matrix pushed: scaled, turned, skewed) is rasterized at: `k` times its drawn size, rounded
/// up to a whole pixel, and drawn from there at its size. A box whose scale is animated (a pane carried or landing in
/// scalpel's window) gives its text another drawn size at every frame: each was a face of its own, its atlas and glyph
/// textures made for one frame and kept ten seconds (1,100 faces and 47,000 glyphs held after 30 pane moves, the GPU
/// driver's memory grown with them); rounded up, a few faces serve every frame of every move, finer than asked.
pub(crate) fn turned_raster_size(size: f32, k: f32) -> f32 {
    (size * k).ceil().max(1.0)
}

/// A scaled text's size as it was last drawn, and until when it counts as moving (`View::moving_raster`).
#[derive(Clone, Copy, Debug)]
struct MovingText {
    drawn: u32,
    until: Option<Instant>,
    frame: u64,
}

/// Device pixels a text is at least high at to be drawn from a step's raster while its size moves: a smaller one has few
/// sizes to go through, small glyphs each.
const MOVING_TEXT: f32 = 64.0;

/// How long after its size last changed a text still counts as moving.
const MOVING_TEXT_FOR: std::time::Duration = std::time::Duration::from_millis(100);

/// A shape of more device pixels than this is rastered once, not at twice its size and averaged (`white_raster`), and is drawn in
/// parts where it can be.
const FINE_SHAPE: f64 = 1_000_000.0;

/// A large shape as it was drawn last (`key`: its picture's name) in the parts a graphics card draws at once; None: it is not
/// mostly flat.
struct ShapeParts {
    name: u64,
    key: String,
    parts: Option<crate::svg::plain::Parts>,
}

/// What tells a shape `n` draws from the others, beside the nodes' own numbers in `moving_texts`.
fn shape_name(n: usize, tint: u32, svg: &str) -> u64 {
    use std::hash::BuildHasher;
    lilyframe_compiler::fast::Seeded::default().hash_one((n, tint, svg)) | 1 << 63
}

/// Where in a pixel of the window a box's corner is, to a 64th of one.
fn shape_phase(corner: (f64, f64)) -> u32 {
    let part = |v: f64| ((v - v.floor()) * 64.0).round() as u32 % 64;
    part(corner.0) << 8 | part(corner.1)
}

/// The size (device pixels) a text whose size moves is rasterized at, drawn from there at its own: one of eight steps
/// between a power of two and the next, never smaller than the text. A word that grows from nothing to 150 px went through
/// a face of its own, its atlas and its letters made again, at each frame: 37 % of the page's thread in the film of
/// LilyFrame's welcome. A browser's compositor draws such a layer from one raster too, until it stands still.
pub(crate) fn moving_step(size: f32) -> f32 {
    let step = 2.0_f32.powi(size.max(1.0).log2().floor() as i32) / 8.0;
    (size / step).ceil() * step
}

#[cfg(test)]
mod moving_step_tests {
    use super::moving_step;

    #[test]
    fn a_text_that_grows_and_shrinks_goes_through_the_same_few_sizes() {
        let sizes = |from: u32, to: u32| (from..=to).map(|size| moving_step(size as f32)).collect::<Vec<_>>();
        let (mut there, mut back) = (sizes(64, 300), sizes(64, 300));
        back.reverse();
        there.dedup();
        back.dedup();
        back.reverse();
        assert_eq!(there, back);
        assert_eq!(there.len(), 19, "{there:?}");
        assert_eq!((there[0], there[1], there[8], there[9]), (64.0, 72.0, 128.0, 144.0));
        // Never smaller than the text, nor an eighth larger.
        for tenths in 640..20_000 {
            let size = tenths as f32 / 10.0;
            assert!(moving_step(size) >= size && moving_step(size) <= size * 1.125 + 0.001, "{size}: {}", moving_step(size));
        }
    }
}

/// Whether two rasters of an address (keys `address|WxH…`) are a pixel apart at most on each side.
/// Where the boxes being painted are on the page's layer, for a gradient's dither: what turns a drawn coordinate into the
/// document's (`x`, `y`, CSS pixels: less the view's corner, plus the scroll), and the inner size of the tiles Edge would
/// rasterize that layer in, in device pixels (`lilyframe_compiler::gradient::raster_tiles`). The C# host's
/// LilyImagePainter.GradientPlacement.
#[derive(Clone, Copy, Debug)]
struct Placement {
    x: f32,
    y: f32,
    tile_width: i32,
    tile_height: i32,
}

/// LILY_GRADIENT_DITHER=0: gradients as before, undithered (a strip one pixel thick stretched along an axis).
fn gradient_dithers() -> bool {
    static DITHERS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DITHERS.get_or_init(|| std::env::var("LILY_GRADIENT_DITHER").map_or(true, |v| v != "0"))
}

/// A dithered gradient's strip drawn over `tile`: its rows (or columns, `vertical`) are the dither table's, `band` of
/// them; the box's rows are drawn in runs, each from the row its first one's place on the page's tiles calls for (from
/// its own corner for a repeated tile, `placement` None). The C# host's LilyImagePainter.AddBand.
#[allow(clippy::too_many_arguments)]
fn add_band(list: &mut DrawList, texture: u32, tile: Rect, band: i32, vertical: bool, placement: Option<Placement>, density: f32, tint: u32) {
    use lilyframe_compiler::gradient::{tile_coordinate, to_next_tile};
    /// Past so many pixels along its bands (four times the tallest screens, and far from where an f32 leaves some out), what
    /// there is to draw of the tile is one rectangle, its colours the same, its dither stretched.
    const MOST_PIXELS: f32 = 32768.0;
    const FARTHEST: f32 = 8_388_608.0;
    let (at, length) = if vertical { (tile.x, tile.w) } else { (tile.y, tile.h) };
    let end = round(length * density).max(1.0);
    // (What can show of it: a page's gradient 20,000 px tall was 2,500 rectangles a frame, one of 1e38 px the memory of
    // the machine.)
    let (first, last) = match list.seen.map(|s| if vertical { (s.x, s.right()) } else { (s.y, s.bottom()) }) {
        Some((from, to)) => (((from - at) * density).floor().max(0.0), ((to - at) * density).ceil().min(end)),
        None => (0.0, end),
    };
    if !(last > first) {
        return;
    }
    let part = |from: f32, length: f32, start: f32, rows: f32| {
        let b = band as f32;
        if vertical {
            (Rect::new(tile.x + from, tile.y, length, tile.h), Rect::new(start / b, 0.0, rows / b, 1.0))
        } else {
            (Rect::new(tile.x, tile.y + from, tile.w, length), Rect::new(0.0, start / b, 1.0, rows / b))
        }
    };
    if last - first > MOST_PIXELS || last > FARTHEST {
        let (rect, uv) = part(first / density, (last - first) / density, 0.0, 8.0);
        list.image(texture, rect, uv, tint);
        return;
    }
    let (mut i, count) = (first as i32, last as i32);
    let origin = placement.map_or(0, |p| round((at + if vertical { p.x } else { p.y }) * density) as i32);
    let tile_size = placement.map_or(0, |p| if vertical { p.tile_width } else { p.tile_height });
    while i < count {
        let c = origin.saturating_add(i);
        let start = tile_coordinate(c, tile_size) & 7;
        let mut run = (band - start).min(count - i);
        if tile_size > 0 {
            run = run.min(to_next_tile(c, tile_size));
        }
        let (rect, uv) = part(i as f32 / density, run as f32 / density, start as f32, run as f32);
        list.image(texture, rect, uv, tint);
        i += run;
    }
}

/// `Gradient::parse`, those read lately kept: a page that moves asks for each of its gradients at every frame.
fn gradient_of(address: &str) -> Option<std::rc::Rc<lilyframe_compiler::gradient::Gradient>> {
    type Read = HashMap<String, Option<std::rc::Rc<lilyframe_compiler::gradient::Gradient>>>;
    const KEPT: usize = 256;
    thread_local! {
        static READ: std::cell::RefCell<Read> = std::cell::RefCell::new(HashMap::new());
    }
    READ.with_borrow_mut(|read| {
        if let Some(gradient) = read.get(address) {
            return gradient.clone();
        }
        // (One a script changes at each frame is another each time.)
        if read.len() >= KEPT {
            read.clear();
        }
        let gradient = lilyframe_compiler::gradient::Gradient::parse(address).map(std::rc::Rc::new);
        read.insert(address.to_owned(), gradient.clone());
        gradient
    })
}

/// The border box `border` of a box painted `unit` times larger than it is laid out, at its size as laid out; and what puts a
/// rectangle measured in that one where it is painted.
fn laid_and_painted(border: Rect, unit: (f64, f64)) -> (Rect, impl Fn(Rect) -> Rect) {
    let (kx, ky) = (unit.0 as f32, unit.1 as f32);
    let as_is = unit == (1.0, 1.0);
    let laid = if as_is { border } else { Rect::new(border.x, border.y, border.w / kx, border.h / ky) };
    let painted = move |r: Rect| {
        if as_is { r } else { Rect::new(border.x + (r.x - border.x) * kx, border.y + (r.y - border.y) * ky, r.w * kx, r.h * ky) }
    };
    (laid, painted)
}

/// The raster each node shows each picture at, by the node then the picture's address: the last `KEPT` a node showed, the
/// latest last, each with the last frame that did. (By node first: a change of the page's tree moves the nodes, and hashing the addresses again then, an
/// inline svg's whole text each, took 8 ms of each frame of an animated page.)
#[derive(Default)]
struct NodeRasters(HashMap<usize, Vec<ShownRaster>>);

struct ShownRaster {
    address: String,
    raster: String,
    frame: u64,
    /// What tells the raster from another (`gone::mark`), read of its name once.
    mark: u64,
}

impl NodeRasters {
    /// How many pictures of a node are kept: a box's backgrounds, a picture it shows when hovered. (Those of one frame are,
    /// however many: `take_past`.)
    const KEPT: usize = 8;

    fn get(&self, n: usize, address: &str) -> Option<&String> {
        self.0.get(&n)?.iter().find(|s| s.address == address).map(|s| &s.raster)
    }

    /// Notes that `n` shows `address` at `raster` in the frame `frame`: the raster it showed it at.
    fn show(&mut self, n: usize, address: &str, raster: &str, frame: u64) -> Option<String> {
        let of = self.0.entry(n).or_default();
        if let Some(at) = of.iter().position(|s| s.address == address) {
            of[at].frame = frame;
            let before = if of[at].raster == raster {
                raster.to_owned()
            } else {
                of[at].mark = gone::mark(raster);
                std::mem::replace(&mut of[at].raster, raster.to_owned())
            };
            of[at..].rotate_left(1);
            return Some(before);
        }
        of.push(ShownRaster { address: address.to_owned(), raster: raster.to_owned(), frame, mark: gone::mark(raster) });
        None
    }

    /// The picture `n` showed last, and at what.
    fn last(&self, n: usize) -> Option<(&String, &String)> {
        self.0.get(&n)?.last().map(|s| (&s.address, &s.raster))
    }

    /// Those `n` showed before its last whose address `like` tells, but those of the frame `now`, let go.
    fn take_older(&mut self, n: usize, now: u64, like: impl Fn(&str) -> bool) -> Vec<(String, String)> {
        let Some(of) = self.0.get_mut(&n) else { return Vec::new() };
        of.extract_if(.., |s| s.frame < now && like(&s.address)).map(|s| (s.address, s.raster)).collect()
    }

    /// The oldest of those `n` showed past the last `KEPT`, but those of the frame `drawn`, let go.
    fn take_past(&mut self, n: usize, drawn: u64) -> Vec<(String, String)> {
        let Some(of) = self.0.get_mut(&n) else { return Vec::new() };
        let past = of.len().saturating_sub(Self::KEPT);
        let old = of.iter().take(past).take_while(|s| s.frame < drawn).count();
        of.drain(..old).map(|s| (s.address, s.raster)).collect()
    }

    fn remove(&mut self, n: usize, address: &str) -> Option<String> {
        let of = self.0.get_mut(&n)?;
        let at = of.iter().position(|s| s.address == address)?;
        Some(of.remove(at).raster)
    }

    fn shows(&self, raster: &str) -> bool {
        self.0.values().flatten().any(|s| s.raster == raster)
    }

    fn marks(&self) -> impl Iterator<Item = u64> + '_ {
        self.0.values().flatten().map(|s| s.mark)
    }

    /// The nodes are where `place` says: those that went, each raster with its mark and its pixels.
    fn take_gone(&mut self, place: impl Fn(usize) -> Option<usize>) -> Vec<(u64, String, u64)> {
        let gone = remap_taking(&mut self.0, place);
        gone.into_iter().flatten().map(|s| (s.mark, named_pixels(&s.raster), s.raster)).map(|(mark, pixels, raster)| (mark, raster, pixels)).collect()
    }
}

/// The picture an svg a script changes showed last (`View::svg_before`): its key, how much of it is its address, and
/// its natural size.
struct SvgBefore {
    address: usize,
    raster: String,
    natural: (u32, u32),
}

/// A drawing of more pixels than this is made again when a script changes it back, rather than kept.
const LARGE_RASTER: u64 = 256 * 256;

/// The pixels of a picture's raster by its key (`address|WxH|…`); 0 for one that has no size in it.
fn raster_pixels(address: &str, key: &str) -> u64 {
    let size = key.get(address.len()..).and_then(|k| k.strip_prefix('|')).and_then(|k| k.split('|').next()?.split_once('x'));
    size.and_then(|(w, h)| Some(w.parse::<u64>().ok()? * h.parse::<u64>().ok()?)).unwrap_or(0)
}

/// The root element's tag of an inline svg's address (the compiler's `data:` URL, every `>` of it escaped): what an
/// image of it is sized by. None for another image.
fn svg_root(address: &str) -> Option<&str> {
    let markup = address.strip_prefix("data:image/svg+xml,")?;
    markup.find("%3E").map(|end| &markup[..end])
}

#[cfg(test)]
mod node_rasters_tests {
    use super::NodeRasters;

    #[test]
    fn a_raster_s_key_says_its_pixels() {
        assert_eq!(super::raster_pixels("data:image/svg+xml,%3Csvg%3E", "data:image/svg+xml,%3Csvg%3E|2560x1600|1280x800"), 2560 * 1600);
        for (address, key) in [("a.png", "a.png"), ("a.png", "a.png|"), ("a.png", "a.png|12"), ("a.png", "b"), ("a.png", "a.png|-4x9")] {
            assert_eq!(super::raster_pixels(address, key), 0, "{key}");
        }
    }

    /// The pictures an animated svg was are let go of but the last; another picture of the node stays, and those of its frame.
    #[test]
    fn a_nodes_older_pictures_of_one_svg_are_taken() {
        let mut rasters = NodeRasters::default();
        for (a, r, frame) in [("back.png", "b", 1), ("svg1", "1", 1), ("svg2", "2", 2), ("svg-beside", "4", 3), ("svg3", "3", 3)] {
            rasters.show(5, a, r, frame);
        }
        let old = rasters.take_older(5, 3, |a| a.starts_with("svg"));
        assert_eq!(old, [("svg1".to_owned(), "1".to_owned()), ("svg2".into(), "2".into())]);
        assert_eq!(rasters.last(5).map(|(a, _)| a.as_str()), Some("svg3"));
        assert!(rasters.shows("b") && rasters.shows("4") && !rasters.shows("1"));
        assert!(rasters.take_older(6, 3, |_| true).is_empty() && rasters.last(6).is_none());
    }

    /// A node whose picture a script changes at each frame keeps the last ones only; one it shows again stays.
    #[test]
    fn a_node_keeps_the_last_pictures_it_showed() {
        let mut rasters = NodeRasters::default();
        assert_eq!(rasters.show(3, "a", "a|1x1", 1), None);
        assert_eq!(rasters.show(3, "a", "a|2x2", 2).as_deref(), Some("a|1x1"));
        for i in 1..NodeRasters::KEPT {
            assert_eq!(rasters.show(3, &format!("p{i}"), "r", 2), None);
        }
        assert_eq!(rasters.show(3, "a", "a|2x2", 3).as_deref(), Some("a|2x2"));
        assert!(rasters.take_past(3, 3).is_empty());
        assert_eq!(rasters.show(3, "new", "n", 3), None);
        assert_eq!(rasters.take_past(3, 3), [("p1".to_owned(), "r".to_owned())]);
        assert_eq!(rasters.get(3, "a").map(String::as_str), Some("a|2x2"));
        assert!(rasters.shows("n") && !rasters.shows("a|1x1"));
        assert_eq!((rasters.remove(3, "new").as_deref(), rasters.remove(4, "new")), (Some("n"), None));
    }

    /// All the pictures of one frame are kept, whatever their number; the one a layer was, not.
    #[test]
    fn a_box_of_many_layers_keeps_those_of_its_last_frame() {
        let mut rasters = NodeRasters::default();
        (0..26).for_each(|i| assert_eq!(rasters.show(7, &format!("l{i}"), &format!("r{i}"), 4), None));
        assert!(rasters.take_past(7, 4).is_empty());
        assert_eq!(rasters.show(7, "changed", "c", 5), None);
        (1..26).for_each(|i| assert!(rasters.show(7, &format!("l{i}"), &format!("r{i}"), 5).is_some()));
        assert_eq!(rasters.take_past(7, 5), [("l0".to_owned(), "r0".to_owned())]);
        assert!((1..26).all(|i| rasters.shows(&format!("r{i}"))) && rasters.shows("c"));
    }
}

fn pixel_apart(a: &str, b: &str, address: &str) -> bool {
    let size = |key: &str| -> Option<(i64, i64)> {
        let rest = key.strip_prefix(address)?.strip_prefix('|')?;
        let wh = rest.split('|').next()?;
        let (w, h) = wh.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    };
    matches!((size(a), size(b)), (Some(x), Some(y)) if (x.0 - y.0).abs() <= 1 && (x.1 - y.1).abs() <= 1)
}

/// A white svg drawn `w` by `h` pixels: at twice that where it is not large, each 2 × 2 averaged (its alpha; white stays white).
pub(crate) fn white_raster(svg: &str, w: u32, h: u32) -> Vec<u8> {
    let factor = if f64::from(w) * f64::from(h) <= FINE_SHAPE { 2 } else { 1 };
    let Some(fine) = crate::svg::render(svg, w * factor, h * factor) else { return Vec::new() };
    if factor == 1 {
        return fine;
    }
    let stride = (w * factor * 4) as usize;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let at = 2 * y * stride + 2 * x * 4 + 3;
            let sum = u32::from(fine[at]) + u32::from(fine[at + 4]) + u32::from(fine[at + stride]) + u32::from(fine[at + stride + 4]);
            let o = (y * w as usize + x) * 4;
            rgba[o..o + 4].copy_from_slice(&[255, 255, 255, ((sum + 2) / 4) as u8]);
        }
    }
    rgba
}

/// A text's shadows under it, from its glyphs' quads and its lines (a blurred one from its `silhouette` where there is one).
fn text_shadows(list: &mut DrawList, shadow: &crate::draw::NodeFilter, blurred: bool, silhouette: Option<&[(u32, Rect, Rect, bool)]>, quads: &[GlyphQuad], lines: &[Rect]) {
    const SILHOUETTE: u32 = 0x0000_00FF;
    if blurred {
        list.push_layer_filtered(1.0, Some(shadow));
        match silhouette {
            Some(s) => s.iter().for_each(|&(t, r, uv, color)| glyph_quad(list, t, r, uv, SILHOUETTE, color, false)),
            None => quads.iter().for_each(|&(t, r, uv, _, color)| glyph_quad(list, t, r, uv, SILHOUETTE, color, false)),
        }
        for &l in lines {
            list.rect(l, SILHOUETTE, 0.0, None);
        }
        list.pop_layer();
    } else {
        for op in shadow.ops.iter().rev().filter(|op| op.sigma <= 0.0) {
            for &(t, r, uv, _, color) in quads {
                glyph_quad(list, t, Rect::new(r.x + op.dx, r.y + op.dy, r.w, r.h), uv, op.rgba, color, false);
            }
            for &l in lines {
                list.rect(Rect::new(l.x + op.dx, l.y + op.dy, l.w, l.h), op.rgba, 0.0, None);
            }
        }
    }
}

/// A glyph's quad: an emoji face's colour glyph (its COLR layers composed by the engine) drawn as the picture it is, white
/// tint at the text's alpha for the text itself (`text`), a shadow's or silhouette's colour for those (its colours
/// multiplied: black makes the silhouette); the others as coverage in their colour. The C# host's `AddQuad` (lf-lily-color-emoji).
fn glyph_quad(list: &mut DrawList, texture: u32, rect: Rect, uv: Rect, rgba: u32, color: bool, text: bool) {
    if color {
        list.image(texture, rect, uv, if text { 0xFFFF_FF00 | (rgba & 0xFF) } else { rgba });
    } else {
        list.glyph(texture, rect, uv, rgba);
    }
}

/// An underline or an overline leaving a gap where a glyph's ink crosses it, its thickness on each side
/// (text-decoration-skip-ink: auto, Chromium's default; the ink taken as the glyph's bitmap). The C# host's
/// `SkippingInk` (e44dbf9b).
fn skipping_ink(into: &mut Vec<Rect>, x: f32, width: f32, y: f32, thickness: f32, inks: Option<&[Rect]>) {
    let end = x + width;
    let mut x = x;
    if let Some(inks) = inks {
        let mut crossing: Vec<&Rect> = inks.iter().filter(|i| i.y < y + thickness && i.y + i.h > y).collect();
        crossing.sort_by(|a, b| a.x.total_cmp(&b.x));
        for ink in crossing {
            let (from, to) = (ink.x - thickness, ink.x + ink.w + thickness);
            if from > x {
                into.push(Rect::new(x, y, from.min(end) - x, thickness));
            }
            x = x.max(to);
            if x >= end {
                return;
            }
        }
    }
    if end > x {
        into.push(Rect::new(x, y, end - x, thickness));
    }
}

/// Where a box's border is, for a background seen only there (`background-clip: border-area`): its widths (left, top, right,
/// bottom), its corners, and what of it shows (`paint::border_sides`).
struct BorderArea {
    widths: [f32; 4],
    radii: Corners,
    oval: Option<(Corners, Corners)>,
    view: Option<Rect>,
}

/// A border around rounded corners as shapes (`crate::draw::ItemKind::Shape`), where the renderer draws them and its sides are solid,
/// dashed or dotted: one shape a colour, drawing the sides of that colour (all of them when they share one), each corner
/// split between its two sides as Chromium splits it, a dashed or dotted side's pattern along the centre line (UI shader
/// mode 11, as the rasterizer placed it). A double side is two such rings, a third of the widths outside and a third
/// inside; a two-tone one (groove, ridge) two halves, each its colour: bands of the ring, each a shape a colour, the
/// inner ones on the box inset, its corners' radii less the insets (the rasterizer's bands, which cost a frame nothing
/// to draw: a double border of 4,000 px took it 15 s). `widths` top, right, bottom, left, as `sides`; `scale` device
/// pixels a pixel (the thirds and halves are whole device pixels). False without shapes: the caller rasterizes it.
fn border_shapes(
    list: &mut DrawList,
    rect: Rect,
    widths: [f32; 4],
    radii: Corners,
    oval: Option<(Corners, Corners)>,
    sides: &crate::page::BorderSides,
    scale: f32,
) -> bool {
    use crate::page::BorderLine;
    if !list.round_shapes {
        return false;
    }
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    // Each corner's horizontal and vertical radius: an ellipse's as given (fitted to the box already), else `radii`'s.
    let (r, r_y) = oval.unwrap_or_else(|| {
        let r = crate::draw::fit_corners(radii, rect.w, rect.h);
        (r, r)
    });
    // A part of each width on whole device pixels, as the rasterizer cuts a double border in thirds and a two-tone one
    // in halves (rounded.rs's `sample`).
    let part = |parts: f32| widths.map(|w| (w * scale / parts).round_ties_even() / scale);
    let (third, half) = (part(3.0), part(2.0));
    // A double side under 3 device pixels is solid.
    let line = |i: usize| match sides[i].line {
        BorderLine::Double if widths[i] * scale < 3.0 => BorderLine::Solid,
        line => line,
    };
    // One band of the ring: the border box inset by `inset` (top, right, bottom, left), `band` wide, its corners the
    // box's less the insets beside them (elliptical when they differ); a shape for each colour `pick` gives its sides
    // (None: a side of another band), that colour's sides alone drawn.
    let band = |list: &mut DrawList, inset: [f32; 4], band: [f32; 4], lines: u32, pick: &dyn Fn(usize) -> Option<u32>| {
        let [t, rt, b, l] = inset;
        let at = Rect::new(rect.x + l, rect.y + t, rect.w - l - rt, rect.h - t - b);
        let (beside, above) = ([l, rt, rt, l], [t, t, b, b]);
        let shape = crate::draw::Shape {
            rx: std::array::from_fn(|c| (r[c] - beside[c]).max(0.0)),
            ry: std::array::from_fn(|c| (r_y[c] - above[c]).max(0.0)),
            widths: band,
            ..crate::draw::Shape::default()
        };
        let colours: [Option<u32>; 4] = std::array::from_fn(|i| if band[i] > 0.0 && widths[i] > 0.0 { pick(i) } else { None });
        let present = (0..4).filter(|&i| band[i] > 0.0).fold(0u32, |m, i| m | 1 << i);
        let mut done = 0u32;
        for i in 0..4 {
            let Some(rgba) = colours[i] else { continue };
            if done & (1 << i) != 0 {
                continue;
            }
            let mask = (0..4).filter(|&j| colours[j] == Some(rgba)).fold(0u32, |m, j| m | 1 << j);
            done |= mask;
            list.shape(at, rgba, shape, (if mask == present { 0 } else { mask }) | lines << 4);
        }
    };
    let none = [0.0; 4];
    // Solid, dashed and dotted sides: the whole ring, their lines in its bits.
    let lines = (0..4).fold(0u32, |m, i| {
        m | match line(i) {
            BorderLine::Dashed if widths[i] > 0.0 => 1 << (2 * i),
            BorderLine::Dotted if widths[i] > 0.0 => 2 << (2 * i),
            _ => 0,
        }
    });
    band(list, none, widths, lines, &|i| matches!(line(i), BorderLine::Solid | BorderLine::Dashed | BorderLine::Dotted).then_some(sides[i].rgba));
    // Double sides: a third outside and a third inside.
    if (0..4).any(|i| line(i) == BorderLine::Double) {
        let double = |i: usize| (line(i) == BorderLine::Double).then_some(sides[i].rgba);
        band(list, none, third, 0, &double);
        band(list, std::array::from_fn(|i| widths[i] - third[i]), third, 0, &double);
    }
    // Two-tone sides (groove, ridge): two halves, the outer one's colour and the inner one's. The outer half reaches a
    // device pixel under the inner one where that one is opaque: round a corner the two meet across pixels, and each
    // antialiased against what is under it would let the background through between them (a paler line along the
    // curve, seen against Edge); the inner half's edge then fades over the outer colour.
    if (0..4).any(|i| line(i) == BorderLine::TwoTone) {
        let opaque = (0..4).all(|i| line(i) != BorderLine::TwoTone || sides[i].inner_rgba & 0xFF == 0xFF);
        let under: [f32; 4] = std::array::from_fn(|i| if opaque { (half[i] + 1.0 / scale).min(widths[i]) } else { half[i] });
        band(list, none, under, 0, &|i| (line(i) == BorderLine::TwoTone).then_some(sides[i].rgba));
        band(list, half, std::array::from_fn(|i| widths[i] - half[i]), 0, &|i| (line(i) == BorderLine::TwoTone).then_some(sides[i].inner_rgba));
    }
    true
}

/// Only the border is clipped. Drawing a patch on top would hide the
/// fieldset's gradients, images and translucent backgrounds.
fn fieldset_clips(frame: Rect, legend: Rect) -> [Rect; 4] {
    let gap = legend.intersect(&frame);
    if gap.w <= 0.0 || gap.h <= 0.0 {
        return [frame, Rect::default(), Rect::default(), Rect::default()];
    }
    [
        Rect::new(frame.x, frame.y, frame.w, gap.y - frame.y),
        Rect::new(frame.x, gap.y, gap.x - frame.x, gap.h),
        Rect::new(gap.right(), gap.y, frame.right() - gap.right(), gap.h),
        Rect::new(frame.x, gap.bottom(), frame.w, frame.bottom() - gap.bottom()),
    ]
}

/// Corners as ellipses when a corner's two radii differ and all are numbers (None: circles of the first ones).
fn oval((rx, ry): (Corners, Corners)) -> Option<(Corners, Corners)> {
    let clean = rx.iter().chain(&ry).all(|v| v.is_finite() && *v >= 0.0);
    (clean && (0..4).any(|c| (rx[c] - ry[c]).abs() > 0.01)).then_some((rx, ry))
}

/// Pops the clip pushed last (a rounded one's mask closed with it: `DrawList::pop_rounded_clip`).
fn close_clip(list: &mut DrawList, masks: &mut Vec<ClipMask>) {
    let mask = masks.pop().unwrap_or(ClipMask::None);
    if mask == ClipMask::Shaped {
        list.pop_layer();
        list.pop_layer();
    }
    list.pop_rounded_clip(mask == ClipMask::Rounded);
}

/// A list drawn for a page scrolled sideways, on its way: what it draws moves left once it is drawn (`by`, on whole device
/// pixels), from its first item and clip on, but what stays where it is in the window (what is fixed there, the window's own
/// box, its bars): the ranges of their items and clips, in order.
#[derive(Default)]
pub(crate) struct Aside {
    pub by: f32,
    pub first: (usize, usize),
    pub still: Vec<(usize, usize, usize, usize)>,
    /// The clips that stay where they are, the window's own and the one an iframe's page is drawn in, each with one that moves
    /// with the page: a box or a field's text brought in from the right was cut to nothing by them.
    pub around: Vec<(i32, i32)>,
}

impl Aside {
    /// The list drawn: moved.
    pub fn moved(self, list: &mut DrawList) {
        if self.by == 0.0 {
            return;
        }
        let Aside { by: sideways, first: (mut item, mut clip), still, .. } = self;
        let mut shifted_shape = vec![false; list.shapes.len()];
        let mut shifted_matrix = vec![false; list.matrices.len()];
        let mut move_items = |list: &mut DrawList, shifted_shape: &mut [bool], to: usize, from: &mut usize| {
            for i in &mut list.items[*from..to] {
                // What is drawn through a matrix, by its matrix (once).
                if let Some(at) = (i.matrix as usize).checked_sub(1) {
                    if shifted_matrix.get(at) == Some(&false) {
                        shifted_matrix[at] = true;
                        crate::draw::move_matrices(&mut list.matrices, &mut list.tilts, at..at + 1, (-sideways, 0.0));
                    }
                    continue;
                }
                i.rect.x -= sideways;
                if i.kind == crate::draw::ItemKind::Shape
                    && let Some(s) = (i.texture as usize).checked_sub(1)
                    && s < shifted_shape.len()
                    && !shifted_shape[s]
                {
                    shifted_shape[s] = true;
                    let shape = &mut list.shapes[s];
                    if shape.cut != [0.0; 4] {
                        shape.cut[0] -= sideways;
                    }
                    if !shape.image_rect.is_empty() {
                        shape.image_rect.x -= sideways;
                    }
                    if !shape.part.is_empty() {
                        shape.part.x -= sideways;
                    }
                }
            }
            *from = to;
        };
        let move_clips = |list: &mut DrawList, from: usize, to: usize| {
            for k in from..to {
                list.clips[k].x -= sideways;
                if let Some(raw) = list.raw_clips.as_mut() {
                    raw[k].0.x -= sideways;
                }
                if let Some(round) = list.clip_rounds.get_mut(k) && round.is_round() {
                    round.rect.x -= sideways;
                }
            }
        };
        for &(i0, i1, c0, c1) in &still {
            move_items(list, &mut shifted_shape, i0, &mut item);
            item = i1;
            move_clips(list, clip, c0);
            clip = c1;
        }
        let end = list.items.len();
        move_items(list, &mut shifted_shape, end, &mut item);
        let clip_end = list.clips.len();
        move_clips(list, clip, clip_end);
    }
}

/// What a clip pushed is closed with: nothing more, the mask of its round corners, or that of its corners' shape.
#[derive(Clone, Copy, PartialEq)]
enum ClipMask {
    None,
    Rounded,
    Shaped,
}

/// A mask's layers, the top one first, each one's picture and how it is put with those under it (`boxes`: `Node::mask_layers`).
fn read_mask(host: &dyn Host, mask: &crate::page::Image, boxes: &[[u8; 3]]) -> painted::MaskLayers {
    let mut images: Vec<crate::page::Image> = mask.layers().into_iter().rev().map(|l| crate::page::Image { under: None, ..l.clone() }).collect();
    let of = |i: usize| boxes.get(i).copied().unwrap_or([0, 0, lilyframe_compiler::node::MASK_ADD]);
    let layers: Vec<crate::mask::Layer> = images
        .iter_mut()
        .enumerate()
        .map(|(i, image)| {
            let [origin, clip, composite] = of(i);
            image.origin = origin;
            if composite & lilyframe_compiler::node::MASK_LUMINANCE != 0
                && let Some((w, h)) = host.image_size(&image.address)
            {
                image.address = light_of(&image.address, w, h);
            }
            let composite = composite & !lilyframe_compiler::node::MASK_LUMINANCE;
            // One colour, over all of its clip box (its size its box's, repeated or its box holding the clip's).
            let covers = matches!(image.size.as_str(), "auto" | "auto auto" | "cover" | "contain" | "100% 100%") && (image.repeat == "repeat" || origin <= clip);
            let plain = (covers && lilyframe_compiler::gradient::is_gradient(&image.address))
                .then(|| gradient_of(&image.address))
                .flatten()
                .and_then(|g| g.plain_alpha())
                .and_then(|a| match a {
                    255 => Some(true),
                    0 => Some(false),
                    _ => None,
                });
            crate::mask::Layer { clip, composite, plain }
        })
        .collect();
    painted::MaskLayers { images: images.into(), layers: layers.into() }
}

/// The address of a picture whose alpha is the light of the one at `address`, `w` by `h`, times its alpha (`mask-mode:
/// luminance`): an svg of the page's own, which shows any picture the page may.
fn light_of(address: &str, w: u32, h: u32) -> String {
    let href = address.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;");
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" preserveAspectRatio=\"none\"><filter id=\"l\" x=\"0\" y=\"0\" width=\"1\" height=\"1\" color-interpolation-filters=\"sRGB\"><feColorMatrix type=\"luminanceToAlpha\" result=\"l\"/><feComposite in=\"l\" in2=\"SourceGraphic\" operator=\"in\"/></filter><image filter=\"url(#l)\" width=\"{w}\" height=\"{h}\" preserveAspectRatio=\"none\" href=\"{href}\"/></svg>"
    );
    format!("data:image/svg+xml,{}", lilyframe_compiler::compiler::escape_data_string(&svg))
}

/// A rule between two columns (`PAINT_COLUMN_RULE`, document ABI 44): `rect` the rule, `rgba` its colour, `style` its
/// `LF_UI_RULE_*` style, drawn as the left side of a border (Blink's gap decorations draw a column rule with
/// `BoxBorderPainter::DrawBoxSide`, its inset as ridge and outset as groove: core/paint/gap_decorations_painter.cc,
/// `ComputedStyle::CollapsedBorderStyle` in core/style/computed_style.h @158.0.8127.100). None or hidden, transparent,
/// empty or out of any float: nothing (the C# host's `PaintColumnRule`). Dashed or dotted, what reaches `view` (security
/// audit E1: a rule as tall as its multicol container, which the core lets be 1e9 px).
/// `upright`: it runs down the page; else across it, drawn as a top side.
pub(crate) fn paint_column_rule(list: &mut DrawList, rgba: u32, style: u64, rect: Rect, upright: bool, view: Option<Rect>) {
    use crate::page::{BorderLine, BorderSide};
    let finite = rect.x.is_finite() && rect.y.is_finite() && rect.w.is_finite() && rect.h.is_finite();
    if rgba & 0xFF == 0 || !finite || rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let (dark, light) = (paint::shade(rgba, false), paint::shade(rgba, true));
    let side = |line, outer, inner| BorderSide { line, rgba: outer, inner_rgba: inner };
    let left = match style {
        2 => side(BorderLine::Dotted, rgba, rgba),
        3 => side(BorderLine::Dashed, rgba, rgba),
        4 => side(BorderLine::Solid, rgba, rgba),
        5 => side(BorderLine::Double, rgba, rgba),
        // groove, and outset drawn as groove: dark outside on a left side, light inside.
        6 | 9 => side(BorderLine::TwoTone, dark, light),
        // ridge, and inset drawn as ridge.
        7 | 8 => side(BorderLine::TwoTone, light, dark),
        _ => return,
    };
    let widths = if upright { [0.0, 0.0, 0.0, rect.w] } else { [rect.h, 0.0, 0.0, 0.0] };
    paint::border_sides(list, rect, widths, &[left; 4], view);
}

/// A run of a right-to-left line that passes its block's left content edge, against the cut (that edge plus the
/// ellipsis's width): whether it has glyphs to hide (those that start before the cut), and where it draws the ellipsis,
/// when the cut falls in it: its right end at the leftmost glyph that shows, at the run's right end when none does
/// (Blink's LineTruncator::PlaceEllipsisNextTo: `InlineOffset() - ellipsis_width_`). `starts` are its glyphs' pens.
fn ellipsis_right_to_left(starts: impl Iterator<Item = f32> + Clone, run_start: f32, run_end: f32, cut: f32, dots: f32) -> (bool, Option<f32>) {
    if run_start >= cut - 0.01 && !starts.clone().any(|x| x < cut - 0.01) {
        return (false, None);
    }
    if run_end < cut - 0.5 {
        return (true, None);
    }
    (true, Some(starts.filter(|&x| x >= cut - 0.01).fold(run_end, f32::min) - dots))
}

/// What the image trace says of a node naming a picture (`View::trace_named`): what would draw it, its place left out
/// (the line written once each time this changes, not at each step of a box that moves).
struct NamedState<'a> {
    tag: Option<&'a str>,
    node: usize,
    /// Whether the core paints its box (a fill command): where its pictures are drawn (`paint_fill`).
    filled: bool,
    /// Its fill: a colour, transparent, or `FILL_MARKER` (its pictures only).
    rgba: u32,
    /// The picture's layer's opacity (0 for an element not visible, as compiled).
    alpha: f64,
    group: Option<f64>,
    visibility: [u8; 2],
    /// Its box's size, None when the core laid out none.
    size: Option<(f64, f64)>,
    /// The size of the view it is in (a frame's, or the window's).
    view: (f32, f32),
}

impl std::fmt::Display for NamedState<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = |v: u8| match v {
            lilyframe_compiler::node::HIDDEN => "hidden",
            lilyframe_compiler::node::COLLAPSE => "collapse",
            _ => "visible",
        };
        write!(f, "<{}> node {}: ", self.tag.unwrap_or("?"), self.node)?;
        f.write_str(if self.filled { "a fill command" } else { "no fill command (nothing draws its pictures)" })?;
        match self.rgba {
            FILL_MARKER => f.write_str(", filled by its pictures only")?,
            rgba if rgba & 0xFF == 0 => f.write_str(", fill transparent")?,
            rgba => write!(f, ", fill #{rgba:08x}")?,
        }
        write!(f, ", layer opacity {}", self.alpha)?;
        if let Some(group) = self.group {
            write!(f, ", group opacity {group}")?;
        }
        let [drawn, computed] = self.visibility;
        if drawn == computed {
            write!(f, ", {}", name(drawn))?;
        } else {
            write!(f, ", {} as drawn ({} as computed)", name(drawn), name(computed))?;
        }
        match self.size {
            Some((w, h)) => write!(f, ", box {w:.0}x{h:.0}")?,
            None => f.write_str(", no box (not laid out)")?,
        }
        write!(f, " in a view {:.0}x{:.0}", self.view.0, self.view.1)
    }
}

#[cfg(test)]
mod named_trace_tests {
    use super::{FILL_MARKER, NamedState};

    /// A picture the page names but the view never draws: the image trace says what would draw it, so that a run's log
    /// tells a box compiled hidden (no fill command) from one drawn in a colour over it, or laid out with no size.
    #[test]
    fn the_image_trace_says_what_would_draw_a_picture_a_node_names() {
        let hidden = NamedState {
            tag: Some("div"),
            node: 12,
            filled: false,
            rgba: 0,
            alpha: 0.0,
            group: None,
            visibility: [1, 1],
            size: Some((110.0, 110.0)),
            view: (400.0, 600.0),
        };
        assert_eq!(
            hidden.to_string(),
            "<div> node 12: no fill command (nothing draws its pictures), fill transparent, layer opacity 0, hidden, box 110x110 in a view 400x600"
        );
        let shown = NamedState { filled: true, rgba: FILL_MARKER, alpha: 1.0, group: Some(0.5), visibility: [0, 1], size: None, ..hidden };
        assert_eq!(
            shown.to_string(),
            "<div> node 12: a fill command, filled by its pictures only, layer opacity 1, group opacity 0.5, visible as drawn (hidden as computed), no box (not laid out) in a view 400x600"
        );
        let grey = NamedState { tag: None, filled: true, rgba: 0x5A5A_5AFF, alpha: 1.0, visibility: [0, 0], ..hidden };
        assert_eq!(
            grey.to_string(),
            "<?> node 12: a fill command, fill #5a5a5aff, layer opacity 1, visible, box 110x110 in a view 400x600"
        );
    }
}

#[cfg(test)]
mod select_tests {
    use super::{uses_page_frame, Control, CONTROL_BORDER, CONTROL_BORDER_DISABLED, DARK_BORDER, DARK_LIST_BORDER_DISABLED};
    use crate::page::Node;

    #[test]
    fn single_select_keeps_author_corners_and_border_without_restyling_other_controls() {
        let mut field = Node { control: Control::Select, ..Node::default() };
        field.style.set_border_rgba(CONTROL_BORDER);
        assert!(!uses_page_frame(&field));
        field.style.set_border_rgba(CONTROL_BORDER_DISABLED);
        assert!(!uses_page_frame(&field));
        // A dark one's frame is the dark sheet's.
        field.control_dark = true;
        assert!(uses_page_frame(&field));
        field.style.set_border_rgba(DARK_BORDER);
        assert!(!uses_page_frame(&field));
        field.style.set_border_rgba(DARK_LIST_BORDER_DISABLED);
        assert!(!uses_page_frame(&field));
        field.control_dark = false;
        field.style.set_border_rgba(CONTROL_BORDER);
        field.style.set_radii([8.0; 4]);
        assert!(uses_page_frame(&field));
        field.style.set_radii([0.0; 4]);
        field.style.set_border_rgba(0x123456FF);
        assert!(uses_page_frame(&field));
        for control in [Control::ListBox, Control::ColorWell] {
            field.control = control;
            assert!(uses_page_frame(&field));
        }
        field.control = Control::Button;
        assert!(!uses_page_frame(&field));
    }
}

#[cfg(test)]
mod ellipsis_tests {
    use super::ellipsis_right_to_left;

    /// A right-to-left line that passes the left edge at 100 with an ellipsis 12 wide (the cut at 112): the run the cut
    /// falls in hides the glyphs that start before it and draws the ellipsis left of the leftmost glyph kept; a run
    /// wholly right of the cut is untouched, one wholly left of it is hidden and draws nothing.
    #[test]
    fn a_right_to_left_line_is_cut_at_its_left_end() {
        let pens = [90.0f32, 100.0, 110.0, 120.0, 130.0];
        assert_eq!(ellipsis_right_to_left(pens.iter().copied(), 90.0, 140.0, 112.0, 12.0), (true, Some(108.0)));
        // The glyphs in any order (a reordered run).
        let mixed = [130.0f32, 90.0, 120.0, 100.0, 110.0];
        assert_eq!(ellipsis_right_to_left(mixed.iter().copied(), 90.0, 140.0, 112.0, 12.0), (true, Some(108.0)));
        assert_eq!(ellipsis_right_to_left([150.0f32, 160.0].iter().copied(), 150.0, 170.0, 112.0, 12.0), (false, None));
        assert_eq!(ellipsis_right_to_left([60.0f32, 70.0].iter().copied(), 60.0, 80.0, 112.0, 12.0), (true, None));
        // No glyph of the run fits: the ellipsis ends at the run's right end.
        assert_eq!(ellipsis_right_to_left([95.0f32].iter().copied(), 95.0, 118.0, 112.0, 12.0), (true, Some(106.0)));
        // A glyph that starts on the cut is kept.
        assert_eq!(ellipsis_right_to_left([100.0f32, 112.0].iter().copied(), 100.0, 124.0, 112.0, 12.0), (true, Some(100.0)));
    }
}

#[cfg(test)]
mod border_shape_tests {
    use super::*;
    use crate::page::{BorderLine, BorderSide};

    #[test]
    fn a_border_shapes_radii_are_fitted_whatever_it_is_given() {
        // Radii the core or radii_in fitted already come through unchanged; others (150 and 10 on a side of 120) are
        // scaled by 120 / 160 here (CSS Backgrounds 3 §5.5), never drawn past the box (the verification's S5).
        let side = BorderSide { line: BorderLine::Solid, rgba: 0x1234_56FF, inner_rgba: 0x1234_56FF };
        let mut list = DrawList::new();
        assert!(!border_shapes(&mut list, Rect::new(0.0, 0.0, 200.0, 120.0), [4.0, 6.0, 4.0, 6.0], [150.0, 10.0, 10.0, 10.0], None, &[side; 4], 1.0));
        list.round_shapes = true;
        assert!(border_shapes(&mut list, Rect::new(0.0, 0.0, 200.0, 120.0), [4.0, 6.0, 4.0, 6.0], [150.0, 10.0, 10.0, 10.0], None, &[side; 4], 1.0));
        assert_eq!(list.shapes.len(), 1);
        assert_eq!((list.shapes[0].rx, list.shapes[0].ry), ([112.5, 7.5, 7.5, 7.5], [112.5, 7.5, 7.5, 7.5]));
    }
}
#[cfg(test)]
#[path = "hit_stacking_tests.rs"]
mod hit_stacking_tests;
#[cfg(test)]
#[path = "top_layer_tests.rs"]
mod top_layer_tests;
#[cfg(test)]
#[path = "view_transition_tests.rs"]
mod view_transition_tests;

/// A CSS animation's or transition's uid as the scripts have it (`a<n>`, `t<n>`, `t<n>.<property index>`): its kind and
/// its runner's number.
pub(crate) fn css_uid(uid: &str) -> Option<(char, u32)> {
    let kind = uid.chars().next().filter(|c| matches!(c, 'a' | 't'))?;
    let number = uid[1..].split('.').next()?;
    Some((kind, number.parse().ok()?))
}

/// LILY_TRACE_LAYERS: each layer drawn is told. Asked of the environment once: it is read for each layer of each frame,
/// and the environment is searched from its start under a lock.
fn traces_layers() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LILY_TRACE_LAYERS").is_some())
}

/// LILYFRAME_DEBUG_IMAGES: each image drawn is told (asked once, as above).
fn traces_images() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LILYFRAME_DEBUG_IMAGES").is_some())
}

#[cfg(test)]
mod anchor_tests {
    /// The list of anchored boxes kept from frame to frame: none in a page without any, looked for again when a restyle
    /// changes more than colours (a box given its anchor's rules, then left without), kept through one of colours alone.
    #[test]
    fn the_anchored_boxes_are_found_again_when_a_restyle_may_have_changed_them() {
        let page = "<!doctype html><html><head><style>body { margin: 0 }\
            #b { position: absolute; left: 40px; top: 30px; width: 100px; height: 20px; anchor-name: --btn; background: #00f }\
            #b:hover { background: #f00 }\
            #t { position: absolute; left: 5px; top: 5px; width: 10px; height: 10px }\
            #t:hover { width: 12px }\
            </style></head><body><div id=b></div><div id=t></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-anchored-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        // (The view's own resolution: its list is what this reads; the core's records would change the page each time.)
        view.core_anchors = false;
        let named = |view: &super::View, id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        let (b, t) = (named(view, "b"), named(view, "t"));
        let media = view.page.state().media;
        let restyle = |view: &mut super::View, hover: Option<usize>, rules: &[(u8, f64)]| {
            let changes = view.page.set_state(crate::page::StateKey { hover, active: None, focus: None, media, drawn: [None; 2] });
            assert!(!changes.is_empty());
            // (As the restyled record would have them.)
            view.page.nodes[t].anchor = (!rules.is_empty()).then(|| {
                let rule = |&(property, along): &(u8, f64)| lilyframe_compiler::anchor::AnchorRule { property, name: Some("--btn".into()), along, offset: 0.0 };
                Box::new(lilyframe_compiler::anchor::AnchorSpec { rules: rules.iter().map(rule).collect(), ..Default::default() })
            });
            view.restyled(changes);
            view.doc.layout(&view.page, 400.0, 300.0).unwrap();
            let resolved = view.resolve_anchors(400.0, 300.0);
            view.doc.layout(&view.page, 400.0, 300.0).unwrap();
            let (laid, _) = view.doc.read_box(t).unwrap();
            (resolved, laid.x, laid.y)
        };
        view.doc.layout(&view.page, 400.0, 300.0).unwrap();
        assert!(!view.resolve_anchors(400.0, 300.0));
        let version = view.subtrees_version;
        assert_eq!(view.anchored, Some((version, Vec::new())));
        assert_eq!(restyle(view, Some(b), &[]), (false, 5.0, 5.0));
        assert_eq!(view.subtrees_version, version, "a colour: the list kept");
        assert_eq!(restyle(view, Some(t), &[(0, 0.0), (1, 1.0)]), (true, 40.0, 50.0));
        assert_eq!(view.anchored.as_ref().unwrap().1, [t]);
        assert_eq!(restyle(view, None, &[]), (false, 5.0, 5.0));
        assert!(view.anchored.as_ref().unwrap().1.is_empty());
    }

    /// A tooltip under its button (`top: anchor(bottom)`, `left: anchor(center)` less half its width, `width:
    /// anchor-size(width)`), resolved once the page is laid out; near the bottom, its fallback flips it above.
    #[test]
    fn an_anchored_box_sits_against_its_anchor_and_flips_when_it_overflows() {
        let page = "<!doctype html><html><head><style>body { margin: 0 } div { box-sizing: border-box }\
            #b { position: absolute; left: 40px; top: 30px; width: 100px; height: 20px; anchor-name: --btn }\
            #t { position: absolute; position-anchor: --btn; top: calc(anchor(bottom) + 4px); left: anchor(left);\
                 width: anchor-size(width); height: 10px }\
            #c { position: absolute; left: 200px; top: 280px; width: 50px; height: 10px; anchor-name: --low }\
            #u { position: absolute; top: anchor(--low bottom); left: anchor(--low right); height: 30px; width: 10px;\
                 position-try-fallbacks: flip-block }\
            </style></head><body><div id=b></div><div id=t></div><div id=c></div><div id=u></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-anchor-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.doc.layout(&view.page, 400.0, 300.0).unwrap();
        assert!(view.resolve_anchors(400.0, 300.0));
        view.doc.layout(&view.page, 400.0, 300.0).unwrap();
        assert!(!view.resolve_anchors(400.0, 300.0), "resolved once");
        let named = |view: &super::View, id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        let (t, u) = (named(view, "t"), named(view, "u"));
        let (tb, _) = view.doc.read_box(t).unwrap();
        assert_eq!((tb.x, tb.y, tb.width), (40.0, 54.0, 100.0));
        // Below its anchor it would pass the bottom (290 + 30 > 300): flipped, its bottom at the anchor's top.
        let (ub, _) = view.doc.read_box(u).unwrap();
        assert_eq!((ub.x, ub.y + ub.height), (250.0, 280.0));
    }

    /// The options of @position-try rules, for an absolute box (the core's to place) and a fixed one (the view's): the
    /// first that fits gives its insets, its rules and its width, a percentage of the containing block; a name without a
    /// rule is passed over (Chromium 152 on this page).
    #[test]
    fn an_anchored_box_takes_a_position_try_rule_when_its_own_does_not_fit() {
        let page = "<!doctype html><html><head><style>body { margin: 0 } #w { position: relative; width: 200px; height: 100px }\
            #a { position: absolute; left: 50px; top: 80px; width: 40px; height: 10px; anchor-name: --a }\
            #b { position: fixed; left: 20px; top: 280px; width: 50px; height: 10px; anchor-name: --b }\
            #t, #u { position: absolute; position-anchor: --a; top: anchor(bottom); left: 3px; width: 30px; height: 25px;\
                 position-try-fallbacks: --gone, --above }\
            #u { position: fixed; position-anchor: --b }\
            @position-try --above { inset: auto; bottom: anchor(top); left: anchor(right); width: 10% }\
            </style></head><body><div id=w><div id=a></div><div id=t></div></div><div id=b></div><div id=u></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-position-try-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        let of = |view: &mut super::View, id: &str| {
            let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            let (b, _) = view.doc.read_box(n).unwrap();
            (b.x, b.y, b.width, b.height)
        };
        assert_eq!(of(view, "t"), (90.0, 55.0, 20.0, 25.0));
        assert_eq!(of(view, "u"), (70.0, 255.0, 40.0, 25.0));
        assert!(!view.resolve_anchors(400.0, 300.0), "resolved once");
    }

    /// `anchor-scope` and `position-try-order`, each box where Edge 159 has it: a scope's anchors are its own boxes' alone, and theirs
    /// are its own; of the places that fit, the roomiest, the box's own among them.
    #[test]
    fn a_scope_keeps_its_anchors_and_the_roomiest_place_is_taken() {
        let boxes = |css: &str, body: &str| {
            let page = format!(
                "<!doctype html><html><head><style>body {{ margin: 0 }} * {{ box-sizing: border-box }} .w {{ position: absolute; left: 0; top: 0; width: 800px; height: 600px }}\
                 .a {{ position: absolute; width: 40px; height: 20px; anchor-name: --n }} .t {{ position: absolute; width: 60px; height: 30px; left: anchor(--n right, 700px); top: anchor(--n bottom, 500px) }}\
                 @position-try --r {{ inset: 0 0 0 anchor(right) }} @position-try --d {{ inset: anchor(bottom) 0 0 0 }} {css}</style></head><body><div class=w>{body}</div></body></html>"
            );
            let dir = std::env::temp_dir().join(format!("lf-anchor-scope-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("index.html"), page).unwrap();
            let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
            std::fs::remove_dir_all(&dir).ok();
            let view = &mut opened.view;
            view.lay_out_as_shown(800.0, 600.0).unwrap();
            let nodes: Vec<usize> = (0..view.page.nodes.len()).filter(|&n| view.page.nodes[n].name.as_deref() == Some("t")).collect();
            nodes.into_iter().map(|n| view.doc.read_box(n).unwrap().0).map(|b| [b.x, b.y, b.width, b.height]).collect::<Vec<_>>()
        };
        let anchor = |x: u32, y: u32| format!("<div class=a style='left: {x}px; top: {y}px'></div>");
        let (first, second, target) = (anchor(100, 100), anchor(300, 300), "<div class=t id=t></div>");
        let in_a_scope = |scope: &str, inside: &str| format!("<div style='anchor-scope: {scope}'>{inside}</div>");
        let (found, other, lost) = ([140.0, 120.0, 60.0, 30.0], [340.0, 320.0, 60.0, 30.0], [700.0, 500.0, 60.0, 30.0]);
        let of = |body: String| boxes("", &body)[0];
        assert_eq!(of(in_a_scope("all", &format!("{first}{target}")) + &second), found);
        assert_eq!(of(in_a_scope("--x, --n", &format!("{first}{target}")) + &second), found);
        assert_eq!(of(second.clone() + &in_a_scope("none", &(first.clone() + target))), found);
        assert_eq!(of(second.clone() + &in_a_scope("--n", &(second.clone() + target))), other);
        assert_eq!(of(in_a_scope("all", &first) + target), lost, "an anchor in a scope");
        assert_eq!(of(first.clone() + &in_a_scope("all", target)), lost, "a box in one");
        assert_eq!(of(first.clone() + "<div class=t id=t style='anchor-scope: all'></div>"), lost, "its own");
        let placed = |css: &str| boxes(&format!(".t {{ width: auto; height: auto; position-anchor: --n; inset: 0 anchor(left) 0 0; {css} }}"), &(anchor(300, 200) + target))[0];
        let (own, below) = ([0.0, 0.0, 300.0, 600.0], [0.0, 220.0, 800.0, 380.0]);
        assert_eq!(placed("position-try: --r, --d"), own);
        assert_eq!(placed("position-try: most-width --r, --d"), below);
        assert_eq!(placed("position-try-fallbacks: --r, --d; position-try-order: most-inline-size"), below);
        assert_eq!(placed("position-try: most-height --r, --d"), own);
        assert_eq!(placed("position-try: most-width --d; width: 900px; height: 20px"), [0.0, 0.0, 900.0, 20.0], "none fits");
    }

    /// Rows that each scroll and hold an anchor by the same name: each row's box reads its own row's, laid out in all the
    /// row's content, not the last of the page (Chromium 152: 300 wide in each). In the window, a box below its anchor at the
    /// bottom of the first screen of a longer page stays there: the page goes on below.
    #[test]
    fn an_absolute_box_reads_the_anchor_of_its_own_containing_block() {
        let row = |id: &str| format!("<div class=r><div class=a></div><div class=w></div><div class=t id={id}></div></div>");
        let page = format!(
            "<!doctype html><html><head><style>body {{ margin: 0 }}\
            .r {{ position: relative; overflow: hidden; width: 100px; height: 50px }} .w {{ width: 300px; height: 20px }}\
            .a {{ width: 20px; height: 10px; anchor-name: --row }}\
            .t {{ position: absolute; position-anchor: --row; inset: 0; top: anchor(bottom) }}\
            #b {{ position: absolute; left: 0; top: 280px; width: 9px; height: 10px; anchor-name: --b }}\
            #u {{ position: absolute; position-anchor: --b; top: anchor(bottom); height: 40px; width: 9px;\
                 position-try-fallbacks: flip-block }}\
            </style></head><body>{}{}<div style='height: 900px'></div><div id=b></div><div id=u></div></body></html>",
            row("t1"),
            row("t2")
        );
        let dir = std::env::temp_dir().join(format!("lf-anchor-rows-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        let of = |view: &mut super::View, id: &str| {
            let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            let (b, _) = view.doc.read_box(n).unwrap();
            (b.x, b.y, b.width, b.height)
        };
        assert_eq!(of(view, "t1"), (0.0, 10.0, 300.0, 40.0));
        assert_eq!(of(view, "t2"), (0.0, 60.0, 300.0, 40.0));
        assert_eq!(of(view, "u").1, 290.0);
    }

    /// A box on an offset path of its containing block's: put where that is once both are laid out, moved with it, and
    /// itself no other box's place.
    #[test]
    fn a_box_on_a_path_of_its_containing_block_is_put_there_once_it_is_laid_out() {
        let page = "<!doctype html><html><head><style>body { margin: 0 }\
            #o { position: relative; left: 100px; top: 50px; width: 200px; height: 100px; border: 10px solid; padding: 5px }\
            #r { width: 40px; height: 20px; offset-path: ray(90deg closest-side); offset-distance: 100% }\
            #c { position: absolute; left: 60px; top: 60px; width: 10px; height: 10px; offset: left top content-box 200px 0deg / 0 0 }\
            </style></head><body><div id=o><div id=r></div><div id=c></div></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-motion-path-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        let named = |view: &super::View, id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        let drawn = |view: &mut super::View, id: &str| {
            let n = named(view, id);
            let (b, _) = view.doc.read_box(n).unwrap();
            (b.drawn_x.round(), b.drawn_y.round(), b.x)
        };
        // From the middle of a border box of 230 × 130 at 100, 50, right by its closest side, 65.
        assert_eq!(drawn(view, "r"), (260.0, 105.0, 115.0));
        // At the content box's top right corner.
        assert_eq!(drawn(view, "c"), (315.0, 65.0, 170.0));
        assert!(!view.resolve_motion_paths(400.0, 300.0), "placed once");
        // The containing block wider: they move with it.
        let o = named(view, "o");
        view.page.nodes[o].style.set_width(crate::style::Length::Points(300.0));
        view.doc.restyle(&view.page, o, crate::style::field::WIDTH, 0);
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        assert_eq!(drawn(view, "r").0, 310.0);
    }

    /// The core places the anchored boxes (`Document::sync_anchors`: their records sent, the page laid out again), absolute
    /// or fixed, in a page whose styles have a direction too. An anchor moved by a restyle moves its box.
    #[test]
    fn the_core_places_absolute_and_fixed_anchored_boxes() {
        let lay_out = |rtl: bool| {
            let page = format!(
                "<!doctype html><html><head><style>body {{ margin: 0 }} {}\
                 #b {{ position: absolute; left: 40px; top: 30px; width: 100px; height: 20px; anchor-name: --btn }}\
                 #t {{ position: absolute; position-anchor: --btn; top: anchor(bottom); left: anchor(right); width: 10px; height: 10px }}\
                 #f {{ position: fixed; top: anchor(--btn bottom); left: anchor(--btn left); width: 10px; height: 10px }}\
                 </style></head><body><div id=b></div><div id=t></div><div id=f></div></body></html>",
                if rtl { "html { direction: rtl }" } else { "" }
            );
            let dir = std::env::temp_dir().join(format!("lf-anchor-core-{}-{rtl}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("index.html"), page).unwrap();
            let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
            std::fs::remove_dir_all(&dir).ok();
            let mut view = opened.view;
            assert!(view.core_anchors);
            view.lay_out_as_shown(400.0, 300.0).unwrap();
            let named = |view: &super::View, id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            let at = |view: &mut super::View, id: &str| {
                let (laid, _) = view.doc.read_box(named(view, id)).unwrap();
                (laid.x, laid.y)
            };
            let boxes = (at(&mut view, "t"), at(&mut view, "f"), view.view_anchored.is_empty());
            (view, boxes)
        };
        let (mut view, boxes) = lay_out(false);
        assert_eq!(boxes, ((140.0, 50.0), (40.0, 50.0), true));
        assert_eq!(lay_out(true).1, ((140.0, 50.0), (40.0, 50.0), true));
        // The anchor 20 lower: the box the core places with it, the page laid out as shown once more.
        let b = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("b")).unwrap();
        view.page.nodes[b].style.set_length(360, crate::style::Length::Points(50.0));
        view.doc.restyle(&view.page, b, crate::style::field::INSET, 0);
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        let t = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("t")).unwrap();
        let (laid, _) = view.doc.read_box(t).unwrap();
        assert_eq!((laid.x, laid.y), (140.0, 70.0));
    }

    /// A zoomed page's lines are whole pixels of the screen high, their baselines on them, as Edge 159 lays it out at each of
    /// these zooms (the three heights in the screen's pixels, measured there on Windows, the zoom its profile's); zoomed back,
    /// they are what they were, and another page of the process keeps its own.
    #[test]
    fn a_zoomed_pages_lines_are_whole_pixels_of_the_screen() {
        let page = "<!doctype html><html><head><style>body { margin: 0; font-family: Arial, sans-serif }</style></head><body>\
            <div id=a style='font-size: 11px'>HE</div><div id=b style='font-size: 13px'>HE</div>\
            <div id=c style='font: 16px Times New Roman, serif'>HE</div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-zoomed-lines-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let open = || crate::open_site(&dir.to_string_lossy(), "index.html", 600.0, 300.0, None).unwrap().view;
        let (mut view, mut other) = (open(), open());
        std::fs::remove_dir_all(&dir).ok();
        let heights = |view: &mut super::View| -> Vec<f64> {
            view.fit_screen();
            view.lay_out_as_shown(600.0, 300.0).unwrap();
            view.doc.refresh_paint().unwrap();
            let screen = view.doc.screen();
            // (Where the text is drawn: its line's place in the box, a whole pixel too.)
            for c in view.doc.paint.iter().filter(|c| c.kind == super::core::PAINT_TEXT) {
                let above = f64::from(c.baseline - c.rect.y) * screen;
                assert!((above - above.round()).abs() < 1e-3, "a baseline {above} pixels down");
            }
            ["a", "b", "c"]
                .map(|id| {
                    let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
                    view.doc.read_box(n).unwrap().0.height * screen
                })
                .to_vec()
        };
        let still = heights(&mut view);
        assert_eq!(heights(&mut other), still);
        let edge = [(0.9, [11.0, 13.0, 17.0]), (1.1, [14.0, 16.0, 21.0]), (1.25, [15.0, 19.0, 23.0]), (1.5, [19.0, 23.0, 27.0]), (2.0, [26.0, 31.0, 37.0])];
        for (zoom, edge) in edge {
            view.set_zoom(zoom);
            assert!(view.doc.for_another_screen());
            let zoomed = heights(&mut view);
            assert!(zoomed.iter().all(|h| (h - h.round()).abs() < 0.02), "{zoomed:?} at {zoom}");
            if cfg!(windows) {
                assert_eq!(zoomed.iter().map(|h| h.round()).collect::<Vec<_>>(), edge, "at {zoom}");
            }
            assert!(!other.doc.for_another_screen());
            assert_eq!(heights(&mut other), still);
        }
        // Two pages of the thread, each of its own zoom, laid out one after the other.
        view.set_zoom(1.5);
        other.set_zoom(1.1);
        let (at_150, at_110) = (heights(&mut view), heights(&mut other));
        assert_ne!((&at_150, &at_110), (&still, &still));
        for _ in 0..2 {
            view.doc_afresh();
            other.doc_afresh();
            assert_eq!((heights(&mut other), heights(&mut view)), (at_110.clone(), at_150.clone()));
        }
        view.set_zoom(1.0);
        assert_eq!(heights(&mut view), still);
        assert_eq!(heights(&mut other), at_110);
        assert_eq!(lilyframe_truetype::screen_scale(), 1.0, "the thread's as it was");
    }

    /// A line without a text of its box's own is on that box's font, one made bold or slanted of a web font too (Edge 159:
    /// nodejs.org's buttons were a pixel high, their lines set on the page's font).
    #[test]
    fn a_line_is_on_the_made_face_of_its_box() {
        if !crate::test_arial::there() {
            return;
        }
        let page = "<!doctype html><html><head><style>@font-face { font-family: F; src: local(Arial); ascent-override: 150% } body { margin: 0 }\
            div { font: 16px/40px F } i { display: inline-block; width: 5px; height: 0 }</style></head><body>\
            <div><i id=a></i></div><div style='font-weight: 600'><i id=b></i></div><div style='font-style: italic'><i id=c></i></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-made-face-lines-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 600.0, 300.0, None).unwrap().view;
        std::fs::remove_dir_all(&dir).ok();
        view.lay_out_as_shown(600.0, 300.0).unwrap();
        let at = ["a", "b", "c"].map(|id| {
            let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            view.doc.read_box(n).unwrap().0.y
        });
        assert_eq!([at[1] - at[0], at[2] - at[1]], [40.0, 40.0], "{at:?}");
    }

    /// A box cut by `overflow: clip` on either axis is no scroller: what sticks in it sticks to the window (Edge 159); in one
    /// that hides, it goes with the page.
    #[test]
    fn a_sticky_box_sticks_through_a_box_that_clips() {
        for (overflow, y) in [("overflow-x: clip", 0.0), ("overflow-y: clip", 0.0), ("overflow: clip", 0.0), ("overflow: hidden", -500.0), ("", 0.0)] {
            let page = format!(
                "<!doctype html><html><body style='margin: 0'><div style='{overflow}'><div id=s style='position: sticky; top: 0; height: 20px'></div>\
                 <div style='height: 3000px'></div></div></body></html>"
            );
            let dir = std::env::temp_dir().join(format!("lf-sticky-clip-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("index.html"), page).unwrap();
            let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
            std::fs::remove_dir_all(&dir).ok();
            let mut list = crate::draw::DrawList::new();
            for _ in 0..2 {
                view.set_scroll_y(500.0);
                list.clear();
                view.frame(&mut crate::test_host::FakeHost, &mut list, crate::draw::Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
            }
            let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("s")).unwrap();
            assert_eq!(view.doc.box_of(n).unwrap().y as f32 + view.shift(Some(n)), y, "{overflow}");
        }
    }

    /// The zoom a call measures for is put back however it ends: an error returned, a panic, one in another.
    #[test]
    fn a_zoom_is_put_back_after_an_error_or_a_panic() {
        let measure = || (lilyframe_truetype::screen_scale(), lilyframe_truetype::set_zoom(1.0), lilyframe_ui::text::set_zoom(1.0));
        let outer = crate::Zoomed::new(1.25);
        let failed = |zoom: f64| -> Result<(), ()> {
            let _zoomed = crate::Zoomed::new(zoom);
            assert_eq!(lilyframe_truetype::screen_scale(), zoom);
            Err(())
        };
        assert_eq!(failed(1.5), Err(()));
        assert_eq!(lilyframe_truetype::screen_scale(), 1.25);
        let broken = std::panic::catch_unwind(|| {
            let _zoomed = crate::Zoomed::new(2.0);
            let _within = crate::Zoomed::new(0.5);
            std::panic::resume_unwind(Box::new(lilyframe_truetype::screen_scale()));
        });
        assert_eq!(broken.unwrap_err().downcast_ref(), Some(&0.5f64));
        assert_eq!(lilyframe_truetype::screen_scale(), 1.25);
        drop(outer);
        assert_eq!(measure(), (1.0, 1.0, 1.0));
    }

    /// An iframe's page compiled again asks the network as it did, and is in the sandbox it was in: it is no page of the
    /// window's.
    #[test]
    fn a_page_compiled_again_asks_as_itself() {
        let dir = std::env::temp_dir().join(format!("lf-asks-again-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><p>x</p>").unwrap();
        let open = || crate::open_site(&dir.to_string_lossy(), "index.html", 200.0, 100.0, None).unwrap().view;
        let (mut view, again) = (open(), open());
        std::fs::remove_dir_all(&dir).ok();
        let asker = crate::electron::Asker { apart: true, ..Default::default() };
        let sandboxed = crate::frames::Sandboxed { opaque: true, scriptless: true, kept: 3 };
        (view.asker, view.sandboxed, view.origin) = (asker.clone(), sandboxed, "https://other.example".into());
        view.replace_page(again.page, &[]).unwrap();
        assert_eq!((&view.asker, view.sandboxed, view.origin.as_str()), (&asker, sandboxed, "https://other.example"));
    }

    /// The pointer finds what is painted under it in boxes on whole device pixels (`Style::settles`), one in another, scrolled
    /// or transformed: the view's own hit test (the hover's) as the core's (a click's), and each box's first and last rows
    /// where its fill is. Their boxes keep their fractions.
    #[test]
    fn a_box_on_whole_device_pixels_is_found_where_it_is_painted() {
        let page = "<!doctype html><html><head><style>body { margin: 0 } div { background: #fff }\
            .p { position: absolute; width: 60px; padding-top: 3.3px } .s { contain: paint; margin-top: 3.45px; padding: 2.3px 0 }\
            .r { height: 10.3px; margin-top: 4.2px }</style></head><body>\
            <div class=p style='left: 0; top: 10.2px'><div class=s><div class=r id=a></div></div></div>\
            <div class=p style='left: 100px; top: 10.6px'><div class=s><div class=s><div class=r id=b></div></div></div></div>\
            <div class=p style='left: 200px; top: 10.45px; transform: translate(3.3px, 5.4px)'><div class=s><div class=r id=c></div></div></div>\
            <div class=p style='left: 300px; top: 9.3px; will-change: transform; transform: scale(2); transform-origin: 0 0'><div class=s><div class=r id=d></div></div></div>\
            <div class=p style='left: 0; top: 100.7px; height: 60px; overflow: hidden scroll' id=scroller><div class=s><div class=r id=e></div><div style='height: 200px'></div></div></div>\
            </body></html>";
        let dir = std::env::temp_dir().join(format!("lf-settled-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 600.0, 300.0, None).unwrap().view;
        std::fs::remove_dir_all(&dir).ok();
        view.lay_out_as_shown(600.0, 300.0).unwrap();
        view.doc.refresh_scene().unwrap();
        view.clipped = Some(view.clipped_nodes());
        let named = |view: &super::View, id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        let laid = view.doc.box_of(named(&view, "a")).unwrap().y;
        for (scale, scrolled) in [(1.0, 0.0), (2.0, 0.0), (1.25, 7.0)] {
            view.doc.set_paint_scale(scale);
            view.doc.scroll(named(&view, "scroller"), 0.0, scrolled);
            view.doc.refresh_paint().unwrap();
            for id in ["a", "b", "c", "d", "e"] {
                let n = named(&view, id);
                let fill = view.doc.paint.iter().find(|c| c.kind == super::core::PAINT_FILL && view.doc.node_of(c.node) == Some(n)).unwrap().rect;
                let x = fill.x + 5.0;
                let (first, last) = (fill.y, fill.y + fill.height);
                for (y, on) in [(first + 0.01, true), (first - 0.01, false), (last - 0.01, true), (last + 0.01, false)] {
                    let found = view.hit_test_page(x, y, &|_| true);
                    assert_eq!(found == Some(n), on, "#{id} at {y} of {first} to {last}, scale {scale}");
                    assert_eq!(found, view.doc.hit_test(f64::from(x), f64::from(y)), "#{id} at {y}, the core's, scale {scale}");
                }
            }
            assert_eq!(view.doc.box_of(named(&view, "a")).unwrap().y, laid);
        }
        assert_ne!(laid.fract(), 0.0);
    }

    /// A box its `position-visibility` hides draws nothing of its own nor of what it holds, controls, shadows, pictures and
    /// media included, and takes no pointer: the frame is that of the page without it; it is back with its anchor.
    #[test]
    fn a_box_hidden_with_its_anchor_leaves_nothing_drawn() {
        let open = |style: &str| {
            let page = format!(
                "<!doctype html><html><head><style>body {{ margin: 0 }} #r {{ position: relative; width: 300px; height: 280px }}\
                 #s {{ overflow: hidden; width: 200px; height: 100px; background: #eee }} #b {{ anchor-name: --a; width: 50px; height: 20px }}\
                 #t {{ position: absolute; position-anchor: --a; left: 60px; top: calc(anchor(top) + 100px); width: 220px; height: 150px;\
                 border: 2px solid red; border-radius: 9px; box-shadow: 0 0 9px 4px blue, inset 0 0 5px lime; outline: 3px dotted black;\
                 background: linear-gradient(red, blue); {style} }}</style></head><body><div id=r><div id=s><div id=b></div><div style='height: 900px'></div></div>\
                 <div id=t>text<button>go</button><input value=in><select><option>one</select><input type=checkbox checked>\
                 <video controls width=50 height=30></video><audio controls></audio><p style='visibility: visible; position: relative; z-index: 3; background: lime'>on top</p>\
                 <ul><li>item</ul></div></div></body></html>"
            );
            let dir = std::env::temp_dir().join(format!("lf-hidden-with-anchor-{}-{}", std::process::id(), style.len()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("index.html"), page).unwrap();
            let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
            std::fs::remove_dir_all(&dir).ok();
            view.lay_out_as_shown(400.0, 300.0).unwrap();
            view
        };
        // What a frame draws with #s scrolled so, and what is under a point in the box.
        let frame = |view: &mut super::View, scroll: f64| {
            let named = |id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            let (s, r) = (named("s"), named("r"));
            assert_eq!(view.doc.scroll(s, 0.0, scroll).unwrap().y, scroll);
            let mut list = crate::draw::DrawList::new();
            // (Twice: the scroll's layout, then a frame at rest.)
            for _ in 0..2 {
                list.clear();
                view.frame(&mut crate::test_host::FakeHost, &mut list, crate::draw::Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
            }
            (list.items.len(), format!("{:?}", list.items), view.hit_test_page(270.0, 200.0, &|_| true) == Some(r))
        };
        let (mut view, mut without) = (open(""), open("display: none"));
        let (hidden, none) = (frame(&mut view, 50.0), frame(&mut without, 50.0));
        assert_eq!(hidden, none);
        assert!(hidden.2);
        let (shown, none) = (frame(&mut view, 10.0), frame(&mut without, 10.0));
        assert!(shown.0 > none.0 + 10 && !shown.2, "{} {}", shown.0, none.0);
        assert_eq!(frame(&mut view, 50.0), hidden);
        assert!(frame(&mut open("position-visibility: always"), 50.0).0 > hidden.0 + 10);
    }

    /// `visibility: hidden`, an element's own or the box's around it, leaves nothing of it drawn, what the host draws itself
    /// included: a site's tabs, each a hidden box with its iframe, were all seen at once.
    #[test]
    fn a_hidden_element_draws_nothing_whatever_it_is() {
        let drawn = |element: &str, around: &str, style: &str| {
            let page = format!(
                "<!doctype html><html><head><style>body {{ margin: 0 }} #r {{ height: 200px; {around} }} #r > * {{ width: 120px; height: 60px; {style} }}</style></head>\
                 <body><div id=r>{element}</div></body></html>"
            );
            let name = format!("{element}{around}{style}").bytes().fold(0u64, |h, b| h.wrapping_mul(31) + u64::from(b));
            let dir = std::env::temp_dir().join(format!("lf-hidden-{}-{name:x}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("index.html"), page).unwrap();
            let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
            view.lay_out_as_shown(400.0, 300.0).unwrap();
            let mut list = crate::draw::DrawList::new();
            // (An iframe's page is there from the second frame on.)
            for _ in 0..4 {
                list.clear();
                view.frame(&mut crate::test_host::FakeHost, &mut list, crate::draw::Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
            }
            std::fs::remove_dir_all(&dir).ok();
            list.items.len()
        };
        let nothing = drawn("", "", "");
        for element in [
            "<iframe srcdoc='<body style=background:red>in'></iframe>",
            "<audio controls></audio>",
            "<video style=background:red></video>",
            "<input type=checkbox checked>",
            "<input type=radio checked>",
            "<input type=range>",
            "<input type=color>",
            "<input type=date>",
            "<input type=file>",
            "<input value=field>",
            "<progress value=.5></progress>",
            "<meter value=.5></meter>",
            "<select><option>one</select>",
            "<button>go</button>",
            "<div style='background: linear-gradient(red, blue); border: 3px dashed red; box-shadow: 0 0 9px red; outline: 2px solid'>text</div>",
        ] {
            assert!(drawn(element, "", "") > nothing, "{element} draws something");
            assert_eq!(drawn(element, "", "visibility: hidden"), nothing, "{element} hidden");
            assert_eq!(drawn(element, "visibility: hidden", ""), nothing, "{element} in a hidden box");
            assert!(drawn(element, "visibility: hidden", "visibility: visible") > nothing, "{element} shown in a hidden box");
        }
    }

    /// A box anchored in an inline box is placed from that box's padding edges, and reads an absolute anchor only when it is
    /// laid out before it (Chromium 152, measured on each).
    #[test]
    fn a_box_is_anchored_in_an_inline_box() {
        // (The box's style; where it is from the page's corner, and its size.)
        let cases = [
            ("left: anchor(right); right: 0; top: 0; height: 5px", [122.0, 2.0, 38.0, 5.0]),
            ("right: anchor(left); width: 9px; top: 0; height: 5px", [83.0, 2.0, 9.0, 5.0]),
            ("left: 0; width: 50%; bottom: anchor(top); height: 4px", [32.0, 3.0, 64.0, 4.0]),
            ("left: 0; width: anchor-size(--b width); top: 0; height: 4px", [32.0, 2.0, 7.0, 4.0]),
        ];
        for (index, (style, [x, y, width, height])) in cases.into_iter().enumerate() {
            let page = format!(
                "<!doctype html><html><head><style>body {{ margin: 0 }} #c {{ position: relative; border: 2px solid }} i {{ display: inline-block; width: 128px;\
                 height: 20px; vertical-align: top }} .a {{ position: absolute; left: 60px; top: 5px; width: 30px; height: 10px; anchor-name: --a }}\
                 .b {{ position: absolute; anchor-name: --b; height: 1px }} #t {{ position: absolute; position-anchor: --a }}</style></head><body>\
                 <div style='line-height: 20px; font-size: 16px; padding-left: 30px'><span id=c><i></i><b class=a></b><b class=b style='width: 7px'></b>\
                 <b id=t style='{style}'></b><b class=b style='width: 11px'></b></span></div></body></html>"
            );
            let dir = std::env::temp_dir().join(format!("lf-inline-anchor-{}-{index}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("index.html"), page).unwrap();
            let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
            std::fs::remove_dir_all(&dir).ok();
            view.lay_out_as_shown(800.0, 600.0).unwrap();
            let named = |id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            let (c, t) = (view.doc.read_box(named("c")).unwrap().0, view.doc.read_box(named("t")).unwrap().0);
            // (The span's own top is the font's: from its padding edge.)
            assert_eq!([t.x, t.y - c.y, t.width, t.height], [x, y, width, height], "{style}");
        }
    }

    /// The absolute boxes of a containing block are laid out in tree order, whichever box they are right in: a box is anchored
    /// to the last one by the name before it, or to one in the normal flow (Chromium 152, measured on each).
    #[test]
    fn absolute_anchors_count_in_tree_order() {
        // (`p`: an absolute box; `f`: one in the flow; `t`: the box anchored; the width it takes. In a block, a flex box, a grid.)
        let cases = [
            ("<b class=p><b class='a p' style='width: 110px'></b></b><b class=t></b>", 110.0),
            ("<b><b class=p><b class='a' style='width: 110px'></b></b></b><b><b class=t></b></b><b class='a p' style='width: 60px'></b>", 110.0),
            ("<b class='a p' style='width: 60px'></b><b><b class=t></b></b><b class=p><b class=a style='width: 110px'></b></b>", 60.0),
            ("<b><b class='a p' style='width: 60px'></b><b class=t></b></b><b class='a p' style='width: 80px'></b>", 60.0),
            ("<b><b class='a p' style='width: 60px'></b></b><b class=t></b><b class='a p' style='width: 80px'></b>", 60.0),
            ("<b><b class='a p' style='width: 60px'></b></b><b class='a p' style='width: 80px'></b><b class=t></b>", 80.0),
            ("<b class=t></b><b><b class='a p' style='width: 60px'></b></b>", 0.0),
        ];
        for (index, (boxes, width)) in cases.into_iter().enumerate() {
            for display in ["block", "flex", "grid"] {
                let page = format!(
                    "<!doctype html><html><head><style>body {{ margin: 0 }} b {{ display: block }} #c {{ position: relative; display: {display} }}\
                     .p {{ position: absolute }} .a {{ anchor-name: --a; height: 3px }} .t {{ position: absolute; height: 4px; width: anchor-size(--a width) }}\
                     </style></head><body><div id=c>{}</div></body></html>",
                    boxes.replace("class=t", "class=t id=t")
                );
                let dir = std::env::temp_dir().join(format!("lf-anchor-order-{}-{index}-{display}", std::process::id()));
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("index.html"), &page).unwrap();
                let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
                std::fs::remove_dir_all(&dir).ok();
                view.lay_out_as_shown(800.0, 600.0).unwrap();
                let t = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("t")).unwrap();
                assert_eq!(view.doc.read_box(t).unwrap().0.width, width, "{display}: {boxes}");
            }
        }
    }

    /// An `@position-try` rule that makes the box's own width or height automatic sizes it by its content, or between its
    /// insets, as a box without that size (Chromium 152, measured on each: the option taken is at 22, 11).
    #[test]
    fn a_position_try_rule_makes_a_size_automatic() {
        // (The box's own style, the sizes and insets its option gives; its width and height.)
        let cases = [
            ("", "width: auto; height: auto", [30.0, 7.0]),
            ("", "width: 40px; height: auto", [40.0, 7.0]),
            ("", "right: 30px; width: auto; height: auto", [148.0, 7.0]),
            ("", "width: auto; height: auto; min-width: 0", [30.0, 7.0]),
            ("min-width: 60px; max-height: 5px", "width: auto; height: auto", [60.0, 5.0]),
            ("box-sizing: border-box; padding: 3px; border: 2px solid", "width: auto; height: auto", [40.0, 17.0]),
            ("writing-mode: vertical-rl", "width: 40px; height: auto", [40.0, 7.0]),
            ("aspect-ratio: 2", "width: auto; height: auto", [30.0, 15.0]),
            ("aspect-ratio: 2", "width: 40px; height: auto", [40.0, 20.0]),
            ("display: flex", "width: auto; height: auto", [30.0, 7.0]),
        ];
        for (index, (own, option, size)) in cases.into_iter().enumerate() {
            let page = format!(
                "<!doctype html><html><head><style>body {{ margin: 0 }} #c {{ width: 200px; height: 200px; position: relative }}\
                 .s {{ height: 50px }} .a {{ width: 100px; height: 100px; margin-left: 50px; anchor-name: --a }} i {{ display: block; width: 30px; height: 7px }}\
                 #t {{ position: absolute; width: 100px; height: 50px; left: 0; right: anchor(--a left); position-try-fallbacks: --one; {own} }}\
                 @position-try --one {{ inset: auto; top: 11px; left: 22px; {option} }}</style></head><body>\
                 <div id=c><div class=s></div><div class=a></div><div id=t><i></i></div></div></body></html>"
            );
            let dir = std::env::temp_dir().join(format!("lf-try-auto-{}-{index}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("index.html"), page).unwrap();
            let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
            std::fs::remove_dir_all(&dir).ok();
            view.lay_out_as_shown(800.0, 600.0).unwrap();
            let t = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("t")).unwrap();
            let t = view.doc.read_box(t).unwrap().0;
            assert_eq!([t.x, t.y, t.width, t.height], [22.0, 11.0, size[0], size[1]], "{own}, {option}");
        }
    }

    /// Each of many boxes anchored in one inline box to the one before it, all by one name, finds it at once: 40,000 took
    /// over 45 s when each looked through those after it.
    #[test]
    fn boxes_that_share_a_name_in_an_inline_box_find_their_anchor_at_once() {
        let count = 400;
        let boxes = "<b class=t></b>".repeat(count);
        let page = format!(
            "<!doctype html><html><head><style>body {{ margin: 0 }} #c {{ position: relative }} i {{ display: inline-block; width: 50px; height: 20px }}\
             b {{ position: absolute; anchor-name: --a; width: 3px; height: 3px; left: 1px }} .t {{ left: anchor(--a right) }}</style></head><body>\
             <div style='font-size: 0'><span id=c><i></i><b></b><b class=t id=first></b>{boxes}</span></div></body></html>"
        );
        let dir = std::env::temp_dir().join(format!("lf-inline-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        super::HOLDERS_ASKED.with(|asked| asked.set(0));
        let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
        std::fs::remove_dir_all(&dir).ok();
        view.lay_out_as_shown(800.0, 600.0).unwrap();
        let first = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("first")).unwrap();
        assert_eq!(view.doc.read_box(first).unwrap().0.x, 4.0);
        let asked = super::HOLDERS_ASKED.with(|asked| asked.get());
        // (Once for each anchor in each round of each of a few layouts.)
        assert!(asked > 0 && asked < count * 40, "{asked}");
    }

    /// A box anchored in an inline box over several lines: its containing block goes from the first line's start padding edge
    /// to the last one's end (Chromium 152, measured on each; three boxes of 60 in a row 200 wide, one before the inline box).
    #[test]
    fn a_box_is_anchored_in_an_inline_box_over_several_lines() {
        // (The paragraph's style, how many boxes are in the inline box, the anchored box's style; where it is and its width.)
        let cases = [
            ("", 2, "left: anchor(right); right: 0; top: 0", [95.0, 9.0, 100.0]),
            ("", 2, "left: 0; width: 50%; bottom: anchor(top)", [65.0, 8.0, 65.0]),
            ("", 4, "left: anchor(right); right: 0; top: 0", [95.0, 9.0, 29.0]),
            ("", 4, "right: anchor(left); width: 9px; bottom: 0", [76.0, 28.0, 9.0]),
            ("direction: rtl", 4, "left: anchor(right); right: 0; top: 0", [104.0, 9.0, 34.0]),
            ("direction: rtl", 4, "left: 0; width: 50%; bottom: anchor(top)", [74.0, 8.0, 32.0]),
        ];
        for (index, (block, count, style, expected)) in cases.into_iter().enumerate() {
            let boxes = "<i></i>".repeat(count);
            let page = format!(
                "<!doctype html><html><head><style>body {{ margin: 0 }} .d {{ width: 200px; height: 200px; line-height: 20px; font-size: 0 }}\
                 .c {{ position: relative; border: 2px solid; border-left-width: 5px; padding: 1px 4px 3px 6px }}\
                 i {{ display: inline-block; width: 60px; height: 20px; vertical-align: top }} .c > b {{ position: absolute; height: 5px }}\
                 .a {{ left: 20px; top: 4px; width: 10px; height: 6px !important; anchor-name: --a }} #t {{ position-anchor: --a }}</style></head><body>\
                 <div class=d style='{block}'><i></i><span class=c>{boxes}<b class=a></b><b id=t style='{style}'></b></span></div></body></html>"
            );
            let dir = std::env::temp_dir().join(format!("lf-inline-lines-{}-{index}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("index.html"), page).unwrap();
            let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
            std::fs::remove_dir_all(&dir).ok();
            view.lay_out_as_shown(800.0, 600.0).unwrap();
            let t = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("t")).unwrap();
            let t = view.doc.read_box(t).unwrap().0;
            assert_eq!([t.x, t.y, t.width], expected, "{block}, {count}: {style}");
        }
    }

    /// An anchored box in a grid area is moved back inside the whole padding box of its grid, not its area (Chromium 152,
    /// measured: `position-area` and `anchor-center`, a child of the grid or below one).
    #[test]
    fn an_anchored_box_in_a_grid_area_stays_in_its_grid() {
        // (The box's column and row, its style, its anchor's column and row, where it is from the grid's border box.)
        let cases = [
            ("1/2", "1/2", "position-area: right; width: 50px", "2/3", 221.0),
            ("1/2", "1/2", "position-area: right; width: 250px", "2/3", 91.0),
            ("1/2", "1/2", "position-area: right; width: 50px; justify-self: center", "2/3", 196.0),
            ("2/3", "2/3", "position-area: left; width: 130px", "1/2", 1.0),
            ("2/3", "2/3", "position-area: center; width: 130px", "1/2", 6.0),
            ("1/2", "1/2", "justify-self: anchor-center; width: 130px", "1/2", 6.0),
            ("1/2", "1/2", "justify-self: anchor-center; width: 260px", "3/4", 81.0),
        ];
        // (In a grid that scrolls, a box may go past its end.)
        let scrolled = [("1/2", "1/2", "position-area: right; width: 250px; --scrolls: 1", "2/3", 221.0)];
        let cases = cases.into_iter().chain(scrolled);
        for (index, (column, row, style, anchor, x)) in cases.enumerate() {
            let overflow = if style.contains("--scrolls") { "hidden" } else { "visible" };
            for (open, close) in [("", ""), ("<div style='grid-area: 1/1/2/2'>", "</div>")] {
                if !open.is_empty() && column != "1/2" {
                    continue;
                }
                let page = format!(
                    "<!doctype html><html><head><style>body {{ margin: 0 }} #g {{ display: grid; grid: 100px 100px 100px / 100px 100px 100px; width: 300px;\
                     height: 300px; padding: 20px; border: 1px solid; position: relative; overflow: {overflow} }} #t {{ position: absolute; position-anchor: --f; height: 15px }}\
                     </style></head><body><div id=g><div style='grid-column: {anchor}; grid-row: 2/3; anchor-name: --f'></div>{open}\
                     <div id=t style='grid-column: {column}; grid-row: {row}; {style}'></div>{close}</div></body></html>"
                );
                let dir = std::env::temp_dir().join(format!("lf-grid-area-{}-{index}", std::process::id()));
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("index.html"), page).unwrap();
                let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
                std::fs::remove_dir_all(&dir).ok();
                view.lay_out_as_shown(800.0, 600.0).unwrap();
                let t = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("t")).unwrap();
                assert_eq!(view.doc.read_box(t).unwrap().0.x, x, "{style}, {open:?}");
            }
        }
    }

    /// `position-visibility: no-overflow` with its anchor scrolled: whether the box shows, in pages shown then scrolled in
    /// Chromium 152. The edges its insets set go with the anchor, those of its `auto` insets stay.
    #[test]
    fn a_box_that_overflows_is_hidden_as_its_anchor_scrolls() {
        // (The box's insets; how far down its anchor is, how far #s is scrolled, whether the box shows.)
        type Shown = (u32, u32, bool);
        let cases: [(&str, &[Shown]); 9] = [
            ("top:anchor(top)", &[(100, 0, true), (100, 60, true), (100, 130, true), (100, 160, true), (300, 0, false), (300, 150, true), (300, 180, true), (300, 290, true)]),
            ("top:anchor(bottom)", &[(100, 0, true), (100, 60, true), (100, 130, true), (100, 160, true), (300, 0, false), (300, 150, false), (300, 180, false), (300, 290, true)]),
            ("bottom:anchor(top)", &[(100, 0, true), (100, 60, false), (100, 130, false), (100, 160, false), (300, 0, true), (300, 150, true), (300, 180, true), (300, 290, false)]),
            ("bottom:anchor(bottom)", &[(100, 0, true), (100, 60, true), (100, 130, false), (100, 160, false), (300, 0, true), (300, 150, true), (300, 180, true), (300, 290, true)]),
            ("top:anchor(top);bottom:0;height:auto;min-height:50px", &[(100, 0, true), (100, 60, true), (100, 130, true), (100, 160, true), (300, 0, false), (300, 150, false), (300, 180, false), (300, 290, false)]),
            ("position-area:bottom;left:auto", &[(100, 0, true), (100, 60, true), (100, 130, true), (100, 160, true), (300, 0, false), (300, 150, false), (300, 180, false), (300, 290, false)]),
            ("position-area:top;left:auto", &[(100, 0, true), (100, 60, false), (100, 130, false), (100, 160, false), (300, 0, true), (300, 150, true), (300, 180, true), (300, 290, false)]),
            ("top:0;bottom:anchor(top)", &[(100, 0, true), (100, 60, true), (300, 0, true)]),
            ("top:20px;left:anchor(right)", &[(100, 0, true), (100, 60, true), (100, 130, true), (100, 160, true), (300, 0, true), (300, 150, true), (300, 180, true), (300, 290, true)]),
        ];
        for (index, (style, shown)) in cases.into_iter().enumerate() {
            for &(down, scroll, shown) in shown {
                let page = format!(
                    "<!doctype html><html><head><style>body {{ margin: 0 }} .r {{ position: relative; width: 300px; height: 200px; margin-top: 100px }}\
                     #s {{ overflow: hidden; width: 300px; height: 200px }} .a {{ anchor-name: --a; width: 50px; height: 40px }}\
                     #t {{ position: absolute; position-anchor: --a; width: 60px; height: 50px; left: anchor(right) }}</style></head><body><div class=r>\
                     <div id=s><div style='height: {down}px'></div><div class=a></div><div style='height: 900px'></div></div>\
                     <div id=t style='{style}; position-visibility: no-overflow'></div></div></body></html>"
                );
                let dir = std::env::temp_dir().join(format!("lf-no-overflow-{}-{index}-{down}-{scroll}", std::process::id()));
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("index.html"), page).unwrap();
                let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
                std::fs::remove_dir_all(&dir).ok();
                view.lay_out_as_shown(800.0, 600.0).unwrap();
                let named = |view: &super::View, id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
                let (s, t) = (named(&view, "s"), named(&view, "t"));
                view.doc.scroll(s, 0.0, scroll as f64).unwrap();
                view.lay_out_as_shown(800.0, 600.0).unwrap();
                view.doc.refresh_scene().unwrap();
                let item = view.doc.scene.iter().find(|item| view.doc.node_of(item.id) == Some(t)).unwrap();
                assert_eq!(item.flags, u32::from(!shown), "{style:?}, {down} down, scrolled by {scroll}");
            }
        }
    }

    /// `position-visibility`: whether the box `t` shows, in pages laid out and scrolled in Chromium 152 (its answers, by
    /// `elementFromPoint`), and what it holds with it, though that is `visibility: visible`. It keeps its place.
    #[test]
    fn a_box_is_hidden_as_its_position_visibility_says() {
        // (The box's style over the common one, the page, how far #s is scrolled, whether it shows.)
        let cases = [
            ("", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 60.0, false),
            ("position-visibility: always", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 60.0, true),
            ("", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 19.0, true),
            ("", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 20.0, false),
            ("left: 80px; top: 120px", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 60.0, true),
            ("left: 80px; top: 120px; width: anchor-size(width)", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 60.0, true),
            ("left: 0; right: 0; top: 120px; justify-self: anchor-center", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 60.0, false),
            ("position-anchor: auto; left: anchor(--a right); top: 120px", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 60.0, true),
            ("left: anchor(--a right); top: 120px", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 60.0, false),
            ("left: auto; top: auto; position-area: right", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 60.0, false),
            ("position: fixed", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 60.0, false),
            ("position-visibility: no-overflow", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 60.0, true),
            ("", "<div class=r><div class=s id=s><div class=a style='visibility: hidden'></div><div class=d></div></div>{t}</div>", 0.0, false),
            ("", "<div class=r><div class=s id=s><div class=a style='opacity: 0'></div><div class=d></div></div>{t}</div>", 0.0, true),
            ("", "<div class=r><div class=s id=s style='overflow: clip'><div class=a style='margin-top: 120px'></div><div class=d></div></div>{t}</div>", 0.0, true),
            ("", "<div class=r><div class=s id=s style='overflow: hidden'><div class=a style='margin-top: 120px'></div><div class=d></div></div>{t}</div>", 0.0, false),
            ("", "<div class=r><div class=s id=s><div class=a style='height: 0; margin-top: 100px'></div><div class=d></div></div>{t}</div>", 0.0, true),
            ("", "<div class=r><div class=s id=s><div class=a style='margin-top: 100px'></div><div class=d></div></div>{t}</div>", 0.0, false),
            ("", "<div class=r><div class=s id=s><div class=a style='transform: translateY(60px)'></div><div class=d></div></div>{t}</div>", 60.0, true),
            ("", "<div class='r s' id=s style='height: 180px'><div class=a></div><div class=d></div>{t}</div>", 60.0, true),
            ("left: calc(anchor(right) + 100px)", "<div class=r><div class=s id=s><div class=a style='anchor-name: --z'></div><div class=d></div></div><div class=t style='position-anchor: --z'><div class=a></div></div>{t}</div>", 60.0, false),
            ("position-visibility: no-overflow; width: 280px", "<div class=r><div class=a></div>{t}</div>", 0.0, false),
            ("position-visibility: no-overflow; width: 250px", "<div class=r><div class=a></div>{t}</div>", 0.0, true),
            ("width: 280px", "<div class=r><div class=a></div>{t}</div>", 0.0, true),
            ("position-visibility: no-overflow; position-anchor: auto; left: 250px; top: 0", "<div class=r>{t}</div>", 0.0, false),
            ("position-visibility: no-overflow; margin-right: 250px", "<div class=r><div class=a></div>{t}</div>", 0.0, false),
            ("position-visibility: no-overflow; top: calc(anchor(top) + 40px)", "<div class=r><div class=s id=s><div class=a></div><div class=d></div></div>{t}</div>", 60.0, true),
            ("position-anchor: --none; left: anchor(left, 5px)", "<div class=r>{t}</div>", 0.0, true),
        ];
        for (index, (style, body, scroll, shown)) in cases.into_iter().enumerate() {
            let page = format!(
                "<!doctype html><html><head><style>body {{ margin: 0; padding-top: 200px }}\
                 .r {{ position: relative; width: 300px; height: 200px }} .s {{ overflow: hidden; width: 200px; height: 100px }}\
                 .d {{ height: 400px }} .a {{ anchor-name: --a; width: 50px; height: 20px }}\
                 .t {{ position: absolute; position-anchor: --a; width: 60px; height: 30px; left: anchor(right); top: calc(anchor(top) + 100px) }}\
                 #k {{ visibility: visible; height: 30px; background: lime }}</style></head><body>{}</body></html>",
                body.replace("{t}", &format!("<div id=t class=t style='{style}'><div id=k></div></div>"))
            );
            let dir = std::env::temp_dir().join(format!("lf-position-visibility-{}-{index}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("index.html"), page).unwrap();
            let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 800.0, None).unwrap().view;
            std::fs::remove_dir_all(&dir).ok();
            view.lay_out_as_shown(1000.0, 800.0).unwrap();
            let named = |view: &super::View, id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id));
            if let Some(s) = named(&view, "s").filter(|_| scroll != 0.0) {
                view.doc.scroll(s, 0.0, scroll).unwrap();
                view.lay_out_as_shown(1000.0, 800.0).unwrap();
            }
            view.doc.refresh_scene().unwrap();
            let k = named(&view, "k").unwrap();
            let item = view.doc.scene.iter().find(|item| view.doc.node_of(item.id) == Some(k)).copied().unwrap();
            let case = format!("{style:?} in {body}, scrolled by {scroll}");
            assert!(item.width > 0.0 && item.height == 30.0, "{case}");
            assert_eq!(item.flags, u32::from(!shown), "{case}");
        }
    }

    /// A fixed box centered on its anchor (`anchor-center`, rule properties 6 and 7) is placed as Chromium 152
    /// places it (probed: an anchor 100 × 30 at 200, 0; boxes 40 × 60 at 230, then 0 `safe`, -15
    /// `unsafe`, 0 by default, moved back inside the viewport; one with `left: 240px; top: 100px` at 240, 100, kept
    /// inside its inset-modified containing block), and placed once: the insets it was given stay its own.
    #[test]
    fn a_fixed_box_is_centered_on_its_anchor() {
        let page = "<!doctype html><html><head><style>body { margin: 0 }\
            #a { position: fixed; left: 200px; top: 0; width: 100px; height: 30px; anchor-name: --a }\
            .f { position: fixed; position-anchor: --a; width: 40px; height: 60px; justify-self: anchor-center }\
            #s { align-self: safe anchor-center } #u { align-self: unsafe anchor-center } #d { align-self: anchor-center }\
            #r { left: 240px; top: 100px }\
            </style></head><body><div id=a></div><div class=f id=s></div><div class=f id=u></div><div class=f id=d></div>\
            <div class=f id=r></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-anchor-center-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        let at = |view: &mut super::View, id: &str| {
            let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            let (laid, _) = view.doc.read_box(n).unwrap();
            (laid.x, laid.y)
        };
        let placed = |view: &mut super::View| ["s", "u", "d", "r"].map(|id| at(view, id));
        assert_eq!(placed(view), [(230.0, 0.0), (230.0, -15.0), (230.0, 0.0), (240.0, 100.0)]);
        assert!(!view.resolve_anchors(400.0, 300.0), "placed once");
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        assert_eq!(placed(view), [(230.0, 0.0), (230.0, -15.0), (230.0, 0.0), (240.0, 100.0)]);
    }

    /// Boxes centered on their anchors (`justify-self: anchor-center`) in right-to-left containing blocks are placed as Chromium 152 places
    /// them (probed): in relative blocks 100 square, an anchor 50 square at `left:
    /// 40px; top: 40px` (90 to 140), a box below it with content 180 wide: `max-width: 60px` at 40, 80 wide at 20, 140
    /// wide at -40, 50 wide between insets 10 and 60 at 50, 30 wide with a left margin of 10 at 70.
    #[test]
    fn boxes_in_a_right_to_left_block_are_centered_on_their_anchors() {
        let boxes = ["max-width: 60px", "width: 80px", "width: 140px", "left: 10px; right: 60px; width: 50px", "width: 30px; margin-left: 10px"];
        let mut page = "<!doctype html><html><head><style>body { margin: 0 }\
            .c { position: relative; width: 100px; height: 100px; margin-bottom: 10px; direction: rtl }\
            .a { position: relative; left: 40px; top: 40px; width: 50px; height: 50px }\
            .t { position: absolute; justify-self: anchor-center; top: anchor(bottom); height: 20px }\
            .w { display: inline-block; width: 180px; height: 1px }\
            </style></head><body>"
            .to_string();
        for (index, own) in boxes.iter().enumerate() {
            page += &format!(
                "<div class=c><div class=a style=\"anchor-name: --a{index}\"></div>\
                 <div class=t id=t{index} style=\"position-anchor: --a{index}; {own}\"><span class=w></span></div></div>"
            );
        }
        page += "</body></html>";
        let dir = std::env::temp_dir().join(format!("lf-anchor-center-rtl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 600.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.lay_out_as_shown(400.0, 600.0).unwrap();
        let placed: Vec<(f64, f64, f64)> = (0..boxes.len())
            .map(|index| {
                let id = format!("t{index}");
                let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id.as_str())).unwrap();
                let (laid, _) = view.doc.read_box(n).unwrap();
                (laid.x, laid.y, laid.width)
            })
            .collect();
        // (On the page: each block 110 below the one before, each box 90 below its block's top.)
        let expected = [(40.0, 60.0), (20.0, 80.0), (-40.0, 140.0), (50.0, 50.0), (70.0, 30.0)];
        let expected: Vec<_> = expected.iter().enumerate().map(|(index, &(x, width))| (x, 90.0 + 110.0 * index as f64, width)).collect();
        assert_eq!(placed, expected);
    }

    /// A box the view placed by its anchors, taken over by the core, gets back the lengths it was given: the insets the view wrote are not its own (`restore_declared`).
    #[test]
    fn a_box_the_core_takes_over_gets_its_own_insets_back() {
        let page = "<!doctype html><html><head><style>body { margin: 0 }\
            #cb { position: relative; width: 300px; height: 300px }\
            #a { anchor-name: --x; width: 50px; height: 20px; margin: 60px 0 0 30px }\
            #p { position: absolute; position-anchor: --x; top: anchor(bottom); left: anchor(left); width: 10px; height: 10px }\
            </style></head><body><div id=cb><div style=\"display: flow-root\"><div id=a></div></div><div id=p></div></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-anchor-back-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        let named = |view: &super::View, id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        let p = named(view, "p");
        let given = super::anchor_lengths(&view.page.nodes[p].style);
        view.core_anchors = false;
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        assert_ne!(super::anchor_lengths(&view.page.nodes[p].style), given, "the view wrote its insets");
        let at = |view: &mut super::View| {
            let (laid, _) = view.doc.read_box(p).unwrap();
            (laid.x, laid.y)
        };
        assert_eq!(at(view), (30.0, 80.0));
        // The core places it now, in the lengths it was given.
        view.core_anchors = true;
        view.view_anchored = vec![p];
        view.subtrees_version += 1;
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        assert!(!view.view_anchored.contains(&p));
        assert_eq!(super::anchor_lengths(&view.page.nodes[p].style), given);
        assert_eq!(at(view), (30.0, 80.0));
    }

    /// An anchor in a scroll container that its anchored box's containing block is not in: the box follows the scroll,
    /// as Chromium 152 (probed: a box at
    /// `anchor(bottom)` of an anchor scrolled up by 40 in an `overflow: auto` block is 40 higher); one whose anchor is
    /// outside the scroll container stays. The core places both.
    #[test]
    fn a_box_anchored_in_a_scroll_container_follows_its_scroll() {
        let page = "<!doctype html><html><head><style>body { margin: 0 }\
            #cb { position: relative; width: 300px; height: 300px }\
            #sc { overflow: auto; width: 200px; height: 100px }\
            #a { anchor-name: --x; width: 50px; height: 20px; margin: 60px 0 0 30px }\
            #c { anchor-name: --y; width: 20px; height: 20px; margin-left: 250px }\
            #p1 { position: absolute; position-anchor: --x; top: anchor(bottom); left: anchor(left); width: 10px; height: 10px }\
            #p2 { position: absolute; top: anchor(--y bottom); left: anchor(--y left); width: 10px; height: 10px }\
            </style></head><body><div id=cb><div id=sc><div id=a></div><div style=\"height: 500px\"></div></div>\
            <div id=c></div><div id=p1></div><div id=p2></div></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-anchor-scroll-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        let named = |view: &super::View, id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        let (sc, p1, p2) = (named(view, "sc"), named(view, "p1"), named(view, "p2"));
        assert!(super::core_places(&view.page, p1));
        assert!(super::core_places(&view.page, p2));
        let at = |view: &mut super::View, n: usize| {
            let (laid, _) = view.doc.read_box(n).unwrap();
            (laid.x, laid.y)
        };
        assert_eq!((at(view, p1), at(view, p2)), ((30.0, 80.0), (250.0, 120.0)));
        assert!(view.doc.scroll(sc, 0.0, 40.0).is_some());
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        assert_eq!((at(view, p1), at(view, p2)), ((30.0, 40.0), (250.0, 120.0)));
    }

    /// A fixed box follows its anchor as the window scrolls, but one that is fixed too (Chromium 152, probed).
    #[test]
    fn a_fixed_box_follows_its_anchor_as_the_window_scrolls() {
        let page = "<!doctype html><html><head><style>body { margin: 0; height: 3000px }\
            #a { position: absolute; left: 100px; top: 200px; width: 50px; height: 20px; anchor-name: --a }\
            #f { position: fixed; left: 200px; top: 40px; width: 50px; height: 20px; anchor-name: --f }\
            .t { position: fixed; width: 10px; height: 10px; left: anchor(right); top: anchor(bottom) }\
            #t1 { position-anchor: --a } #t2 { position-anchor: --f }\
            </style></head><body><div id=a></div><div id=f></div><div id=t1 class=t></div><div id=t2 class=t></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-anchor-fixed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        let named = |view: &super::View, id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        // (A fixed box is laid out from the window's corner.)
        let places = |view: &super::View| ["t1", "t2"].map(|id| view.doc.read_box(named(view, id)).map(|(b, _)| (b.x, b.y)).unwrap());
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        assert!(view.view_anchored.is_empty(), "the core's");
        assert_eq!(places(view), [(150.0, 220.0), (250.0, 60.0)]);
        view.scroll_y = 120.0;
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        assert_eq!(places(view), [(150.0, 100.0), (250.0, 60.0)]);
    }

    /// Boxes each anchored to the one before it, all following one that a scroll moved: in place after one layout; two that
    /// follow each other end.
    #[test]
    fn a_chain_of_anchored_boxes_is_in_place_after_one_layout() {
        let page = "<!doctype html><html><head><style>body { margin: 0 } #sc { overflow: auto; width: 200px; height: 100px }\
            #a { anchor-name: --a; width: 50px; height: 20px; margin-top: 60px } .p { position: fixed; width: 10px; height: 10px }\
            #b1 { anchor-name: --b1; position-anchor: --a; top: anchor(bottom) } #b2 { anchor-name: --b2; position-anchor: --b1; top: anchor(bottom) }\
            #b3 { position-anchor: --b2; top: anchor(bottom) } #x { anchor-name: --x; top: calc(anchor(--y bottom) + 1px) }\
            #y { anchor-name: --y; top: calc(anchor(--x bottom) + 1px) }\
            </style></head><body><div id=sc><div id=a></div><div style='height: 500px'></div></div>\
            <div id=b1 class=p></div><div id=b2 class=p></div><div id=b3 class=p></div><div id=x class=p></div><div id=y class=p></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-anchor-chain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        let named = |view: &super::View, id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        let tops = |view: &super::View| ["b1", "b2", "b3"].map(|id| view.doc.read_box(named(view, id)).unwrap().0.y);
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        assert_eq!(tops(view), [80.0, 90.0, 100.0]);
        let sc = named(view, "sc");
        view.doc.scroll(sc, 0.0, 40.0);
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        assert_eq!(tops(view), [40.0, 50.0, 60.0]);
    }

    /// A wheel's scroll goes on before the page's scripts have their turn (`go_on_scrolling`), and the frame is drawn where
    /// they saw it: what they place by it is with it. A page without scripts goes on as it is drawn.
    #[test]
    fn a_frame_is_drawn_at_the_scroll_its_scripts_saw() {
        let dir = std::env::temp_dir().join(format!("lf-scroll-seen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><body style='margin: 0; height: 9000px'></body>").unwrap();
        let view = &mut crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
        std::fs::remove_dir_all(&dir).ok();
        let mut frame = |view: &mut super::View| {
            view.frame(&mut crate::test_host::FakeHost, &mut crate::draw::DrawList::new(), super::Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
            view.scroll_y()
        };
        let later = || std::thread::sleep(std::time::Duration::from_millis(20));
        frame(view);
        view.motion.start(0.0, 6000.0, 30.0);
        for _ in 0..3 {
            later();
            view.go_on_scrolling();
            let seen = view.scroll_y();
            assert!(seen > 0.0);
            later();
            assert_eq!(frame(view), seen);
        }
        let seen = view.scroll_y();
        later();
        assert!(frame(view) > seen, "goes on by itself");
        // A notch after a long frame: on from where the scroll is by then, not from where that frame showed it.
        view.motion.stop();
        view.set_scroll_y(0.0);
        view.motion.start(0.0, 6000.0, 0.4);
        view.go_on_scrolling();
        let seen = view.scroll_y();
        std::thread::sleep(std::time::Duration::from_millis(150));
        view.scroll_by(100.0, true);
        assert!(view.motion.position() > f64::from(seen) + 500.0, "{} after {seen}", view.motion.position());
        assert_eq!(view.motion.target(), 6100.0);
    }

    /// A page whose overflow is hidden stays where it is scrolled, and scripts scroll it (Chromium 152); the wheel does
    /// not, nor has it bars.
    #[test]
    fn a_window_of_hidden_overflow_keeps_its_scroll() {
        use crate::input::{Pointer, PointerKind};
        let page = "<!doctype html><html><head><style>body { margin: 0; height: 3000px; width: 900px } .lock { overflow: hidden }</style></head><body class=LOCK id=b></body></html>";
        let mut at = Vec::new();
        for class in ["lock", "free"] {
            let dir = std::env::temp_dir().join(format!("lf-locked-{class}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("index.html"), page.replace("LOCK", class)).unwrap();
            let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
            std::fs::remove_dir_all(&dir).ok();
            let view = &mut opened.view;
            view.options.behavior.smooth_wheel = false;
            let mut host = crate::test_host::FakeHost;
            let bounds = super::Rect::new(0.0, 0.0, 400.0, 300.0);
            let mut frame = |view: &mut super::View| {
                view.frame(&mut host, &mut crate::draw::DrawList::new(), bounds, 1.0).unwrap();
                (view.scroll_x(), view.scroll_y())
            };
            frame(view);
            view.set_scroll_x(70.0);
            view.set_scroll_y(500.0);
            let scripted = frame(view);
            let body = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("b")).unwrap();
            assert_eq!(view.box_shown(body).map(|b| (b[0], b[1])), Some((-70.0, -500.0)), "drawn there");
            view.pointer(&mut crate::test_host::FakeHost, Pointer { kind: PointerKind::Scroll, x: 50.0, y: 50.0, button: 0, notches: -1.0, shift: false });
            let wheeled = frame(view);
            at.push((scripted, wheeled != scripted));
        }
        assert_eq!(at, [((70.0, 500.0), false), ((70.0, 500.0), true)]);
    }

    /// A page laid out as shown (`lay_out_as_shown`, what the WPT runner reads): its anchored box against its anchor
    /// after the one call, as after a frame.
    #[test]
    fn a_page_laid_out_as_shown_has_its_anchored_boxes_in_place() {
        let page = "<!doctype html><html><head><style>body { margin: 0 }\
            #b { position: absolute; left: 40px; top: 30px; width: 100px; height: 20px; anchor-name: --btn }\
            #t { position: absolute; position-anchor: --btn; top: anchor(bottom); left: anchor(right); width: 10px; height: 10px }\
            </style></head><body><div id=b></div><div id=t></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-anchor-shown-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        let t = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("t")).unwrap();
        let (tb, _) = view.doc.read_box(t).unwrap();
        assert_eq!((tb.x, tb.y), (140.0, 50.0));
    }

    /// A page laid out in motion (`lay_out_in_motion`, what the WPT runner reads) has the boxes of its first frame:
    /// its animations at their start, one past its delay where it is by then, paused or not.
    #[test]
    fn a_page_laid_out_in_motion_is_at_its_animations_first_frame() {
        let page = "<!doctype html><html><head><style>body { margin: 0 } div { width: 50px; height: 20px }\
            @keyframes move { from { transform: translateX(40px) } to { transform: none } }\
            @keyframes grow { from { width: 100px } to { width: 200px } }\
            #a { animation: move 100s } #b { animation: grow 100s linear -50s } #c { animation: grow 100s paused }\
            #d { animation: grow 100s 5s }</style></head><body><div id=a></div><div id=b></div><div id=c></div><div id=d></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-in-motion-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.motion_virtual_clock = true;
        view.lay_out_in_motion(400.0, 300.0).unwrap();
        let drawn = ["a", "b", "c", "d"].map(|id| {
            let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            let (b, _) = view.doc.read_box(n).unwrap();
            (b.drawn_x, b.drawn_width)
        });
        assert_eq!(drawn, [(40.0, 50.0), (0.0, 150.0), (0.0, 100.0), (0.0, 50.0)]);
    }

    /// An unregistered custom property in keyframes switches halfway through each interval (Chromium 152, probed): for
    /// what reads it on the element or only under it, the last of two animations of it winning. The page is restyled at
    /// a switch, not in between; one that nothing drawn reads is told to scripts alone, by an animation that asks for no
    /// frame.
    #[test]
    fn an_animated_custom_property_switches_halfway_for_what_reads_it() {
        let page = "<!doctype html><html><head><style>body { margin: 0 } div, p { margin: 0; height: 20px }\
            @keyframes x { from { --x: 50px } to { --x: 150px } } @keyframes y { from { --x: 60px } to { --x: 160px } }\
            @keyframes unread { from { --u: 1px } to { --u: 2px } }\
            .r { width: var(--x, 33px) } #a, #b { animation: x 100s linear -20s paused } #c { animation: x 100s linear -60s paused }\
            #d { animation: x 100s linear -20s paused, y 100s linear -60s paused } #e { animation: x 100s linear }\
            #f { animation: unread 100s }</style></head><body><div id=a class=r></div><div id=b><p id=in class=r></p></div>\
            <div id=c class=r></div><div id=d class=r></div><div id=e class=r></div><div id=f></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-animated-custom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.motion_virtual_clock = true;
        view.lay_out_in_motion(400.0, 300.0).unwrap();
        let node = |view: &super::View, id: &str| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        let widths = ["a", "in", "c", "d", "e"].map(|id| view.doc.read_box(node(view, id)).unwrap().0.width);
        assert_eq!(widths, [50.0, 50.0, 150.0, 160.0, 50.0]);
        let f = node(view, "f");
        let unread = view.page.nodes[f].motion.as_ref().and_then(|m| m.animations.clone()).expect("its animation");
        assert_eq!((unread.len(), unread[0].fields), (1, 0));
        assert!(unread[0].discrete.iter().all(|d| d.told() == Some("--u")) && !unread[0].discrete.is_empty(), "told only");
        assert_eq!(view.animations.computed_value(f, "--u", None).as_deref(), Some("1px"));
        // The running one: told to the page once in a hundred frames, at its half.
        let e = node(view, "e");
        let now = view.motion_now();
        let mut told = Vec::new();
        for second in 1..100 {
            view.animations.advance(now + 1000.0 * second as f64, &mut view.page);
            told.extend(view.animations.declarations_wanted.drain(..).map(|(n, list)| (second, n, list)));
        }
        assert_eq!(told, [(50, e, vec![("--x".to_string(), "150px".to_string())])]);
        assert_eq!(view.animations.computed_value(f, "--u", None).as_deref(), Some("2px"), "a script reads it past its half");
    }

    /// An animation whose keyframes compute other values after a restyle moves to those, at the time it was (Chromium 152,
    /// probed): from what a variable another animation switched gives them.
    #[test]
    fn an_animation_follows_what_a_restyle_gives_its_keyframes() {
        let page = "<!doctype html><html><head><style>body { margin: 0 } div { height: 20px; --x: 44px }\
            @keyframes x { from { --x: 50px } to { --x: 150px } } @keyframes s { from { width: var(--x) } to { width: 200px } }\
            #a { animation: x 100s linear -60s paused, s 100s linear -50s paused }</style></head><body><div id=a></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-restyled-keyframes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.motion_virtual_clock = true;
        view.lay_out_in_motion(400.0, 300.0).unwrap();
        let a = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("a")).unwrap();
        assert_eq!(view.doc.read_box(a).unwrap().0.width, 175.0);
    }

    /// A line break in a line height of 0 adds none of its font's height to its line, as a text there: two lines of
    /// 20 px are 40 px high (Chromium 152; WPT css-flexbox/alignment/flex-align-baseline-overflow-001).
    #[test]
    fn a_line_break_s_line_height_may_be_0() {
        let page = "<!doctype html><html><head><style>body { margin: 0; font-size: 20px } i { display: inline-block; width: 20px; height: 20px }\
            #z { line-height: 0 } #p { line-height: 0px } #n { line-height: 10px }</style></head><body>\
            <div id=z><i></i><br><i></i></div><div id=p><i></i><br><i></i></div><div id=n><i></i><br><i></i></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-break-height-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        for id in ["z", "p", "n"] {
            let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            assert_eq!(view.doc.read_box(n).unwrap().0.height, 40.0, "{id}");
        }
    }
}
