//! The pages the inspector can show in a window whose program gives it several (an Electron window's views, a browser's
//! tabs), each running in a process of its own (docs/inspector.md, "Several pages"). The panel stays the window's: its
//! UI, its place and its keys. What the UI asks goes to the chosen page's FrogLight over the inspector's own endpoint,
//! which that process opened for it alone (`Panel::serve`); its answers and its events come back here.
//!
//! Page 0 is the window's own page, inspected in this process as in any other window.

use std::sync::{Arc, Mutex};

use lilyframe_host::draw::Rect;
use lilyframe_host::json::{self, Json};

use super::RemoteUi;

/// The window's own page.
pub const WINDOW: u64 = 0;

/// A page of the list, as its program names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub title: String,
    pub url: String,
}

/// The pages offered, the one shown, and the link to its process.
#[derive(Default)]
pub struct Pages {
    list: Vec<Entry>,
    current: u64,
    link: Option<RemoteUi>,
    /// The link being made, on a thread: the page's process answers it between two frames, and a page that hangs must
    /// not hold the window.
    joining: Option<Arc<Mutex<Option<std::io::Result<RemoteUi>>>>>,
    /// The UI is not told of the list as it is yet.
    news: bool,
    /// The UI showed another page (or this one's process before it navigated): it starts again on this one.
    restart: bool,
    /// The UI has spoken with a page since it was opened.
    spoke: bool,
    /// What the UI asked before its page's process answered (its `hello`), sent when it does.
    early: Vec<String>,
    /// Device mode as the page's process last left it, to remember (it starts the same in the page shown next).
    device_pref: Option<Json>,
    /// What the program keeps of the window around its pages, in points: above, right, below, left (a browser's bar, a
    /// panel of its own). None: the panel takes its part of the whole window.
    insets: Option<[f32; 4]>,
    /// What the UI is to hear of the program (`program`, `show`), each an event's text.
    said: Vec<String>,
    /// Pick mode and device mode as the page's own process last said them.
    pub picking: bool,
    pub device: bool,
}

/// One request of the UI's, as text, and whether it is the panel's own (its place, its settings, its list) or the page's.
#[derive(Debug, PartialEq, Eq)]
pub struct Asked {
    pub text: String,
    pub own: bool,
    pub id: i64,
    /// The UI starts (`hello`): it is told of the list and of its place.
    pub hello: bool,
    /// The page chosen in the list (`page.select`).
    pub select: Option<u64>,
    /// Whether the UI shows the program's figures (`program.watch`): it is told of them while it does.
    pub watch: Option<bool>,
}

impl Pages {
    /// The list and the page to show, from the program's command (`{pages: [{id, title, url}], current}`). An entry
    /// without an id is left out; a page to show that is not listed is the window's own.
    pub fn set(&mut self, cmd: &Json) {
        let text = |e: &Json, k: &str| e.get(k).and_then(Json::str).unwrap_or("").to_string();
        let list: Vec<Entry> = cmd
            .get("pages")
            .map(|p| p.array())
            .unwrap_or_default()
            .iter()
            .filter_map(|e| {
                let id = e.get("id").and_then(Json::num).filter(|n| *n >= 0.0)? as u64;
                Some(Entry { id, title: text(e, "title"), url: text(e, "url") })
            })
            .collect();
        let asked = cmd.get("current").and_then(Json::num).filter(|n| *n >= 0.0).map(|n| n as u64).unwrap_or(self.current);
        let current = if list.iter().any(|e| e.id == asked) { asked } else { WINDOW };
        if list != self.list || current != self.current {
            self.news = true;
        }
        self.insets = cmd.get("insets").map(|i| {
            let side = |k: &str| i.get(k).and_then(Json::num).filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(0.0) as f32;
            [side("top"), side("right"), side("bottom"), side("left")]
        });
        self.list = list;
        if current != self.current {
            self.current = current;
            self.let_go();
            self.restart = true;
        }
    }

    /// Whether the program gave any page.
    pub fn listed(&self) -> bool {
        !self.list.is_empty()
    }

    /// Whether the page shown runs in another process.
    pub fn away(&self) -> bool {
        self.current != WINDOW
    }

    /// Whether the panel is docked in the part of the window the program keeps for its pages.
    pub fn has_area(&self) -> bool {
        self.away() && self.insets.is_some()
    }

    /// That part of the window's `bounds`, in the list's units (`zoom` points each); all of it when the program said
    /// none, or for the window's own page.
    pub fn within(&self, bounds: Rect, zoom: f32) -> Rect {
        let Some(i) = self.insets.filter(|_| self.away()) else { return bounds };
        let [top, right, bottom, left] = i.map(|v| v / zoom);
        let (x, y) = (bounds.x + left.min(bounds.w), bounds.y + top.min(bounds.h));
        Rect::new(x, y, (bounds.w - left - right).max(0.0), (bounds.h - top - bottom).max(0.0))
    }

    pub fn current(&self) -> u64 {
        self.current
    }

    /// The link to the page's process closed, with what was known of it.
    fn let_go(&mut self) {
        (self.link, self.joining) = (None, None);
        (self.picking, self.device) = (false, false);
        self.news = true;
    }

    /// The panel closed: its page's process hears it from the link, and closes its own side.
    pub fn close(&mut self) {
        self.said.clear();
        self.let_go();
        (self.restart, self.spoke) = (false, false);
        self.early.clear();
    }

    /// Device mode as the page's process left it, when it changed.
    pub fn take_device(&mut self) -> Option<Json> {
        self.device_pref.take()
    }

    /// Page `id`'s process answers at `url` (its endpoint, with its token): connected to, when it is the page shown.
    pub fn connect(&mut self, id: u64, url: &str) {
        if id != self.current || id == WINDOW {
            return;
        }
        self.let_go();
        let joining = Arc::new(Mutex::new(None));
        self.joining = Some(joining.clone());
        let url = url.to_string();
        std::thread::spawn(move || {
            let made = RemoteUi::connect(&url);
            *joining.lock().unwrap_or_else(|p| p.into_inner()) = Some(made);
            crate::js::wake();
        });
    }

    /// The link the thread made, once it is.
    fn join(&mut self) {
        let made = self.joining.as_ref().and_then(|j| j.lock().unwrap_or_else(|p| p.into_inner()).take());
        match made {
            Some(Ok(link)) => {
                (self.link, self.joining) = (Some(link), None);
                self.restart |= self.spoke;
                self.news = true;
                for text in std::mem::take(&mut self.early) {
                    if !self.restart {
                        self.send(&text);
                    }
                }
            }
            // (Never the address: its token is in it.)
            Some(Err(e)) => {
                self.joining = None;
                eprintln!("inspector: page {} could not be reached: {}", self.current, e.kind());
            }
            None => {}
        }
    }

    pub fn connected(&self) -> bool {
        self.link.is_some()
    }

    /// Whether the UI is to start again on the page now shown (once).
    pub fn take_restart(&mut self) -> bool {
        // (Not before the new page's process answers: the page before stays readable until then.)
        if self.away() && self.link.is_none() {
            return false;
        }
        std::mem::take(&mut self.restart)
    }

    /// The UI was opened: it is to be told of the list, and has spoken with no page.
    pub fn ui_opened(&mut self) {
        self.news = true;
        (self.restart, self.spoke) = (false, false);
        self.early.clear();
    }

    /// The UI started (`hello`): it is told of the list again.
    pub fn greet(&mut self) {
        self.news = true;
    }

    /// The program's figures for the Performance panel (`{"event":"program","figures":…}`): the last ones only.
    pub fn figures(&mut self, figures: &Json) {
        self.said.retain(|e| !e.starts_with("{\"event\":\"program\""));
        self.said.push(format!("{{\"event\":\"program\",\"figures\":{}}}", json::stringify(figures)));
    }

    /// The panel the program asks the UI, open already, to show.
    pub fn show(&mut self, view: &str) {
        self.said.push(format!("{{\"event\":\"show\",\"view\":{}}}", json::quote(view)));
    }

    /// Something came from the page's process, or is to be told to the UI: a frame is wanted.
    pub fn pending(&mut self) -> bool {
        self.join();
        self.news || !self.said.is_empty() || self.restart && (!self.away() || self.link.is_some()) || self.link.as_ref().is_some_and(|l| l.pending())
    }

    /// The list for the UI (`pages`), when it changed since it was told. `waiting`: the page's process has not answered.
    pub fn take_news(&mut self) -> Option<String> {
        let said = std::mem::take(&mut self.said);
        let list = self.take_list();
        let all: Vec<String> = list.into_iter().chain(said).collect();
        (!all.is_empty()).then(|| all.join(","))
    }

    fn take_list(&mut self) -> Option<String> {
        if !std::mem::take(&mut self.news) {
            return None;
        }
        let pages: Vec<String> = self
            .list
            .iter()
            .map(|e| format!("{{\"id\":{},\"title\":{},\"url\":{}}}", e.id, json::quote(&e.title), json::quote(&e.url)))
            .collect();
        Some(format!(
            "{{\"event\":\"pages\",\"pages\":[{}],\"current\":{},\"waiting\":{}}}",
            pages.join(","),
            self.current,
            self.away() && self.link.is_none()
        ))
    }

    /// Requests to the page's process (a JSON array's text). One that has not answered yet gets them when it does; one
    /// that is gone does not: the UI starts again on the page that follows it.
    pub fn send(&mut self, text: &str) {
        match self.link.as_ref() {
            Some(link) => {
                self.spoke = true;
                if !link.send(text) {
                    self.let_go();
                }
            }
            None if !self.spoke && self.early.len() < 64 => self.early.push(text.to_string()),
            None => {}
        }
    }

    /// What the page's process said since the last call: answers and events, each a JSON array's text.
    pub fn heard(&mut self) -> Vec<String> {
        let Some(link) = self.link.as_ref() else { return Vec::new() };
        let heard = link.take();
        for text in &heard {
            // (What changes what the panel's own keys do; the other answers are not read here.)
            if !["\"event\"", "\"pick\"", "\"device\""].iter().any(|k| text.contains(k)) {
                continue;
            }
            let Some(Json::Array(list)) = json::parse(text) else { continue };
            for m in &list {
                if let Some(r) = m.get("result") {
                    if let Some(on) = r.get("pick").and_then(Json::boolean) {
                        self.picking = on;
                    } else if let (Some(on), Some(_)) = (r.get("on").and_then(Json::boolean), r.get("zoom")) {
                        self.device = on;
                    }
                    continue;
                }
                let on = m.get("on").and_then(Json::boolean);
                match (m.get("event").and_then(Json::str), on) {
                    (Some("pick"), Some(on)) => self.picking = on,
                    (Some("picked"), _) => self.picking = false,
                    (Some("device"), Some(on)) => {
                        self.device = on;
                        self.device_pref = Some(m.clone());
                    }
                    _ => {}
                }
            }
        }
        // The process ended (its tab closed or went elsewhere): what it said last is given, then its page is waited for.
        if self.link.as_ref().is_some_and(|l| l.closed()) {
            self.let_go();
        }
        heard
    }
}

/// The UI's requests (a JSON array's text) one by one, each the panel's own or the page's.
pub fn split(batch: &str) -> Vec<Asked> {
    json::array_items(batch)
        .map(|r| {
            let op = r.get("op").and_then(Json::str).unwrap_or("");
            let select = (op == "page.select").then(|| r.get("page").and_then(Json::num).filter(|n| *n >= 0.0).map(|n| n as u64)).flatten();
            let id = r.get("id").and_then(Json::int).unwrap_or(0);
            Asked { id, hello: op == "hello", text: json::stringify(&r), own: matches!(op, "dock" | "close" | "prefs.set" | "page.select"), select, watch: (op == "program.watch").then(|| r.get("on").and_then(Json::boolean) == Some(true)) }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(p: &mut Pages, text: &str) {
        p.set(&json::parse(text).unwrap());
    }

    /// The list follows the program's: a title changed, a page gone; the UI is told once of each change, and a page
    /// shown that is no longer listed gives its place to the window's own.
    #[test]
    fn the_list_is_the_program_s() {
        let mut p = Pages::default();
        assert!(!p.away() && !p.pending());
        set(&mut p, r#"{"pages":[{"id":3,"title":"Un \"titre\"","url":"https://a.test/"},{"id":4,"title":"Deux"},{"title":"sans id"}],"current":4}"#);
        assert!(p.away() && p.current() == 4);
        assert_eq!(
            p.take_news().unwrap(),
            r#"{"event":"pages","pages":[{"id":3,"title":"Un \"titre\"","url":"https://a.test/"},{"id":4,"title":"Deux","url":""}],"current":4,"waiting":true}"#
        );
        assert!(p.take_news().is_none(), "told once");
        set(&mut p, r#"{"pages":[{"id":3,"title":"Un \"titre\"","url":"https://a.test/"},{"id":4,"title":"Deux"}],"current":4}"#);
        assert!(p.take_news().is_none(), "the same list is no news");
        // The program's figures and the panel it asks for: the last figures only.
        p.figures(&json::parse(r#"{"n":1}"#).unwrap());
        p.show("performance");
        p.figures(&json::parse(r#"{"n":2}"#).unwrap());
        assert_eq!(p.take_news().unwrap(), r#"{"event":"show","view":"performance"},{"event":"program","figures":{"n":2}}"#);
        assert!(p.take_news().is_none(), "told once");
        let asked = split(r#"[{"id":1,"op":"program.watch","on":true},{"id":2,"op":"stats"}]"#);
        assert_eq!(asked.iter().map(|a| (a.watch, a.own)).collect::<Vec<_>>(), [(Some(true), false), (None, false)]);
        set(&mut p, r#"{"pages":[{"id":3,"title":"Un"}],"current":4}"#);
        assert_eq!(p.current(), WINDOW, "its page closed");
        assert!(p.take_restart(), "the UI starts again on the window's own page");
        assert!(!p.take_restart(), "once");
    }

    /// A page whose process has not answered keeps the UI as it was: it starts again when the process does.
    #[test]
    fn the_ui_waits_for_the_page_s_process() {
        let mut p = Pages::default();
        set(&mut p, r#"{"pages":[{"id":3},{"id":4}],"current":3}"#);
        assert!(!p.take_restart());
        let server = lilyframe_host::inspect_agent::AgentServer::bind(0).unwrap();
        p.connect(4, &server.url());
        assert!(!p.connected(), "not the page shown");
        // (Its handshake is answered on another thread, as another process would.)
        let url = server.url();
        let t = std::thread::spawn(move || {
            let mut server = server;
            for _ in 0..400 {
                server.poll();
                std::thread::sleep(std::time::Duration::from_millis(5));
                if server.connected() > 0 {
                    break;
                }
            }
            server
        });
        p.connect(3, &url);
        for _ in 0..400 {
            if p.pending() && p.connected() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(p.connected());
        assert!(p.take_restart());
        drop(t.join().unwrap());
        for _ in 0..400 {
            if p.pending() && p.heard().is_empty() && !p.connected() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!p.connected() && p.current() == 3, "its process ended: the page is waited for");
    }

    /// What is the panel's own stays here; all else is the page's, as the UI wrote it.
    #[test]
    fn requests_go_to_the_page_or_stay_the_panel_s() {
        let asked = split(r#"[{"id":1,"op":"hello"},{"id":2,"op":"dock","side":"bottom"},{"id":3,"op":"page.select","page":7},{"id":4,"op":"console.eval","code":"[\"}\"]"}]"#);
        assert_eq!(asked.iter().map(|a| a.own).collect::<Vec<_>>(), [false, true, true, false]);
        assert_eq!(asked[2].select, Some(7));
        assert_eq!(json::parse(&asked[3].text).unwrap().get("code").and_then(Json::str), Some("[\"}\"]"));
        assert!(split("not json").is_empty());
    }
}
