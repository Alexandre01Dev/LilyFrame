//! `<video>` as the C# host's LilyFrameView.Media draws it at rest, through a player the host gives (`Host::open_video`):
//! its box sized by its metadata where the page left its size to it, its picture in its content box, its controls
//! (Edge's gradient, timeline, buttons and time) when it asks for them; the window waiting for its first picture.
//! Needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::video::VideoPlayer;
use lilyframe_host::view::{Glyph, Host, ImageTexture, ViewOptions};

/// A player of a 640 by 360 video (or `size`) of 12.5 s, paused at its start, whose picture comes at the second frame.
struct FakePlayer {
    asked: u32,
    size: (u32, u32),
}

impl VideoPlayer for FakePlayer {
    fn video_size(&self) -> Option<(u32, u32)> {
        Some(self.size)
    }
    fn duration(&self) -> f64 {
        12.5
    }
    fn current_time(&self) -> f64 {
        0.0
    }
    fn paused(&self) -> bool {
        true
    }
    fn muted(&self) -> bool {
        false
    }
    fn volume(&self) -> f64 {
        1.0
    }
    fn failed(&self) -> bool {
        false
    }
    fn read_frame(&mut self, rgba: &mut Vec<u8>) -> Option<(u32, u32)> {
        self.asked += 1;
        if self.asked < 2 {
            return None;
        }
        rgba.clear();
        rgba.extend_from_slice(&[255, 0, 0, 255].repeat(4));
        Some((2, 2))
    }
}

#[derive(Default)]
struct FakeHost {
    textures: Vec<String>,
    opened: Vec<String>,
    forgotten: Vec<String>,
    /// The players' size (640 by 360 when none).
    size: Option<(u32, u32)>,
}

impl Textures for FakeHost {
    fn texture(&mut self, key: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        if let Some(i) = self.textures.iter().position(|t| t == key) {
            return 100 + i as u32;
        }
        make();
        self.textures.push(key.to_string());
        100 + self.textures.len() as u32 - 1
    }
    fn forget_texture(&mut self, key: &str) {
        self.forgotten.push(key.to_string());
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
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
    fn open_video(&mut self, address: &str, _: bool, _: bool, _: bool) -> Option<Box<dyn VideoPlayer>> {
        self.opened.push(address.to_string());
        Some(Box::new(FakePlayer { asked: 0, size: self.size.unwrap_or((640, 360)) }))
    }
}

/// An MP4 file's first bytes (its `ftyp` box): what the gate's sniffing looks for.
const MP4: &[u8] = b"\0\0\0\x18ftypisom\0\0\x02\0isomiso2";

/// The process's players are one cap (N2): its tests one at a time.
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn fonts() -> bool {
    std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists()
}

fn site(name: &str, page: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-video-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    std::fs::write(dir.join("clip.mp4"), MP4).unwrap();
    dir
}

/// The site's page, its folder the one its videos play from (as FrogLight's `frame_site`).
fn open(dir: &std::path::Path, w: f64, h: f64) -> lilyframe_host::Opened {
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", w, h, Some(ViewOptions::default())).unwrap();
    opened.view.frame_site = Some(lilyframe_host::frames::FrameSite { root: folder.clone(), directory: folder });
    opened
}

fn frames(opened: &mut lilyframe_host::Opened, host: &mut FakeHost, n: usize) {
    for _ in 0..n {
        let mut list = DrawList::new();
        opened.view.frame(host, &mut list, Rect::new(0.0, 0.0, 1000.0, 800.0), 1.0).expect("a frame");
    }
}

fn texture_of(host: &FakeHost, key: impl Fn(&str) -> bool) -> Option<u32> {
    host.textures.iter().position(|t| key(t)).map(|i| 100 + i as u32)
}

#[test]
fn a_video_is_sized_by_its_metadata_and_drawn_with_its_controls() {
    let _serial = serial();
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-video-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><html><body style='margin:0'><video id=v src=clip.mp4 controls></video><p id=after>after</p></body></html>",
    )
    .unwrap();
    std::fs::write(dir.join("clip.mp4"), MP4).unwrap();
    let mut opened = open(&dir, 1000.0, 800.0);
    let mut host = FakeHost::default();
    let bounds = Rect::new(0.0, 0.0, 1000.0, 800.0);
    // Its player opens once its box is laid out (the first frame lays it out, the second opens it).
    let mut list = DrawList::new();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).expect("a frame");
    assert!(host.opened.is_empty(), "not laid out yet: not opened");
    let mut list = DrawList::new();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).expect("a frame");
    assert_eq!(host.opened.len(), 1, "its player opened once");
    assert!(host.opened[0].ends_with("clip.mp4"), "{:?}", host.opened);
    assert!(opened.view.settling(), "the window waits for its first picture");
    let n = opened.view.page.nodes.iter().position(|n| n.name.as_deref() == Some("v")).expect("the video's node");
    let laid = opened.view.doc.box_of(n).expect("laid out");
    assert_eq!((laid.width, laid.height), (640.0, 360.0), "sized by its metadata (300 by 150 before)");
    // Its picture at the second frame, in its box: placed by the size it is shown at, not by its pixels' (2 by 2).
    let mut list = DrawList::new();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).expect("a second frame");
    assert!(!opened.view.settling(), "its picture is in");
    let picture = texture_of(&host, |k| k.starts_with("video:")).expect("its picture uploaded");
    let item = list.items.iter().find(|i| i.kind == ItemKind::Image && i.texture == picture).expect("its picture drawn");
    assert_eq!(item.rect, Rect::new(0.0, 0.0, 640.0, 360.0));
    // Its controls over it: the gradient over the bottom 124 px, the timeline's track, the buttons, the time.
    let gradient = texture_of(&host, |k| k == "video-controls-gradient").expect("the gradient");
    let g = list.items.iter().find(|i| i.texture == gradient).expect("the gradient drawn");
    assert_eq!(g.rect, Rect::new(0.0, 360.0 - 124.0, 640.0, 124.0));
    let track = list.items.iter().find(|i| i.kind == ItemKind::Rect && i.rgba == 0xFFFF_FFAE).expect("the timeline's track");
    assert_eq!(track.rect, Rect::new(16.0, 336.0, 608.0, 4.0));
    let icons = host.textures.iter().filter(|k| k.starts_with("video-icon:24:")).count();
    assert_eq!(icons, 4, "play, volume, full screen, menu: {:?}", host.textures);
    let glyphs = list.items.iter().filter(|i| i.kind == ItemKind::Glyph && i.rgba == 0xFFFF_FFFF).count();
    assert_eq!(glyphs, "0:00/0:12".len(), "the time, its spaces drawn as none");
    std::fs::remove_dir_all(&dir).ok();
}

/// The video audit's E1, E2, M1, M3 through a page: only a file of its own site, an MP4 or a WebM, reaches the host's
/// player; data: URLs (any case, in `src` or a `<source>`), web addresses, shares, a sibling folder whose name starts
/// as the site's, another container never do.
#[test]
fn a_page_plays_only_a_file_of_its_site() {
    let _serial = serial();
    if !fonts() {
        return;
    }
    let name = format!("lilyframe-host-video-gate-{}", std::process::id());
    let page = format!(
        "<!doctype html><html><body>\
         <video src='data:/../../../../../Windows/x.mp4'></video>\
         <video src='DATA:x/../clip.mp4'></video>\
         <video><source src='data:/../clip.mp4'></video>\
         <video src='../{name}-secret/clip.mp4'></video>\
         <video src='http://127.0.0.1:9/clip.mp4'></video>\
         <video src='//127.0.0.1/D$/clip.mp4'></video>\
         <video src='file:///C:/Windows/clip.mp4'></video>\
         <video src='avi.mp4'></video>\
         <video src='page.mp4'></video>\
         <video><source src='clip.mp4'></video>\
         </body></html>"
    );
    let dir = site("gate", &page);
    let sibling = dir.parent().unwrap().join(format!("{name}-secret"));
    std::fs::create_dir_all(&sibling).unwrap();
    std::fs::write(sibling.join("clip.mp4"), MP4).unwrap();
    std::fs::write(dir.join("avi.mp4"), b"RIFF\x10\0\0\0AVI LIST").unwrap();
    std::fs::write(dir.join("page.mp4"), b"<!doctype html>").unwrap();
    let mut opened = open(&dir, 1000.0, 800.0);
    let mut host = FakeHost::default();
    frames(&mut opened, &mut host, 3);
    assert_eq!(host.opened.len(), 1, "{:?}", host.opened);
    assert!(host.opened[0].ends_with("clip.mp4") && !host.opened[0].contains("secret"), "{:?}", host.opened);
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&sibling).ok();
}

/// E2 through a bundle's MEDIA (read as it is written): a share, the network, a file: URL, a file outside the bundle's
/// folder never reach the host's player; one of its folder does.
#[test]
fn a_forged_bundles_media_never_reaches_the_player() {
    let _serial = serial();
    if !fonts() {
        return;
    }
    let dir = site("forged", "<!doctype html><html><body><video id=v src=clip.mp4></video></body></html>");
    let mut opened = open(&dir, 1000.0, 800.0);
    let n = opened.view.page.nodes.iter().position(|n| n.name.as_deref() == Some("v")).expect("the video's node");
    let outside = std::env::temp_dir().join(format!("lilyframe-host-video-outside-{}.mp4", std::process::id()));
    std::fs::write(&outside, MP4).unwrap();
    let mut host = FakeHost::default();
    for forged in [
        "file://127.0.0.1/D$/clip.mp4".to_string(),
        r"\\127.0.0.1\D$\clip.mp4".into(),
        "http://127.0.0.1:9/clip.mp4".into(),
        "https://example.com/clip.mp4".into(),
        format!("file:///{}", dir.join("clip.mp4").to_string_lossy().replace('\\', "/")),
        outside.to_string_lossy().into_owned(),
    ] {
        opened.view.page.nodes[n].media.as_mut().unwrap().address = forged.clone();
        frames(&mut opened, &mut host, 2);
        assert!(host.opened.is_empty(), "{forged}: {:?}", host.opened);
    }
    // The address changed back to a file of the folder: that one plays.
    opened.view.page.nodes[n].media.as_mut().unwrap().address = dir.join("clip.mp4").to_string_lossy().into_owned();
    frames(&mut opened, &mut host, 2);
    assert_eq!(host.opened.len(), 1);
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_file(&outside).ok();
}

/// E3: a page of a thousand videos opens no more players than the view may hold, near the view only.
#[test]
fn a_thousand_videos_open_at_most_sixteen_players() {
    let _serial = serial();
    if !fonts() {
        return;
    }
    let page = format!("<!doctype html><html><body style='margin:0'>{}</body></html>", "<video src=clip.mp4 width=40 height=30></video>".repeat(1000));
    let dir = site("thousand", &page);
    let mut opened = open(&dir, 1000.0, 800.0);
    let mut host = FakeHost::default();
    frames(&mut opened, &mut host, 4);
    assert!(!host.opened.is_empty() && host.opened.len() <= lilyframe_host::video::MAX_PLAYERS, "{} players", host.opened.len());
    std::fs::remove_dir_all(&dir).ok();
}

/// E3: the videos' pictures within the view's budget: a third 8K video is let go.
#[test]
fn the_videos_pictures_stay_within_the_views_budget() {
    let _serial = serial();
    if !fonts() {
        return;
    }
    let page = "<!doctype html><html><body style='margin:0'><video src=clip.mp4 width=40 height=30></video><video src=clip.mp4 width=40 height=30></video><video src=clip.mp4 width=40 height=30></video></body></html>";
    let dir = site("budget", page);
    let mut opened = open(&dir, 1000.0, 800.0);
    let mut host = FakeHost { size: Some((8192, 4096)), ..FakeHost::default() };
    frames(&mut opened, &mut host, 3);
    assert_eq!(host.opened.len(), 3, "each opened");
    let pictures = host.textures.iter().filter(|k| k.starts_with("video:")).count();
    assert_eq!(pictures, 2, "two 128 MB pictures in 256 MB, the third let go: {:?}", host.textures);
    std::fs::remove_dir_all(&dir).ok();
}

/// M2, F7: a video whose address changes, or whose node stops being a video, is let go and its texture given back;
/// the new one has a key of its own.
#[test]
fn a_video_let_go_gives_its_texture_back() {
    let _serial = serial();
    if !fonts() {
        return;
    }
    let dir = site("forget", "<!doctype html><html><body><video id=v src=clip.mp4></video></body></html>");
    std::fs::write(dir.join("other.mp4"), MP4).unwrap();
    let mut opened = open(&dir, 1000.0, 800.0);
    let n = opened.view.page.nodes.iter().position(|n| n.name.as_deref() == Some("v")).expect("the video's node");
    let mut host = FakeHost::default();
    frames(&mut opened, &mut host, 3);
    let first: Vec<String> = host.textures.iter().filter(|k| k.starts_with("video:")).cloned().collect();
    assert_eq!(first.len(), 1);
    opened.view.page.nodes[n].media.as_mut().unwrap().address = dir.join("other.mp4").to_string_lossy().into_owned();
    frames(&mut opened, &mut host, 3);
    assert_eq!(host.forgotten, first, "the first video's texture given back");
    assert_eq!(host.opened.len(), 2);
    let keys: Vec<&String> = host.textures.iter().filter(|k| k.starts_with("video:")).collect();
    assert_eq!(keys.len(), 2);
    assert_ne!(keys[0], keys[1], "a key of its own");
    opened.view.page.nodes[n].media = None;
    frames(&mut opened, &mut host, 2);
    assert_eq!(host.forgotten.len(), 2, "no longer a video: let go too");
    std::fs::remove_dir_all(&dir).ok();
}

/// N2 (the counter-check): each iframe is a view of its own; thirty iframes of sixteen videos still open at most
/// MAX_PLAYERS players in the process.
#[test]
fn iframes_of_videos_share_the_processs_cap() {
    let _serial = serial();
    if !fonts() {
        return;
    }
    let frame = "<video src=clip.mp4 width=10 height=10></video>".repeat(16).replace('"', "&quot;");
    let page = format!(
        "<!doctype html><html><body style='margin:0'>{}</body></html>",
        format!("<iframe srcdoc=\"{frame}\" style='width:300px;height:40px'></iframe>").repeat(30)
    );
    let dir = site("iframes", &page);
    let mut opened = open(&dir, 1000.0, 800.0);
    let mut host = FakeHost::default();
    frames(&mut opened, &mut host, 6);
    assert!(!host.opened.is_empty(), "the iframes' videos open (the cap, not the gate, holds them)");
    assert!(host.opened.len() <= lilyframe_host::video::MAX_PLAYERS, "{} players for 30 iframes", host.opened.len());
    assert!(lilyframe_host::video::players_open() <= lilyframe_host::video::MAX_PLAYERS);
    drop(opened);
    assert_eq!(lilyframe_host::video::players_open(), 0, "every place given back with its views");
    std::fs::remove_dir_all(&dir).ok();
}

/// E3 (near_view): a video far down the page opens its player only once it is scrolled near the window.
#[test]
fn a_video_opens_when_it_comes_near_the_window() {
    let _serial = serial();
    if !fonts() {
        return;
    }
    let page = "<!doctype html><html><body style='margin:0'><div style='height:6000px'></div><video id=v src=clip.mp4 width=40 height=30></video></body></html>";
    let dir = site("near", page);
    let mut opened = open(&dir, 1000.0, 800.0);
    let mut host = FakeHost::default();
    frames(&mut opened, &mut host, 3);
    assert!(host.opened.is_empty(), "6000 px down: not opened ({:?})", host.opened);
    opened.view.set_scroll_y(5200.0);
    frames(&mut opened, &mut host, 3);
    assert_eq!(host.opened.len(), 1, "scrolled near it: opened");
    std::fs::remove_dir_all(&dir).ok();
}
