//! FrogLight built without the inspector (`--no-default-features`; docs/inspector.md, "An optional module"): what the
//! window's loop calls, answering that there is none. No code of the inspector, no byte of its UI; F12 is the page's.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::json::Json;
use lilyframe_host::scripts::{JsWorld, Scripts};
use lilyframe_host::view::{CursorShape, Host, View, ViewOptions};
use lilyframe_host::view_pages::PageWorlds;
use lilyframe_host::Pointer;
use std::path::{Path, PathBuf};
use std::time::Instant;

const NONE: &str = "this FrogLight was built without the inspector (its feature `inspector`)";

pub fn panels() -> &'static str {
    ""
}
pub const PANELS_FILE: &str = "";

pub fn write_ui(_folder: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other(NONE))
}

/// What a program or a manifest asks for is read, and there is nothing to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Off,
    Program,
    Keys,
}

impl Access {
    pub fn read(_: &Json) -> Option<Access> {
        Some(Access::Off)
    }
}

/// Where a pointer event went: never here.
#[derive(Default)]
pub struct Route {
    pub taken: bool,
    pub main_left: bool,
}

pub struct HostInfo {
    pub host: String,
    pub title: String,
    pub url: String,
    pub frame_ms: f64,
    pub fps: f64,
    pub memory_mb: f64,
    pub performance: Option<std::rc::Rc<Json>>,
}

pub struct Inspected<'a> {
    pub view: &'a mut View,
    pub scripts: Option<(&'a mut Scripts, &'a mut dyn JsWorld)>,
    pub site: Option<(&'a str, &'a str)>,
    pub info: HostInfo,
}

pub struct Panel;

impl Panel {
    pub fn new(_: Option<PageWorlds>, _: ViewOptions, open: bool, _: bool) -> Panel {
        if open {
            eprintln!("froglight: --inspect: {NONE}");
        }
        Panel
    }
    pub fn set_access(&mut self, _: Access) {}
    pub fn names(op: &str) -> bool {
        op.starts_with("inspector") || op.ends_with("DevTools")
    }
    pub fn command(&mut self, _: &str) -> Option<String> {
        None
    }
    pub fn take_news(&mut self) -> Vec<String> {
        Vec::new()
    }
    pub fn serve_agents(&mut self, _: u16) -> Result<(String, Option<PathBuf>), String> {
        Err(NONE.into())
    }
    pub fn serves_agents(&self) -> bool {
        false
    }
    pub fn announce(&mut self, _: &str) {}
    pub fn is_open(&self) -> bool {
        false
    }
    pub fn attends(&mut self) -> bool {
        false
    }
    pub fn split(&mut self, bounds: Rect, _: f32) -> Rect {
        bounds
    }
    pub fn room(&self) -> Option<Rect> {
        None
    }
    pub fn page_point(&self, at: (f32, f32)) -> (f32, f32) {
        at
    }
    pub fn takes(&self, _: (f32, f32)) -> bool {
        false
    }
    pub fn let_go(&mut self) {}
    pub fn begin_page(&mut self, _: &mut DrawList) -> f32 {
        1.0
    }
    pub fn end_page(&mut self, _: &mut DrawList) {}
    pub fn hit(&self, _: f32, _: f32) -> bool {
        false
    }
    pub fn holds_site(&self) -> bool {
        false
    }
    pub fn forget_page(&mut self) {}
    pub fn recompile(&mut self, _: &mut View) {}
    pub fn key(&mut self, _: &mut dyn Host, _: i32, _: i32, _: i32, _: Option<char>) -> Option<bool> {
        None
    }
    pub fn text(&mut self, _: &mut dyn Host, _: u32) -> bool {
        false
    }
    pub fn compose(&mut self, _: &mut dyn Host, _: &lilyframe_host::composing::Composing) -> bool {
        false
    }
    pub fn text_caret(&mut self) -> Option<Option<lilyframe_host::composing::TextCaret>> {
        None
    }
    pub fn pointer(&mut self, _: &mut dyn Host, _: &View, _: Pointer, _: i32) -> Route {
        Route::default()
    }
    pub fn wheel(&mut self, _: &mut dyn Host, _: (f32, f32), _: f32, _: i32) -> bool {
        false
    }
    pub fn precise_scroll(&mut self, _: &mut dyn Host, _: (f32, f32), _: (f64, f64), _: u8, _: u8, _: i32) -> bool {
        false
    }
    pub fn leave(&mut self, _: (f32, f32)) -> bool {
        false
    }
    pub fn cursor(&self) -> Option<CursorShape> {
        None
    }
    pub fn scripted_key(&mut self, _: &mut dyn Host, _: i32, _: i32, _: Option<char>) -> bool {
        false
    }
    pub fn scripted_click(&mut self, _: &mut dyn Host, _: &View, _: (f32, f32)) -> bool {
        false
    }
    pub fn scripted_right_click(&mut self, _: &mut dyn Host, _: &View, _: (f32, f32)) -> bool {
        false
    }
    pub fn scripted_drag(&mut self, _: &mut dyn Host, _: &View, _: (f32, f32), _: (f32, f32)) -> bool {
        false
    }
    pub fn scripted_move(&mut self, _: &mut dyn Host, _: &View, _: (f32, f32)) -> bool {
        false
    }
    pub fn wants_frame(&mut self, _: Instant) -> bool {
        false
    }
    pub fn wake_at(&self) -> Option<Instant> {
        None
    }
    pub fn frame(&mut self, _: &mut dyn Host, _: &mut DrawList, _: Inspected, _: f32) {}
    pub fn redraw(&mut self, _: &mut dyn Host, _: &mut DrawList, _: f32) {}
}

/// `--inspector-window`: another FrogLight's inspector, which this one cannot show.
pub struct RemoteUi;

impl RemoteUi {
    pub fn connect(_: &str) -> std::io::Result<RemoteUi> {
        Err(std::io::Error::other(NONE))
    }
    pub fn pending(&self) -> bool {
        false
    }
    pub fn closed(&self) -> bool {
        true
    }
    pub fn take_restart(&mut self) -> bool {
        false
    }
    pub fn pump(&mut self, _: &mut dyn FnMut(&str, &str) -> Option<String>) -> bool {
        false
    }
}
