//! The media elements of a page whose scripts run: a player for each, under a number of its own, so that one never
//! shown plays too (`new Audio()`); the node that shows it is known by its element's id, as a canvas's is. The element
//! (the JS bridge's `src/media.js`) is the master: it opens the player, has its bytes asked for and tells its state to
//! the page; a press on the controls drawn by the view is handed to it, that `play()` and its events go one way.
//!
//! The operations (`host_op`): fields separated by tabs, answered in JSON. Nothing here opens an address: a `file` is
//! one the page's other requests may read, the web's bytes are asked of the page's own network (`media.ask`), a blob's
//! are given by its script.

use super::buffer::Placing;
use super::codecs;
use super::film::{Film, Presses};
use super::player::{Answer, Platform, Player};
use super::{Ticks, from_seconds, seconds};
use crate::json::quote;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

static PLATFORM: OnceLock<Arc<dyn Platform>> = OnceLock::new();

/// The host's decoders, given once at its start (nothing of them is loaded before a page plays something).
pub fn set_platform(platform: Arc<dyn Platform>) {
    let _ = PLATFORM.set(platform);
}
pub fn platform() -> Option<&'static Arc<dyn Platform>> {
    #[cfg(test)]
    if let Some(p) = tests::PLATFORM.with(std::cell::Cell::get) {
        return Some(p);
    }
    PLATFORM.get()
}

/// The most players a page has (Chromium's of a frame, on a desktop).
const MOST_PLAYERS: usize = 75;
/// What is given at once of a file that came whole.
const PIECE: usize = 1 << 20;
/// The most bytes a page gives at once.
const MOST_BYTES: usize = 64 << 20;

/// A state changed, or a picture awaited came: the page's scripts and its frames look at once.
pub fn wake() -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(|| {
        crate::scripts::note_worker_news();
        crate::pty::wake_host_loop();
    })
}

/// A request of a film's bytes under way: the address asked, from which of its bytes, and whether with CORS.
struct Asked {
    answer: crate::electron::Later,
    url: String,
    at: u64,
    cors: bool,
}

struct Element {
    player: Arc<Player>,
    /// Its element's id when it is in the page, 0 (the document's) when not.
    host: i32,
    /// A request of its bytes under way, what came of one, and a file that came whole (its server knows no ranges):
    /// they go from the page's network to the player, never through its scripts.
    asked: Option<Asked>,
    came: Option<Vec<u8>>,
    whole: Option<Vec<u8>>,
    /// The origin its bytes come from (asked without CORS): one site's are not finished by another's (HTML).
    from: Option<String>,
    /// The state's version last told.
    told: u64,
    presses: Presses,
}

/// A page's players.
#[derive(Default)]
pub struct Elements {
    all: HashMap<u32, Element>,
    /// The player each node shows (`Scripts::remap_canvases`).
    pub at: HashMap<usize, u32>,
    /// Its scripts hold its media elements: the view opens none by itself.
    pub scripted: bool,
    /// The number the next player takes: one that loads another address has another.
    opened: u32,
}

impl Elements {
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// The nodes of its elements, found again.
    pub fn place(&mut self, node_of: impl Fn(i32) -> Option<usize>) {
        self.at = self.all.iter().filter_map(|(&key, e)| node_of(e.host).map(|n| (n, key))).collect();
    }

    /// The player a node shows.
    pub fn shown_at(&self, n: usize) -> Option<u32> {
        self.at.get(&n).copied().filter(|key| self.all.contains_key(key))
    }

    /// What the view draws and presses for an element.
    pub(crate) fn film(&self, key: u32) -> Option<Film> {
        self.all.get(&key).map(|e| Film::pressed(e.player.clone(), e.presses.clone()))
    }

    /// An operation of the page's scripts whose argument is text. `file`: a `file:` address's path, one of those its
    /// other requests may read; `node_of`: where an element is in the page.
    pub fn op(&mut self, op: &str, arg: &str, file: impl Fn(&str) -> Option<PathBuf>, node_of: impl Fn(i32) -> Option<usize>) -> Option<String> {
        let mut fields = arg.split('\t');
        let first = fields.next()?;
        let platform = platform()?;
        let decodes = |c| platform.decodes(c);
        match op {
            // `canPlayType`'s answer.
            "media.can" => return Some(codecs::can_play(arg, &decodes).text().into()),
            "media.mse" => return Some(if codecs::segments(arg, &decodes).is_some() { "1" } else { "" }.into()),
            // The states of the players asked that changed since the last time.
            "media.poll" => {
                let mut out = Vec::new();
                for key in arg.split('\t').filter_map(|k| k.parse::<u32>().ok()) {
                    let Some(e) = self.all.get_mut(&key) else { continue };
                    let came = e.came();
                    let version = e.player.state().version;
                    if came.is_some() || version != e.told || !e.presses.lock().is_ok_and(|p| p.is_empty()) {
                        out.push(e.tell(key, came));
                    }
                }
                return Some(format!("[{}]", out.join(",")));
            }
            _ => {}
        }
        if op == "media.open" {
            let (kind, pictures, address) = (first, fields.next()? == "1", fields.next().unwrap_or(""));
            if self.all.len() >= MOST_PLAYERS {
                return Some("too many players".into());
            }
            let from = match kind {
                "web" => super::player::From::Web,
                "source" => super::player::From::Source,
                // (A page from the web reads no file of this machine.)
                "file" => match file(address).filter(|_| !crate::electron::network_page()) {
                    Some(path) => super::player::From::Disk(path),
                    None => return Some("Not allowed to load local resource".into()),
                },
                _ => return None,
            };
            return Some(match Player::new(platform.clone(), from, pictures, wake()) {
                Ok(player) => {
                    self.opened += 1;
                    let e = Element { player: Arc::new(player), host: 0, asked: None, came: None, whole: None, from: None, told: u64::MAX, presses: Presses::default() };
                    self.all.insert(self.opened, e);
                    format!("+{}", self.opened)
                }
                Err(why) => why.to_string(),
            });
        }
        let key = first.parse::<u32>().ok()?;
        if op == "media.close" || op == "media.at" {
            self.at.retain(|_, k| *k != key);
            if op == "media.close" {
                self.all.remove(&key);
            } else {
                let host = fields.next()?.parse::<i32>().ok()?;
                self.all.get_mut(&key)?.host = host;
                if let Some(n) = node_of(host) {
                    self.at.insert(n, key);
                }
            }
            return Some(String::new());
        }
        let e = self.all.get_mut(&key)?;
        if op == "media.ask" {
            // (Asked as the page's other requests of the web are, `fetch.later`: by the main process, its network, with
            // its session's cookies, its listeners, CORS and its rules on private addresses. Empty: no longer wanted.)
            let request = fields.next()?;
            e.asked = None;
            if request.is_empty() {
                return Some(String::new());
            }
            let asked = crate::json::parse(request)?;
            let url = asked.get("url")?.str()?;
            if url.starts_with("file:") || !(crate::electron::answers(url) || crate::scripts::asked_by_page() && crate::electron::asked(url)) {
                return None;
            }
            let range = asked.get("headers").and_then(|h| h.get("range")).and_then(crate::json::Json::str);
            let at = range.and_then(|r| r.strip_prefix("bytes=")?.split('-').next()?.parse().ok()).unwrap_or(0);
            let cors = asked.get("mode").and_then(crate::json::Json::str) != Some("no-cors");
            e.asked = Some(Asked { answer: crate::electron::protocol_fetch_raw_later(request)?, url: url.to_owned(), at, cors });
            return Some("1".into());
        }
        let p = &e.player;
        let mut number = || fields.next().and_then(|f| f.parse::<f64>().ok());
        Some(match op {
            "media.state" => return Some(e.tell(key, None)),
            // What came goes to the player (`at`, the file's length or -1), or is kept whole; a piece of what was kept.
            "media.take" => {
                let (at, total) = (number()?, number()?);
                p.data(at.max(0.0) as u64, (total >= 0.0).then_some(total as u64), e.came.take().unwrap_or_default());
                String::new()
            }
            "media.whole" => {
                e.whole = e.came.take();
                String::new()
            }
            "media.give" => {
                let (at, whole) = (number()?.max(0.0) as usize, e.whole.as_ref()?);
                let from = at.min(whole.len());
                p.data(at as u64, Some(whole.len() as u64), whole[from..whole.len().min(from + PIECE)].to_vec());
                String::new()
            }
            "media.time" => {
                let s = p.state();
                format!("{} {}", seconds(s.now()), u8::from(s.playing()))
            }
            "media.play" => {
                p.play();
                String::new()
            }
            "media.pause" => {
                p.pause();
                String::new()
            }
            "media.seek" => {
                p.seek(from_seconds(number()?));
                String::new()
            }
            "media.rate" => {
                p.set_rate(number()?);
                String::new()
            }
            "media.volume" => {
                p.set_volume(number()? as f32, number()? != 0.0);
                String::new()
            }
            "media.loop" => {
                p.set_looping(number()? != 0.0);
                String::new()
            }
            "media.lost" => {
                p.lost(fields.next().unwrap_or("lost"));
                String::new()
            }
            "media.quality" => {
                let s = p.state();
                format!("[{},{}]", s.presented + s.dropped, s.dropped)
            }
            // The picture shown now, for a canvas: its size and time, its RGBA in base64.
            "media.picture" => {
                let shown = p.picture()?;
                let (w, h) = shown.picture.size();
                format!("{w} {h} {} {}", seconds(shown.pts), crate::files::base64_encode(&shown.picture.rgba()?))
            }
            // How many were shown, and the last one's time (`requestVideoFrameCallback`).
            "media.shown" => {
                // (Asked for as the view does: one drawn only into a canvas has its pictures too.)
                p.picture();
                let s = p.state();
                format!("[{},{}]", s.presented, s.shown_at().map_or("null".into(), |t| seconds(t).to_string()))
            }
            "media.add" => {
                let source = number()? as u32;
                let kind = codecs::segments(fields.next()?, &decodes)?;
                p.add_source(source, kind);
                "1".into()
            }
            "media.change" => {
                let source = number()? as u32;
                p.change_source(source, codecs::segments(fields.next()?, &decodes)?);
                "1".into()
            }
            "media.drop" => {
                p.drop_source(number()? as u32);
                String::new()
            }
            "media.abort" => {
                p.abort(number()? as u32);
                String::new()
            }
            "media.remove" => {
                p.remove(number()? as u32, from_seconds(number()?), from_seconds(number()?));
                String::new()
            }
            "media.ranges" => ranges(&p.ranges(number()? as u32, number()? != 0.0)),
            "media.ended" => {
                p.end_of_stream(number()? != 0.0);
                String::new()
            }
            "media.duration" => {
                p.set_duration(number().filter(|d| d.is_finite()).map(from_seconds));
                String::new()
            }
            _ => return None,
        })
    }

    /// An operation whose argument ends with bytes: 'media.data' (a file's, `id from length|-1`), 'media.append' (a
    /// source buffer's, `id source offset window-start window-end sequence`).
    pub fn bytes(&mut self, op: &str, head: &str, bytes: &[u8]) -> Option<String> {
        let mut fields = head.split(' ');
        let e = self.all.get(&fields.next()?.parse::<u32>().ok()?)?;
        if bytes.len() > MOST_BYTES {
            return Some("0".into());
        }
        let mut number = || fields.next().and_then(|f| f.parse::<f64>().ok());
        match op {
            "media.data" => {
                let (at, total) = (number().filter(|n| *n >= 0.0)? as u64, number()?);
                e.player.data(at, (total >= 0.0).then_some(total as u64), bytes.to_vec());
                Some("1".into())
            }
            "media.append" => {
                let source = number()? as u32;
                let placing = Placing { offset: from_seconds(number()?), window: (from_seconds(number()?), from_seconds(number()?)), sequence: number()? != 0.0 };
                Some(if e.player.append(source, bytes.to_vec(), placing) { "1" } else { "0" }.into())
            }
            _ => None,
        }
    }
}

fn ranges(list: &[(Ticks, Ticks)]) -> String {
    let list: Vec<String> = list.iter().map(|r| format!("[{},{}]", seconds(r.0), seconds(r.1))).collect();
    format!("[{}]", list.join(","))
}

/// What became of an append, for `SourceBuffer`.
fn answer(a: &Answer) -> String {
    match &a.result {
        Err(why) => format!("{{\"source\":{},\"error\":{}}}", a.source, quote(why)),
        Ok(done) => {
            let tracks = done.movie.as_ref().map(|m| {
                let list: Vec<String> = m.tracks.iter().map(|t| format!("[{},{}]", u8::from(t.codec.is_video()), quote(codecs::name(t.codec)))).collect();
                let duration = m.duration.map_or("null".into(), |d| seconds(d).to_string());
                format!(",\"tracks\":[{}],\"duration\":{duration}", list.join(","))
            });
            format!("{{\"source\":{},\"offset\":{}{}}}", a.source, seconds(done.offset), tracks.unwrap_or_default())
        }
    }
}

impl Element {
    /// What is said of a request that was answered (`null`: refused, or it failed), its bytes kept here. Of another site's
    /// answer, asked without CORS, only what became of it (`given`): its status, its length and where it was sent on to were
    /// told to the page's realm, whose arrays a page may watch.
    fn came(&mut self) -> Option<String> {
        let answer = self.asked.as_mut()?.answer.take_raw()?;
        let Asked { url, at, cors, .. } = self.asked.take()?;
        let (answer, raw) = answer.unzip();
        let Some(crate::json::Json::Object(mut said)) = answer.as_deref().and_then(crate::json::parse) else { return Some("null".into()) };
        let (bytes, text) = (said.remove("body64"), said.remove("body"));
        self.came = match bytes {
            _ if raw.as_ref().is_some_and(Option::is_some) => raw.flatten(),
            Some(b) => b.str().and_then(crate::files::base64_decode),
            None => text.as_ref().and_then(crate::json::Json::str).map(|t| t.as_bytes().to_vec()),
        };
        let said = crate::json::Json::Object(said);
        let told = |did: &str| Some(format!("{{\"type\":\"opaque\",\"did\":\"{did}\"}}"));
        let origin = crate::frames::origin_of(said.get("url").and_then(crate::json::Json::str).unwrap_or(&url));
        let moved = !cors && self.from.as_ref().is_some_and(|from| *from != origin);
        if said.get("type").and_then(crate::json::Json::str) == Some("opaque") {
            let bytes = self.came.take().unwrap_or_default();
            let did = if moved { "moved" } else { self.given(&said, at, bytes) };
            if matches!(did, "given" | "whole") {
                self.from = Some(origin);
            }
            return told(did);
        }
        if moved {
            return told("moved");
        }
        if !cors && said.get("status").and_then(crate::json::Json::num).is_some_and(|s| (200.0..300.0).contains(&s)) {
            self.from = Some(origin);
        }
        Some(crate::json::stringify(&said))
    }

    /// Another site's answer to a request of the bytes from `at` on, given to the player as media.js gives the others
    /// (`arrived`): `given`; `whole`, its server knowing no ranges; `failed`; `lost`, which may be asked again.
    fn given(&mut self, said: &crate::json::Json, at: u64, bytes: Vec<u8>) -> &'static str {
        let behind = |key: &str| said.get("behind").and_then(|b| b.get(key));
        let status = behind("status").and_then(crate::json::Json::num).unwrap_or(0.0);
        let range = behind("range").and_then(crate::json::Json::str).unwrap_or("").trim();
        let total = range.rsplit_once('/').and_then(|(_, total)| total.parse::<u64>().ok());
        if status == 416.0 {
            self.player.data(at, Some(total.unwrap_or(at)), Vec::new());
            return "given";
        }
        if !(200.0..300.0).contains(&status) {
            return if status < 400.0 { "lost" } else { "failed" };
        }
        if status == 206.0 {
            let unit = range.get(..6).is_some_and(|u| u.eq_ignore_ascii_case("bytes "));
            if !unit || range[6..].split('-').next().and_then(|from| from.parse::<u64>().ok()) != Some(at) {
                return "failed";
            }
            self.player.data(at, total, bytes);
            return "given";
        }
        self.whole = Some(bytes);
        "whole"
    }

    fn tell(&mut self, id: u32, came: Option<String>) -> String {
        let mut s = self.player.state();
        self.told = s.version;
        let answers: Vec<String> = s.answers.drain(..).map(|a| answer(&a)).collect();
        let presses = self.presses.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default();
        let (w, h) = s.size.unwrap_or((0, 0));
        let duration = match (&s.movie, s.duration) {
            (None, _) => "null".into(),
            // (JSON has no infinity.)
            (_, None) => "-1".into(),
            (_, Some(d)) => seconds(d).to_string(),
        };
        let known = s.movie.as_ref().map_or(String::new(), |m| {
            let list: Vec<String> = m.tracks.iter().map(|t| format!("[{},{}]", u8::from(t.codec.is_video()), quote(codecs::name(t.codec)))).collect();
            list.join(",")
        });
        format!(
            "{{\"id\":{id}{},\"ready\":{},\"duration\":{duration},\"width\":{w},\"height\":{h},\"tracks\":[{known}],\"time\":{},\"seeking\":{},\"seeks\":{},\"ended\":{},\"waiting\":{},\"need\":{},\"error\":{},\"buffered\":{},\"answers\":[{}],\"presses\":[{}]}}",
            came.map_or(String::new(), |c| format!(",\"came\":{c}")),
            s.ready,
            seconds(s.now()),
            s.seeking,
            s.seeks,
            s.ended,
            s.waiting,
            s.need.map_or("null".into(), |(at, blocked)| format!("[{at},{blocked}]")),
            s.error.as_ref().map_or("null".into(), |e| format!("[{},{}]", e.code, quote(&e.why))),
            ranges(&s.buffered),
            answers.join(","),
            presses.iter().map(|(what, value)| format!("[{},{value}]", quote(what))).collect::<Vec<_>>().join(","),
        )
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::json::{Json, parse};
    use std::time::{Duration, Instant};

    thread_local! {
        /// The platform of a test's thread (the process's own is given once, for all).
        pub(super) static PLATFORM: std::cell::Cell<Option<&'static Arc<dyn Platform>>> = const { std::cell::Cell::new(None) };
    }

    const FILM: &[u8] = include_bytes!("fixtures/film.mp4");

    fn page() -> impl FnMut(&str, &str) -> Option<String> {
        PLATFORM.with(|p| p.set(Some(Box::leak(Box::new(super::super::tests::fake())))));
        let mut elements = Elements::default();
        move |op, arg| {
            if let Some((head, name)) = arg.split_once('\n') {
                return elements.bytes(op, head, if name == "film" { FILM } else { name.as_bytes() });
            }
            let file = |url: &str| url.starts_with("file:///site/").then(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/media/fixtures/film.mp4"));
            elements.op(op, arg, file, |id| (id == 7).then_some(3))
        }
    }

    fn until(ask: &mut impl FnMut(&str, &str) -> Option<String>, key: &str, done: impl Fn(&Json) -> bool) -> Json {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            ask("media.shown", key);
            if let Some(Json::Array(mut list)) = parse(&ask("media.poll", key).unwrap())
                && let Some(state) = list.pop()
                && done(&state)
            {
                return state;
            }
            assert!(Instant::now() < end, "{:?}", ask("media.state", key));
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    #[test]
    fn a_page_s_operations_drive_its_players() {
        let mut ask = page();
        assert_eq!(ask("media.can", "video/mp4; codecs=\"avc1.42E01E\"").as_deref(), Some("probably"));
        assert_eq!(ask("media.open", "file\t1\tfile:///etc/passwd").as_deref(), Some("Not allowed to load local resource"));
        assert_eq!(ask("media.open", "file\t1\tfile:///site/film.mp4").as_deref(), Some("+1"));
        assert_eq!(ask("media.open", "web\t1\thttps://a.test/film.mp4").as_deref(), Some("+2"));
        ask("media.at", "1\t7").unwrap();
        ask("media.data", &format!("2 0 {}\nfilm", FILM.len())).unwrap();
        for key in ["1", "2"] {
            let s = until(&mut ask, key, |s| s.get("ready").and_then(Json::int) == Some(4));
            assert_eq!((s.get("width").and_then(Json::int), s.get("error").map(crate::json::stringify)), (Some(96), Some("null".into())));
        }
        // (Told once: nothing changed since.)
        std::thread::sleep(Duration::from_millis(50));
        ask("media.poll", "2").unwrap();
        assert_eq!(ask("media.poll", "2").as_deref(), Some("[]"));
        ask("media.seek", "2\t2.9").unwrap();
        ask("media.play", "2").unwrap();
        until(&mut ask, "2", |s| crate::json::stringify(s).contains("\"ended\":true"));
        ask("media.close", "2").unwrap();
        assert_eq!(ask("media.state", "2"), None);
        for _ in 1..MOST_PLAYERS {
            assert!(ask("media.open", "source\t1\t").unwrap().starts_with('+'));
        }
        assert_eq!(ask("media.open", "source\t1\t").as_deref(), Some("too many players"));
    }

    /// Another site's answer, read here: the bytes to the player where the page asked them, or one word of why not.
    #[test]
    fn another_sites_answer_is_given_to_the_player_here() {
        PLATFORM.with(|p| p.set(Some(Box::leak(Box::new(super::super::tests::fake())))));
        let mut elements = Elements::default();
        let mut op = |op: &str, arg: &str| elements.op(op, arg, |_| None, |_| None);
        op("media.open", "web\t1\thttps://a.test/film.mp4").unwrap();
        let e = elements.all.get_mut(&1).unwrap();
        let mut given = |status: u16, range: &str, at: u64, bytes: &[u8]| {
            let said = parse(&format!("{{\"status\":0,\"type\":\"opaque\",\"behind\":{{\"status\":{status},\"range\":\"{range}\"}}}}")).unwrap();
            e.given(&said, at, bytes.to_vec())
        };
        assert_eq!((given(404, "", 0, b"no"), given(503, "", 0, b""), given(0, "", 0, b""), given(304, "", 0, b"")), ("failed", "failed", "lost", "lost"));
        for range in ["", "bytes", "bytes 5-9/10", "bytes x-9/10", "bytes -1-9/10", "é"] {
            assert_eq!(given(206, range, 0, FILM), "failed", "{range}");
        }
        let end = FILM.len();
        assert_eq!(given(416, &format!("bytes */{end}"), end as u64, b""), "given");
        assert_eq!(given(206, &format!("bytes 0-{}/{end}", end - 1), 0, FILM), "given");
        assert_eq!(given(200, "", 0, FILM), "whole");
        assert_eq!(e.whole.as_deref(), Some(FILM));
        let end = Instant::now() + Duration::from_secs(10);
        while e.player.state().ready < 1 {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    /// Whatever a page's realm may say, nothing breaks.
    #[test]
    fn strange_numbers_do_no_harm() {
        let mut ask = page();
        ask("media.open", "source\t1\t").unwrap();
        ask("media.add", "1\t1\tvideo/mp4; codecs=\"avc1.42E01E\"").unwrap();
        let odd = ["NaN", "Infinity", "-Infinity", "1e300", "-1e300", "-1", "9223372036854775807", "", "x"];
        for a in odd {
            for op in ["seek", "rate", "volume", "loop", "ranges", "ended", "duration", "drop", "abort", "remove", "take", "give", "at", "change", "nothing"] {
                ask(&format!("media.{op}"), &format!("1\t{a}"));
                ask(&format!("media.{op}"), &format!("{a}\t1"));
                for b in odd {
                    ask(&format!("media.{op}"), &format!("1\t{a}\t{b}"));
                    ask(&format!("media.{op}"), &format!("1\t1\t{a}\t{b}"));
                }
            }
            ask("media.play", "1");
            ask("media.add", "1\t1\tvideo/mp4; codecs=\"avc1.42E01E\"");
            for b in odd {
                ask("media.append", &format!("1 1 {a} {b} Infinity 0\nfilm"));
                ask("media.append", &format!("1 1 {a} 0 {b} 1\nfilm"));
                ask("media.append", &format!("1 1 0 {a} {b} 0\nfilm"));
                ask("media.data", &format!("1 {a} {b}\nfilm"));
            }
            std::thread::sleep(Duration::from_millis(30));
            // (The player's thread lives: it still answers.)
            assert!(ask("media.state", "1").is_some());
        }
        ask("media.open", "source\t1\t").unwrap();
        ask("media.add", "2\t1\tvideo/mp4; codecs=\"avc1.42E01E\"").unwrap();
        assert_eq!(ask("media.append", "2 1 0 0 Infinity 0\nfilm").as_deref(), Some("1"));
        until(&mut ask, "2", |s| crate::json::stringify(s).contains("\"source\":1"));
        ask("media.lost", "1\tgone").unwrap();
        until(&mut ask, "1", |s| crate::json::stringify(s).contains("gone"));
    }
}
