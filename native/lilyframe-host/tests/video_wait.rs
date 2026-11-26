//! F5 (the video audit): a player that neither fails nor gives its size in the time the window waits (a source that
//! never answers) is let go. A binary of its own: the wait (`LILYFRAME_VIDEO_WAIT`) is read once a process, set here to
//! a tenth of a second before any video is made.

use std::cell::Cell;
use std::rc::Rc;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::video::VideoPlayer;
use lilyframe_host::view::{Glyph, Host, ImageTexture, ViewOptions};

/// A player that never answers: no size, no failure; its drop counted.
struct Silent(Rc<Cell<u32>>);

impl Drop for Silent {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

impl VideoPlayer for Silent {
    fn video_size(&self) -> Option<(u32, u32)> {
        None
    }
    fn duration(&self) -> f64 {
        f64::NAN
    }
    fn current_time(&self) -> f64 {
        0.0
    }
    fn paused(&self) -> bool {
        true
    }
    fn muted(&self) -> bool {
        true
    }
    fn volume(&self) -> f64 {
        1.0
    }
    fn failed(&self) -> bool {
        false
    }
    fn read_frame(&mut self, _: &mut Vec<u8>) -> Option<(u32, u32)> {
        None
    }
}

struct FakeHost {
    dropped: Rc<Cell<u32>>,
    opened: u32,
}

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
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
    fn open_video(&mut self, _: &str, _: bool, _: bool, _: bool) -> Option<Box<dyn VideoPlayer>> {
        self.opened += 1;
        Some(Box::new(Silent(self.dropped.clone())))
    }
}

#[test]
fn a_player_that_never_answers_is_let_go() {
    // SAFETY: set before any thread of this test binary reads it (its only test).
    unsafe { std::env::set_var("LILYFRAME_VIDEO_WAIT", "0.1") };
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-video-wait-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<!doctype html><html><body><video src=clip.mp4 width=40 height=30></video></body></html>").unwrap();
    std::fs::write(dir.join("clip.mp4"), b"\0\0\0\x18ftypisom\0\0\x02\0isomiso2").unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    opened.view.frame_site = Some(lilyframe_host::frames::FrameSite { root: folder.clone(), directory: folder });
    let dropped = Rc::new(Cell::new(0));
    let mut host = FakeHost { dropped: dropped.clone(), opened: 0 };
    let mut frame = |host: &mut FakeHost| {
        let mut list = DrawList::new();
        opened.view.frame(host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    };
    frame(&mut host);
    frame(&mut host);
    assert_eq!((host.opened, dropped.get()), (1, 0), "opened, waited for");
    std::thread::sleep(std::time::Duration::from_millis(250));
    frame(&mut host);
    assert_eq!(dropped.get(), 1, "past the wait with nothing: let go");
    frame(&mut host);
    assert_eq!(host.opened, 1, "not opened again");
    assert_eq!(lilyframe_host::video::players_open(), 0);
    std::fs::remove_dir_all(&dir).ok();
}
