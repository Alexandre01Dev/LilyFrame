//! A page script's `<audio>` and `<video>`: the players (`media::element`) of a page that has no script bridge, where media.js
//! holds them for a page in JavaScript.
//!
//! std.dom has no word for "play": an element plays by its attributes, as a browser reads them. `src` names a file of the
//! page's site (`#t=12.5`: where it starts), `autoplay` has it play once it can to its end, `loop` starts it again, `muted`
//! silences it, `preload="none"` leaves its file alone until it has `autoplay`. Without `src`, or taken out of the page, it stops and
//! its player goes; put back, it starts over. The page hears `loadedmetadata`, `loadeddata`, `canplay`, `canplaythrough`, `play`,
//! `playing`, `waiting`, `pause`, `ended` and `error`, none of which bubbles. No file of the web is played: an address with a
//! scheme is an `error`.

use super::{Ev, FrogletWorld};
use crate::json::{self, Json};

/// An element, as its page wrote it and as its player last said.
#[derive(Default)]
struct Sound {
    node: i32,
    src: String,
    /// Its player's number, 0 for none.
    key: u32,
    /// Where it starts, in seconds, until its player was told.
    start: f64,
    /// HAVE_NOTHING (0) to HAVE_ENOUGH_DATA (4).
    ready: i64,
    /// It began by itself: once for each file, as a browser.
    begun: bool,
    playing: bool,
    ended: bool,
    looping: bool,
    muted: bool,
    /// It was in the page at the last look.
    placed: bool,
    /// Its file waits for `autoplay` (`preload="none"`).
    waits: bool,
}

/// What a page script keeps of its media elements.
pub(super) struct Media {
    all: Vec<Sound>,
    /// The page's folder, `file:///…/`.
    folder: String,
    /// What the host answers an operation of a page's scripts with.
    pub(super) ask: fn(&str, &str) -> Option<String>,
}

impl Default for Media {
    fn default() -> Media {
        Media { all: Vec::new(), folder: String::new(), ask: crate::scripts::host_op }
    }
}

impl Media {
    /// The page's own address: what its files are named from.
    pub(super) fn page_is(&mut self, href: &str) {
        let page = href.split(['?', '#']).next().unwrap_or("");
        self.folder = page.rfind('/').map_or(String::new(), |at| page[..=at].to_owned());
    }

    /// An element was made: followed when it is one of these.
    pub(super) fn made(&mut self, node: i32, tag: Option<&str>) {
        if tag.is_some_and(is_media) {
            self.all.push(Sound { node, ..Sound::default() });
        }
    }

    /// The address its player opens: a file of the site, by its place from the page's; None for anything else.
    fn address(&self, src: &str) -> Option<String> {
        let path = src.split('#').next().unwrap_or("").trim();
        if path.is_empty() || path.len() > 4096 || path.contains([':', '\\', '\t', '\n']) || path.starts_with("//") || !self.folder.starts_with("file:") {
            return None;
        }
        Some(if path.starts_with('/') { format!("file://{path}") } else { format!("{}{path}", self.folder) })
    }

    fn of(&mut self, node: i32) -> Option<&mut Sound> {
        self.all.iter_mut().find(|s| s.node == node)
    }
}

fn is_media(tag: &str) -> bool {
    tag.eq_ignore_ascii_case("audio") || tag.eq_ignore_ascii_case("video")
}

/// `#t=12.5`, `#t=npt:12.5`, `#t=12.5,20`: the seconds it starts at, 0 without one.
fn start_of(src: &str) -> f64 {
    let Some((_, fragment)) = src.split_once('#') else { return 0.0 };
    let at = fragment.split('&').find_map(|part| part.strip_prefix("t=")).unwrap_or("");
    let at = at.strip_prefix("npt:").unwrap_or(at).split(',').next().unwrap_or("");
    at.parse::<f64>().ok().filter(|t| t.is_finite() && *t > 0.0).unwrap_or(0.0)
}

impl FrogletWorld {
    /// At the end of a call of the host's: what the page changed of its elements told to their players, what those say told to
    /// the page; twice at most, for what the page changes as it hears it.
    pub(in crate::froglet) fn media_turn(&mut self) {
        for _ in 0..2 {
            let Some(dom) = self.dom.as_ref().filter(|d| !d.media.all.is_empty()) else { return };
            for node in dom.media.all.iter().map(|s| s.node).collect::<Vec<_>>() {
                self.media_follow(node);
            }
            if !self.media_news() {
                return;
            }
        }
    }

    fn media_ask(&mut self, op: &str, arg: &str) -> Option<String> {
        (self.dom().media.ask)(op, arg)
    }

    fn media_fire(&mut self, node: i32, kind: &str) {
        self.fire(Some(node), Ev { kind: kind.into(), ..Ev::default() }, false);
    }

    /// Its player let go of, and what it had said forgotten.
    fn media_close(&mut self, node: i32) {
        let Some(sound) = self.dom().media.of(node) else { return };
        let key = std::mem::take(&mut sound.key);
        (sound.ready, sound.begun, sound.playing, sound.ended, sound.waits) = (0, false, false, false, false);
        if key != 0 {
            self.media_ask("media.close", &key.to_string());
        }
    }

    /// The attributes of `node` now, against those its player has.
    fn media_follow(&mut self, node: i32) {
        if !self.tag_of(node).is_some_and(is_media) {
            // (Let go of by the page and by `collect`.)
            self.media_close(node);
            self.dom().media.all.retain(|s| s.node != node);
            return;
        }
        let (src, autoplay) = (self.attr(node, "src").unwrap_or("").trim().to_owned(), self.attr(node, "autoplay").is_some());
        let (looping, muted) = (self.attr(node, "loop").is_some(), self.attr(node, "muted").is_some());
        let (idle, placed) = (self.attr(node, "preload").is_some_and(|p| p.eq_ignore_ascii_case("none")) && !autoplay, self.in_page(node));
        let Some(sound) = self.dom().media.of(node) else { return };
        let left = std::mem::replace(&mut sound.placed, placed) && !placed;
        let came = placed && sound.key == 0 && !sound.waits && !sound.src.is_empty() && !left && sound.start < 0.0;
        let changed = sound.src != src;
        if left {
            // (`start` below zero: it is opened again if it comes back.)
            let was = sound.playing;
            self.media_close(node);
            if let Some(sound) = self.dom().media.of(node) {
                sound.start = -1.0;
            }
            if was {
                self.media_fire(node, "pause");
            }
            if !changed {
                return;
            }
        }
        if changed {
            self.media_close(node);
        }
        let waited = self.dom().media.of(node).is_some_and(|s| s.waits) && !idle;
        if changed || waited || came {
            let Some(sound) = self.dom().media.of(node) else { return };
            sound.start = start_of(&src);
            sound.waits = idle && !src.is_empty();
            sound.src = src;
            if !sound.src.is_empty() && !sound.waits {
                self.media_open(node, looping, muted);
            }
        }
        let Some(sound) = self.dom().media.of(node).filter(|s| s.key != 0) else { return };
        let key = sound.key;
        if std::mem::replace(&mut sound.looping, looping) != looping {
            self.media_ask("media.loop", &format!("{key}\t{}", u8::from(looping)));
        }
        if self.dom().media.of(node).is_some_and(|s| std::mem::replace(&mut s.muted, muted) != muted) {
            self.media_ask("media.volume", &format!("{key}\t1\t{}", u8::from(muted)));
        }
        if autoplay {
            self.media_begin(node);
        }
    }

    fn media_open(&mut self, node: i32, looping: bool, muted: bool) {
        let video = self.tag_of(node).is_some_and(|t| t.eq_ignore_ascii_case("video"));
        let host = self.host_id(node);
        let media = &mut self.dom().media;
        let address = media.of(node).map(|s| s.src.clone()).and_then(|src| media.address(&src));
        let opened = address.and_then(|a| self.media_ask("media.open", &format!("file\t{}\t{a}", u8::from(video))));
        let Some(key) = opened.as_deref().and_then(|o| o.strip_prefix('+')).and_then(|k| k.parse::<u32>().ok()) else {
            let src = self.dom().media.of(node).map(|s| s.src.clone()).unwrap_or_default();
            eprintln!("froglet: the page's <{}> does not play '{src}': {}", if video { "video" } else { "audio" }, opened.as_deref().unwrap_or("not a file of its site"));
            self.media_fire(node, "error");
            return;
        };
        if let Some(sound) = self.dom().media.of(node) {
            (sound.key, sound.looping, sound.muted) = (key, looping, muted);
        }
        self.media_ask("media.at", &format!("{key}\t{host}"));
        if looping {
            self.media_ask("media.loop", &format!("{key}\t1"));
        }
        if muted {
            self.media_ask("media.volume", &format!("{key}\t1\t1"));
        }
    }

    /// It plays by itself, once it can to its end.
    fn media_begin(&mut self, node: i32) {
        let Some(sound) = self.dom().media.of(node).filter(|s| s.key != 0 && s.ready == 4 && !s.begun) else { return };
        (sound.begun, sound.playing) = (true, true);
        let key = sound.key;
        self.media_ask("media.play", &key.to_string());
        self.media_fire(node, "play");
        self.media_fire(node, "playing");
    }

    /// What the players say since they were last asked. Whether any did.
    fn media_news(&mut self) -> bool {
        let keys: Vec<String> = self.dom().media.all.iter().filter(|s| s.key != 0).map(|s| s.key.to_string()).collect();
        if keys.is_empty() {
            return false;
        }
        let said = self.media_ask("media.poll", &keys.join("\t")).and_then(|t| json::parse(&t));
        let Some(said) = said.filter(|s| !s.array().is_empty()) else { return false };
        for state in said.array() {
            let int = |name: &str| state.get(name).and_then(Json::int);
            let Some(node) = int("id").and_then(|id| self.dom().media.all.iter().find(|s| i64::from(s.key) == id).map(|s| s.node)) else { continue };
            if let Some(error) = state.get("error").filter(|e| !e.array().is_empty()) {
                eprintln!("froglet: a sound of the page stopped: {}", error.array().get(1).and_then(Json::str).unwrap_or(""));
                self.media_close(node);
                self.media_fire(node, "error");
                continue;
            }
            self.media_ready(node, int("ready").unwrap_or(0));
            if state.get("ended").and_then(Json::boolean) == Some(true)
                && let Some(sound) = self.dom().media.of(node).filter(|s| s.key != 0 && !s.ended && s.playing)
            {
                (sound.ended, sound.playing) = (true, false);
                let key = sound.key;
                self.media_ask("media.pause", &key.to_string());
                self.media_fire(node, "pause");
                self.media_fire(node, "ended");
            }
        }
        true
    }

    fn media_ready(&mut self, node: i32, ready: i64) {
        let Some(sound) = self.dom().media.of(node) else { return };
        let (was, start, key) = (std::mem::replace(&mut sound.ready, ready), sound.start, sound.key);
        if was == ready {
            return;
        }
        if was == 0 {
            if start > 0.0 {
                sound.start = 0.0;
                self.media_ask("media.seek", &format!("{key}\t{start}"));
            }
            self.media_fire(node, "loadedmetadata");
        }
        let playing = |w: &mut FrogletWorld| w.dom().media.of(node).is_some_and(|s| s.playing);
        if was < 2 && ready >= 2 {
            self.media_fire(node, "loadeddata");
        }
        if was >= 3 && ready <= 2 && playing(self) {
            self.media_fire(node, "waiting");
        }
        if was < 3 && ready >= 3 {
            self.media_fire(node, "canplay");
            if playing(self) {
                self.media_fire(node, "playing");
            }
        }
        if ready == 4 {
            if self.attr(node, "autoplay").is_some() {
                self.media_begin(node);
            }
            self.media_fire(node, "canplaythrough");
        }
    }
}
