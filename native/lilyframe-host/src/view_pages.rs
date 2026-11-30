//! The pages of an Electron window's WebContentsViews, drawn in the window as Electron draws them (unbound-electron's
//! `WebContentsView`): each view's page is a page of its own in the window's process, with its own document, layout
//! and JS world, its own preload, and its own link to the main process (`electron::connect_page`, as Electron keeps a
//! renderer per webContents). It is drawn over the window's page at its view's bounds (window coordinates, DIPs), in
//! the order of the window's view tree, clipped by the views around it, as the main process lays them out
//! (`viewLayout`). The pointer goes to the topmost visible page under it (or the one a press began on, until the
//! buttons are up), the keys to the focused one (a press focuses it, and so does `webContents.focus()`).
//!
//! The window asks for each page with a command of its own link (`viewPage`, `viewPageDrop`, `viewLayout`): the
//! host's FrogLight passes them here (`command`), calls `before_frame` and `frame` around its own page's, and gives
//! its input here first (`pointer`, `key`…), the window's page getting what no view's page took.

use std::rc::Rc;
use std::time::Instant;

use crate::draw::{DrawList, Rect};
use crate::frames::{FrameSite, Worlds};
use crate::grants::Grants;
use crate::images::ImageStore;
use crate::input::{Pointer, PointerKind};
use crate::json::{self, Json};
use crate::scripts::JsWorld;
use crate::session::LiveScripts;
use crate::view::{CursorShape, Host, View, ViewOptions};

/// A view's page's JS world, and the factory of its iframes' worlds (which share its ports): None without a JS bridge.
pub type PageWorlds = Rc<dyn Fn() -> Option<(Box<dyn JsWorld>, Option<Worlds>)>>;

/// The size a page is compiled for when the window does not say its view's (its first frame lays it out again).
const DEFAULT_SIZE: (f64, f64) = (800.0, 600.0);

/// Chromium's page background when a view sets none: white.
pub const DEFAULT_BACKGROUND: u32 = 0xFFFF_FFFF;

/// Where a view's page is shown, as the main process lays the window's views out: its view's bounds and what the views
/// around it leave of them (`clip`), in window coordinates, whether it is shown (it and every view around it visible),
/// and the colour under the page (RRGGBBAA; 0 for none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub id: u64,
    pub bounds: Rect,
    pub clip: Rect,
    pub visible: bool,
    pub background: u32,
}

impl Placement {
    /// What of the page is seen: its bounds within its clip.
    pub fn shown(&self) -> Rect {
        self.bounds.intersect(&self.clip)
    }

    /// Whether the point (window coordinates) is on what is seen of the page.
    pub fn hit(&self, x: f32, y: f32) -> bool {
        let r = self.shown();
        self.visible && !r.is_empty() && r.contains(x, y)
    }
}

/// The views' layout the main process sent (`{views: [{id, x, y, width, height, clip, visible, background}]}`), bottom
/// to top; an entry without an id or bounds is left out.
pub fn parse_layout(cmd: &Json) -> Vec<Placement> {
    let num = |j: &Json, k: &str| j.get(k).and_then(Json::num).filter(|v| v.is_finite()).map(|v| v as f32);
    let rect = |j: &Json| -> Option<Rect> { Some(Rect::new(num(j, "x")?, num(j, "y")?, num(j, "width")?.max(0.0), num(j, "height")?.max(0.0))) };
    cmd.get("views")
        .map(Json::array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|v| {
            let id = v.get("id").and_then(Json::num).filter(|n| *n >= 1.0)? as u64;
            let bounds = rect(v)?;
            let clip = v.get("clip").and_then(rect).unwrap_or(bounds);
            let visible = v.get("visible").and_then(Json::boolean).unwrap_or(true);
            let background = match v.get("background").and_then(Json::str) {
                Some(c) => parse_color(c).unwrap_or(DEFAULT_BACKGROUND),
                None => DEFAULT_BACKGROUND,
            };
            Some(Placement { id, bounds, clip, visible, background })
        })
        .collect()
}

/// A colour as Electron's `setBackgroundColor` takes it, as RRGGBBAA: `#RGB`, `#ARGB`, `#RRGGBB`, `#AARRGGBB` (alpha
/// first, Electron's order), `rgb(r, g, b)`, `rgba(r, g, b, a)`, `transparent`; None for anything else.
pub fn parse_color(text: &str) -> Option<u32> {
    let t = text.trim().to_ascii_lowercase();
    if t == "transparent" {
        return Some(0);
    }
    if let Some(hex) = t.strip_prefix('#') {
        let digits: Vec<u32> = hex.chars().map(|c| c.to_digit(16)).collect::<Option<_>>()?;
        let pair = |i: usize| digits[i] << 4 | digits[i + 1];
        let twice = |d: u32| d << 4 | d;
        let (a, r, g, b) = match digits.len() {
            3 => (0xFF, twice(digits[0]), twice(digits[1]), twice(digits[2])),
            4 => (twice(digits[0]), twice(digits[1]), twice(digits[2]), twice(digits[3])),
            6 => (0xFF, pair(0), pair(2), pair(4)),
            8 => (pair(0), pair(2), pair(4), pair(6)),
            _ => return None,
        };
        return Some(r << 24 | g << 16 | b << 8 | a);
    }
    let inner = t.strip_prefix("rgba(").or_else(|| t.strip_prefix("rgb("))?.strip_suffix(')')?;
    let parts: Vec<f64> = inner.split(',').map(|p| p.trim().parse::<f64>().ok()).collect::<Option<_>>()?;
    let channel = |v: f64| v.round().clamp(0.0, 255.0) as u32;
    let (r, g, b, a) = match parts[..] {
        [r, g, b] => (channel(r), channel(g), channel(b), 0xFF),
        [r, g, b, a] => (channel(r), channel(g), channel(b), (a.clamp(0.0, 1.0) * 255.0).round() as u32),
        _ => return None,
    };
    Some(r << 24 | g << 16 | b << 8 | a)
}

/// What became of a pointer event given to the views' pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointerRoute {
    /// A view's page took it: the window's page hears nothing of it.
    pub taken: bool,
    /// The pointer left the window's page for a view's: the window's page hears it leave (before anything else).
    pub main_left: bool,
}

/// One view's page.
pub struct ViewPage {
    pub id: u64,
    pub view: View,
    session: LiveScripts,
    /// Its images (its site's), the host's while it is drawn (`Host::swap_images`).
    images: ImageStore,
    pub place: Placement,
    /// It speaks to the main process (a test's page does not).
    linked: bool,
    /// Its main process told it loaded (`did-finish-load`).
    loaded: bool,
    title: Option<String>,
    /// The size it was compiled for, until the window lays it out.
    size: (f64, f64),
}

impl ViewPage {
    /// Whether it loaded (its scripts started, `did-finish-load` said).
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Whether its scripts started (or it has none and drew its first frame): the page loaded.
    fn has_loaded(&self) -> bool {
        self.session.started() || (!self.session.has_world() && self.view.frames >= 1)
    }

    /// Whether its view shows any of it: visible, within the window and its clip, of some size.
    fn seen(&self) -> bool {
        self.place.visible && !self.place.shown().is_empty()
    }

    /// Whether frames lay it out: seen, or not loaded yet (a page not shown loads unseen). A loaded page out of sight is
    /// not laid out, so its view's animations and wakes ask for no frame: they would change nothing (Chromium stops a
    /// hidden page's painting too); its scripts' timers and messages still run.
    fn laid_out(&self) -> bool {
        self.seen() || !self.loaded
    }

    fn size(&self) -> (f64, f64) {
        let b = self.place.bounds;
        if b.w > 0.0 && b.h > 0.0 { (b.w as f64, b.h as f64) } else { self.size }
    }

    fn event(&self, json: &str) {
        if self.linked {
            crate::electron::with_page(self.id, || crate::electron::send_event(json));
        }
    }
}

/// The window's views' pages, bottom to top.
pub struct ViewPages {
    pages: Vec<ViewPage>,
    worlds: Option<PageWorlds>,
    grants: Grants,
    options: ViewOptions,
    /// The page the keys go to (None: the window's).
    focused: Option<u64>,
    /// The page the pointer is over (None: the window's).
    hovered: Option<u64>,
    /// While buttons are held, the page the first press was on (`Some(None)`: the window's), which hears the pointer
    /// until they are all up, wherever it goes, as a browser's capture.
    held: Option<Option<u64>>,
    buttons: u32,
    /// Frames still to draw after a change (as FrogLight's loop settles after input).
    settle: u32,
    /// A capture's clock (a 60th of a second a frame) for the pages' animations, as the window's page's.
    pub virtual_clock: bool,
    /// Said once: the views' pages are not zoomed.
    zoom_said: bool,
}

impl ViewPages {
    /// The views' pages of a window whose pages' worlds `worlds` makes (None: their scripts do not run), granted what the
    /// window's page is, laid out with `options`.
    pub fn new(worlds: Option<PageWorlds>, grants: Grants, options: ViewOptions) -> ViewPages {
        ViewPages {
            pages: Vec::new(),
            worlds,
            grants,
            options,
            focused: None,
            hovered: None,
            held: None,
            buttons: 0,
            settle: 0,
            virtual_clock: false,
            zoom_said: false,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    pub fn len(&self) -> usize {
        self.pages.len()
    }

    /// The pages, bottom to top.
    pub fn pages(&self) -> &[ViewPage] {
        &self.pages
    }

    pub fn page(&self, id: u64) -> Option<&ViewPage> {
        self.pages.iter().find(|p| p.id == id)
    }

    pub fn page_mut(&mut self, id: u64) -> Option<&mut ViewPage> {
        self.pages.iter_mut().find(|p| p.id == id)
    }

    /// The page the keys go to, None for the window's.
    pub fn focused(&self) -> Option<u64> {
        self.focused
    }

    /// One of the window's commands for its views (`viewPage`, `viewPageDrop`, `viewLayout`); false for any other.
    pub fn command(&mut self, host: &mut dyn Host, text: &str) -> bool {
        let Some(cmd) = json::parse(text) else { return false };
        let id = cmd.get("id").and_then(Json::num).filter(|n| *n >= 1.0).map(|n| n as u64);
        match cmd.get("op").and_then(Json::str).unwrap_or("") {
            "viewPage" => {
                let (Some(id), Some(site), Some(page)) =
                    (id, cmd.get("site").and_then(Json::str), cmd.get("page").and_then(Json::str))
                else {
                    eprintln!("electron: a viewPage without its id, site or page");
                    return true;
                };
                let size = match (cmd.get("width").and_then(Json::num), cmd.get("height").and_then(Json::num)) {
                    (Some(w), Some(h)) if w > 0.0 && h > 0.0 => (w, h),
                    _ => DEFAULT_SIZE,
                };
                // Its link first: its INIT says its preload, its scheme's folder and whether it is from the web, which
                // its compilation needs.
                match crate::electron::connect_page(id) {
                    Ok(_) => {
                        let preload = crate::electron::with_page(id, crate::electron::preload);
                        if let Err(e) = self.open_page(host, id, site, page, size, preload, true) {
                            eprintln!("electron: the page of view {id} could not be opened: {e}");
                            crate::electron::drop_page(id);
                        }
                    }
                    Err(e) => eprintln!("electron: the page of view {id} could not connect: {e}"),
                }
            }
            "viewPageDrop" => {
                if let Some(id) = id {
                    self.drop_page(host, id);
                }
            }
            "viewLayout" => self.layout(&parse_layout(&cmd)),
            _ => return false,
        }
        true
    }

    /// Opens the page `page` of the site `site` as view `id`'s (the one it replaces dropped), compiled for `size`, its
    /// `preload` run before its scripts; hidden until the window lays it out. `linked`: it has a link of its own to the
    /// main process (`electron::connect_page`), which its compilation and its scripts use.
    pub fn open_page(
        &mut self,
        host: &mut dyn Host,
        id: u64,
        site: &str,
        page: &str,
        size: (f64, f64),
        preload: Option<String>,
        linked: bool,
    ) -> Result<(), String> {
        let open = || crate::open_site(site, page, size.0, size.1, Some(self.options.clone()));
        let mut opened = if linked { crate::electron::with_page(id, open) } else { open() }?;
        let place = match self.pages.iter().position(|p| p.id == id) {
            Some(i) => {
                let old = self.pages.remove(i);
                let place = old.place;
                host.drop_images(old.images);
                place
            }
            None => Placement { id, bounds: Rect::new(0.0, 0.0, 0.0, 0.0), clip: Rect::new(0.0, 0.0, 0.0, 0.0), visible: false, background: DEFAULT_BACKGROUND },
        };
        let mut images = ImageStore::new(std::mem::take(&mut opened.images));
        images.set_site(opened.site.clone());
        let mut view = opened.view;
        let page_file = page.split(['?', '#']).next().unwrap_or(page);
        view.frame_site = std::path::absolute(site).ok().and_then(|p| crate::files::site_root(&p.to_string_lossy())).map(|root| {
            let directory = std::path::Path::new(&root).join(page_file).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| root.clone());
            FrameSite { root, directory }
        });
        images.set_root(view.frame_site.as_ref().map(|s| s.root.as_str()));
        view.motion_virtual_clock = self.virtual_clock;
        let (world, frame_worlds) = match self.worlds.as_ref().and_then(|make| make()) {
            Some((w, f)) => (Some(w), f),
            None => (None, None),
        };
        view.worlds = frame_worlds;
        let mut session = LiveScripts::new(world, opened.dom.take(), std::mem::take(&mut opened.scripts), opened.live.take(), self.grants.clone());
        if let Some(code) = preload {
            session = session.with_preload("unbound-electron-preload.js", code);
        }
        self.pages.push(ViewPage { id, view, session, images, place, linked, loaded: false, title: None, size });
        self.settle = 3;
        Ok(())
    }

    /// View `id`'s page gone (its link closed, its images given back).
    pub fn drop_page(&mut self, host: &mut dyn Host, id: u64) {
        let Some(i) = self.pages.iter().position(|p| p.id == id) else { return };
        let page = self.pages.remove(i);
        if page.linked {
            crate::electron::drop_page(id);
        }
        host.drop_images(page.images);
        if self.focused == Some(id) {
            self.focused = None;
        }
        if self.hovered == Some(id) {
            self.hovered = None;
        }
        if self.held == Some(Some(id)) {
            self.held = None;
            self.buttons = 0;
        }
        self.settle = 3;
    }

    /// The views laid out (bottom to top): the pages listed in that order, at their places; the others hidden, below.
    pub fn layout(&mut self, placements: &[Placement]) {
        let mut ordered: Vec<ViewPage> = Vec::with_capacity(self.pages.len());
        let mut rest = std::mem::take(&mut self.pages);
        for place in placements {
            if let Some(i) = rest.iter().position(|p| p.id == place.id) {
                let mut page = rest.remove(i);
                page.place = *place;
                // (Its page's points are from its corner: the pointer before its next frame is heard where it is now.)
                (page.view.bounds.x, page.view.bounds.y) = (place.bounds.x, place.bounds.y);
                ordered.push(page);
            }
        }
        for page in &mut rest {
            page.place.visible = false;
        }
        rest.extend(ordered);
        self.pages = rest;
        // The pointer over a page hidden now: over the window's page again (told by the next move).
        if self.hovered.is_some_and(|id| !self.page(id).is_some_and(|p| p.place.visible)) {
            let id = self.hovered.take().unwrap();
            if let Some(page) = self.page_mut(id) {
                let at = (page.place.bounds.x - 1.0, page.place.bounds.y - 1.0);
                let (linked, view, session) = (page.linked, &mut page.view, &mut page.session);
                as_page(linked, id, || session.leave(view, at));
            }
        }
        self.settle = 3;
    }

    /// The page the pointer at `at` (window coordinates) is over: the topmost visible one whose shown part has it.
    pub fn hit(&self, x: f32, y: f32) -> Option<u64> {
        self.pages.iter().rev().find(|p| p.place.hit(x, y)).map(|p| p.id)
    }

    /// The pages' turn before a frame: each page's scripts (its messages, timers, the pointer's last move), started after
    /// its first frame; what each was asked by its main process (`focus`, `destroy`), its title, where it asked to go.
    pub fn before_frame(&mut self, host: &mut dyn Host) {
        let mut gone = Vec::new();
        let mut focus = Vec::new();
        for page in &mut self.pages {
            let id = page.id;
            if page.linked && crate::electron::with_page(id, crate::electron::closed) {
                gone.push(id);
                continue;
            }
            let commands = if page.linked { crate::electron::with_page(id, crate::electron::take_commands) } else { Vec::new() };
            for text in commands {
                let cmd = json::parse(&text);
                match cmd.as_ref().and_then(|c| c.get("op")).and_then(Json::str).unwrap_or("") {
                    "focus" => focus.push(id),
                    "destroy" => gone.push(id),
                    "setZoomLevel" | "setZoomFactor" if !self.zoom_said => {
                        self.zoom_said = true;
                        eprintln!("electron: a view's page is not zoomed (setZoomLevel on a WebContentsView's contents)");
                    }
                    // (What a page host's BrowserWindow is asked, which a view's page has no window for: its title,
                    // show and hide, its bounds; and what has no meaning here yet.)
                    _ => {}
                }
            }
            let size = page.size();
            let (view, session) = (&mut page.view, &mut page.session);
            let navigation = page_turn(page.linked, id, view, session, size);
            if !page.loaded && page.has_loaded() {
                page.loaded = true;
                page.event("{\"ev\":\"did-finish-load\"}");
            }
            let title = page.view.document_title.clone();
            if page.loaded && title.is_some() && title != page.title {
                page.title = title;
                let t = page.title.as_deref().unwrap_or("");
                page.event(&format!("{{\"ev\":\"page-title-updated\",\"title\":{}}}", json::quote(t)));
            }
            if let Some(url) = navigation {
                // (Where the page asked to go: its main process's to do, as Electron's will-navigate and loadURL.)
                if page.linked {
                    let asked = format!("{{\"t\":\"navigate\",\"request\":{{\"url\":{}}}}}", json::quote(&url));
                    crate::electron::with_page(id, || crate::electron::request(&asked));
                }
            }
            let linked = page.linked;
            let session = &mut page.session;
            for url in as_page(linked, id, || session.take_opened()) {
                if let Err(e) = crate::external::open(&url) {
                    eprintln!("open: {e}");
                }
            }
        }
        for id in gone {
            self.drop_page(host, id);
        }
        for id in focus {
            self.focus(Some(id));
        }
    }

    /// Draws the visible pages over what `list` has (the window's page), each at its view's bounds within its clip, on
    /// the colour under it; `scale` is the device's pixels per DIP.
    pub fn frame(&mut self, host: &mut dyn Host, list: &mut DrawList, scale: f32) {
        for page in &mut self.pages {
            let shown = page.place.shown();
            let seen = page.seen();
            // A page not shown (its view hidden, out of the window, of no size yet) is laid out all the same, unseen,
            // until it has loaded: its scripts start after its first frame, and Electron loads a hidden view's page (an
            // app often shows a view once its page has loaded).
            if !page.laid_out() {
                continue;
            }
            let mut unseen = DrawList::new();
            let target = if seen { &mut *list } else { &mut unseen };
            let size = page.size();
            let bounds = if seen { page.place.bounds } else { Rect::new(page.place.bounds.x, page.place.bounds.y, size.0 as f32, size.1 as f32) };
            target.push_clip(if seen { shown } else { bounds });
            if seen && page.place.background & 0xFF != 0 {
                target.rect(page.place.bounds, page.place.background, 0.0, None);
            }
            page.images.begin_frame();
            let swapped = host.swap_images(&mut page.images);
            let (linked, id) = (page.linked, page.id);
            let view = &mut page.view;
            let drawn = if linked {
                crate::electron::with_page(id, || view.frame(host, target, bounds, scale))
            } else {
                view.frame(host, target, bounds, scale)
            };
            if swapped {
                host.swap_images(&mut page.images);
            }
            target.pop_clip();
            if let Err(e) = drawn {
                eprintln!("electron: the page of view {id}: {}", e.0);
            }
        }
        self.settle = self.settle.saturating_sub(1);
    }

    /// Whether the pages want a frame now: a change to settle, an animation, a page loading, a timer due, a message or a
    /// command for a page.
    pub fn wants_frame(&self, now: Instant) -> bool {
        self.settle > 0
            || self.pages.iter().any(|p| {
                p.laid_out() && (p.view.animating() || p.view.wake_at().is_some_and(|t| now >= t))
                    || (p.session.has_world() && !p.session.started())
                    || (p.linked && !p.loaded)
                    || p.session.next_wake().is_some_and(|t| now >= t)
                    || p.session.io_pending()
            })
            || (!self.pages.is_empty() && crate::electron::pending())
    }

    /// When a page wants its next frame (its timers, its view's animations), for the loop's sleep.
    pub fn wake_at(&self) -> Option<Instant> {
        self.pages.iter().flat_map(|p| [p.view.wake_at().filter(|_| p.laid_out()), p.session.next_wake()]).flatten().min()
    }

    /// The pointer's look: the page's it is over, None over the window's.
    pub fn cursor(&self) -> Option<CursorShape> {
        let id = self.held.unwrap_or(self.hovered)?;
        self.page(id).map(|p| p.view.cursor)
    }

    /// The keys to page `id` (None: to the window's page): it hears `focus`, the one before `blur`.
    pub fn focus(&mut self, id: Option<u64>) {
        if self.focused == id {
            return;
        }
        if let Some(before) = self.focused.and_then(|b| self.page(b)) {
            before.event("{\"ev\":\"blur\"}");
        }
        self.focused = id.filter(|id| self.page(*id).is_some());
        if let Some(now) = self.focused.and_then(|f| self.page(f)) {
            now.event("{\"ev\":\"focus\"}");
        }
        self.settle = 3;
    }

    /// A pointer event (window coordinates; `mods` GLFW's): given to the page under it (or the one holding it), which
    /// a press focuses. The window's page is told when the pointer left it for a page; it gets the event when no page
    /// took it.
    pub fn pointer(&mut self, host: &mut dyn Host, p: Pointer, mods: i32) -> PointerRoute {
        let target = self.held.unwrap_or_else(|| self.hit(p.x, p.y));
        let mut route = PointerRoute::default();
        if target != self.hovered {
            match self.hovered {
                Some(id) => {
                    if let Some(page) = self.pages.iter_mut().find(|q| q.id == id) {
                        let (linked, view, session) = (page.linked, &mut page.view, &mut page.session);
                        as_page(linked, id, || session.leave(view, (p.x, p.y)));
                    }
                }
                None => route.main_left = true,
            }
            self.hovered = target;
        }
        if p.kind == PointerKind::Down {
            if self.buttons == 0 {
                self.held = Some(target);
            }
            self.buttons += 1;
            self.focus(target);
        }
        if let Some(id) = target
            && let Some(page) = self.pages.iter_mut().find(|q| q.id == id)
        {
            let (linked, view, session) = (page.linked, &mut page.view, &mut page.session);
            as_page(linked, id, || session.pointer(view, host, p, mods));
            route.taken = true;
            self.settle = 3;
        }
        if p.kind == PointerKind::Up {
            self.buttons = self.buttons.saturating_sub(1);
            if self.buttons == 0 {
                self.held = None;
            }
        }
        route
    }

    /// A trackpad's scroll at `at` (window coordinates): the page's under it, true when one took it.
    pub fn precise_scroll(&mut self, host: &mut dyn Host, at: (f32, f32), delta: (f64, f64), phase: u8, momentum: u8, mods: i32) -> bool {
        let Some(id) = self.held.unwrap_or_else(|| self.hit(at.0, at.1)) else { return false };
        let Some(page) = self.pages.iter_mut().find(|q| q.id == id) else { return false };
        let (linked, view, session) = (page.linked, &mut page.view, &mut page.session);
        as_page(linked, id, || session.precise_scroll(view, host, at, delta, phase, momentum, mods));
        self.settle = 3;
        true
    }

    /// The pointer left the window from `at`: the page it was over hears it; true when it was over the window's page.
    pub fn leave(&mut self, at: (f32, f32)) -> bool {
        match self.hovered.take() {
            Some(id) => {
                if let Some(page) = self.pages.iter_mut().find(|q| q.id == id) {
                    let (linked, view, session) = (page.linked, &mut page.view, &mut page.session);
                    as_page(linked, id, || session.leave(view, at));
                }
                false
            }
            None => true,
        }
    }

    /// A key (GLFW's), with the character it types: the focused page's, when there is one (the window's page then hears
    /// nothing of it): whether that page took it (its scripts cancelled it, so the character GLFW gives next is not
    /// typed). None: no view's page is focused.
    pub fn key(&mut self, host: &mut dyn Host, key: i32, action: i32, mods: i32, typed: Option<char>) -> Option<bool> {
        let id = self.focused?;
        let page = self.pages.iter_mut().find(|q| q.id == id)?;
        let (linked, view, session) = (page.linked, &mut page.view, &mut page.session);
        let taken = as_page(linked, id, || session.key(view, host, key, action, mods, typed));
        self.settle = 3;
        Some(taken)
    }

    /// A character typed: the focused page's, true when there is one.
    pub fn text(&mut self, host: &mut dyn Host, codepoint: u32) -> bool {
        let Some(id) = self.focused else { return false };
        let Some(page) = self.pages.iter_mut().find(|q| q.id == id) else { return false };
        let (linked, view, session) = (page.linked, &mut page.view, &mut page.session);
        as_page(linked, id, || session.text(view, host, codepoint));
        self.settle = 3;
        true
    }

    /// The system's theme changed: every page restyled for it, its scripts told.
    pub fn color_scheme(&mut self, dark: bool) {
        for page in &mut self.pages {
            let (linked, id, view, session) = (page.linked, page.id, &mut page.view, &mut page.session);
            as_page(linked, id, || session.color_scheme(view, dark));
        }
        self.settle = 3;
    }

    /// A press and release of `button` at `at` (a scripted step), given to the page under it as the user's; false when no
    /// page is there (the window's page's).
    pub fn click(&mut self, host: &mut dyn Host, at: (f32, f32), button: u32) -> bool {
        if self.hit(at.0, at.1).is_none() {
            return false;
        }
        for kind in [PointerKind::Move, PointerKind::Down, PointerKind::Up] {
            self.pointer(host, Pointer { kind, x: at.0, y: at.1, button, notches: 0.0, shift: false }, 0);
        }
        true
    }

    /// Calls a page's function by name (a test's), None before its scripts start.
    pub fn call_function(&mut self, id: u64, name: &str, arg: &str) -> Option<String> {
        let page = self.pages.iter_mut().find(|q| q.id == id)?;
        let (linked, view, session) = (page.linked, &mut page.view, &mut page.session);
        as_page(linked, id, || session.call_function(view, name, arg))
    }
}

/// Runs `f` as page `id`'s when it is linked.
fn as_page<R>(linked: bool, id: u64, f: impl FnOnce() -> R) -> R {
    if linked { crate::electron::with_page(id, f) } else { f() }
}

/// A page's scripts' turn before its frame, as its page's (its link's): where it asked to go.
fn page_turn(linked: bool, id: u64, view: &mut View, session: &mut LiveScripts, size: (f64, f64)) -> Option<String> {
    as_page(linked, id, || {
        session.before_frame(view, size);
        session.take_navigation()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_as_electron_writes_them() {
        assert_eq!(parse_color("#fff"), Some(0xFFFF_FFFF));
        assert_eq!(parse_color("#123456"), Some(0x1234_56FF));
        // Electron's alpha comes first.
        assert_eq!(parse_color("#80123456"), Some(0x1234_5680));
        assert_eq!(parse_color("#8abc"), Some(0xAABB_CC88));
        assert_eq!(parse_color("transparent"), Some(0));
        assert_eq!(parse_color("#00000000"), Some(0));
        assert_eq!(parse_color("rgb(255, 0, 10)"), Some(0xFF00_0AFF));
        assert_eq!(parse_color("rgba(0,0,0,0.5)"), Some(0x0000_0080));
        assert_eq!(parse_color("red"), None);
        assert_eq!(parse_color("#12345"), None);
    }

    #[test]
    fn a_layout_lists_its_views_bottom_to_top_with_their_clips() {
        let cmd = json::parse(
            r##"{"op":"viewLayout","views":[
                {"id":4,"x":0,"y":0,"width":400,"height":300,"clip":{"x":0,"y":0,"width":800,"height":600},"visible":true},
                {"id":7,"x":350,"y":10,"width":400,"height":300,"clip":{"x":360,"y":0,"width":440,"height":600},"visible":false,"background":"#00000000"},
                {"x":1,"y":2,"width":3,"height":4},
                {"id":9,"x":"no"}
            ]}"##,
        )
        .unwrap();
        let views = parse_layout(&cmd);
        assert_eq!(views.len(), 2, "an entry without an id or bounds is left out");
        assert_eq!(views[0].id, 4);
        assert_eq!(views[0].background, DEFAULT_BACKGROUND, "white under a page that sets no colour, as Chromium's");
        assert_eq!(views[1].shown(), Rect::new(360.0, 10.0, 390.0, 300.0), "its bounds within its clip");
        assert!(!views[1].visible);
        assert_eq!(views[1].background, 0);
    }

    struct NoHost;

    impl crate::scrollbar::Textures for NoHost {
        fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
            make();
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

    /// A view's page speaks on its own link: it says it loaded there, the main process's `focus` for its contents
    /// (`webContents.focus()`) gives it the keys and it says so there, and its link closes when the window drops it.
    #[cfg(unix)]
    #[test]
    fn a_view_page_speaks_on_its_own_link() {
        use crate::electron::{EVENT, HELLO, INIT, COMMAND, read_frame, write_frame};
        use std::os::unix::net::UnixStream;
        const ID: u64 = 9301;
        let dir = std::env::temp_dir().join(format!("lilyframe-host-view-page-link-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><body style=margin:0>").unwrap();
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let (told, heard) = std::sync::mpsc::channel();
        let main_side = std::thread::spawn(move || {
            let (kind, _) = read_frame(&mut main).unwrap().unwrap();
            assert_eq!(kind, HELLO);
            write_frame(&mut main, INIT, br#"{"preload":"","url":"app-v://left/"}"#).unwrap();
            write_frame(&mut main, COMMAND, br#"{"op":"focus"}"#).unwrap();
            while let Ok(Some((kind, body))) = read_frame(&mut main) {
                if kind == EVENT {
                    told.send(String::from_utf8(body).unwrap()).unwrap();
                }
            }
            told.send("closed".into()).unwrap();
        });
        let closing = window_side.try_clone().unwrap();
        crate::electron::connect_page_streams(
            ID,
            Box::new(window_side.try_clone().unwrap()),
            Box::new(window_side),
            "tok",
            Some(Box::new(move || drop(closing.shutdown(std::net::Shutdown::Both)))),
        )
        .unwrap();
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        let mut host = NoHost;
        pages.open_page(&mut host, ID, &dir.to_string_lossy(), "index.html", (200.0, 100.0), Some(String::new()), true).unwrap();
        pages.layout(&[Placement { id: ID, bounds: Rect::new(0.0, 0.0, 200.0, 100.0), clip: Rect::new(0.0, 0.0, 200.0, 100.0), visible: true, background: 0 }]);
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        let mut frames = 0;
        while (pages.focused() != Some(ID) || frames < 3) && Instant::now() < deadline {
            frames += 1;
            pages.before_frame(&mut host);
            pages.frame(&mut host, &mut DrawList::new(), 1.0);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(pages.focused(), Some(ID), "its contents focused by the main process");
        pages.drop_page(&mut host, ID);
        main_side.join().unwrap();
        let events: Vec<String> = heard.try_iter().collect();
        assert!(events.iter().any(|e| e == r#"{"ev":"did-finish-load"}"#), "{events:?}");
        assert!(events.iter().any(|e| e == r#"{"ev":"focus"}"#), "{events:?}");
        assert_eq!(events.last().map(String::as_str), Some("closed"), "its link closed when the window dropped it");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_pointer_hits_the_topmost_visible_view_within_its_clip() {
        let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
        // (Placements alone: the hit test needs no page.)
        let place = |id, x, clip_w, visible| Placement {
            id,
            bounds: Rect::new(x, 0.0, 200.0, 100.0),
            clip: Rect::new(x, 0.0, clip_w, 100.0),
            visible,
            background: 0,
        };
        let placements = [place(1, 0.0, 200.0, true), place(2, 100.0, 50.0, true), place(3, 0.0, 200.0, false)];
        assert_eq!(pages.hit(10.0, 10.0), None, "no page: the window's");
        pages.layout(&placements);
        assert!(pages.pages().is_empty(), "a layout of views whose pages are not here moves nothing");
        let hit = |x: f32| placements.iter().rev().find(|p| p.hit(x, 10.0)).map(|p| p.id);
        assert_eq!(hit(120.0), Some(2), "the upper view");
        assert_eq!(hit(170.0), Some(1), "the upper view's clip ends at 150: the one under it");
        assert_eq!(hit(10.0), Some(1), "a hidden view is never hit");
        assert_eq!(hit(250.0), None);
    }
}
