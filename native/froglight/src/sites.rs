//! Pages of the web that a native Froglet page stands in its window (`--grant web-views`, the channel `sites`:
//! lilyframe-host's web_sites.rs), over what it draws. Each is shown by a process of its own, a froglight behind a wall
//! (lilyframe-embed's `sites` and `web`), which is this very program started again: nothing is added to an application but
//! the wall, the network and the rules. Here: where they stand, their picture, and which of them the user's hand is on.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use lilyframe_embed::sites::{Given, News, Page, Shower, Window};
use lilyframe_host::composing::Composing;
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::json;
use lilyframe_host::PointerKind;
use lilyframe_host::view::{CursorShape, Host, SharedTexture};
use lilyframe_host::view_link::Input;
use lilyframe_host::view_pages::{DEFAULT_BACKGROUND, Placement, draw_picture};
use lilyframe_host::web_sites::{self, Asked, Stand};

/// Under this much of it, a page is not seen: it is not drawn, and its process rests.
const SEEN: f32 = 0.01;

struct Site {
    at: Stand,
    page: Page,
    said: Window,
    title: String,
    url: String,
    /// The name of its picture in the window's textures, the texture and its size in pixels.
    key: String,
    picture: Option<(u32, u32, u32)>,
    /// Or the surface its page drew in, and those before it that a frame may still be drawn from: each goes back to its page
    /// once none is (`Given`).
    given: Option<Given>,
    changed: bool,
    before: Vec<Given>,
    cursor: u8,
    /// Its news since its page was last told.
    news: BTreeMap<&'static str, String>,
}

impl Site {
    fn takes_the_hand(&self) -> bool {
        self.at.turn.is_none() && self.at.seen > SEEN
    }

    fn holds(&self, (x, y): (f32, f32)) -> bool {
        self.takes_the_hand() && self.at.bounds.contains(x, y)
    }

    fn placement(&self) -> Placement {
        let mut place = Placement::whole(0, self.at.bounds, DEFAULT_BACKGROUND);
        (place.radius, place.transform, place.opacity, place.visible) = (self.at.round, self.at.turn, self.at.seen, self.at.seen > SEEN);
        place
    }
}

pub struct Sites {
    shower: Result<Shower, String>,
    /// The furthest first.
    all: Vec<Site>,
    /// By their names: under the pointer, holding it since a press (with the buttons down), and given the keys.
    over: Option<String>,
    held: Option<(String, u32)>,
    keys: Option<String>,
    /// One was given the keys since the window's page was last told (`took_keys`).
    keys_taken: bool,
    /// The window's: how many pixels to a point of its page, whether it has the keys, whether its colours are dark, and its
    /// pictures a second.
    scale: f32,
    focused: bool,
    dark: bool,
    hz: f32,
    /// A page has something to find (`Page::turn`), whoever's thread it came on.
    woken: Arc<AtomicBool>,
    made: u64,
    changed: bool,
    /// When a page last gave a surface.
    given_at: Option<Instant>,
    near: bool,
    /// Whether the engine draws from another process's surface.
    surfaces: bool,
    /// To tell the page's logic.
    told: Vec<String>,
}

/// What a press or a move over them was.
#[derive(Default)]
pub struct Route {
    pub taken: bool,
    /// The pointer has left the window's own page for one of them.
    pub main_left: bool,
}

impl Sites {
    /// `engine`: None when it is linked into this program. `near`: a test's own server is reached. `surfaces`: the engine draws
    /// from another process's surface (`canvas_surfaces::opens`); else each picture is copied.
    pub fn new(engine: Option<&std::path::Path>, bridge: Option<&std::path::Path>, near: bool, surfaces: bool) -> Sites {
        let shower = std::env::current_exe().map_err(|e| e.to_string()).and_then(|program| {
            let bridge = bridge.ok_or("pages of the web need the scripts' library beside this program")?;
            Shower::new(&program, engine, bridge)
        });
        web_sites::hears_its_page(true);
        Sites {
            shower,
            all: Vec::new(),
            over: None,
            held: None,
            keys: None,
            keys_taken: false,
            scale: 1.0,
            focused: true,
            dark: false,
            hz: 60.0,
            woken: Arc::default(),
            made: 0,
            changed: false,
            given_at: None,
            near,
            surfaces,
            told: Vec::new(),
        }
    }

    /// The window as it is now.
    pub fn window(&mut self, scale: f32, focused: bool, dark: bool, hz: f32) {
        let now = (scale, focused, dark, hz);
        if (self.scale, self.focused, self.dark, self.hz) != now {
            (self.scale, self.focused, self.dark, self.hz) = now;
            self.say_windows();
        }
    }

    fn window_of(&self, at: &Stand) -> Window {
        Window {
            width: at.bounds.w.round().max(1.0) as u32,
            height: at.bounds.h.round().max(1.0) as u32,
            scale: self.scale,
            visible: at.seen > SEEN,
            focused: self.focused && self.keys.as_deref() == Some(at.id.as_str()),
            dark: self.dark,
            transparent: false,
            hz: self.hz,
            surfaces: self.surfaces,
        }
    }

    fn say_windows(&mut self) {
        for i in 0..self.all.len() {
            let window = self.window_of(&self.all[i].at);
            let site = &mut self.all[i];
            if site.said != window {
                site.said = window;
                site.page.window(window);
            }
        }
    }

    fn site(&mut self, id: &str) -> Option<&mut Site> {
        self.all.iter_mut().find(|s| s.at.id == id)
    }

    /// What the page asked since the last time. True: `whole`, all of the field the user is in is to be selected.
    pub fn asked(&mut self, host: &mut dyn Host) -> bool {
        let mut whole = false;
        for asked in web_sites::asked() {
            match asked {
                Asked::Stand(all) => self.stand(all),
                Asked::Go(id, url) => {
                    if let Some(site) = self.site(&id) {
                        site.page.open(&url);
                    }
                }
                Asked::Step(id, by) => {
                    if let Some(site) = self.site(&id) {
                        site.page.step(by);
                    }
                }
                Asked::Shut(id) => self.shut(host, |s| s.at.id == id),
                Asked::Away => self.shut(host, |_| true),
                Asked::Whole => whole = true,
            }
        }
        whole
    }

    fn stand(&mut self, all: Vec<Stand>) {
        let before = self.all.iter().map(|s| s.at.clone()).collect::<Vec<_>>();
        for at in all {
            match self.all.iter().position(|s| s.at.id == at.id) {
                Some(i) => {
                    self.all[i].at = at;
                    // (Those not named keep their place under the others.)
                    self.all[i..].rotate_left(1);
                }
                None => self.open(at),
            }
        }
        self.changed |= before.len() != self.all.len() || before.iter().zip(&self.all).any(|(was, now)| *was != now.at);
        self.say_windows();
    }

    fn open(&mut self, at: Stand) {
        if self.all.len() >= web_sites::MOST {
            return;
        }
        let window = self.window_of(&at);
        let woken = self.woken.clone();
        let wake = Arc::new(move || {
            if !woken.swap(true, Ordering::AcqRel) {
                crate::js::wake();
            }
        });
        let made = self.shower.as_ref().map_err(String::clone).and_then(|shower| Page::new(shower, window, wake, self.near));
        let mut page = match made {
            Ok(page) => page,
            Err(why) => {
                self.told.push(web_sites::told(&at.id, &BTreeMap::from([("busy", "false".to_owned()), ("failed", json::quote(&why))])));
                return;
            }
        };
        if !page.open(&at.url) {
            // (Said once: it stands, with nothing in it, until it is sent somewhere.)
            let why = json::quote("not an address of the web");
            self.told.push(web_sites::told(&at.id, &BTreeMap::from([("busy", "false".to_owned()), ("failed", why)])));
        }
        self.made += 1;
        let (key, url) = (format!("web-view:{}", self.made), at.url.clone());
        self.all.push(Site { at, page, said: window, title: String::new(), url, key, picture: None, given: None, changed: false, before: Vec::new(), cursor: 1, news: BTreeMap::new() });
    }

    fn shut(&mut self, host: &mut dyn Host, gone: impl Fn(&Site) -> bool) {
        for site in self.all.extract_if(.., |s| gone(s)) {
            host.forget_texture(&site.key);
            self.changed = true;
        }
        let there = |id: &String| self.all.iter().any(|s| s.at.id == *id);
        self.over = self.over.take().filter(there);
        self.held = self.held.take().filter(|(id, _)| there(id));
        self.keys = self.keys.take().filter(there);
    }

    /// Takes what came of the pages: their pictures, and their news for the page's logic (`told`). True: the window is to
    /// be drawn again.
    pub fn turn(&mut self, host: &mut dyn Host) -> bool {
        self.woken.store(false, Ordering::Release);
        for site in &mut self.all {
            let turn = site.page.turn();
            // (Else a site could show a false page, then send the view to a slow one of another site: its picture stayed, under
            // that site's address.)
            if turn.blank {
                site.before.extend(site.given.take());
                if site.picture.take().is_some() || !site.before.is_empty() {
                    host.forget_texture(&site.key);
                }
                self.changed = true;
            }
            if let Some(given) = turn.given {
                site.before.extend(site.given.replace(given));
                (site.changed, self.changed) = (true, true);
                self.given_at = Some(Instant::now());
            }
            site.before.retain(Given::in_use);
            if let Some(shown) = turn.picture {
                let rgba = rgba(&shown.canvas);
                let texture = host.replace_texture(&site.key, shown.width, shown.height, &rgba);
                site.picture = Some((texture, shown.width, shown.height));
                self.changed = true;
            }
            for news in turn.news {
                match news {
                    News::Address(url) => site.url = url,
                    News::Title(title) => site.title = title,
                    News::Compiled(c) => {
                        let said = format!("{{\"from\":\"{}\",\"reused\":{},\"total\":{},\"ms\":{:.1}}}", c.from, c.reused, c.total, c.ms);
                        site.news.insert("compiled", said);
                    }
                    News::Busy(busy) => {
                        site.news.insert("busy", busy.to_string());
                    }
                    News::Failed(why) => {
                        eprintln!("froglight: a page of the web did not come, or ended: {why}");
                        site.news.insert("busy", "false".to_owned());
                        site.news.insert("failed", json::quote(&why));
                    }
                    News::Cursor(cursor) => {
                        site.cursor = cursor;
                        continue;
                    }
                }
                site.news.entry("url").or_default();
            }
            if !site.news.is_empty() {
                let mut news = std::mem::take(&mut site.news);
                let ways = site.page.ways();
                news.insert("url", json::quote(&site.url));
                news.insert("title", json::quote(&site.title));
                news.insert("back", (ways.back > 0).to_string());
                news.insert("ahead", (ways.forward > 0).to_string());
                self.told.push(web_sites::told(&site.at.id, &news));
            }
        }
        std::mem::take(&mut self.changed)
    }

    /// What the page's logic is to hear, on the channel `sites`.
    pub fn told(&mut self) -> Vec<String> {
        std::mem::take(&mut self.told)
    }

    /// The page's logic asked for something, perhaps without changing anything of its own page.
    pub fn wants_frame(&self) -> bool {
        web_sites::pending()
    }

    pub fn wake_at(&self) -> Option<Instant> {
        // (A surface to give back: as soon as the graphics card is done with it. A window that nobody sees draws no frame, and is
        // done with nothing: not looked at 125 times a second for as long as that lasts.)
        let every = Duration::from_millis(if self.given_at.is_some_and(|at| at.elapsed() < Duration::from_millis(200)) { 8 } else { 500 });
        let back = self.all.iter().any(|s| !s.before.is_empty()).then(|| Instant::now() + every);
        self.all.iter().filter_map(|s| s.page.next()).chain(back).min()
    }

    /// Their pictures over the page's, each as it stands.
    pub fn draw(&mut self, host: &mut dyn Host, list: &mut DrawList) {
        for site in &mut self.all {
            let place = site.placement();
            let picture = match &site.given {
                Some(given) if place.visible => {
                    let (whole, raw) = (given.whole, given.surface.raw() as u64);
                    // (Complete when its page host said it: there is nothing to wait for.)
                    let shared = SharedTexture { handle: raw, name: raw, ready: (0, 0), kept: Some(given.surface.clone()) };
                    let texture = host.foreign_texture(&site.key, whole.0, whole.1, &shared, std::mem::take(&mut site.changed));
                    // (Its rows are the last first.)
                    let part = |n: u32, of: u32| n as f32 / of as f32;
                    let uv = Rect::new(0.0, 1.0, part(given.size.0, whole.0), -part(given.size.1, whole.1));
                    Some((texture, given.size, uv))
                }
                Some(_) => {
                    // (Out of sight, the window shows none of its surfaces: those that wait go back.)
                    if !site.before.is_empty() {
                        host.forget_texture(&site.key);
                    }
                    None
                }
                None => site.picture.map(|(texture, w, h)| (texture, (w, h), Rect::new(0.0, 0.0, 1.0, 1.0))),
            };
            draw_picture(list, &place, picture, self.scale);
        }
    }

    // ---- The user's hand ----

    fn hit(&self, at: (f32, f32)) -> Option<String> {
        self.all.iter().rev().find(|s| s.holds(at)).map(|s| s.at.id.clone())
    }

    fn send(&mut self, id: &str, input: Input) {
        if let Some(site) = self.site(id) {
            site.page.input(input);
        }
    }

    fn moved(&mut self, id: &str, at: (f32, f32)) {
        if let Some(Rect { x, y, .. }) = self.site(id).map(|s| s.at.bounds) {
            self.send(id, Input::Move { x: f64::from(at.0 - x), y: f64::from(at.1 - y) });
        }
    }

    fn give_keys(&mut self, to: Option<String>) {
        if self.keys == to {
            return;
        }
        self.keys = to;
        if let Some(id) = self.keys.clone()
            && let Some(site) = self.site(&id)
        {
            site.news.insert("focus", "true".to_owned());
            self.keys_taken = true;
            self.woken.store(true, Ordering::Release);
        }
        self.say_windows();
    }

    /// Whether a press gave one of them the keys, once: what had the focus in the window's own page has it no more, as when
    /// one presses in an iframe.
    pub fn took_keys(&mut self) -> bool {
        std::mem::take(&mut self.keys_taken)
    }

    /// `at` in the page's points, for all that follow.
    pub fn pointer(&mut self, kind: PointerKind, at: (f32, f32), button: u32, mods: i32) -> Route {
        let bit = 1u32 << button.min(31);
        let target = match &self.held {
            Some((id, _)) => Some(id.clone()),
            None => self.hit(at),
        };
        let main_left = self.over.is_none() && target.is_some();
        if self.over != target
            && let Some(left) = std::mem::replace(&mut self.over, target.clone())
        {
            self.send(&left, Input::Leave);
        }
        if kind == PointerKind::Down && self.held.is_none() {
            self.give_keys(target.clone());
        }
        let Some(id) = target else { return Route { taken: false, main_left } };
        self.moved(&id, at);
        match kind {
            PointerKind::Down | PointerKind::Up => {
                let down = kind == PointerKind::Down;
                let was = self.held.as_ref().map_or(0, |(_, buttons)| *buttons);
                if !down && was & bit == 0 {
                    // (Pressed over the window's page, let go here: its page's to hear.)
                    return Route { taken: false, main_left };
                }
                let buttons = if down { was | bit } else { was & !bit };
                self.held = (buttons != 0).then(|| (id.clone(), buttons));
                self.send(&id, Input::Button { button: button as i32, action: i32::from(down), mods });
            }
            _ => {}
        }
        Route { taken: true, main_left }
    }

    /// A press and its release (`--click`). False: over none of them.
    pub fn click(&mut self, at: (f32, f32)) -> bool {
        self.pointer(PointerKind::Move, at, 0, 0);
        self.pointer(PointerKind::Down, at, 0, 0).taken && self.pointer(PointerKind::Up, at, 0, 0).taken
    }

    /// The pointer has left the window. True: it was over one of them.
    pub fn leave(&mut self) -> bool {
        if self.held.is_some() {
            return true;
        }
        match self.over.take() {
            Some(id) => {
                self.send(&id, Input::Leave);
                true
            }
            None => false,
        }
    }

    /// The wheel, a trackpad's scroll or a pinch, over one of them.
    pub fn over(&mut self, at: (f32, f32), input: Input) -> bool {
        let Some(id) = self.hit(at) else { return false };
        self.moved(&id, at);
        self.send(&id, input);
        true
    }

    /// A key, a character or an input method's word, for the one that has the keys.
    pub fn typed(&mut self, input: Input) -> bool {
        let Some(id) = self.keys.clone() else { return false };
        // (The clipboard is the user's: its wall closes it to the page, and nothing is typed in its place yet.)
        self.send(&id, input);
        true
    }

    pub fn composed(&mut self, c: &Composing) -> bool {
        self.keys.is_some() && self.typed(Input::Compose(c.clone()))
    }

    pub fn cursor(&self) -> Option<CursorShape> {
        let id = self.over.as_ref()?;
        self.all.iter().find(|s| s.at.id == *id).map(|s| CursorShape::Keyword(s.cursor))
    }
}

impl Drop for Sites {
    fn drop(&mut self) {
        web_sites::hears_its_page(false);
        self.all.clear();
        lilyframe_embed::sites::forget();
    }
}

/// 0xAARRGGBB as the engine's textures have them: red, green, blue, alpha.
fn rgba(pixels: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len() * 4);
    for &p in pixels {
        out.extend_from_slice(&(p.rotate_left(8)).to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_pixel_keeps_its_colours() {
        assert_eq!(super::rgba(&[0x80_11_22_33]), [0x11, 0x22, 0x33, 0x80]);
    }
}
