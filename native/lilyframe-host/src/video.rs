//! Videos: each `<video>` played by the host's player (`Host::open_video`: the platform's decoder; FrogLight's is
//! Media Foundation's Media Engine), its pictures drawn in its content box (`object-fit: contain`, as Chromium draws
//! them), its poster until it plays, its box sized by its metadata where the page left its width or height to it, and
//! its controls as Edge 158 draws them: the C# host's `LilyFrameView.Media` (its geometry, colours and gradient,
//! measured on Edge's screenshots), at rest. Not yet here: the pointer and keys on the controls, their fading, the menu,
//! full screen (the C# host has them).

use crate::draw::{DrawList, Rect};
use crate::page::MediaSpec;
use crate::view::Host;
use std::time::{Duration, Instant};

/// A video's player, opened by the host. Times in seconds.
pub trait VideoPlayer {
    /// Its picture's size in pixels, None until its metadata is in.
    fn video_size(&self) -> Option<(u32, u32)>;
    /// Its length, NaN until its metadata is in, infinity for a live stream.
    fn duration(&self) -> f64;
    fn current_time(&self) -> f64;
    fn paused(&self) -> bool;
    fn muted(&self) -> bool;
    /// 0 to 1.
    fn volume(&self) -> f64;
    /// Whether it cannot play (a file it cannot read, a format the platform does not decode).
    fn failed(&self) -> bool;
    /// The picture to show now, into `rgba` (straight RGBA, opaque, top row first, grown as needed): its size when it is
    /// a new one since the last call.
    fn read_frame(&mut self, rgba: &mut Vec<u8>) -> Option<(u32, u32)>;
}

/// The largest picture a video is drawn from (Chromium's media limits: 16384 a side; 8K's pixels): a player that
/// gives a larger one, or one its pixels do not fill, is not drawn from.
pub fn fits(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && width <= 16384 && height <= 16384 && u64::from(width) * u64::from(height) <= 1 << 25
}

/// What the view keeps of a video.
pub(crate) struct Video {
    player: Option<Box<dyn VideoPlayer>>,
    opened_at: Instant,
    rgba: Vec<u8>,
    /// Its picture's texture (0: none yet), its key, its size.
    texture: u32,
    key: String,
    width: u32,
    height: u32,
    sized: bool,
    /// It has played: its pictures, no longer its poster.
    played: bool,
    /// The controls' opacity, and when they were last drawn.
    opacity: f32,
    painted_at: Option<Instant>,
}

// The controls' geometry, from Edge's: offsets of each part's centre from the side and from the bottom.
const ICON_ROW: f32 = 49.0;
const ICON_SIZE: f32 = 24.0;
const PLAY_X: f32 = 24.0;
const TIME_X: f32 = 48.0;
const BUTTON_STEP: f32 = 48.0;
const FIRST_BUTTON_X: f32 = 24.0;
const TIMELINE_INSET: f32 = 16.0;
const TIMELINE_BOTTOM: f32 = 24.0;
const TIMELINE_HEIGHT: f32 = 4.0;

/// Edge's gradient: its black's opacity at a distance from the bottom, every 4 px (read off its screenshots).
const GRADIENT: [f32; 32] = [
    1.0, 0.996, 0.986, 0.976, 0.9605, 0.945, 0.9115, 0.878, 0.833, 0.788, 0.737, 0.686, 0.6295, 0.573, 0.512, 0.451, 0.394,
    0.337, 0.2805, 0.224, 0.182, 0.14, 0.1075, 0.075, 0.055, 0.035, 0.0255, 0.016, 0.012, 0.008, 0.004, 0.0,
];
const GRADIENT_STEP: f32 = 4.0;

// The style of Edge's controls (the C# LilyMediaControlsStyle.Edge).
const FOREGROUND_RGBA: u32 = 0xFFFF_FFFF;
const PLAYED_RGBA: u32 = 0xFFFF_FFFF;
const TRACK_RGBA: u32 = 0xFFFF_FFAE;
const TIME_FACE: &str = "segoe ui semibold";
const TIME_SIZE: f32 = 14.0;
const FADE_IN: f32 = 0.15;
const FADE_OUT: f32 = 0.3;

// Material icons (Apache 2.0), as Chromium's media controls draw them: 24 by 24.
const PLAY_ICON: &str = "M8 5v14l11-7z";
const PAUSE_ICON: &str = "M6 19h4V5H6v14zm8-14v14h4V5h-4z";
const VOLUME_UP_ICON: &str = "M3 9v6h4l5 5V4L7 9H3zm13.5 3c0-1.77-1.02-3.29-2.5-4.03v8.05c1.48-.73 2.5-2.25 2.5-4.02zM14 3.23v2.06c2.89.86 5 3.54 5 6.71s-2.11 5.85-5 6.71v2.06c4.01-.91 7-4.49 7-8.77s-2.99-7.86-7-8.77z";
const VOLUME_OFF_ICON: &str = "M16.5 12c0-1.77-1.02-3.29-2.5-4.03v2.21l2.45 2.45c.03-.2.05-.41.05-.63zm2.5 0c0 .94-.2 1.82-.54 2.64l1.51 1.51C20.63 14.91 21 13.5 21 12c0-4.28-2.99-7.86-7-8.77v2.06c2.89.86 5 3.54 5 6.71zM4.27 3L3 4.27 7.73 9H3v6h4l5 5v-6.73l4.25 4.25c-.67.52-1.42.93-2.25 1.18v2.06c1.38-.31 2.63-.95 3.69-1.81L19.73 21 21 19.73l-9-9L4.27 3zM12 4L9.91 6.09 12 8.18V4z";
const FULLSCREEN_ICON: &str = "M7 14H5v5h5v-2H7v-3zm-2-4h2V7h3V5H5v5zm12 7h-3v2h5v-5h-2v3zM14 5v2h3v3h2V5h-5z";
const MENU_ICON: &str = "M12 8c1.1 0 2-.9 2-2s-.9-2-2-2-2 .9-2 2 .9 2 2 2zm0 2c-1.1 0-2 .9-2 2s.9 2 2 2 2-.9 2-2-.9-2-2-2zm0 6c-1.1 0-2 .9-2 2s.9 2 2 2 2-.9 2-2-.9-2-2-2z";

/// How long a video may take to give its first picture before the window stops waiting for it: 5 s as the C# host, or
/// `LILYFRAME_VIDEO_WAIT` seconds (the fast bench, whose sixteen FrogLights slow each other's decoders down).
fn loading_wait() -> Duration {
    static WAIT: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *WAIT.get_or_init(|| {
        let s = std::env::var("LILYFRAME_VIDEO_WAIT").ok().and_then(|v| v.parse::<f64>().ok()).filter(|s| *s > 0.0).unwrap_or(5.0);
        Duration::from_secs_f64(s)
    })
}

impl Video {
    pub(crate) fn new(player: Option<Box<dyn VideoPlayer>>, n: usize) -> Video {
        Video {
            player,
            opened_at: Instant::now(),
            rgba: Vec::new(),
            texture: 0,
            key: format!("video:{n}"),
            width: 0,
            height: 0,
            sized: false,
            played: false,
            opacity: 0.0,
            painted_at: None,
        }
    }

    /// Its size once its metadata is in, the first time (then None).
    pub(crate) fn metadata(&mut self) -> Option<(u32, u32)> {
        if self.sized {
            return None;
        }
        let size = self.player.as_ref()?.video_size().filter(|&(w, h)| fits(w, h))?;
        self.sized = true;
        Some(size)
    }

    /// Its new picture, if any, uploaded; true when it started playing (its poster then gives way).
    pub(crate) fn take_frame(&mut self, host: &mut dyn Host) -> bool {
        let Some(player) = self.player.as_mut() else { return false };
        let Some((w, h)) = player.read_frame(&mut self.rgba) else { return false };
        // A picture its size does not describe (a player that lied) is not drawn.
        if !fits(w, h) || self.rgba.len() < w as usize * h as usize * 4 {
            return false;
        }
        self.texture = host.replace_texture(&self.key, w, h, &self.rgba[..w as usize * h as usize * 4]);
        (self.width, self.height) = (w, h);
        if !player.paused() && !self.played {
            self.played = true;
            return true;
        }
        false
    }

    /// Whether the window waits for it: its first picture still coming (for at most five seconds).
    pub(crate) fn loading(&self) -> bool {
        self.player.as_ref().is_some_and(|p| self.texture == 0 && !p.failed() && self.opened_at.elapsed() < loading_wait())
    }

    /// Whether it keeps the window drawing: playing, or loading.
    pub(crate) fn animating(&self) -> bool {
        self.loading() || self.player.as_ref().is_some_and(|p| !p.paused())
    }

    /// Its picture (in `content`, as `object-fit: contain`) unless its poster stands for it, and its controls when it has
    /// them (the C# `PaintMedia`, at rest).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint(&mut self, host: &mut dyn Host, list: &mut DrawList, media: &MediaSpec, has_poster: bool, content: Rect, scale: f32, time_font: Option<(&str, &crate::truetype::TrueType)>) {
        if self.texture != 0 && (self.played || !has_poster) && self.width > 0 && self.height > 0 {
            let fit = (content.w / self.width as f32).min(content.h / self.height as f32);
            let (w, h) = (self.width as f32 * fit, self.height as f32 * fit);
            let r = Rect::new(content.x + (content.w - w) / 2.0, content.y + (content.h - h) / 2.0, w, h);
            list.image(self.texture, r, Rect::new(0.0, 0.0, 1.0, 1.0), 0xFFFF_FFFF);
        }
        if !media.controls || self.player.is_none() {
            return;
        }
        self.fade();
        if self.opacity > 0.0 {
            self.paint_controls(host, list, media, content, scale, time_font);
        }
    }

    // The controls' opacity eased toward its target since the last frame: shown while paused (and, playing, for three
    // seconds after the pointer moves over it: not followed here yet).
    fn fade(&mut self) {
        let now = Instant::now();
        let elapsed = self.painted_at.map_or(1.0, |at| now.duration_since(at).as_secs_f32());
        self.painted_at = Some(now);
        let target = if self.player.as_ref().is_some_and(|p| p.paused()) { 1.0 } else { 0.0 };
        let duration = if target > self.opacity { FADE_IN } else { FADE_OUT };
        let step = if duration > 0.0 { elapsed / duration } else { 1.0 };
        self.opacity = if target > self.opacity { (self.opacity + step).min(target) } else { (self.opacity - step).max(target) };
    }

    fn paint_controls(&mut self, host: &mut dyn Host, list: &mut DrawList, media: &MediaSpec, r: Rect, scale: f32, time_font: Option<(&str, &crate::truetype::TrueType)>) {
        let Some(player) = self.player.as_ref() else { return };
        let o = self.opacity;
        list.push_clip(r);
        let (bottom, right) = (r.y + r.h, r.x + r.w);
        gradient(host, list, r, o);
        // The timeline: what is loaded (the whole of a local file) at 0.68 white, what played white.
        let (duration, at) = (player.duration(), player.current_time());
        let line = Rect::new(r.x + TIMELINE_INSET, bottom - TIMELINE_BOTTOM, (r.w - 2.0 * TIMELINE_INSET).max(0.0), TIMELINE_HEIGHT);
        list.rect(line, faded(TRACK_RGBA, o), TIMELINE_HEIGHT / 2.0, None);
        let fraction = if duration.is_finite() && duration > 0.0 { (at / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
        if fraction > 0.0 {
            list.rect(Rect::new(line.x, line.y, line.w * fraction, line.h), faded(PLAYED_RGBA, o), TIMELINE_HEIGHT / 2.0, None);
        }
        let row = bottom - ICON_ROW;
        // The buttons on the right, as Chromium's flex panel lays them out: the menu (when it has items: the speeds,
        // unless noplaybackrate), full screen (unless nofullscreen), the volume.
        let mut x = FIRST_BUTTON_X;
        let menu = (!media.no_playback_rate).then(|| {
            let at = x;
            x += BUTTON_STEP;
            at
        });
        let fullscreen = (!media.no_fullscreen).then(|| {
            let at = x;
            x += BUTTON_STEP;
            at
        });
        let volume_x = right - x;
        let icon_rgba = faded(FOREGROUND_RGBA, o);
        let (paused, muted, volume) = (player.paused(), player.muted(), player.volume());
        icon(host, list, if paused { PLAY_ICON } else { PAUSE_ICON }, r.x + PLAY_X, row, scale, icon_rgba);
        icon(host, list, if muted || volume == 0.0 { VOLUME_OFF_ICON } else { VOLUME_UP_ICON }, volume_x, row, scale, icon_rgba);
        if let Some(f) = fullscreen {
            icon(host, list, FULLSCREEN_ICON, right - f, row, scale, icon_rgba);
        }
        if let Some(m) = menu {
            icon(host, list, MENU_ICON, right - m, row, scale, icon_rgba);
        }
        // The time: where it is and how long it is.
        if let Some((file, face)) = time_font {
            let time = format!("{} / {}", clock(at), clock(duration));
            text(host, list, file, face, &time, r.x + TIME_X, row, icon_rgba);
        }
        list.pop_clip();
    }
}

/// A colour's alpha times an opacity, rounded as .NET rounds it.
fn faded(rgba: u32, o: f32) -> u32 {
    let a = (f64::from((rgba & 0xFF) as f32 * o.clamp(0.0, 1.0))).round_ties_even() as u32;
    (rgba & 0xFFFF_FF00) | a.min(255)
}

/// A time as Chromium's controls write it: m:ss, or h:mm:ss from an hour; 0:00 before it is known.
pub fn clock(seconds: f64) -> String {
    let s = if seconds.is_finite() && seconds >= 0.0 { seconds.floor() as u64 } else { 0 };
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h >= 1 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// Edge's darkening gradient over the bottom of the picture: 4 px bands from the bottom up, each fading from one
/// measured opacity to the next (the C# host draws each band with its corners' colours; here a texture of the 32
/// opacities, its texel centres at the bands' edges, filtered between them). The band the box's top cuts is drawn
/// whole in what is left of it, as the C# host squeezes it.
fn gradient(host: &mut dyn Host, list: &mut DrawList, r: Rect, o: f32) {
    // Texel k (top to bottom) holds GRADIENT[31 - k]: the top band's top first.
    let texture = host.texture("video-controls-gradient", 1, 32, &mut || {
        let mut rgba = Vec::with_capacity(32 * 4);
        for k in 0..32 {
            let a = (f64::from(255.0 * GRADIENT[31 - k])).round_ties_even() as u8;
            rgba.extend_from_slice(&[0, 0, 0, a]);
        }
        rgba
    });
    if texture == 0 {
        return;
    }
    let tint = faded(0xFFFF_FFFF, o);
    let bottom = r.y + r.h;
    // Whole bands: band i from bottom - 4 (i + 1) to bottom - 4 i, between texels 30 - i and 31 - i.
    let whole = (0..GRADIENT.len() - 1).take_while(|&i| bottom - GRADIENT_STEP * (i as f32 + 1.0) >= r.y).count();
    if whole > 0 {
        let top = bottom - GRADIENT_STEP * whole as f32;
        let (v0, v1) = ((31 - whole) as f32 + 0.5, 31.5);
        list.image(texture, Rect::new(r.x, top, r.w, bottom - top), Rect::new(0.0, v0 / 32.0, 1.0, (v1 - v0) / 32.0), tint);
    }
    // The band the box's top cuts: its whole fade squeezed into what is left.
    let i = whole;
    let lower = bottom - GRADIENT_STEP * i as f32;
    if i + 1 < GRADIENT.len() && lower > r.y {
        let (v0, v1) = ((30 - i) as f32 + 0.5, (31 - i) as f32 + 0.5);
        list.image(texture, Rect::new(r.x, r.y, r.w, lower - r.y), Rect::new(0.0, v0 / 32.0, 1.0, (v1 - v0) / 32.0), tint);
    }
}

/// An icon centred on a point, rasterized white at the screen's density once and tinted.
fn icon(host: &mut dyn Host, list: &mut DrawList, path: &str, x: f32, y: f32, scale: f32, rgba: u32) {
    let pixels = (f64::from(ICON_SIZE * scale.max(1.0))).round_ties_even() as u32;
    let key = format!("video-icon:{pixels}:{path}");
    let texture = host.texture(&key, pixels, pixels, &mut || {
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\"><path fill=\"#fff\" d=\"{path}\"/></svg>"
        );
        crate::svg::render(&svg, pixels, pixels).unwrap_or_else(|| vec![0; (pixels * pixels * 4) as usize])
    });
    if texture != 0 {
        list.image(texture, Rect::new(x - ICON_SIZE / 2.0, y - ICON_SIZE / 2.0, ICON_SIZE, ICON_SIZE), Rect::new(0.0, 0.0, 1.0, 1.0), rgba);
    }
}

/// A line of text as FrogUI's TextPainter lays it: its pen from `x`, its baseline at the row's middle plus half the
/// face's cap height, each glyph at its pen plus its bearing, pens on whole pixels.
#[allow(clippy::too_many_arguments)]
fn text(host: &mut dyn Host, list: &mut DrawList, file: &str, face: &crate::truetype::TrueType, s: &str, x: f32, row: f32, rgba: u32) {
    let cap = host.glyph(file, TIME_SIZE, 'H' as u32).map_or(TIME_SIZE * 0.7, |g| g.bearing_y);
    let baseline = (row + cap / 2.0).round();
    let mut pen = x.round();
    for c in s.chars() {
        let advance = face.advance(c as u32, f64::from(TIME_SIZE)).unwrap_or(0.0) as f32;
        if let Some(g) = host.glyph(file, TIME_SIZE, c as u32)
            && g.width > 0.0
            && g.height > 0.0
        {
            let r = Rect::new((pen + g.bearing_x).round(), (baseline - g.bearing_y).round(), g.width, g.height);
            list.glyph(g.texture, r, g.uv, rgba);
        }
        pen += advance;
    }
}

/// The face the controls write their time in (Segoe UI Semibold, else the page's), when its metrics can be read.
pub(crate) const TIME_FACE_NAME: &str = TIME_FACE;

/// A video's box sized by its metadata where the page left its width or height to it (the C# `SizeByMetadata`): both
/// left, its natural size; one, the other auto with its ratio. Returns the core style fields changed.
pub(crate) fn size_by_metadata(style: &mut crate::style::Style, media: &MediaSpec, (w, h): (u32, u32)) -> u32 {
    use crate::style::{Length, field};
    if !media.auto_width && !media.auto_height {
        return 0;
    }
    if media.auto_width && media.auto_height {
        style.set_width(Length::Points(f64::from(w)));
        style.set_height(Length::Points(f64::from(h)));
        style.set_f64(64, 0.0);
    } else if media.auto_height {
        style.set_height(Length::Auto);
        style.set_f64(64, f64::from(w) / f64::from(h));
    } else {
        style.set_width(Length::Auto);
        style.set_f64(64, f64::from(w) / f64::from(h));
    }
    field::WIDTH | field::HEIGHT | field::ASPECT_RATIO
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_reads_as_chromium_writes_it() {
        assert_eq!(clock(f64::NAN), "0:00");
        assert_eq!(clock(12.7), "0:12");
        assert_eq!(clock(75.0), "1:15");
        assert_eq!(clock(3725.0), "1:02:05");
    }

    #[test]
    fn a_colour_fades_by_its_alpha() {
        assert_eq!(faded(0xFFFF_FFAE, 1.0), 0xFFFF_FFAE);
        assert_eq!(faded(0xFFFF_FFFF, 0.5), 0xFFFF_FF80);
        assert_eq!(faded(0xFFFF_FFFF, 0.0), 0xFFFF_FF00);
    }
}
