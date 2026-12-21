//! The window's scrollbar in the C# host's six looks (LilyScrollbarStyle, measured on Edge 158), its parts and how it
//! is drawn.

use std::time::Instant;

use crate::draw::{DrawList, Rect, round};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollbarKind {
    Chrome,
    Windows11,
    Windows10,
    MacOS,
    Linux,
    Custom,
    /// Windows 11's thin overlay bar (`ScrollbarStyle::fluent`), LilyFrame's own on Windows.
    Fluent,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScrollbarStyle {
    pub kind: ScrollbarKind,
    pub gutter: f32,
    pub width: f32,
    pub thumb_width: f32,
    pub thumb_hover_width: f32,
    /// Negative: a pill (half the thumb's width).
    pub thumb_radius: f32,
    pub thumb_end_inset: f32,
    pub centered: bool,
    pub edge_inset: f32,
    pub min_thumb: f32,
    pub track: u32,
    pub track_hover: u32,
    pub track_line: u32,
    pub thumb: u32,
    pub thumb_hover: u32,
    pub thumb_active: u32,
    pub arrow_length: f32,
    pub arrow_glyph: f32,
    /// The arrow as a polygon in the button's own pixels (x, y pairs), the up arrow; the down one mirrored.
    pub arrow_shape: Option<Vec<f32>>,
    pub arrow_down_shift: f32,
    pub arrow: u32,
    pub arrow_hover: u32,
    pub arrow_active: u32,
    pub arrow_box: u32,
    pub arrow_box_hover: u32,
    pub arrow_box_active: u32,
    /// Seconds before an overlay bar fades (0: always shown).
    pub hide_after: f64,
}

impl ScrollbarStyle {
    /// The gutter of this look's thin bar (`scrollbar-width: thin`): 10 px, as Edge 158 draws it on Windows 11; an
    /// overlay bar (no gutter) stays one. The C# host's `LilyScrollbarStyle.Thin().Gutter`.
    pub fn thin_gutter(&self) -> f32 {
        if self.gutter > 0.0 { 10.0 } else { 0.0 }
    }

    fn base(kind: ScrollbarKind) -> Self {
        Self {
            kind,
            gutter: 15.0,
            width: 15.0,
            thumb_width: 9.0,
            thumb_hover_width: 9.0,
            thumb_radius: 0.0,
            thumb_end_inset: 0.0,
            centered: true,
            edge_inset: 0.0,
            min_thumb: 20.0,
            track: 0,
            track_hover: 0,
            track_line: 0,
            thumb: 0,
            thumb_hover: 0,
            thumb_active: 0,
            arrow_length: 0.0,
            arrow_glyph: 7.0,
            arrow_shape: None,
            arrow_down_shift: 0.0,
            arrow: 0,
            arrow_hover: 0,
            arrow_active: 0,
            arrow_box: 0,
            arrow_box_hover: 0,
            arrow_box_active: 0,
            hide_after: 0.0,
        }
    }

    pub fn chrome() -> Self {
        Self {
            min_thumb: 17.0,
            track: 0xF1F1F1FF,
            thumb: 0xC1C1C1FF,
            thumb_hover: 0xA8A8A8FF,
            thumb_active: 0x787878FF,
            arrow_length: 17.0,
            arrow: 0x505050FF,
            arrow_hover: 0x505050FF,
            arrow_active: 0xFFFFFFFF,
            arrow_box_hover: 0xD2D2D2FF,
            arrow_box_active: 0x787878FF,
            ..Self::base(ScrollbarKind::Chrome)
        }
    }

    pub fn windows11() -> Self {
        Self {
            thumb_radius: -1.0,
            min_thumb: 17.0,
            track: 0xFCFCFCFF,
            thumb: 0x8B8B8BFF,
            thumb_hover: 0x6E6E6EFF,
            thumb_active: 0x555555FF,
            arrow_length: 18.0,
            arrow: 0x8B8B8BFF,
            arrow_hover: 0x6E6E6EFF,
            arrow_active: 0x555555FF,
            arrow_shape: Some(vec![6.675, 6.0, 8.325, 6.0, 11.375, 10.36, 11.375, 12.0, 3.625, 12.0, 3.625, 10.36]),
            ..Self::base(ScrollbarKind::Windows11)
        }
    }

    pub fn windows10() -> Self {
        Self {
            gutter: 17.0,
            width: 17.0,
            thumb_width: 17.0,
            thumb_hover_width: 17.0,
            min_thumb: 17.0,
            track: 0xF0F0F0FF,
            thumb: 0xCDCDCDFF,
            thumb_hover: 0xA6A6A6FF,
            thumb_active: 0x606060FF,
            arrow_length: 17.0,
            arrow: 0x606060FF,
            arrow_hover: 0x000000FF,
            arrow_active: 0xFFFFFFFF,
            arrow_box_hover: 0xDADADAFF,
            arrow_box_active: 0x606060FF,
            ..Self::base(ScrollbarKind::Windows10)
        }
    }

    pub fn macos() -> Self {
        Self {
            gutter: 0.0,
            width: 16.0,
            thumb_width: 7.0,
            thumb_hover_width: 11.0,
            thumb_radius: -1.0,
            centered: false,
            edge_inset: 2.0,
            min_thumb: 18.0,
            track_hover: 0xFAFAFAE6,
            track_line: 0x00000014,
            thumb: 0x00000080,
            thumb_hover: 0x00000099,
            thumb_active: 0x000000B3,
            hide_after: 1.0,
            ..Self::base(ScrollbarKind::MacOS)
        }
    }

    /// Whether this look's colours follow what is behind the bar: the stock macOS overlay look, as AppKit's knob style
    /// and Chromium's overlay colour scheme do (`ScrollableArea::RecalculateOverlayScrollbarColorScheme`: the
    /// background's lightness at most a half, light bars). A look a page or its user coloured keeps its colours.
    pub fn follows_background(&self) -> bool {
        let stock = match self.kind {
            ScrollbarKind::MacOS => Self::macos(),
            ScrollbarKind::Fluent => Self::fluent(),
            _ => return false,
        };
        (self.thumb, self.thumb_hover, self.thumb_active, self.track_hover, self.track_line)
                == (stock.thumb, stock.thumb_hover, stock.thumb_active, stock.track_hover, stock.track_line)
    }

    /// This look over a dark background (AppKit's light knob style): a light thumb on a dark track and a faint light
    /// line, where the stock look's black thumb hardly showed and its hovered track was a white strip. A look whose
    /// colours do not follow the background (`follows_background`) is returned as it is.
    pub fn on_dark(&self) -> Self {
        if !self.follows_background() {
            return self.clone();
        }
        Self {
            track_hover: 0x2B2B2BE6,
            track_line: 0xFFFFFF1F,
            thumb: 0xFFFFFF80,
            thumb_hover: 0xFFFFFF99,
            thumb_active: 0xFFFFFFB3,
            ..self.clone()
        }
    }

    /// This look as a scrolling box's own bars ask it (the compiler's `CompiledScrollbar`), `gutter` the room the box
    /// was laid out with beside them. `::-webkit-scrollbar`: a bar of the page's own, Chromium's custom scrollbar (never
    /// an overlay one): as wide as its room, its thumb inset by its border (its background clipped to its padding box),
    /// rounded as it asks, its track's and thumb's colours (none drawn where it gives none), no arrows. Otherwise this
    /// look: thinner for `scrollbar-width: thin` (a gutter look scaled to its thin gutter; an overlay one a 5 px thumb,
    /// 8 px hovered), and `scrollbar-color`'s thumb in every state and its track (an overlay bar's track is the one it
    /// shows hovered, without its line).
    pub fn styled(&self, spec: &lilyframe_compiler::computed::CompiledScrollbar, gutter: f32) -> Self {
        if spec.webkit {
            let inset = spec.thumb_inset as f32;
            let (thumb, track) = (spec.thumb.unwrap_or(0), spec.track.unwrap_or(0));
            let hover = spec.thumb_hover.unwrap_or(thumb);
            let across = (gutter - 2.0 * inset).max(0.0);
            return Self {
                gutter,
                width: gutter,
                thumb_width: across,
                thumb_hover_width: across,
                thumb_radius: (spec.thumb_radius as f32 - inset).max(0.0),
                thumb_end_inset: inset,
                min_thumb: (gutter * 2.0).max(10.0),
                track,
                track_hover: track,
                thumb,
                thumb_hover: hover,
                thumb_active: spec.thumb_active.unwrap_or(hover),
                ..Self::base(ScrollbarKind::Custom)
            };
        }
        let mut look = self.clone();
        if spec.thin {
            if self.gutter > 0.0 {
                let k = gutter / self.gutter;
                look.gutter = gutter;
                look.width = gutter;
                look.thumb_width = (self.thumb_width * k).round().max(2.0);
                look.thumb_hover_width = (self.thumb_hover_width * k).round().max(2.0);
                look.arrow_length = (self.arrow_length * k).round();
                look.arrow_glyph = (self.arrow_glyph * k).round();
                look.arrow_shape = self.arrow_shape.as_ref().map(|shape| shape.iter().map(|v| v * k).collect());
            } else {
                // (An overlay bar thinner already, Windows' Fluent one, stays as thin.)
                (look.width, look.thumb_width, look.thumb_hover_width) =
                    (self.width.min(11.0), self.thumb_width.min(5.0), self.thumb_hover_width.min(8.0));
            }
        }
        if let Some(thumb) = spec.thumb {
            (look.thumb, look.thumb_hover, look.thumb_active) = (thumb, thumb, thumb);
        }
        if let Some(track) = spec.track {
            if self.gutter > 0.0 {
                look.track = track;
            } else {
                (look.track_hover, look.track_line) = (track, 0);
            }
        }
        look
    }

    /// Windows 11's thin overlay bar, as Edge draws its Fluent overlay scrollbars: no room taken beside the content, a
    /// 3 px pill along the edge while the page moves, 8 px with a light track under it while the pointer is over it, no
    /// arrows, gone a second after the last move (a quarter of a second fading). Its colours follow what is behind it
    /// (light on a dark page), as the macOS look's do. LilyFrame's own bar on Windows (`platform`): a page's
    /// `scrollbar-width`, `scrollbar-color` and `::-webkit-scrollbar` style it as they style the others (`styled`).
    pub fn fluent() -> Self {
        Self {
            gutter: 0.0,
            width: 12.0,
            thumb_width: 3.0,
            thumb_hover_width: 8.0,
            thumb_radius: -1.0,
            centered: false,
            edge_inset: 2.0,
            min_thumb: 18.0,
            track_hover: 0xF9F9F9E6,
            track_line: 0x0000000F,
            thumb: 0x00000066,
            thumb_hover: 0x0000008C,
            thumb_active: 0x000000A6,
            hide_after: 1.0,
            ..Self::base(ScrollbarKind::Fluent)
        }
    }

    pub fn linux() -> Self {
        Self {
            thumb_width: 7.0,
            thumb_hover_width: 9.0,
            thumb_radius: -1.0,
            min_thumb: 40.0,
            track: 0xFAFAFAFF,
            track_line: 0xE1E1E1FF,
            thumb: 0x9A9A9AFF,
            thumb_hover: 0x787878FF,
            thumb_active: 0x3584E4FF,
            ..Self::base(ScrollbarKind::Linux)
        }
    }

    pub fn custom() -> Self {
        Self {
            gutter: 12.0,
            width: 12.0,
            thumb_width: 6.0,
            thumb_hover_width: 8.0,
            thumb_radius: -1.0,
            min_thumb: 28.0,
            thumb: 0x4CC2FFB3,
            thumb_hover: 0x4CC2FFFF,
            thumb_active: 0x1E9BE0FF,
            ..Self::base(ScrollbarKind::Custom)
        }
    }

    /// A phone's or a tablet's bar, as a page asks for it (`<meta name="scrollbar" content="mobile">`): drawn over the
    /// page (no room taken), a thin grey pill along the edge while the page moves, gone 0.6 s after, as Android's and
    /// iOS's own views show theirs. Not a look the C# host has: a Custom one (its colours never follow the background).
    pub fn mobile() -> Self {
        Self {
            gutter: 0.0,
            width: 8.0,
            thumb_width: 3.0,
            thumb_hover_width: 3.0,
            thumb_radius: -1.0,
            centered: false,
            edge_inset: 2.0,
            min_thumb: 36.0,
            thumb: 0x00000059,
            thumb_hover: 0x00000059,
            thumb_active: 0x00000080,
            hide_after: 0.6,
            ..Self::base(ScrollbarKind::Custom)
        }
    }

    /// No window bar at all (`content="none"`): no room kept, nothing drawn, nothing to grab; the page still scrolls
    /// (touch, wheel, keys). A phone's default (`platform`).
    pub fn hidden() -> Self {
        Self {
            gutter: 0.0,
            width: 0.0,
            thumb_width: 0.0,
            thumb_hover_width: 0.0,
            min_thumb: 0.0,
            ..Self::base(ScrollbarKind::Custom)
        }
    }

    /// The bar of the system this runs on: macOS's and Linux's looks there, Windows 11's thin overlay one (`fluent`, no
    /// more Windows' classic bar with its arrows in a LilyFrame page: `windows11` is Edge's, which a page asks for by
    /// name, and the WPT runner compares with) on other desktops; none on a
    /// phone (Android, iOS), where a page that wants one says so in its code (`<meta name="scrollbar">`,
    /// `app_window::scrollbar_of`): `mobile`, or a desktop look.
    pub fn platform() -> Self {
        if cfg!(any(target_os = "android", target_os = "ios")) {
            Self::hidden()
        } else if cfg!(target_os = "macos") {
            Self::macos()
        } else if cfg!(target_os = "linux") {
            Self::linux()
        } else {
            Self::fluent()
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "chrome" => Self::chrome(),
            "win11" | "windows11" => Self::windows11(),
            "win10" | "windows10" => Self::windows10(),
            "macos" | "mac" => Self::macos(),
            "linux" | "gnome" => Self::linux(),
            "custom" => Self::custom(),
            "fluent" | "thin" | "overlay" => Self::fluent(),
            "mobile" => Self::mobile(),
            "none" | "hidden" => Self::hidden(),
            "platform" | "auto" => Self::platform(),
            _ => return None,
        })
    }
}

/// The bar's parts in the window.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Geometry {
    pub bar: Rect,
    pub up: Rect,
    pub down: Rect,
    pub thumb: Rect,
    pub shown: bool,
}

/// The window's scrollbar: its style, what the pointer does on it, and the arrow textures it has drawn.
pub struct Scrollbar {
    pub style: ScrollbarStyle,
    pub hot: bool,
    pub over_thumb: bool,
    pub dragging: bool,
    pub over_arrow: i32,
    pub pressed_arrow: i32,
    /// A sideways bar: along the bottom of its bounds, its arrows pointing left (`up`) and right (`down`), its thumb
    /// moving sideways; measured and drawn as the vertical bar with its axes swapped.
    pub horizontal: bool,
    active: Instant,
}

/// A rectangle with its axes swapped.
fn swap(r: Rect) -> Rect {
    Rect::new(r.y, r.x, r.h, r.w)
}

/// What draws the arrows: a white glyph texture of this size, made once per key by the host.
pub trait Textures {
    fn texture(&mut self, key: &str, width: u32, height: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32;
    /// The texture under `key` made again from these pixels (a canvas drawn into again); a host that keeps no textures
    /// of its own makes it as `texture` does.
    fn replace_texture(&mut self, key: &str, width: u32, height: u32, rgba: &[u8]) -> u32 {
        self.texture(key, width, height, &mut || rgba.to_vec())
    }
    /// Lets go of the texture under `key` (a clip-path's coverage no longer drawn); a host that keeps none does nothing.
    fn forget_texture(&mut self, _key: &str) {}
}

impl Scrollbar {
    pub fn new(style: ScrollbarStyle) -> Self {
        // Windows' Fluent overlay bar is not shown as a page opens (Edge shows it once the page moves or the pointer
        // comes near): opened as if it had faded already. macOS's flashes, as AppKit's does.
        let now = Instant::now();
        let active = if style.kind == ScrollbarKind::Fluent {
            now.checked_sub(std::time::Duration::from_secs_f64(style.hide_after + 0.25)).unwrap_or(now)
        } else {
            now
        };
        Self {
            style,
            hot: false,
            over_thumb: false,
            dragging: false,
            over_arrow: 0,
            pressed_arrow: 0,
            horizontal: false,
            active,
        }
    }

    /// A sideways bar in that style (see `horizontal`).
    pub fn new_horizontal(style: ScrollbarStyle) -> Self {
        Self { horizontal: true, ..Self::new(style) }
    }

    /// Where the parts are; `gutter` is the room the page keeps (0 for an overlay bar). A sideways bar's content,
    /// scroll and max are its width and its sideways scroll.
    pub fn measure(&self, bounds: Rect, gutter: f32, content: f32, scroll: f32, max: f32) -> Geometry {
        if !self.horizontal {
            return self.measure_along(bounds, gutter, content, scroll, max);
        }
        let g = self.measure_along(swap(bounds), gutter, content, scroll, max);
        Geometry { bar: swap(g.bar), up: swap(g.up), down: swap(g.down), thumb: swap(g.thumb), shown: g.shown }
    }

    fn measure_along(&self, bounds: Rect, gutter: f32, content: f32, scroll: f32, max: f32) -> Geometry {
        let width = if gutter > 0.0 { gutter } else { self.style.width };
        if max <= 0.0 || width <= 0.0 {
            return Geometry::default();
        }
        let bar = Rect::new(bounds.x + bounds.w - width, bounds.y, width, bounds.h);
        let arrow =
            if self.style.arrow_length > 0.0 && bounds.h > 4.0 * self.style.arrow_length { self.style.arrow_length } else { 0.0 };
        let up = Rect::new(bar.x, bar.y, width, arrow);
        let down = Rect::new(bar.x, bar.y + bar.h - arrow, width, arrow);
        let track = bar.h - 2.0 * arrow;
        let length = (track * bounds.h / bounds.h.max(content)).clamp(self.style.min_thumb.min(track), track);
        let top = bar.y + arrow + (track - length) * (scroll / max).clamp(0.0, 1.0);
        let thumb_width =
            width.min(if self.hot || self.dragging { self.style.thumb_hover_width } else { self.style.thumb_width });
        let x = if self.style.centered {
            bar.x + (width - thumb_width) / 2.0
        } else {
            bar.x + width - self.style.edge_inset - thumb_width
        };
        let end = self.style.thumb_end_inset.min((length - 1.0) / 2.0);
        Geometry { bar, up, down, thumb: Rect::new(x, top + end, thumb_width, length - 2.0 * end), shown: true }
    }

    pub fn touch(&mut self) {
        self.active = Instant::now();
    }

    /// Until when it stays shown as it is before it fades (`hide_after` since it was last used); None when it is fading
    /// or gone already, or does not fade now (a style that never hides it, the pointer over it, a drag).
    pub fn held_until(&self) -> Option<Instant> {
        if self.style.hide_after <= 0.0 || self.hot || self.dragging {
            return None;
        }
        let end = self.active + std::time::Duration::from_secs_f64(self.style.hide_after);
        (Instant::now() < end).then_some(end)
    }

    /// Whether it fades at this time: what draws a frame after the other. A bar held as it is (the pointer over it, a
    /// drag) changes with the input alone.
    pub fn fading(&self) -> bool {
        !self.hot && !self.dragging && self.visibility() > 0.0 && self.held_until().is_none()
    }

    /// The pointer left the view: over no part of the bar any more, which stays its time, then fades. (Left over it, it
    /// was held for good, and the page drew as if animated, 120 times a second, until the pointer came back.)
    pub fn pointer_left(&mut self) {
        if std::mem::take(&mut self.hot) {
            self.touch();
        }
        (self.over_thumb, self.over_arrow) = (false, 0);
    }

    pub fn visibility(&self) -> f32 {
        if self.style.hide_after <= 0.0 || self.hot || self.dragging {
            return 1.0;
        }
        let rest = self.active.elapsed().as_secs_f64() - self.style.hide_after;
        if rest <= 0.0 { 1.0 } else { (1.0 - rest / 0.25).clamp(0.0, 1.0) as f32 }
    }

    pub fn paint(&self, list: &mut DrawList, g: &Geometry, textures: &mut dyn Textures, pixel_scale: f32) {
        let alpha = self.visibility();
        if !g.shown || alpha <= 0.0 {
            return;
        }
        let c = |rgba: u32| (rgba & 0xFFFF_FF00) | round((rgba & 0xFF) as f32 * alpha) as u32;
        let track = if self.hot && self.style.track_hover != 0 { self.style.track_hover } else { self.style.track };
        if track != 0 {
            let r = if self.horizontal {
                Rect::new(g.bar.x - 1.0, g.bar.y, g.bar.w + 2.0, g.bar.h + 1.0)
            } else {
                Rect::new(g.bar.x, g.bar.y - 1.0, g.bar.w + 1.0, g.bar.h + 2.0)
            };
            list.rect(r, c(track), 0.0, None);
        }
        if self.style.track_line != 0 && (self.style.gutter > 0.0 || self.hot) {
            let r = if self.horizontal { Rect::new(g.bar.x, g.bar.y, g.bar.w, 1.0) } else { Rect::new(g.bar.x, g.bar.y, 1.0, g.bar.h) };
            list.rect(r, c(self.style.track_line), 0.0, None);
        }
        if (if self.horizontal { g.up.w } else { g.up.h }) > 0.0 {
            self.arrow(list, g.up, true, self.over_arrow == -1, self.pressed_arrow == -1, &c, textures, pixel_scale);
            self.arrow(list, g.down, false, self.over_arrow == 1, self.pressed_arrow == 1, &c, textures, pixel_scale);
        }
        let thumb = if self.dragging {
            self.style.thumb_active
        } else if self.over_thumb {
            self.style.thumb_hover
        } else {
            self.style.thumb
        };
        let half = g.thumb.w.min(g.thumb.h) / 2.0;
        let radius = if self.style.thumb_radius < 0.0 { half } else { self.style.thumb_radius.min(half) };
        list.rect(g.thumb, c(thumb), radius, None);
    }

    #[allow(clippy::too_many_arguments)]
    fn arrow(
        &self,
        list: &mut DrawList,
        b: Rect,
        up: bool,
        hover: bool,
        pressed: bool,
        color: &dyn Fn(u32) -> u32,
        textures: &mut dyn Textures,
        pixel_scale: f32,
    ) {
        let s = &self.style;
        let background = if pressed {
            s.arrow_box_active
        } else if hover {
            s.arrow_box_hover
        } else {
            s.arrow_box
        };
        if background != 0 {
            list.rect(b, color(background), 0.0, None);
        }
        let tint = if pressed {
            s.arrow_active
        } else if hover {
            s.arrow_hover
        } else {
            s.arrow
        };
        let scale = pixel_scale.max(1.0);
        if let Some(shape) = s.arrow_shape.as_ref().filter(|v| v.len() >= 6) {
            let (w, h) = (round(b.w * scale).max(1.0) as u32, round(b.h * scale).max(1.0) as u32);
            // A sideways bar's glyph: the same with its axes swapped, pointing left and right.
            let along = if self.horizontal { b.w } else { b.h };
            let points: Vec<(f32, f32)> = shape
                .chunks(2)
                .map(|p| {
                    let at = if up { p[1] } else { along - p[1] + s.arrow_down_shift };
                    if self.horizontal { (at, p[0]) } else { (p[0], at) }
                })
                .collect();
            let key = format!("arrow|{}|{up}|{w}|{h}|{points:?}", self.horizontal);
            let (vw, vh) = (b.w, b.h);
            let texture = textures.texture(&key, w, h, &mut || crate::raster::polygon(&points, vw, vh, w as usize, h as usize));
            if texture != 0 {
                list.image(texture, b, Rect::new(0.0, 0.0, 1.0, 1.0), color(tint));
            }
            return;
        }
        let size = round(s.arrow_glyph);
        if size <= 0.0 {
            return;
        }
        let pixels = round(size * scale).max(1.0) as u32;
        // A triangle wider than tall, in a 10×10 view box, as the platforms draw their arrows.
        let points: Vec<(f32, f32)> = match (self.horizontal, up) {
            (false, true) => vec![(5.0, 1.4), (9.6, 8.6), (0.4, 8.6)],
            (false, false) => vec![(5.0, 8.6), (9.6, 1.4), (0.4, 1.4)],
            (true, true) => vec![(1.4, 5.0), (8.6, 0.4), (8.6, 9.6)],
            (true, false) => vec![(8.6, 5.0), (1.4, 0.4), (1.4, 9.6)],
        };
        let key = format!("tri|{}|{up}|{pixels}", self.horizontal);
        let texture = textures
            .texture(&key, pixels, pixels, &mut || crate::raster::polygon(&points, 10.0, 10.0, pixels as usize, pixels as usize));
        if texture == 0 {
            return;
        }
        let glyph = Rect::new(round(b.x + (b.w - size) / 2.0), round(b.y + (b.h - size) / 2.0), size, size);
        list.image(texture, glyph, Rect::new(0.0, 0.0, 1.0, 1.0), color(tint));
    }
}

#[cfg(test)]
mod sideways_tests {
    use super::*;

    #[test]
    fn a_sideways_bar_is_the_vertical_one_with_its_axes_swapped() {
        // A 1000 x 800 window, 2400 px of content, scrolled 700 of 1400: along the bottom, arrows at its ends.
        let vertical = Scrollbar::new(ScrollbarStyle::windows10());
        let sideways = Scrollbar::new_horizontal(ScrollbarStyle::windows10());
        let v = vertical.measure(Rect::new(0.0, 0.0, 800.0, 1000.0), 17.0, 2400.0, 700.0, 1400.0);
        let h = sideways.measure(Rect::new(0.0, 0.0, 1000.0, 800.0), 17.0, 2400.0, 700.0, 1400.0);
        assert!(h.shown);
        assert_eq!(h.bar, Rect::new(0.0, 783.0, 1000.0, 17.0));
        assert_eq!((h.up.x, h.up.w, h.down.x, h.down.w), (0.0, 17.0, 983.0, 17.0));
        assert_eq!(h.thumb, Rect::new(v.thumb.y, v.thumb.x, v.thumb.h, v.thumb.w));
        // Nothing to scroll sideways: no bar.
        assert!(!sideways.measure(Rect::new(0.0, 0.0, 1000.0, 800.0), 17.0, 1000.0, 0.0, 0.0).shown);
    }
}

#[cfg(test)]
mod dark_tests {
    use super::*;

    #[test]
    fn the_macos_look_has_a_dark_variant_and_the_others_keep_theirs() {
        let mac = ScrollbarStyle::macos();
        assert!(mac.follows_background());
        let dark = mac.on_dark();
        // A light thumb (and lighter as it is hovered and held), a dark hovered track, the same sizes.
        assert_eq!(dark.thumb & 0xFFFF_FF00, 0xFFFF_FF00);
        assert!(dark.thumb & 0xFF < dark.thumb_hover & 0xFF && dark.thumb_hover & 0xFF < dark.thumb_active & 0xFF);
        assert!((dark.track_hover >> 24) < 0x80, "{:08X}", dark.track_hover);
        assert_eq!((dark.width, dark.thumb_width, dark.thumb_hover_width, dark.hide_after), (mac.width, mac.thumb_width, mac.thumb_hover_width, mac.hide_after));
        // Its own colours: not followed again (a page's or a user's look is theirs).
        assert!(!dark.follows_background());
        assert_eq!(dark.on_dark(), dark);
        // A coloured macOS look, and every other look, kept.
        let coloured = ScrollbarStyle { thumb: 0x4CC2FFB3, ..ScrollbarStyle::macos() };
        assert_eq!(coloured.on_dark(), coloured);
        for other in [ScrollbarStyle::chrome(), ScrollbarStyle::windows11(), ScrollbarStyle::windows10(), ScrollbarStyle::linux(), ScrollbarStyle::custom()] {
            assert!(!other.follows_background());
            assert_eq!(other.on_dark(), other);
        }
    }
}

#[cfg(test)]
mod styled_tests {
    use super::*;
    use lilyframe_compiler::computed::CompiledScrollbar;

    #[test]
    fn thin_bars_are_thinner_in_every_look() {
        let thin = CompiledScrollbar { thin: true, ..Default::default() };
        // A gutter look scaled to its thin gutter, arrows too.
        let win = ScrollbarStyle::windows11();
        let look = win.styled(&thin, win.thin_gutter());
        assert_eq!((look.gutter, look.width), (10.0, 10.0));
        assert!(look.thumb_width < win.thumb_width && look.arrow_length < win.arrow_length, "{look:?}");
        assert_eq!((look.thumb, look.track), (win.thumb, win.track), "its colours kept");
        // An overlay look keeps no gutter: a 5 px thumb, 8 px hovered.
        let mac = ScrollbarStyle::macos();
        let look = mac.styled(&thin, 0.0);
        assert_eq!((look.gutter, look.thumb_width, look.thumb_hover_width), (0.0, 5.0, 8.0));
        assert!(look.follows_background(), "a thin stock bar still follows the background");
    }

    #[test]
    fn scrollbar_color_paints_the_thumb_in_every_state_and_the_track() {
        let coloured = CompiledScrollbar { thumb: Some(0x336699FF), track: Some(0x112233FF), ..Default::default() };
        let look = ScrollbarStyle::chrome().styled(&coloured, 15.0);
        assert_eq!((look.thumb, look.thumb_hover, look.thumb_active, look.track), (0x336699FF, 0x336699FF, 0x336699FF, 0x112233FF));
        // An overlay bar shows its track hovered, without its line; its colours are the page's (not followed).
        let look = ScrollbarStyle::macos().styled(&coloured, 0.0);
        assert_eq!((look.thumb, look.track_hover, look.track_line, look.track), (0x336699FF, 0x112233FF, 0, 0));
        assert!(!look.follows_background());
    }

    #[test]
    fn a_webkit_bar_is_the_pages_own() {
        let webkit = CompiledScrollbar {
            webkit: true,
            thumb: Some(0x888888FF),
            thumb_hover: Some(0x555555FF),
            thumb_radius: 6.0,
            thumb_inset: 2.0,
            ..Default::default()
        };
        // Over any look, the macOS overlay one too: as wide as its room, no arrows, never fading.
        let look = ScrollbarStyle::macos().styled(&webkit, 12.0);
        assert_eq!(look.kind, ScrollbarKind::Custom);
        assert_eq!((look.gutter, look.width, look.thumb_width, look.thumb_end_inset), (12.0, 12.0, 8.0, 2.0));
        assert_eq!((look.arrow_length, look.hide_after, look.thumb_radius), (0.0, 0.0, 4.0));
        assert_eq!((look.thumb, look.thumb_hover, look.thumb_active, look.track), (0x888888FF, 0x555555FF, 0x555555FF, 0));
    }
}

#[cfg(test)]
mod rest_tests {
    use super::*;

    #[test]
    fn a_bar_under_the_pointer_asks_for_no_frames_and_fades_once_the_pointer_has_left_the_view() {
        let mut bar = Scrollbar::new(ScrollbarStyle::macos());
        assert!(bar.style.hide_after > 0.0);
        let past = |bar: &mut Scrollbar, more: f64| bar.active -= std::time::Duration::from_secs_f64(bar.style.hide_after + more);
        bar.touch();
        (bar.hot, bar.over_thumb) = (true, true);
        past(&mut bar, 5.0);
        assert!(!bar.fading() && bar.held_until().is_none() && bar.visibility() == 1.0, "held by the pointer");
        bar.pointer_left();
        assert!(!bar.hot && !bar.over_thumb && !bar.fading() && bar.held_until().is_some(), "shown its time, then");
        past(&mut bar, 0.1);
        assert!(bar.fading() && bar.held_until().is_none(), "fading");
        past(&mut bar, 5.0);
        assert!(!bar.fading() && bar.visibility() == 0.0, "gone, and still");
        // A drag holds it too, and a pointer that was not over it changes nothing when it leaves.
        bar.dragging = true;
        assert!(!bar.fading() && bar.visibility() == 1.0);
        bar.dragging = false;
        bar.pointer_left();
        assert!(bar.visibility() == 0.0);
    }
}
