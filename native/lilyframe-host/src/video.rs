//! Videos: each `<video>` played by the host's player (`Host::open_video`: the platform's decoder; FrogLight's is
//! Media Foundation's Media Engine), its pictures drawn in its content box (`object-fit: contain`, as Chromium draws
//! them), its poster until it plays, its box sized by its metadata where the page left its width or height to it, and
//! its controls as Edge 158 draws them: the C# host's `LilyFrameView.Media` (its geometry, colours and gradient,
//! measured on Edge's screenshots), at rest. Not yet here: the pointer and keys on the controls, their fading, the menu,
//! full screen (the C# host has them).
//! Audio uses the platform decoder without frame textures, and an independent
//! single row of native controls with pointer and keyboard input.

use crate::draw::{DrawList, Rect};
use crate::page::MediaSpec;
use crate::view::Host;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// The most videos the process plays at once, all its views and their iframes together (the video audit's E3 and its
/// counter-check's N2: each player costs some 70 MB, 700 handles and 20 threads of the platform's, and each iframe is
/// a view of its own): beyond, a video shows its poster until one of them is let go.
pub const MAX_PLAYERS: usize = 16;
/// The most bytes of pictures the process's videos hold at once (four bytes a pixel), counted again each time a
/// video's picture changes size: a video whose pictures would go beyond is let go (its poster shown).
pub const PICTURE_BUDGET: u64 = 256 << 20;

/// The players open in the process, and the bytes of pictures they hold.
static PLAYERS: AtomicUsize = AtomicUsize::new(0);
static PICTURE_BYTES: AtomicU64 = AtomicU64::new(0);

/// How many players are open in the process (a test's check of the cap).
pub fn players_open() -> usize {
    PLAYERS.load(Ordering::Acquire)
}

/// A player's place in the process's cap and budget, given back when it is dropped.
pub(crate) struct Slot {
    bytes: u64,
}

impl Slot {
    /// A place, while fewer than `MAX_PLAYERS` are open.
    pub(crate) fn acquire() -> Option<Slot> {
        let mut n = PLAYERS.load(Ordering::Acquire);
        loop {
            if n >= MAX_PLAYERS {
                return None;
            }
            match PLAYERS.compare_exchange_weak(n, n + 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return Some(Slot { bytes: 0 }),
                Err(now) => n = now,
            }
        }
    }

    /// This player's pictures now `bytes`, within the process's budget: false (nothing changed) when they would go
    /// beyond it.
    pub(crate) fn reserve(&mut self, bytes: u64) -> bool {
        if bytes <= self.bytes {
            PICTURE_BYTES.fetch_sub(self.bytes - bytes, Ordering::AcqRel);
            self.bytes = bytes;
            return true;
        }
        let more = bytes - self.bytes;
        let mut held = PICTURE_BYTES.load(Ordering::Acquire);
        loop {
            let Some(total) = held.checked_add(more).filter(|&t| t <= PICTURE_BUDGET) else { return false };
            match PICTURE_BYTES.compare_exchange_weak(held, total, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => {
                    self.bytes = bytes;
                    return true;
                }
                Err(now) => held = now,
            }
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        PICTURE_BYTES.fetch_sub(self.bytes, Ordering::AcqRel);
        PLAYERS.fetch_sub(1, Ordering::AcqRel);
    }
}
/// How near the view a video's box must be for its player to open (as a lazy image's): one far down the page opens
/// as it is scrolled to.
pub const OPEN_DISTANCE: f32 = crate::frames::LAZY_PICTURE_DISTANCE;

/// The file a video may play (the video audit's E1, E2, M3): `address` as its page names it (MEDIA), `root` the folder
/// its page may read (the site's, or the bundle's). It must be an absolute local path (a drive letter's on Windows,
/// `/` elsewhere) with no scheme (`file:`, `http(s):`, `data:`, whatever their case), no share and no device path
/// (`\\host\…`, `\\?\`, `\\.\`, `//…`), no stream of a file (`x.mp4:s`); the file it names, links and junctions
/// resolved, inside `root` up to a separator, an MP4 or a WebM file by its first bytes and its extension. The platform's
/// player is given nothing else: it would open a share (SMB, the user's NTLM hash), the network (outside the host's
/// policy) or any file of the drive. Err says why not. Both may be in the compiler's form (`site::resolve`'s address,
/// `site_root`'s folder: `\tmp\site\clip.mp4` off Windows, its `\` a separator), read as the system's
/// (`site::os_path`); the containment is then on the system's own paths (`site::native_within_root`).
pub fn playable(address: &str, root: &str) -> Result<PathBuf, &'static str> {
    let file = site_file(address, root)?;
    container(&file)?;
    Ok(plain(file))
}

/// A file the media core reads (macOS): one of the site's, by the same rules; what it holds is found by its bytes.
pub(crate) fn readable(address: &str, root: &str) -> Result<PathBuf, &'static str> {
    Ok(plain(site_file(address, root)?))
}

pub(crate) fn playable_audio(address: &str, root: &str) -> Result<PathBuf, &'static str> {
    let file = site_file(address, root)?;
    audio_container(&file)?;
    Ok(plain(file))
}

fn site_file(address: &str, root: &str) -> Result<PathBuf, &'static str> {
    let a = address.trim();
    if a.is_empty() || a.len() > 32_767 || a.contains('\0') {
        return Err("no address");
    }
    let file = canonical_file(&lilyframe_compiler::site::os_path(a))?;
    let root = lilyframe_compiler::site::os_path(root.trim());
    let root = root.as_ref();
    if !is_local_path(root) {
        return Err("no local folder to play from");
    }
    no_link_off_the_drive(Path::new(root))?;
    let base = std::fs::canonicalize(root).map_err(|_| "no folder to play from")?;
    if is_share(&base) {
        return Err("a share");
    }
    // A drive's root is no site (N1-bis of the short check: "D:\\" played any file of the drive).
    if !base.components().any(|c| matches!(c, std::path::Component::Normal(_))) {
        return Err("a drive's root");
    }
    // One the authority on addresses named (an Electron app's main process, for a page of the web: its media of any
    // origin, each in that origin's folder), as its images are read.
    if lilyframe_compiler::site::scheme_answer(&lilyframe_compiler::site::full_path(a)) {
        return Ok(file);
    }
    // Inside the root by component and as the system resolves it: the rule the site's files are read by (trust's
    // within_root, on the native paths: `/tmp/site/clip.mp4` off Windows, where within_root's own form is
    // `\tmp\site\clip.mp4` and every file was outside), not one of the video's own; the root itself is no file.
    let (inside, folder) = (plain(file.clone()), plain(base.clone()));
    if file == base || !lilyframe_compiler::site::native_within_root(&folder, &inside) {
        return Err("outside the site");
    }
    Ok(file)
}

/// The host's own check before its player (FrogLight's `open_video`), what it can see without the page's folder: an
/// absolute local path to an MP4 or WebM file, not on a share (`playable`'s checks but the folder's).
pub fn local_file(address: &str) -> Result<PathBuf, &'static str> {
    checked_file(address, container)
}

/// Repeat the container and local path checks before opening the platform audio player.
pub fn local_audio_file(address: &str) -> Result<PathBuf, &'static str> {
    checked_file(address, audio_container)
}

/// The same for a host whose player finds by itself what a file holds (the media core).
pub fn local_readable(address: &str) -> Result<PathBuf, &'static str> {
    checked_file(address, |_| Ok(()))
}

fn checked_file(address: &str, check: fn(&Path) -> Result<(), &'static str>) -> Result<PathBuf, &'static str> {
    let a = address.trim();
    if a.is_empty() || a.len() > 32_767 || a.contains('\0') {
        return Err("no address");
    }
    let file = canonical_file(a)?;
    check(&file)?;
    Ok(plain(file))
}

/// An absolute local path's file, links resolved, not on a share.
fn canonical_file(a: &str) -> Result<PathBuf, &'static str> {
    let two: Vec<char> = a.chars().take(2).collect();
    if two.len() == 2 && matches!(two[0], '\\' | '/') && matches!(two[1], '\\' | '/') {
        return Err("a share or a device path");
    }
    local_form(a)?;
    no_link_off_the_drive(Path::new(a))?;
    let file = std::fs::canonicalize(a).map_err(|_| "no such file")?;
    if is_share(&file) {
        return Err("a share");
    }
    if !file.is_file() {
        return Err("not a file");
    }
    Ok(file)
}

/// An absolute local path, by its form only.
fn local_form(a: &str) -> Result<(), &'static str> {
    let b = a.as_bytes();
    if cfg!(windows) {
        // C:\… or C:/…, and no other colon (a scheme, a file's stream).
        if !(b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')) {
            return Err("not an absolute local path");
        }
        if a[2..].contains(':') {
            return Err("a scheme or a file's stream");
        }
    } else if !a.starts_with('/') || a.split('/').next().is_some_and(|s| s.contains(':')) || a.contains("://") {
        return Err("not an absolute local path");
    }
    Ok(())
}

/// Whether a path is an absolute local one by its form alone (a drive letter's on Windows, `/` elsewhere; no share, no
/// device path, no scheme): nothing on the disk is read to say so.
pub fn is_local_path(a: &str) -> bool {
    let two: Vec<char> = a.chars().take(2).collect();
    !(two.len() == 2 && matches!(two[0], '\\' | '/') && matches!(two[1], '\\' | '/')) && local_form(a).is_ok()
}

/// The links on a path (symbolic links, junctions), each read without being followed: none may lead off the drive's
/// files (a share, a device, a volume by its name), so that the system is never made to open a share before the gate
/// refuses it (N4 of the video audit's counter-check: `canonicalize` followed a site's link to `\\host\…` and
/// touched it). A local link's target is walked in its turn the same way before the system is let through it (N4-bis of
/// the short check: a link to a local link to a share was followed, 21 s against an address that does not answer),
/// 40 links at most, as the system's own limit. The walk is the one every gate of a site's files takes
/// (`lilyframe_compiler::site::no_link_off_the_drive`, where it went with within-root-unc: one walk, and its
/// corrections, for all of them: a target from the root on the link's own drive, a volume by its name a local disk, the
/// kernel's paths and a network drive refused).
fn no_link_off_the_drive(path: &Path) -> Result<(), &'static str> {
    lilyframe_compiler::site::no_link_off_the_drive(path)
}

/// Whether a link's target is off the machine's own disks (`lilyframe_compiler::site::leaves_the_drive`).
#[cfg(test)]
pub(crate) fn leaves_the_drive(target: &Path) -> bool {
    lilyframe_compiler::site::leaves_the_drive(target)
}

/// A path the system resolved to a share (`\\?\UNC\…`, a mapped network drive's).
fn is_share(p: &Path) -> bool {
    let s = p.to_string_lossy();
    s.starts_with(r"\\?\UNC\") || s.starts_with(r"\\") && !s.starts_with(r"\\?\")
}

/// Without Windows' `\\?\` before a drive letter (the Media Engine's file: URL is made from the plain path).
fn plain(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => p,
    }
}

/// The containers a video may be (the video audit's M3): MP4 (`ftyp` at its fifth byte; .mp4, .m4v) and WebM (EBML's
/// 1A 45 DF A3; .webm), by its first bytes and its extension together: an AVI, an ASF, a file named .mp4 that is not
/// one never reach the platform's decoders.
pub fn container(path: &Path) -> Result<(), &'static str> {
    use std::io::Read;
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    let length = std::fs::metadata(path).map_err(|_| "unreadable")?.len();
    let mut head = [0u8; 64];
    let mut n = 0;
    let mut f = std::fs::File::open(path).map_err(|_| "unreadable")?;
    while n < head.len() {
        match f.read(&mut head[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(_) => return Err("unreadable"),
        }
    }
    // N3 (the counter-check): four bytes are no container. An MP4's first box is its `ftyp`, whose size (big-endian, 16
    // or more, a whole number of brands, within the file) holds it and whose major brand is an MP4's; a WebM starts with
    // EBML's header and says it is one (DocType "webm"). A RIFF file (WAV, AVI) that carries "ftyp" where its size is
    // is neither.
    let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
    let mp4 = n >= 16
        && &head[4..8] == b"ftyp"
        && size >= 16
        && size % 4 == 0
        && u64::from(size) <= length
        && MP4_BRANDS.iter().any(|b| &head[8..12] == *b);
    let webm = n >= 4 && head[..4] == [0x1A, 0x45, 0xDF, 0xA3] && head[..n].windows(7).any(|w| w == b"\x42\x82\x84webm");
    match ext.as_deref() {
        Some("mp4" | "m4v") if mp4 => Ok(()),
        Some("webm") if webm => Ok(()),
        _ => Err("not an MP4 or WebM file"),
    }
}

/// Only audio elements may additionally play canonical little-endian PCM WAV.
/// Check the declared sample layout and both chunk lengths before decoding.
fn audio_container(path: &Path) -> Result<(), &'static str> {
    use std::io::Read;
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("wav")) {
        return container(path);
    }
    let mut file = std::fs::File::open(path).map_err(|_| "unreadable")?;
    let length = file.metadata().map_err(|_| "unreadable")?.len();
    let mut h = [0; 44];
    file.read_exact(&mut h).map_err(|_| "missing WAV header")?;
    if valid_pcm(&h, length) { Ok(()) } else { Err("invalid or unsupported PCM WAV") }
}

fn valid_pcm(h: &[u8; 44], length: u64) -> bool {
    let word = |i: usize| u16::from_le_bytes([h[i], h[i + 1]]) as u32;
    let dword = |i: usize| u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
    let (channels, rate, stride, bits, size) = (word(22), dword(24), word(32), word(34), dword(40));
    &h[..4] == b"RIFF" && u64::from(dword(4)) + 8 == length && &h[8..16] == b"WAVEfmt "
        && dword(16) == 16 && word(20) == 1 && matches!(channels, 1 | 2) && matches!(bits, 8 | 16 | 24 | 32)
        && (8000..=192000).contains(&rate) && stride == channels * (bits / 8) && dword(28) == rate * stride
        && &h[36..40] == b"data" && size > 0 && size % stride == 0 && u64::from(size) + 44 == length
}

/// The major brands of the MP4 files a video may be (ISO base media, MP4 and its H.264, DASH and Apple's M4V).
const MP4_BRANDS: [&[u8; 4]; 14] =
    [b"isom", b"iso2", b"iso3", b"iso4", b"iso5", b"iso6", b"iso8", b"mp41", b"mp42", b"avc1", b"M4V ", b"dash", b"mmp4", b"msnv"];

/// Each video's texture key its own (the video audit's M2: a key by node index was shared after the page's tree changed).
static NEXT_KEY: AtomicU64 = AtomicU64::new(1);

/// Native audio controls operate on the platform player. Times in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AudioCommand {
    Play,
    Pause,
    Seek(f64),
    Muted(bool),
    Volume(f64),
    Rate(f64),
    /// Its picture over the whole screen, or back in its page.
    FullScreen,
}

/// A media player, opened by the host. Times in seconds.
pub trait VideoPlayer {
    fn audio_command(&mut self, _command: AudioCommand) -> bool { false }
    fn playback_rate(&self) -> f64 { 1.0 }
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
    /// The picture to show now as its decoder keeps it, with its number and the size it is shown at (the media core's
    /// players, media/film.rs): `read_frame` is then not asked.
    fn picture(&mut self) -> Option<(u64, std::sync::Arc<dyn crate::media::player::Picture>, (u32, u32))> {
        None
    }
    /// Whether it says itself when there is something to draw (`due`, and the host's loop woken): the window is then
    /// not drawn at each beat of the screen while it plays.
    fn wakes(&self) -> bool {
        false
    }
    /// How long until there is another picture than the one numbered `drawn`.
    fn due(&self, _drawn: u64) -> Option<Duration> {
        None
    }
}

/// The largest picture a video is drawn from (Chromium's media limits: 16384 a side; 8K's pixels): a player that
/// gives a larger one, or one its pixels do not fill, is not drawn from.
pub fn fits(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && width <= 16384 && height <= 16384 && u64::from(width) * u64::from(height) <= 1 << 25
}

/// What the view keeps of a video.
pub(crate) struct Video {
    /// The address it was opened for (MEDIA's): another one makes another video.
    pub(crate) address: String,
    pub(crate) audio: bool,
    panel: AudioPanel,
    rates_open: bool,
    player: Option<Box<dyn VideoPlayer>>,
    /// Its place in the process's cap and budget while its player is open.
    slot: Option<Slot>,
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
    /// The page's element that owns its player (the player's number: `media::element`). None: the view's own.
    pub(crate) element: Option<u32>,
    /// The number of the picture drawn, and whether it is near enough the view for its pictures to be asked for.
    drawn: u64,
    natural: (u32, u32),
    pub(crate) near: bool,
    /// Where its controls were last drawn, and when the pointer last moved over them.
    buttons: Buttons,
    pointed_at: Option<Instant>,
}

/// A video's controls as they were last drawn: the middle of each button, the time line.
#[derive(Clone, Copy, Default)]
struct Buttons {
    bounds: Rect,
    row: f32,
    volume: f32,
    fullscreen: Option<f32>,
    line: Rect,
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
/// How long the controls stay over a video that plays once the pointer stopped (Chromium's 3 s).
const CONTROLS_STAY: Duration = Duration::from_secs(3);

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
    pub(crate) fn new(player: Option<Box<dyn VideoPlayer>>, address: &str, slot: Option<Slot>) -> Video {
        // (No place held without a player.)
        let slot = if player.is_some() { slot } else { None };
        Video {
            address: address.to_string(),
            audio: false,
            panel: AudioPanel::default(),
            rates_open: false,
            player,
            slot,
            opened_at: Instant::now(),
            rgba: Vec::new(),
            texture: 0,
            key: format!("video:{}", NEXT_KEY.fetch_add(1, Ordering::Relaxed)),
            width: 0,
            height: 0,
            sized: false,
            played: false,
            opacity: 0.0,
            painted_at: None,
            element: None,
            drawn: 0,
            natural: (0, 0),
            near: true,
            buttons: Buttons::default(),
            pointed_at: None,
        }
    }

    /// Its size once its metadata is in, the first time (then None).
    pub(crate) fn metadata(&mut self) -> Option<(u32, u32)> {
        if self.sized && !self.player.as_ref().is_some_and(|p| p.wakes()) {
            return None;
        }
        let size = self.player.as_ref()?.video_size().filter(|&(w, h)| fits(w, h))?;
        // (Again when it changes: a stream that goes to another definition.)
        let first = !std::mem::replace(&mut self.sized, true) || self.natural != size;
        self.natural = size;
        first.then_some(size)
    }

    /// Its new picture, if any, uploaded; true when it started playing (its poster then gives way).
    pub(crate) fn take_frame(&mut self, host: &mut dyn Host) -> bool {
        let Some(player) = self.player.as_mut() else { return false };
        if player.wakes() {
            return self.take_picture(host);
        }
        let Some((w, h)) = player.read_frame(&mut self.rgba) else {
            // (Its texture went with the graphics device, `forget_graphics`: the last picture again.)
            let (w, h) = (self.width, self.height);
            if self.texture == 0 && w > 0 && h > 0 && self.rgba.len() >= w as usize * h as usize * 4 {
                self.texture = host.replace_texture(&self.key, w, h, &self.rgba[..w as usize * h as usize * 4]);
            }
            return false;
        };
        // A picture its size does not describe (a player that lied) is not drawn.
        if !fits(w, h) || self.rgba.len() < w as usize * h as usize * 4 {
            return false;
        }
        // A picture of another size (a stream that changes its resolution): the budget counted again, or it is let go.
        if (w, h) != (self.width, self.height) && !self.slot.as_mut().is_some_and(|s| s.reserve(u64::from(w) * u64::from(h) * 4)) {
            self.close();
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

    /// `take_frame`, of a player whose pictures stay in their decoder's surfaces.
    fn take_picture(&mut self, host: &mut dyn Host) -> bool {
        let Some(player) = self.player.as_mut() else { return false };
        let Some((serial, picture, (w, h))) = player.picture() else { return false };
        let playing = !player.paused() && !self.played;
        self.played |= playing;
        if serial == self.drawn && self.texture != 0 || !fits(w, h) {
            return playing;
        }
        if (w, h) != (self.width, self.height) && !self.slot.as_mut().is_some_and(|s| s.reserve(u64::from(w) * u64::from(h) * 4)) {
            self.close();
            return false;
        }
        self.texture = host.picture_texture(&self.key, &*picture);
        (self.width, self.height, self.drawn) = (w, h, serial);
        playing
    }

    /// When there is something of it to draw, when its player says so.
    pub(crate) fn wake_at(&self) -> Option<Instant> {
        let player = self.player.as_ref().filter(|p| self.near && p.wakes())?;
        let now = Instant::now();
        // (Already due: a moment before the one the host's loop compares it to, which it took earlier than this one. An
        // instant of now was always just ahead of the loop's: it waited, and drew six pictures a second out of thirty.)
        let past = now.checked_sub(Duration::from_secs(1)).unwrap_or(now);
        if !self.audio && player.video_size().is_some_and(|size| size != self.natural) {
            return Some(past);
        }
        // (Its time line goes on, four times a second, while its controls are seen.)
        let line = (!player.paused() && (self.audio || self.opacity > 0.0)).then_some(self.painted_at).flatten();
        let hide = self.pointed_at.filter(|_| !self.audio && !player.paused()).map(|at| at + CONTROLS_STAY);
        let next = if self.audio { None } else { player.due(self.drawn) };
        let next = next.map(|d| if d.is_zero() { past } else { now + d });
        [next, line.map(|at| at + Duration::from_millis(250)), hide.filter(|at| *at > now)].into_iter().flatten().min()
    }
}

/// The view's videos after its tree changed (`View::rebase`): each kept at its node's new place, those whose node went
/// returned apart, for their textures to be given back at the next frame (M2).
pub(crate) fn rebase_videos(videos: std::collections::HashMap<usize, Video>, new_place: &dyn Fn(usize) -> Option<usize>) -> (std::collections::HashMap<usize, Video>, Vec<Video>) {
    let (mut kept, mut gone) = (std::collections::HashMap::new(), Vec::new());
    for (old, v) in videos {
        match new_place(old) {
            Some(place) => {
                kept.insert(place, v);
            }
            None => gone.push(v),
        }
    }
    (kept, gone)
}

impl Video {
    /// Lets its player go (its poster shown from now on, its picture's texture kept until `forget`).
    pub(crate) fn close(&mut self) {
        self.player = None;
        self.slot = None;
        self.rgba = Vec::new();
    }

    /// Its pictures `bytes` from now on, within the process's budget: false when they would go beyond it.
    pub(crate) fn reserve(&mut self, bytes: u64) -> bool {
        self.slot.as_mut().is_some_and(|s| s.reserve(bytes))
    }

    /// Its picture's texture went with the graphics device: made again from its player when it is drawn.
    pub(crate) fn forget_graphics(&mut self) {
        self.texture = 0;
    }

    /// Lets it go: its player closed, its picture's texture given back to the host.
    pub(crate) fn forget(mut self, host: &mut dyn Host) {
        self.close();
        if self.texture != 0 {
            host.forget_texture(&self.key);
        }
    }

    /// Whether its player neither failed nor gave metadata in the time the window waits (a source that never answers,
    /// F5): it is let go then.
    pub(crate) fn stalled(&self) -> bool {
        self.player.as_ref().is_some_and(|p| !p.failed() && self.waiting(p.as_ref()) && self.opened_at.elapsed() >= loading_wait())
    }

    fn waiting(&self, player: &dyn VideoPlayer) -> bool {
        if self.audio { !player.duration().is_finite() } else { player.video_size().is_none() }
    }

    /// Wait for audio metadata or the first video picture, up to the configured timeout.
    pub(crate) fn loading(&self) -> bool {
        self.player.as_ref().is_some_and(|p| !p.failed() && self.texture == 0 && (!self.audio || self.waiting(p.as_ref())) && self.opened_at.elapsed() < loading_wait())
    }

    /// Whether it plays, its picture or its sound.
    pub(crate) fn playing(&self) -> bool {
        self.player.as_ref().is_some_and(|p| !p.paused())
    }

    /// Whether it keeps the window drawing: playing, or loading.
    pub(crate) fn animating(&self) -> bool {
        match &self.player {
            Some(p) if p.wakes() => self.near && self.painted_at.is_some() && self.opacity != self.shown_target(),
            _ => self.loading() || self.player.as_ref().is_some_and(|p| !p.paused()),
        }
    }

    /// The controls' opacity once they stand: seen while it is paused, and for three seconds after the pointer moved
    /// over it.
    fn shown_target(&self) -> f32 {
        let paused = self.player.as_ref().is_some_and(|p| p.paused());
        if paused || self.pointed_at.is_some_and(|at| at.elapsed() < CONTROLS_STAY) { 1.0 } else { 0.0 }
    }

    /// Its picture (in `content`, as `object-fit: contain`) unless its poster stands for it, and its controls when it has
    /// them (the C# `PaintMedia`, at rest).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint(&mut self, host: &mut dyn Host, list: &mut DrawList, media: &MediaSpec, has_poster: bool, content: Rect, scale: f32, time_font: Option<(&str, &crate::truetype::TrueType)>) {
        if self.texture != 0 && (self.played || !has_poster) && self.width > 0 && self.height > 0 {
            let (size, position) = media.fit.as_ref().map_or(("contain", "50% 50%"), |f| (&f.0, &f.1));
            // (Its size as shown, which its pixels' shape may make another than its picture's.)
            let shown = if self.natural.0 > 0 && self.natural.1 > 0 { self.natural } else { (self.width, self.height) };
            if let Some((r, uv)) = placed(size, position, content, shown) {
                list.image(self.texture, r, uv, 0xFFFF_FFFF);
            }
        }
        if !media.controls || self.player.is_none() {
            return;
        }
        self.fade();
        if self.opacity > 0.0 {
            self.paint_controls(host, list, media, content, scale, time_font);
        }
    }

    // The controls' opacity eased toward its target since the last frame.
    fn fade(&mut self) {
        let now = Instant::now();
        let elapsed = self.painted_at.map_or(1.0, |at| now.duration_since(at).as_secs_f32());
        self.painted_at = Some(now);
        let target = self.shown_target();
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
        self.buttons = Buttons { bounds: r, row, volume: volume_x, fullscreen: fullscreen.map(|f| right - f), line };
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

// Chromium's single-row audio bar. Share the last painted geometry with
// pointer input, including a CSS width, page scroll and the control's insets.
#[derive(Clone, Copy, Default)]
struct AudioPanel {
    bounds: Rect,
    play: f32,
    time: Option<f32>,
    track: Rect,
    volume: Option<f32>,
    speed: Option<f32>,
}

const RATES: [f64; 4] = [0.5, 1.0, 1.5, 2.0];
const RATE_LABELS: [&str; 4] = ["0.5x", "1x", "1.5x", "2x"];

impl AudioPanel {
    fn new(bounds: Rect, show_speed: bool, time_width: f32) -> Self {
        let centre = bounds.y + bounds.h / 2.0;
        let play = bounds.x + (bounds.w / 2.0).min(26.0);
        let speed = (show_speed && bounds.w >= 200.0).then_some(bounds.right() - 26.0);
        let volume = (bounds.w >= 105.0).then_some(speed.map_or(bounds.right() - 26.0, |x| x - 32.0));
        let end = volume.map_or(bounds.right() - 16.0, |x| x - 32.0);
        let time = (end - bounds.x >= time_width + 92.0).then_some(bounds.x + 47.0);
        let start = time.map_or(play + 24.0, |x| x + time_width + 16.0);
        let track = Rect::new(start, centre - 2.0, (end - start).max(0.0), 4.0);
        Self { bounds, play, time, track, volume, speed }
    }

    fn rate_cell(&self) -> f32 {
        (self.bounds.w - 48.0) / RATES.len() as f32
    }
}

impl Video {
    /// The pointer moved over it: its controls are seen again.
    pub(crate) fn pointed(&mut self) {
        self.pointed_at = Some(Instant::now());
    }

    /// A press on a video that has controls: on one of them, or on its picture, which plays or pauses it (Chromium's).
    fn video_click(&mut self, x: f32, y: f32) {
        self.pointed();
        let b = self.buttons;
        let Some(player) = self.player.as_deref().filter(|p| !p.failed()) else { return };
        if !b.bounds.contains(x, y) {
            return;
        }
        let on = |cx: f32| (x - cx).abs() <= BUTTON_STEP / 2.0 && (y - b.row).abs() <= BUTTON_STEP / 2.0;
        let command = if (y - (b.line.y + b.line.h / 2.0)).abs() <= 8.0 && b.line.w > 0.0 {
            let duration = player.duration();
            if !duration.is_finite() {
                return;
            }
            AudioCommand::Seek(duration * f64::from(((x - b.line.x) / b.line.w).clamp(0.0, 1.0)))
        } else if on(b.volume) {
            AudioCommand::Muted(!player.muted())
        } else if b.fullscreen.is_some_and(on) {
            AudioCommand::FullScreen
        } else if player.paused() {
            AudioCommand::Play
        } else {
            AudioCommand::Pause
        };
        self.send_audio(command);
    }

    fn ready_audio(&self) -> Option<&dyn VideoPlayer> {
        self.player.as_deref().filter(|p| (self.audio || p.wakes()) && !p.failed() && p.duration().is_finite() && p.duration() > 0.0)
    }

    fn send_audio(&mut self, command: AudioCommand) {
        if let Some(player) = self.player.as_mut() {
            player.audio_command(command);
        }
    }

    pub(crate) fn audio_click(&mut self, x: f32, y: f32) {
        if !self.audio {
            return self.video_click(x, y);
        }
        let panel = self.panel;
        let Some(player) = self.ready_audio() else { return };
        if !panel.bounds.contains(x, y) {
            return;
        }
        if panel.speed.is_some_and(|cx| (x - cx).abs() <= 16.0) {
            self.rates_open = !self.rates_open;
        } else if self.rates_open {
            let i = ((x - panel.bounds.x) / panel.rate_cell()) as usize;
            if let Some(rate) = RATES.get(i) {
                self.send_audio(AudioCommand::Rate(*rate));
            }
            self.rates_open = false;
        } else if (x - panel.play).abs() <= 20.0 {
            self.send_audio(if player.paused() { AudioCommand::Play } else { AudioCommand::Pause });
        } else if panel.volume.is_some_and(|cx| (x - cx).abs() <= 16.0) {
            self.send_audio(AudioCommand::Muted(!player.muted()));
        } else if panel.track.w > 0.0 && x >= panel.track.x - 6.0 && x <= panel.track.right() + 6.0 {
            let fraction = ((x - panel.track.x) / panel.track.w).clamp(0.0, 1.0);
            self.send_audio(AudioCommand::Seek(player.duration() * f64::from(fraction)));
        }
    }

    pub(crate) fn audio_key(&mut self, key: i32, pressed: bool) -> bool {
        use crate::input::keys::*;
        use AudioCommand::*;
        let Some(player) = self.ready_audio() else { return false };
        let duration = player.duration();
        let command = match key {
            SPACE | ENTER | KP_ENTER if pressed => if player.paused() { Play } else { Pause },
            77 if pressed => Muted(!player.muted()), // M
            LEFT | RIGHT => Seek((player.current_time() + if key == LEFT { -5.0 } else { 5.0 }).clamp(0.0, duration)),
            HOME => Seek(0.0),
            END => Seek(duration),
            UP | DOWN => Volume((player.volume() + if key == UP { 0.05 } else { -0.05 }).clamp(0.0, 1.0)),
            44 | 46 if self.panel.speed.is_some() => { // comma / period
                Rate((player.playback_rate() + if key == 44 { -0.25 } else { 0.25 }).clamp(0.25, 4.0))
            }
            ESCAPE if self.rates_open => {
                self.rates_open = false;
                return true;
            }
            _ => return false,
        };
        self.rates_open = false;
        self.send_audio(command);
        true
    }
}

/// Render even without a source or a decoder. Disabled controls do not
/// allocate a player or synthesize progress.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_audio(
    host: &mut dyn Host, list: &mut DrawList, mut video: Option<&mut Video>, r: Rect, scale: f32,
    font: Option<(&str, &crate::truetype::TrueType)>, dark: bool, speed: bool, focused: bool,
) {
    let (background, ink) = if dark { (0x38393AFF, 0xFFFFFFFF) } else { (0xF1F3F4FF, 0x000000FF) };
    let player = video.as_deref().and_then(Video::ready_audio);
    let (at, duration) = player.map_or((0.0, 0.0), |p| (p.current_time().max(0.0), p.duration()));
    let time = format!("{} / {}", clock(at), clock(duration));
    let time_width = 66.0 + 8.0 * time.len().saturating_sub(11) as f32;
    let panel = AudioPanel::new(r, speed, time_width);
    let row = r.y + r.h / 2.0;
    let controls = if player.is_some() { ink } else { faded(ink, 0.3) };
    let rates_open = focused && panel.speed.is_some() && video.as_deref().is_some_and(|v| v.rates_open);
    list.push_clip(r);
    list.rect(r, background, r.w.min(r.h) / 2.0, None);
    if let Some(x) = panel.speed {
        sized_icon(host, list, MENU_ICON, x, row, scale, ink, 20.0);
    }
    if rates_open && let Some((file, face)) = font {
        let cell = panel.rate_cell();
        for (i, label) in RATE_LABELS.iter().enumerate() {
            let x = r.x + (i as f32 + 0.5) * cell;
            if player.is_some_and(|p| p.playback_rate() == RATES[i]) {
                list.rect(Rect::new(x - cell / 2.0 + 4.0, row - 15.0, cell - 8.0, 30.0), faded(ink, 0.16), 15.0, None);
            }
            text(host, list, file, face, label, x - 3.5 * label.len() as f32, row, ink);
        }
    } else {
        let play = if player.is_some_and(|p| !p.paused()) { PAUSE_ICON } else { PLAY_ICON };
        sized_icon(host, list, play, panel.play, row, scale, controls, 20.0);
        if let Some((file, face)) = font && let Some(x) = panel.time {
            text(host, list, file, face, &time, x, row, faded(ink, 0.87));
        }
        if !panel.track.is_empty() {
            list.rect(panel.track, faded(ink, 0.2), 2.0, None);
            if player.is_some() {
                let width = panel.track.w * (at / duration).clamp(0.0, 1.0) as f32;
                list.rect(Rect { w: width, ..panel.track }, ink, 2.0, None);
                list.rect(Rect::new(panel.track.x + width - 5.0, row - 5.0, 10.0, 10.0), ink, 5.0, None);
            }
        }
        if let Some(x) = panel.volume {
            let muted = player.is_some_and(|p| p.muted() || p.volume() == 0.0);
            sized_icon(host, list, if muted { VOLUME_OFF_ICON } else { VOLUME_UP_ICON }, x, row, scale, controls, 20.0);
        }
    }
    list.pop_clip();
    if let Some(video) = video.as_mut() {
        video.panel = panel;
        video.rates_open = rates_open;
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
    sized_icon(host, list, path, x, y, scale, rgba, ICON_SIZE);
}

#[allow(clippy::too_many_arguments)]
fn sized_icon(host: &mut dyn Host, list: &mut DrawList, path: &str, x: f32, y: f32, scale: f32, rgba: u32, size: f32) {
    let pixels = (f64::from(size * scale.max(1.0))).round_ties_even() as u32;
    let key = format!("video-icon:{pixels}:{path}");
    let texture = host.texture(&key, pixels, pixels, &mut || {
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\"><path fill=\"#fff\" d=\"{path}\"/></svg>"
        );
        crate::svg::render(&svg, pixels, pixels).unwrap_or_else(|| vec![0; (pixels * pixels * 4) as usize])
    });
    if texture != 0 {
        list.image(texture, Rect::new(x - size / 2.0, y - size / 2.0, size, size), Rect::new(0.0, 0.0, 1.0, 1.0), rgba);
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

/// A video's box sized by its metadata where the page left its width or height to it: its pictures' size is its natural
/// size, and their ratio its own unless the page gives one or contains its size. Returns the core style fields changed.
pub(crate) fn size_by_metadata(node: &mut crate::page::Node, media: &MediaSpec, (w, h): (u32, u32)) -> u32 {
    use crate::style::field;
    if !media.auto_width && !media.auto_height || w == 0 || h == 0 {
        return 0;
    }
    let (w, h) = (f64::from(w), f64::from(h));
    node.natural = Some(Box::new((w, h)));
    if node.style.aspect_ratio() <= 0.0 && !node.style.size_contained() {
        node.style.set_f64(64, -(w / h));
    }
    field::CONTENT | field::ASPECT_RATIO
}

/// Where a picture of this size goes in its box (`object-fit`, `object-position`), and what of it shows there: what is
/// past the box is not drawn.
fn placed(size: &str, position: &str, content: Rect, (w, h): (u32, u32)) -> Option<(Rect, Rect)> {
    let (w, h) = crate::paint::image_size(size, content, w as f32, h as f32);
    let (x, y) = crate::paint::image_position(position, content, w, h);
    let (x0, y0, x1, y1) = (x.max(content.x), y.max(content.y), (x + w).min(content.x + content.w), (y + h).min(content.y + content.h));
    (x1 > x0 && y1 > y0).then(|| (Rect::new(x0, y0, x1 - x0, y1 - y0), Rect::new((x0 - x) / w, (y0 - y) / h, (x1 - x0) / w, (y1 - y0) / h)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_keeps_to_its_box() {
        let all = Rect::new(0.0, 0.0, 1.0, 1.0);
        let content = Rect::new(20.0, 80.0, 400.0, 200.0);
        assert_eq!(placed("contain", "50% 50%", content, (640, 320)), Some((content, all)));
        assert_eq!(placed("contain", "50% 50%", content, (320, 320)), Some((Rect::new(120.0, 80.0, 200.0, 200.0), all)));
        assert_eq!(placed("cover", "50% 50%", content, (320, 320)), Some((content, Rect::new(0.0, 0.25, 1.0, 0.5))));
        assert_eq!(placed("contain", "50% 50%", Rect::new(0.0, 0.0, 0.0, 0.0), (320, 320)), None);
    }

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

#[cfg(test)]
mod gate_tests {
    use super::*;

    #[test]
    fn audio_rejects_malformed_pcm_and_off_site_addresses() {
        let h = *b"RIFF\x24\x7d\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\0\x7d\0\0";
        assert!(valid_pcm(&h, 32_044));
        assert!(!valid_pcm(&h, 32_043));
        for i in [0, 4, 8, 12, 16, 20, 22, 24, 28, 32, 34, 36, 40] {
            let mut bad = h;
            bad[i] ^= 0x7f;
            assert!(!valid_pcm(&bad, 32_044), "header offset {i}");
        }
        for bad in ["https://example.com/song.wav", "file:///temp/song.wav", "//host/share/song.wav", "song.wav"] {
            assert!(local_audio_file(bad).is_err());
            assert!(playable_audio(bad, "").is_err());
        }
    }

    #[test]
    fn audio_without_a_source_paints_a_disabled_bar_in_both_schemes() {
        let rect = Rect::new(41.0, 542.0, 300.0, 54.0);
        for (dark, background, icon) in [(true, 0x38393AFF, 0xFFFFFF4C), (false, 0xF1F3F4FF, 0x0000004C)] {
            let mut list = DrawList::new();
            paint_audio(&mut NoHost, &mut list, None, rect, 1.0, None, dark, true, false);
            assert_eq!(list.items[0].rect, rect);
            assert_eq!(list.items[0].rgba, background);
            assert_eq!(list.items[0].radius, 27.0);
            assert_eq!(list.items.iter().filter(|i| i.rgba == icon).count(), 2);
            assert!(list.items.iter().any(|i| i.rect == Rect::new(170.0, 567.0, 81.0, 4.0)));
        }
    }

    #[test]
    fn audio_narrow_layout_preserves_play_and_drops_controls_that_do_not_fit() {
        for width in [24.0, 96.0, 160.0, 200.0, 248.0, 300.0, 512.0] {
            let r = Rect::new(17.0, 22.0, width, 54.0);
            let panel = AudioPanel::new(r, true, 66.0);
            assert!(r.contains(panel.play, 32.0));
            if !panel.track.is_empty() {
                assert!(panel.track.x > panel.play && panel.track.right() < r.right());
            }
            assert_eq!(panel.speed.is_some(), width >= 200.0);
            assert!(AudioPanel::new(r, false, 66.0).speed.is_none());
        }
    }

    #[test]
    fn audio_input_uses_the_rendered_panel_and_the_players_clock() {
        use crate::input::keys::*;
        use std::{cell::RefCell, rc::Rc};
        struct Recorder(Rc<RefCell<Vec<AudioCommand>>>);
        impl VideoPlayer for Recorder {
            fn video_size(&self) -> Option<(u32, u32)> { None }
            fn duration(&self) -> f64 { 60.0 }
            fn current_time(&self) -> f64 { 59.0 }
            fn paused(&self) -> bool { true }
            fn muted(&self) -> bool { false }
            fn volume(&self) -> f64 { 1.0 }
            fn failed(&self) -> bool { false }
            fn read_frame(&mut self, _: &mut Vec<u8>) -> Option<(u32, u32)> { panic!("no video frames") }
            fn audio_command(&mut self, command: AudioCommand) -> bool {
                self.0.borrow_mut().push(command);
                true
            }
        }
        let commands = Rc::new(RefCell::new(Vec::new()));
        let mut audio = Video::new(Some(Box::new(Recorder(commands.clone()))), "clip.wav", None);
        audio.audio = true;
        audio.opened_at -= loading_wait();
        assert!(!audio.loading() && !audio.stalled(), "audio does not wait for picture dimensions");
        let rect = Rect::new(41.0, 542.0, 300.0, 54.0);
        paint_audio(&mut NoHost, &mut DrawList::new(), Some(&mut audio), rect, 1.0, None, true, true, true);
        audio.audio_click(67.0, 569.0);
        audio.audio_click(210.5, 569.0);
        audio.audio_click(283.0, 569.0);
        audio.audio_click(315.0, 569.0);
        assert!(audio.rates_open);
        audio.audio_click(202.0, 569.0);
        assert!(!audio.rates_open);
        audio.audio_click(67.0, 60.0);
        assert!(audio.audio_key(RIGHT, true));
        assert!(audio.audio_key(DOWN, true));
        assert!(!audio.audio_key(TAB, true));
        use AudioCommand::*;
        assert_eq!(*commands.borrow(), [Play, Seek(30.0), Muted(true), Rate(1.5), Seek(60.0), Volume(0.95)]);
    }

    const MP4: &[u8] = b"\0\0\0\x18ftypisom\0\0\x02\0isomiso2";
    const WEBM: &[u8] = b"\x1a\x45\xdf\xa3\x9f\x42\x86\x81\x01\x42\x82\x84webm\x42\x87\x81\x04";

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lf-video-gate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::canonicalize(&d).unwrap()
    }

    fn shown(p: &Path) -> String {
        plain(p.to_path_buf()).to_string_lossy().into_owned()
    }

    /// E1, E2, M1: what the gate refuses, and what it lets through.
    #[test]
    fn only_a_local_file_of_the_site_is_played() {
        let site = folder("site");
        let sibling = PathBuf::from(format!("{}-secret", site.display()));
        std::fs::create_dir_all(&sibling).unwrap();
        std::fs::write(site.join("clip.mp4"), MP4).unwrap();
        std::fs::write(sibling.join("clip.mp4"), MP4).unwrap();
        let root = shown(&site);
        let good = shown(&site.join("clip.mp4"));
        assert_eq!(playable(&good, &root).map(|p| shown(&p)), Ok(good.clone()));
        assert!(playable(&good.replace('\\', "/"), &root).is_ok(), "forward slashes");
        let refused = [
            "http://127.0.0.1/clip.mp4".to_string(),
            "https://example.com/clip.mp4".into(),
            "HTTP://EXAMPLE.COM/clip.mp4".into(),
            format!("file:///{}", good.replace('\\', "/")),
            "file://127.0.0.1/D$/clip.mp4".into(),
            "file:////127.0.0.1/D$/clip.mp4".into(),
            r"\\127.0.0.1\D$\clip.mp4".into(),
            format!(r"\\?\{good}"),
            r"\\.\C:\clip.mp4".into(),
            "//127.0.0.1/D$/clip.mp4".into(),
            "data:/../../../../clip.mp4".into(),
            "DATA:x/../clip.mp4".into(),
            "C:..\\clip.mp4".into(),
            "clip.mp4".into(),
            "/clip.mp4".into(),
            format!("{good}:stream"),
            shown(&sibling.join("clip.mp4")),
            format!("{root}\\..\\{}\\clip.mp4", sibling.file_name().unwrap().to_string_lossy()),
            shown(&site.join("missing.mp4")),
            root.clone(),
            String::new(),
            "a\0b".into(),
        ];
        for a in &refused {
            assert!(playable(a, &root).is_err(), "{a} played");
        }
        assert!(playable(&good, &format!("{root}x")).is_err(), "no such folder");
        std::fs::remove_dir_all(&site).ok();
        std::fs::remove_dir_all(&sibling).ok();
    }

    /// M3: MP4 and WebM by their bytes and their extension together.
    #[test]
    fn only_mp4_and_webm_files_are_played() {
        let site = folder("containers");
        let files: [(&str, &[u8], bool); 9] = [
            ("a.mp4", MP4, true),
            ("a.m4v", MP4, true),
            ("a.webm", WEBM, true),
            ("webm.mp4", WEBM, false),
            ("mp4.webm", MP4, false),
            ("a.avi", b"RIFF\x10\0\0\0AVI LIST", false),
            ("avi.mp4", b"RIFF\x10\0\0\0AVI LIST", false),
            ("asf.mp4", b"\x30\x26\xb2\x75\x8e\x66\xcf\x11\xa6\xd9\x00\xaa", false),
            ("html.mp4", b"<!doctype html><p>x", false),
        ];
        for (name, bytes, ok) in files {
            std::fs::write(site.join(name), bytes).unwrap();
            assert_eq!(playable(&shown(&site.join(name)), &shown(&site)).is_ok(), ok, "{name}");
            assert_eq!(local_file(&shown(&site.join(name))).is_ok(), ok, "{name}");
        }
        std::fs::write(site.join("empty.mp4"), b"").unwrap();
        assert!(container(&site.join("empty.mp4")).is_err());
        // N3: what four bytes let through. A RIFF file carrying "ftyp" where its size is (WAV, AVI: Media Foundation read
        // the WAV), an ftyp box larger than its file or of no MP4 brand, a Matroska named .webm: refused.
        let refused: [(&str, &[u8]); 7] = [
            ("wave.mp4", b"RIFF\x18\0\0\0ftypWAVEfmt \x10\0\0\0\x01\0\x01\0"),
            ("riffavi.mp4", b"RIFF\x18\0\0\0ftypAVI LIST\0\0\0\0"),
            ("long.mp4", b"\0\0\x10\0ftypisom\0\0\x02\0isomiso2"),
            ("short.mp4", b"\0\0\0\x08ftypisom\0\0\x02\0isomiso2"),
            ("odd.mp4", b"\0\0\0\x17ftypisom\0\0\x02\0isomiso"),
            ("quicktime.mp4", b"\0\0\0\x14ftypqt  \0\0\x02\0qt  "),
            ("matroska.webm", b"\x1a\x45\xdf\xa3\x9f\x42\x86\x81\x01\x42\x82\x88matroska"),
        ];
        for (name, bytes) in refused {
            std::fs::write(site.join(name), bytes).unwrap();
            assert!(container(&site.join(name)).is_err(), "{name}");
        }
        std::fs::remove_dir_all(&site).ok();
    }

    /// N4: a link's target off the drive (a share, a device, a volume by its name) is refused before it is followed; a
    /// drive's path is not.
    #[test]
    fn a_link_to_a_share_is_never_followed() {
        for off in [r"\\host\share", "//host/share", r"\\?\UNC\host\share", r"\??\UNC\host\share", r"\\.\C:", r"\Device\Mup\host\share"] {
            assert!(leaves_the_drive(Path::new(off)), "{off}");
        }
        // (A volume by its name is a local disk: within-root-unc's check, N2.)
        for on in [r"C:\x", r"\\?\C:\x", r"\??\D:\x", "x", r"..\x", r"\\?\Volume{1}\x"] {
            assert!(!leaves_the_drive(Path::new(on)), "{on}");
        }
        // A site's link to a share, when this machine lets a test make one: refused by the gate (its target read, not
        // followed).
        let site = folder("link");
        let link = site.join("share");
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(r"\\127.0.0.1\C$", &link).is_ok();
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink("//127.0.0.1/C$", &link).is_ok();
        if made {
            let through = link.join("clip.mp4");
            assert!(playable(&shown(&through), &shown(&site)).is_err());
            assert_eq!(no_link_off_the_drive(&through), Err("a link to a share or a device"));
            // Each call refuses by the walk, not later by a file the share does not have (the short check's mutants): the
            // address's (canonical_file) and the folder's (playable's root).
            assert_eq!(local_file(&shown(&through)), Err("a link to a share or a device"));
            let clip = site.join("clip.mp4");
            std::fs::write(&clip, b"\0\0\0\x18ftypmp42").unwrap();
            assert_eq!(playable(&shown(&clip), &shown(&link)), Err("a link to a share or a device"));
        } else {
            eprintln!("no symbolic link on this machine: the walk's link part skipped");
        }
        std::fs::remove_dir_all(&site).ok();
    }

    /// The address and the folder as the page's compiler and the host give them (`site::resolve`, `site_root`: Windows'
    /// form, `\tmp\site\clip.mp4` off Windows): the site's clip plays, on every system; one of a sibling does not.
    #[test]
    fn the_compilers_address_and_folder_play() {
        let base = folder("compiled");
        let site = base.join("site");
        std::fs::create_dir_all(&site).unwrap();
        std::fs::create_dir_all(base.join("site2")).unwrap();
        std::fs::write(site.join("clip.mp4"), MP4).unwrap();
        std::fs::write(base.join("site2").join("clip.mp4"), MP4).unwrap();
        let root = crate::files::site_root(&shown(&site)).unwrap();
        let address = lilyframe_compiler::site::resolve(&root, &root, "clip.mp4").unwrap();
        assert_eq!(playable(&address, &root).map(|p| shown(&p)), Ok(shown(&site.join("clip.mp4"))), "{address} in {root}");
        let sibling = lilyframe_compiler::site::full_path(&shown(&base.join("site2").join("clip.mp4")));
        assert_eq!(playable(&sibling, &root), Err("outside the site"), "{sibling}");
        std::fs::remove_dir_all(&base).ok();
    }

    /// Off Windows, the gate on the system's paths: the site's clip plays, and through `..` that the system resolves
    /// back into the site; a sibling whose name starts as the site's, a link of the site leading out (to a folder, to a
    /// file), `..` out of it, the root itself, a relative path, another case (on Linux, where it is another folder) do
    /// not. A `\` is a separator (the compiler's form): `x\..\site` names `x/../site`.
    #[cfg(unix)]
    #[test]
    fn off_windows_the_gate_reads_paths_as_the_system_does() {
        let base = folder("unix");
        let site = base.join("site");
        let dirs = [site.clone(), base.join("site2"), base.join("secret")];
        for dir in &dirs {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("clip.mp4"), MP4).unwrap();
        }
        let root = shown(&site);
        let clip = Ok(shown(&site.join("clip.mp4")));
        assert_eq!(playable(&shown(&site.join("clip.mp4")), &root).map(|p| shown(&p)), clip);
        assert_eq!(playable(&format!("{root}/../site/clip.mp4"), &root).map(|p| shown(&p)), clip, "back inside by ..");
        let through_x = |to: &str| format!("{}/x\\..\\{to}/clip.mp4", shown(&base));
        assert_eq!(playable(&through_x("site"), &root), Err("no such file"), "x/../site, x not there");
        std::fs::create_dir_all(base.join("x")).unwrap();
        assert_eq!(playable(&through_x("site"), &root).map(|p| shown(&p)), clip, "x/../site");
        assert_eq!(playable(&through_x("secret"), &root), Err("outside the site"), "x/../secret");
        assert_eq!(playable(&shown(&base.join("site2").join("clip.mp4")), &root), Err("outside the site"), "the root's prefix");
        assert_eq!(playable(&format!("{root}/../secret/clip.mp4"), &root), Err("outside the site"), "out by ..");
        assert!(playable(&root, &root).is_err(), "the root itself");
        assert_eq!(playable("site/clip.mp4", &root), Err("not an absolute local path"));
        if std::os::unix::fs::symlink(base.join("secret"), site.join("out")).is_ok() {
            assert_eq!(playable(&format!("{root}/out/clip.mp4"), &root), Err("outside the site"), "through a link leading out");
        }
        if std::os::unix::fs::symlink(base.join("secret").join("clip.mp4"), site.join("far.mp4")).is_ok() {
            assert_eq!(playable(&format!("{root}/far.mp4"), &root), Err("outside the site"), "a link to a file outside");
        }
        // Another case: another folder on Linux (on macOS, by default, the same one).
        if cfg!(target_os = "linux") {
            let other = base.join("Site");
            std::fs::create_dir_all(&other).unwrap();
            std::fs::write(other.join("clip.mp4"), MP4).unwrap();
            assert_eq!(playable(&shown(&other.join("clip.mp4")), &root), Err("outside the site"), "Site beside site");
        }
        std::fs::remove_dir_all(&base).ok();
    }

    /// N1-bis: a drive's root, in any form, is no folder to play from; a sibling whose name starts as the root's is
    /// outside it (trust's within_root).
    #[test]
    #[cfg_attr(not(windows), ignore = "a drive's root in its Windows forms (D:\\\\, D:/\\, ...); no drive letters elsewhere")]
    fn a_drives_root_is_no_site() {
        let site = folder("drive-root");
        let clip = site.join("clip.mp4");
        std::fs::write(&clip, b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom").unwrap();
        let drive = &shown(&site)[..2];
        // (A bare "D:\" is no local folder already: refused by its form.)
        for root in ["\\\\", "/\\", "//", "\\/", "\\\\\\"] {
            let root = format!("{drive}{root}");
            assert_eq!(playable(&shown(&clip), &root), Err("a drive's root"), "{root}");
        }
        let sibling = format!("{}x", shown(&site));
        std::fs::create_dir_all(&sibling).unwrap();
        let elsewhere = std::path::Path::new(&sibling).join("clip.mp4");
        std::fs::write(&elsewhere, b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom").unwrap();
        assert_eq!(playable(&shown(&elsewhere), &shown(&site)), Err("outside the site"));
        assert!(playable(&shown(&clip), &shown(&site)).is_ok(), "its own folder's");
        std::fs::remove_dir_all(&site).ok();
        std::fs::remove_dir_all(&sibling).ok();
    }

    /// N4-bis: a chain of links, local ones first, to a share at the end (directories and files), refused before the
    /// system follows it (no share contacted); a loop of links refused, not walked for ever.
    #[test]
    fn a_chain_of_links_to_a_share_is_never_followed() {
        let site = folder("chain");
        #[cfg(windows)]
        let (dir, file) = (
            |t: &str, l: &Path| std::os::windows::fs::symlink_dir(t, l).is_ok(),
            |t: &str, l: &Path| std::os::windows::fs::symlink_file(t, l).is_ok(),
        );
        #[cfg(unix)]
        let (dir, file) = (|t: &str, l: &Path| std::os::unix::fs::symlink(t, l).is_ok(), |t: &str, l: &Path| std::os::unix::fs::symlink(t, l).is_ok());
        let share = if cfg!(windows) { r"\\127.0.0.1\C$" } else { "//127.0.0.1/C$" };
        // A -> B (relative, local) -> the share; f.mp4 -> g.mp4 -> a file of the share.
        if !(dir("B", &site.join("A")) && dir(share, &site.join("B"))) {
            eprintln!("no symbolic link on this machine: skipped");
            std::fs::remove_dir_all(&site).ok();
            return;
        }
        let started = Instant::now();
        let through = site.join("A").join("clip.mp4");
        assert_eq!(no_link_off_the_drive(&through), Err("a link to a share or a device"));
        assert_eq!(playable(&shown(&through), &shown(&site)), Err("a link to a share or a device"));
        let share_file = format!("{share}{}clip.mp4", std::path::MAIN_SEPARATOR);
        assert!(file("g.mp4", &site.join("f.mp4")) && file(&share_file, &site.join("g.mp4")));
        assert_eq!(local_file(&shown(&site.join("f.mp4"))), Err("a link to a share or a device"));
        assert!(started.elapsed() < Duration::from_secs(2), "refused by the walk, not after a share's wait: {:?}", started.elapsed());
        // A loop: refused once it has gone through MAX_LINKS links.
        assert!(dir("L2", &site.join("L1")) && dir("L1", &site.join("L2")));
        assert_eq!(no_link_off_the_drive(&site.join("L1").join("x.mp4")), Err("too many links"));
        std::fs::remove_dir_all(&site).ok();
    }

    /// E3 through the video itself (the short check's mutant): a picture of another size counts its bytes again in
    /// the process's budget (replacing the old size's, not adding to it); one past what is left lets the video go.
    #[test]
    fn a_videos_picture_of_another_size_is_counted_again() {
        let _serial = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
        let player = Sizes(std::cell::Cell::new(0), vec![(100, 100), (200, 100), (4096, 4096)]);
        let mut video = Video::new(Some(Box::new(player)), "clip", Slot::acquire());
        let bytes = |v: &Video| v.slot.as_ref().map(|s| s.bytes);
        let mut host = NoHost;
        video.take_frame(&mut host);
        assert_eq!(bytes(&video), Some(100 * 100 * 4));
        video.take_frame(&mut host);
        assert_eq!(bytes(&video), Some(200 * 100 * 4), "the new size's bytes, not both");
        // The rest of the budget held elsewhere: a 4096 by 4096 picture does not fit, the video is let go.
        let mut other = Slot::acquire().unwrap();
        assert!(other.reserve(PICTURE_BUDGET - 4096 * 4096 * 4 + 1));
        video.take_frame(&mut host);
        assert!(video.player.is_none() && video.slot.is_none(), "past the budget: let go");
        drop(other);
    }

    /// A player that gives a picture of each of its sizes in turn.
    struct Sizes(std::cell::Cell<usize>, Vec<(u32, u32)>);

    impl VideoPlayer for Sizes {
        fn video_size(&self) -> Option<(u32, u32)> {
            self.1.first().copied()
        }
        fn duration(&self) -> f64 {
            1.0
        }
        fn current_time(&self) -> f64 {
            0.0
        }
        fn paused(&self) -> bool {
            false
        }
        fn muted(&self) -> bool {
            true
        }
        fn volume(&self) -> f64 {
            0.0
        }
        fn failed(&self) -> bool {
            false
        }
        fn read_frame(&mut self, rgba: &mut Vec<u8>) -> Option<(u32, u32)> {
            let (w, h) = *self.1.get(self.0.get())?;
            self.0.set(self.0.get() + 1);
            rgba.resize(w as usize * h as usize * 4, 255);
            Some((w, h))
        }
    }

    /// A host that makes every texture 1 and has nothing else.
    struct NoHost;

    impl crate::scrollbar::Textures for NoHost {
        fn texture(&mut self, _: &str, _: u32, _: u32, _: &mut dyn FnMut() -> Vec<u8>) -> u32 {
            1
        }
    }

    impl Host for NoHost {
        fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<crate::view::Glyph> {
            None
        }
        fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<crate::view::ImageTexture> {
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

    /// The tests that hold the process's slots, one at a time.
    static SLOTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// N2: the process's players, all views together, within MAX_PLAYERS; a place given back when it is dropped; the
    /// budget counted again as a picture changes size.
    #[test]
    fn the_process_holds_at_most_its_players_and_budget() {
        let _serial = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
        let slots: Vec<Slot> = (0..MAX_PLAYERS).map_while(|_| Slot::acquire()).collect();
        assert_eq!(slots.len(), MAX_PLAYERS);
        assert!(Slot::acquire().is_none(), "one more than the cap");
        drop(slots);
        let (mut a, mut b) = (Slot::acquire().unwrap(), Slot::acquire().unwrap());
        assert!(a.reserve(PICTURE_BUDGET / 2) && b.reserve(PICTURE_BUDGET / 2));
        assert!(!b.reserve(PICTURE_BUDGET / 2 + 1), "past the budget");
        assert!(a.reserve(16) && b.reserve(PICTURE_BUDGET / 2 + 1), "a smaller picture frees room");
    }

    /// M2: a video whose node went in `rebase` comes back apart, for its texture to be given back; the others follow
    /// their nodes.
    #[test]
    fn rebase_returns_the_videos_whose_node_went() {
        let mut videos = std::collections::HashMap::new();
        for (n, address) in [(3, "a"), (7, "b"), (9, "c")] {
            videos.insert(n, Video::new(None, address, None));
        }
        let new_place = std::collections::HashMap::from([(3, 4), (9, 2)]);
        let (kept, gone) = rebase_videos(videos, &|o| new_place.get(&o).copied());
        let mut kept: Vec<(usize, String)> = kept.into_iter().map(|(n, v)| (n, v.address)).collect();
        kept.sort();
        assert_eq!(kept, [(2, "c".to_string()), (4, "a".to_string())]);
        assert_eq!(gone.iter().map(|v| v.address.as_str()).collect::<Vec<_>>(), ["b"]);
    }

    /// M2: each video its own texture key.
    #[test]
    fn every_video_has_a_key_of_its_own() {
        let (a, b) = (Video::new(None, "a", None), Video::new(None, "a", None));
        assert_ne!(a.key, b.key);
    }
}
