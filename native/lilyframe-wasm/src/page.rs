//! A page: opened, given its input, laid out and drawn.

use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::frames::FrameSite;
use lilyframe_host::grants::Grants;
use lilyframe_host::images::ImageStore;
use lilyframe_host::live;
use lilyframe_host::session::LiveScripts;
use lilyframe_host::view::{View, ViewOptions};
use lilyframe_host::{Pointer, PointerKind, keys};

use crate::host::{Clip, Drawer};
use crate::paint::Painter;
use crate::world::{Outside, World};

pub struct Page {
    view: View,
    live: LiveScripts,
    host: Drawer,
    list: DrawList,
    painter: Painter,
    size: (u32, u32),
    scale: f32,
    /// Under the page: premultiplied 0xAARRGGBB, 0 for a transparent one.
    clear: u32,
    /// Frames still to draw whatever the page says: what shows one frame late is then shown.
    settle: u8,
}

impl Page {
    /// The page `page` of the site in `root`, for a view of `size` CSS pixels at `scale`.
    pub fn open(root: &str, page: &str, size: (u32, u32), scale: f32, clear: u32, outside: Option<impl Outside + 'static>) -> Result<Page, String> {
        crate::glyphs::install();
        lilyframe_host::set_screen_scale(f64::from(scale));
        lilyframe_host::set_color_scheme(Some(false));
        lilyframe_host::set_scripting(outside.is_some());
        live::set_window_canvas(clear);
        let options = ViewOptions { zoom_enabled: false, ..ViewOptions::default() };
        let mut opened = lilyframe_host::open_site(root, page, f64::from(size.0), f64::from(size.1), Some(options))?;
        let mut images = ImageStore::new(std::mem::take(&mut opened.images));
        images.set_site(opened.site.clone());
        images.set_root(Some(root));
        let mut view = opened.view;
        let directory = Path::new(root).join(page).parent().map_or_else(|| root.to_owned(), |p| p.to_string_lossy().into_owned());
        view.frame_site = Some(FrameSite { root: root.to_owned(), directory });
        let world = outside.map(|o| Box::new(World(o)) as _);
        let live = LiveScripts::new(world, opened.dom.take(), Vec::new(), opened.live.take(), Grants::default());
        let host = Drawer::new(images, scale, Rc::new(Clip::default()));
        Ok(Page { view, live, host, list: DrawList::new(), painter: Painter::new(), size, scale, clear, settle: 3 })
    }

    pub fn resize(&mut self, size: (u32, u32), scale: f32) {
        (self.size, self.scale, self.settle) = (size, scale, 2);
        lilyframe_host::set_screen_scale(f64::from(scale));
    }

    /// The page laid out as it is now, then drawn where it changed: the rectangles drawn, none when nothing did.
    pub fn frame(&mut self) -> Result<Vec<[u32; 4]>, String> {
        self.lay_out()?;
        Ok(self.draw())
    }

    /// Its changes taken, laid out, its list made.
    pub fn lay_out(&mut self) -> Result<(), String> {
        self.settle = self.settle.saturating_sub(1);
        let bounds = Rect::new(0.0, 0.0, self.size.0 as f32, self.size.1 as f32);
        self.live.before_frame(&mut self.view, (f64::from(bounds.w), f64::from(bounds.h)));
        self.host.scale = self.scale;
        self.host.begin_frame();
        self.list.clear();
        self.view.frame(&mut self.host, &mut self.list, bounds, self.scale).map_err(|e| e.0)
    }

    pub fn draw(&mut self) -> Vec<[u32; 4]> {
        let changed = self.painter.draw(&self.list, &self.host.textures, self.pixel_size(), self.scale, self.clear);
        self.host.end_frame();
        changed
    }

    pub fn pixel_size(&self) -> (u32, u32) {
        let side = |v: u32| ((f64::from(v) * f64::from(self.scale)).round() as u32).max(1);
        (side(self.size.0), side(self.size.1))
    }

    /// The picture: premultiplied 0xAARRGGBB, a row after another from the top.
    pub fn pixels(&self) -> &[u32] {
        self.painter.pixels()
    }

    /// In how many milliseconds the page wants its next frame, None when it waits for nothing.
    pub fn wait(&self) -> Option<f64> {
        if self.settle > 0 || self.view.animating() || self.view.media_loading() || self.host.images.moving() || self.live.io_pending() {
            return Some(0.0);
        }
        let soon = [self.view.wake_at(), self.live.next_wake()].into_iter().flatten().min()?;
        Some(soon.saturating_duration_since(Instant::now()).as_secs_f64() * 1000.0)
    }

    /// `kind`: 0 the pointer moved, 1 a button went down, 2 up, 3 the wheel (`notches`), 4 it left.
    pub fn pointer(&mut self, kind: u32, (x, y): (f32, f32), button: u32, notches: f32, mods: i32) {
        self.settle = self.settle.max(1);
        let kind = match kind {
            0 => PointerKind::Move,
            1 => PointerKind::Down,
            2 => PointerKind::Up,
            3 => PointerKind::Scroll,
            _ => return self.live.leave(&mut self.view, (x, y)),
        };
        let pointer = Pointer { kind, x, y, button, notches, shift: mods & keys::MOD_SHIFT != 0 };
        self.live.pointer(&mut self.view, &mut self.host, pointer, mods);
    }

    /// A key by GLFW's number and the character it types; whether the page took it.
    pub fn key(&mut self, key: i32, action: i32, mods: i32, typed: Option<char>) -> bool {
        self.settle = self.settle.max(1);
        let taken = self.live.key(&mut self.view, &mut self.host, key, action, mods, typed);
        if let Some(c) = typed.filter(|_| action != keys::RELEASE) {
            self.live.text(&mut self.view, &mut self.host, u32::from(c));
        }
        taken
    }

    /// The element at a point: its node's place in the page, None for none.
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        self.view.node_at(x, y)
    }
}
