//! `<video>` as the C# host's LilyFrameView.Media draws it at rest, through a player the host gives (`Host::open_video`):
//! its box sized by its metadata where the page left its size to it, its picture in its content box, its controls
//! (Edge's gradient, timeline, buttons and time) when it asks for them; the window waiting for its first picture.
//! Needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::video::VideoPlayer;
use lilyframe_host::view::{Glyph, Host, ImageTexture, ViewOptions};

/// A player of a 640 by 360 video of 12.5 s, paused at its start, whose picture comes at the second frame.
struct FakePlayer {
    asked: u32,
}

impl VideoPlayer for FakePlayer {
    fn video_size(&self) -> Option<(u32, u32)> {
        Some((640, 360))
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
        Some(Box::new(FakePlayer { asked: 0 }))
    }
}

fn texture_of(host: &FakeHost, key: impl Fn(&str) -> bool) -> Option<u32> {
    host.textures.iter().position(|t| key(t)).map(|i| 100 + i as u32)
}

#[test]
fn a_video_is_sized_by_its_metadata_and_drawn_with_its_controls() {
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
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 800.0, Some(ViewOptions::default())).unwrap();
    let mut host = FakeHost::default();
    let bounds = Rect::new(0.0, 0.0, 1000.0, 800.0);
    let mut list = DrawList::new();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).expect("a frame");
    assert_eq!(host.opened.len(), 1, "its player opened once");
    assert!(host.opened[0].ends_with("clip.mp4"), "{:?}", host.opened);
    assert!(opened.view.settling(), "the window waits for its first picture");
    let n = opened.view.page.nodes.iter().position(|n| n.name.as_deref() == Some("v")).expect("the video's node");
    let laid = opened.view.doc.box_of(n).expect("laid out");
    assert_eq!((laid.width, laid.height), (640.0, 360.0), "sized by its metadata (300 by 150 before)");
    // Its picture at the second frame, in its box (2 by 2 contained in 640 by 360: 360 high, centred).
    let mut list = DrawList::new();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).expect("a second frame");
    assert!(!opened.view.settling(), "its picture is in");
    let picture = texture_of(&host, |k| k.starts_with("video:")).expect("its picture uploaded");
    let item = list.items.iter().find(|i| i.kind == ItemKind::Image && i.texture == picture).expect("its picture drawn");
    assert_eq!(item.rect, Rect::new(140.0, 0.0, 360.0, 360.0));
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
