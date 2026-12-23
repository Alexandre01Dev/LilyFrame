//! The media elements (src/media.js) over a host whose players say what each test makes them say: the order of the
//! events and promises HTML gives, the requests their bytes are asked with, Media Source Extensions' states.

use crate::*;
use std::collections::VecDeque;
use std::ffi::CString;
use std::os::raw::{c_char, c_int, c_void};

#[derive(Default)]
struct Host {
    /// Whether it has players (`media.can` answers).
    plays: bool,
    asked: Vec<(String, String)>,
    bytes: Vec<(String, String, usize)>,
    /// What the players say, one list a poll.
    news: VecDeque<String>,
    /// What `media.append` answers.
    full: bool,
    opened: u32,
    time: f64,
    ranges: String,
    console: Vec<String>,
}

unsafe extern "C" fn host(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int {
    let state = unsafe { &mut *(user as *mut Host) };
    let op = unsafe { std::str::from_utf8(std::slice::from_raw_parts(op as *const u8, op_length)).unwrap() };
    let raw = if arg.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(arg as *const u8, arg_length) } };
    let answer = if op == "media.data" || op == "media.append" {
        let line = raw.iter().position(|b| *b == b'\n').unwrap();
        state.bytes.push((op.into(), String::from_utf8(raw[..line].into()).unwrap(), raw.len() - line - 1));
        Some(if state.full { "0" } else { "1" }.to_string())
    } else {
        let arg = std::str::from_utf8(raw).unwrap().to_string();
        let first = arg.split('\t').next().unwrap_or("").to_string();
        state.asked.push((op.into(), arg.clone()));
        match op {
            "console" => {
                state.console.push(arg);
                None
            }
            _ if op.starts_with("media.") && !state.plays => None,
            "window.fullscreen" => state.plays.then(|| "1".into()),
            "media.can" => Some(if arg.contains("codecs") { "probably" } else if arg.contains("mp4") || arg.contains("webm") { "maybe" } else { "" }.into()),
            "media.mse" => Some(if arg.contains("codecs") { "1" } else { "" }.into()),
            "media.open" if arg.contains("refused") => Some("Not allowed to load local resource".into()),
            "media.open" => {
                state.opened += 1;
                Some(format!("+{}", state.opened))
            }
            "media.poll" => Some(state.news.pop_front().unwrap_or("[]".into())),
            "media.ask" => Some("1".into()),
            "media.time" => Some(format!("{} 0", state.time)),
            "media.ranges" => Some(if state.ranges.is_empty() { "[]".into() } else { state.ranges.clone() }),
            "media.quality" => Some("[72,3]".into()),
            "media.shown" => Some("[5,0.2]".into()),
            "media.picture" if first == "1" => Some("1 1 0.2 /wAA/w==".into()),
            _ if op.starts_with("media.") => Some(String::new()),
            _ => None,
        }
    };
    if let Some(text) = answer {
        unsafe { lfjs_result(js, text.as_ptr().cast(), text.len()) };
    }
    0
}

pub(super) struct Page {
    js: *mut Lfjs,
    host: Box<Host>,
    clock: f64,
}

impl Page {
    pub(super) fn new(plays: bool, network: bool, html: &str) -> Page {
        let mut host = Box::new(Host { plays, ..Default::default() });
        let user = (&mut *host) as *mut Host as *mut c_void;
        let js = unsafe { lfjs_new(Some(self::host), user, 64 << 20, 1 << 20, LFJS_DOM) };
        assert!(!js.is_null());
        unsafe { lfjs_set_budget(js, 5000) };
        // (As froglight grants a page: the network, which a media element of a page from the web is not to take.)
        let net = r#"{"net":{"allow":["*"]}}"#;
        assert_eq!(unsafe { lfjs_set_capabilities(js, net.as_ptr().cast(), net.len()) }, 0);
        let mut page = Page { js, host, clock: 0.0 };
        let (html, href) = (format!("{html:?}"), if network { "https://site.test/watch" } else { "file:///site/page.html" });
        page.call("__lily_load", &format!(r#"{{"href":"{href}","network":{network},"html":{html},"frameScripts":true}}"#));
        page.call("__lily_run", "");
        page.turn();
        page
    }

    pub(super) fn call(&mut self, name: &str, arg: &str) -> String {
        let name = CString::new(name).unwrap();
        let status = unsafe { lfjs_call(self.js, name.as_ptr(), arg.as_ptr().cast(), arg.len()) };
        unsafe { lfjs_run_jobs(self.js) };
        assert_eq!(status, LFJS_OK, "{}", self.said(true));
        self.said(false)
    }

    pub(super) fn eval(&mut self, code: &str) -> String {
        let status = unsafe { lfjs_eval(self.js, code.as_ptr().cast(), code.len(), c"media-test.js".as_ptr(), 0) };
        unsafe { lfjs_run_jobs(self.js) };
        assert_eq!(status, LFJS_OK, "{}", self.said(true));
        self.said(false)
    }

    fn said(&self, error: bool) -> String {
        let mut n = 0usize;
        let p = unsafe { if error { lfjs_error(self.js, &mut n) } else { lfjs_text(self.js, &mut n) } };
        unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n)) }.into_owned()
    }

    /// Some turns of the event loop, a millisecond apart.
    fn turn(&mut self) {
        for _ in 0..6 {
            self.clock += 1.0;
            let clock = self.clock.to_string();
            self.call("__lily_pump", &clock);
        }
        self.call("__lily_mutations", "");
    }

    /// Time goes on by `ms`, for one turn.
    pub(super) fn pass(&mut self, ms: f64) {
        self.clock += ms;
        let clock = self.clock.to_string();
        self.call("__lily_pump", &clock);
    }

    /// The operations asked until now forgotten.
    pub(super) fn forget(&mut self) {
        self.host.asked.clear();
    }

    /// What player 1 says: a state with these fields over a film of 10 s, 64×36, that wants nothing.
    fn says(&mut self, fields: &str) {
        let mut state: serde::Fields = serde::fields(
            r#"{"id":1,"ready":0,"duration":10,"width":64,"height":36,"tracks":[],"time":0,"seeking":false,"seeks":0,"ended":false,"waiting":false,"need":null,"error":null,"buffered":[[0,10]],"answers":[],"presses":[]}"#,
        );
        for (k, v) in serde::fields(fields) {
            match state.iter_mut().find(|(name, _)| *name == k) {
                Some(f) => f.1 = v,
                None => state.push((k, v)),
            }
        }
        let text: Vec<String> = state.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect();
        self.host.news.push_back(format!("[{{{}}}]", text.join(",")));
        self.turn();
    }

    pub(super) fn ops(&self, op: &str) -> Vec<String> {
        self.host.asked.iter().filter(|(o, _)| o == op).map(|(_, a)| a.replace('\t', " ")).collect()
    }

    /// The events noted since the last time.
    pub(super) fn log(&mut self) -> String {
        self.eval("log.splice(0).join(' ')")
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        unsafe { lfjs_free(self.js) };
    }
}

/// An object's fields, as text (what the states above are made of).
mod serde {
    pub type Fields = Vec<(String, String)>;

    pub fn fields(object: &str) -> Fields {
        let inner = object.trim().strip_prefix('{').and_then(|s| s.strip_suffix('}')).unwrap();
        let (mut depth, mut quoted, mut from, mut out) = (0, false, 0, Vec::new());
        for (i, c) in inner.char_indices().chain([(inner.len(), ',')]) {
            match c {
                '"' => quoted = !quoted,
                '[' | '{' if !quoted => depth += 1,
                ']' | '}' if !quoted => depth -= 1,
                ',' if !quoted && depth == 0 => {
                    let (k, v) = inner[from..i].split_once(':').unwrap();
                    out.push((k.trim().trim_matches('"').to_string(), v.trim().to_string()));
                    from = i + 1;
                }
                _ => {}
            }
        }
        out
    }
}

const LOG: &str = "<script>var log = []; var EVENTS = 'loadstart progress suspend abort error emptied stalled loadedmetadata loadeddata canplay canplaythrough playing waiting seeking seeked ended durationchange timeupdate play pause ratechange resize volumechange'.split(' ');\
function watch(e) { for (const t of EVENTS) e.addEventListener(t, () => log.push(t)); return e; }</script>";

/// A page with a video whose events are noted from its start tag on.
fn video(network: bool, attributes: &str) -> Page {
    Page::new(true, network, &format!("<!doctype html><body>{LOG}<video id=v {attributes}></video><script>var v = watch(document.getElementById('v'));</script></body>"))
}

#[test]
fn a_page_without_media_compiles_nothing_of_it() {
    let mut p = Page::new(true, false, "<!doctype html><body><p id=a>hello</p><video id=v></video></body>");
    p.eval("const d = document.createElement('div'); d.innerHTML = '<b>x</b><audio></audio>'; document.body.append(d); d.remove(); 0");
    p.turn();
    assert!(p.host.asked.iter().all(|(op, _)| !op.starts_with("media.")), "{:?}", p.host.asked);
    assert_eq!(p.eval("[typeof MediaSource, 'play' in HTMLMediaElement.prototype, HTMLMediaElement.prototype.play.name, HTMLVideoElement.prototype.play === HTMLAudioElement.prototype.play].join()"), "function,true,play,true");
    assert!(!p.ops("media.can").is_empty());
}

#[test]
fn a_video_tells_what_it_loads_in_html_s_order() {
    let mut p = video(true, "src='/film.mp4'");
    assert_eq!(p.log(), "loadstart");
    assert_eq!(p.ops("media.open"), ["web 1 https://site.test/film.mp4"]);
    assert_eq!(p.eval("[v.networkState, v.readyState, v.paused, v.duration, v.currentSrc, v.videoWidth].join()"), "2,0,true,NaN,https://site.test/film.mp4,0");
    // Its bytes: a request of the page's own, of a range, whose answer goes to the player alone.
    p.says(r#"{"need":[0,true]}"#);
    let ask = &p.ops("media.ask")[0];
    for part in ["1 {", "\"range\":\"bytes=0-1048575\"", "\"mode\":\"no-cors\"", "\"credentials\":\"include\"", "\"destination\":\"video\""] {
        assert!(ask.contains(part), "{part} in {ask}");
    }
    // (Another origin's, asked without CORS: the host gave the player its bytes, and says no more of them.)
    p.says(r#"{"came":{"type":"opaque","did":"given"}}"#);
    assert!(p.ops("media.take").is_empty(), "{:?}", p.ops("media.take"));
    p.says(r#"{"ready":4}"#);
    assert_eq!(p.log(), "progress durationchange resize loadedmetadata loadeddata canplay canplaythrough");
    assert_eq!(p.eval("[v.networkState, v.readyState, v.duration, v.videoWidth, v.videoHeight, v.buffered.length, v.buffered.end(0), v.seekable.end(0), v.error].join()"), "2,4,10,64,36,1,10,10,");
    // Played, sought, ended.
    p.eval("document.dispatchEvent(new Event('x')); v.muted = true; v.play().then(() => log.push('played')); log.push(v.paused); 0");
    p.turn();
    assert_eq!(p.log(), "false volumechange play playing played");
    p.eval("v.currentTime = 4; log.push(v.seeking, v.currentTime); 0");
    p.turn();
    assert_eq!(p.log(), "true 4 seeking");
    p.host.time = 4.0;
    p.says(r#"{"ready":4,"seeks":1,"time":4}"#);
    assert_eq!(p.log(), "timeupdate seeked");
    p.host.time = 10.0;
    p.says(r#"{"ready":4,"seeks":1,"time":10,"ended":true}"#);
    assert_eq!(p.log(), "timeupdate pause ended");
    assert_eq!(p.eval("[v.ended, v.paused, v.currentTime, v.played.end(0)].join()"), "true,true,10,10");
    // Another origin's film, asked without CORS, taints what is drawn of it.
    assert_eq!(
        p.eval("(() => { const c = document.createElement('canvas'); c.width = c.height = 1; const x = c.getContext('2d'); x.drawImage(v, 0, 0, 1, 1); try { c.toDataURL(); return 'read'; } catch (e) { return e.name; } })()"),
        "SecurityError"
    );
}

/// Another origin's film with CORS: asked of the page's app like the others, not of the bridge's own network, which hides
/// Content-Range (the piece's place in the file) from the page and so from its player.
#[test]
fn another_origins_film_with_cors_is_asked_of_the_pages_app() {
    let mut p = video(true, "crossorigin src='https://cdn.test/film.mp4'");
    p.says(r#"{"need":[0,true]}"#);
    let ask = &p.ops("media.ask")[0];
    for part in ["\"mode\":\"cors\"", "\"credentials\":\"same-origin\"", "\"destination\":\"video\""] {
        assert!(ask.contains(part), "{part} in {ask}");
    }
    p.says(r#"{"came":{"status":206,"type":"cors","headers":{"content-type":"video/mp4"},"url":"https://cdn.test/film.mp4","behind":{"status":206,"range":"bytes 0-1048575/3000000"}}}"#);
    assert_eq!(p.ops("media.take"), ["1 0 3000000"]);
    p.says(r#"{"ready":4}"#);
    // (What CORS let through leaves a canvas clean.)
    assert_eq!(
        p.eval("(() => { const c = document.createElement('canvas'); c.width = c.height = 1; const x = c.getContext('2d'); x.drawImage(v, 0, 0, 1, 1); try { c.toDataURL(); return 'read'; } catch (e) { return e.name; } })()"),
        "read"
    );
}

#[test]
fn play_is_refused_with_sound_before_the_user_acts_and_when_nothing_can_be_played() {
    let mut p = video(true, "src=film.mp4");
    p.eval("v.play().catch((e) => log.push(e.name)); 0");
    p.turn();
    assert_eq!(p.log(), "loadstart NotAllowedError");
    // (An app's own page plays at any time.)
    let mut p = video(false, "src=film.mp4");
    p.eval("v.play().catch((e) => log.push(e.name)); v.pause(); 0");
    p.turn();
    assert_eq!(p.log(), "loadstart play waiting timeupdate pause AbortError");
    p.eval("v.play().catch((e) => log.push(e.name + ' ' + e.message.includes('new load request'))); v.load(); 0");
    p.turn();
    assert_eq!(p.log(), "AbortError true abort emptied loadstart");
    p.eval("v.src = 'refused.mp4'; v.play().catch((e) => log.push(e.name)); 0");
    p.turn();
    p.turn();
    assert!(p.log().ends_with("loadstart NotSupportedError error"), "{:?}", p.host.asked);
    assert_eq!(p.eval("[v.error.code, v.networkState, v.error instanceof MediaError].join()"), "4,3,true");
    p.eval("v.play().catch((e) => log.push(e.name + ' ' + e.message)); 0");
    p.turn();
    assert_eq!(p.log(), "NotSupportedError The element has no supported sources.");
}

#[test]
fn the_first_source_that_may_play_is_taken() {
    let mut p = Page::new(
        true,
        false,
        &format!("<!doctype html><body>{LOG}<video id=v><source id=a src=a.ogv type='video/ogg'><source id=b src=refused.mp4 type='video/mp4'><source id=c src=c.webm></video><script>var v = watch(document.getElementById('v')); for (const i of 'abc') document.getElementById(i).addEventListener('error', () => log.push(i));</script></body>"),
    );
    p.turn();
    assert_eq!(p.log(), "loadstart a b");
    assert_eq!(p.eval("v.currentSrc"), "file:///site/c.webm");
    assert_eq!(p.ops("media.open"), ["file 1 file:///site/refused.mp4", "file 1 file:///site/c.webm"]);
}

#[test]
fn autoplay_waits_for_the_user_unless_it_is_muted() {
    for (attributes, network, played) in [("autoplay", true, false), ("autoplay muted", true, true), ("autoplay", false, true)] {
        let mut p = video(network, &format!("src=film.mp4 {attributes}"));
        p.says(r#"{"ready":4}"#);
        let log = p.log();
        assert_eq!(log.contains("canplay play playing canplaythrough"), played, "{attributes} {network}: {log}");
        if network && played {
            // (A script that gives it its sound without the user stops it.)
            p.eval("v.muted = false; 0");
            p.turn();
            assert_eq!(p.log(), "volumechange timeupdate pause");
        }
    }
}

#[test]
fn a_blob_and_a_server_without_ranges_are_given_by_pieces() {
    let mut p = video(false, "");
    p.eval("var url = URL.createObjectURL(new Blob([new Uint8Array(1500000), 'tail'], { type: 'video/mp4' })); v.src = url; 0");
    p.turn();
    p.says(r#"{"need":[0,true]}"#);
    p.says(r#"{"need":[1048576,true]}"#);
    let given: Vec<(String, usize)> = p.host.bytes.iter().map(|(_, head, n)| (head.clone(), *n)).collect();
    assert_eq!(given.iter().map(|g| g.1).sum::<usize>(), 1500004, "{given:?}");
    assert_eq!(given[0].0, "1 0 1500004");
    // The whole file came: the host keeps it, and gives the pieces itself.
    let mut p = video(true, "src=film.mp4");
    p.says(r#"{"need":[0,true]}"#);
    p.says(r#"{"came":{"status":200,"type":"basic","url":"https://site.test/film.mp4","headers":{}}}"#);
    assert_eq!((p.ops("media.whole"), p.ops("media.give")), (vec!["1".into()], vec!["1 0".into()]));
    p.says(r#"{"need":[1048576,true]}"#);
    assert_eq!(p.ops("media.give"), ["1 0", "1 1048576"]);
    assert_eq!(p.ops("media.ask").len(), 1);
}

#[test]
fn the_host_s_controls_are_the_user_s_own_presses() {
    let mut p = video(true, "src=film.mp4 controls");
    p.says(r#"{"ready":4}"#);
    p.log();
    p.says(r#"{"ready":4,"presses":[["play",1]]}"#);
    assert_eq!(p.log(), "play playing");
    p.says(r#"{"ready":4,"presses":[["muted",1],["volume",0.5],["seek",3],["pause",1]]}"#);
    assert_eq!(p.log(), "volumechange volumechange volumechange seeking timeupdate pause");
    assert_eq!(p.eval("[v.volume, v.muted, v.paused, v.currentTime].join()"), "0.5,false,true,3");
    // Out of the page it stops, and its player is where no node shows it.
    p.eval("document.body.append(v); v.play(); 0");
    p.turn();
    p.log();
    p.eval("v.remove(); 0");
    p.turn();
    assert_eq!(p.log(), "timeupdate pause");
    let at = p.ops("media.at");
    assert!(at[at.len() - 2].starts_with("1 -") && at[at.len() - 1] == "1 0", "{at:?}");
}

#[test]
fn a_media_source_takes_segments_in_order() {
    let mut p = video(true, "");
    p.eval(
        "var ms = new MediaSource(), b; for (const t of ['sourceopen', 'sourceended', 'sourceclose']) ms.addEventListener(t, () => log.push(t));\
         ms.addEventListener('sourceopen', () => { if (b) return; b = ms.addSourceBuffer('video/mp4; codecs=\"avc1.42E01E\"');\
         for (const t of ['updatestart', 'update', 'updateend', 'abort', 'error']) b.addEventListener(t, () => log.push('b.' + t)); });\
         v.src = URL.createObjectURL(ms); 0",
    );
    p.turn();
    assert_eq!(p.log(), "loadstart sourceopen");
    assert_eq!(p.ops("media.add"), ["1 1 video/mp4; codecs=\"avc1.42E01E\""]);
    assert_eq!(p.eval("[ms.readyState, ms.sourceBuffers.length, ms.sourceBuffers[0] === b, ms.duration, b.updating, b.mode].join()"), "open,1,true,NaN,false,segments");
    p.eval("b.timestampOffset = 2; b.appendBuffer(new Uint8Array(100).subarray(10)); log.push(b.updating); try { b.appendBuffer(new ArrayBuffer(1)); } catch (e) { log.push(e.name); } 0");
    assert_eq!(p.host.bytes, [("media.append".into(), "1 1 2 0 Infinity 0".into(), 90)]);
    p.turn();
    assert_eq!(p.log(), "true InvalidStateError b.updatestart");
    p.host.ranges = "[[0,5]]".into();
    p.says(r#"{"ready":1,"duration":null,"answers":[{"source":1,"offset":2,"tracks":[[true,"avc1.42E01E"]],"duration":10}]}"#);
    assert_eq!(p.log(), "resize loadedmetadata progress b.update b.updateend");
    assert_eq!(p.eval("[ms.duration, ms.activeSourceBuffers.length, b.updating, b.buffered.end(0)].join()"), "10,1,false,5");
    assert_eq!(p.ops("media.duration"), ["1 10"]);
    // An append given up: the answer that still comes is not the next one's.
    p.eval("b.appendBuffer(new Uint8Array(5)); b.abort(); b.appendBuffer(new Uint8Array(6)); 0");
    p.turn();
    assert_eq!(p.log(), "b.updatestart b.abort b.updateend b.updatestart");
    p.says(r#"{"ready":1,"answers":[{"source":1,"offset":0}]}"#);
    assert_eq!(p.log(), "durationchange");
    p.says(r#"{"ready":1,"answers":[{"source":1,"offset":0}]}"#);
    assert!(p.log().ends_with("b.update b.updateend"));
    p.eval("b.remove(0, 3); 0");
    p.turn();
    assert_eq!((p.log(), p.ops("media.remove")), ("b.updatestart".into(), vec!["1 1 0 3".into()]));
    p.says(r#"{"ready":1,"answers":[{"source":1,"offset":0}]}"#);
    assert_eq!(p.log(), "b.update b.updateend");
    // Full, ended (its length is what it holds), open again at the next append.
    p.host.full = true;
    assert_eq!(p.eval("(() => { try { b.appendBuffer(new Uint8Array(5)); return 'taken'; } catch (e) { return e.name + ' ' + b.updating; } })()"), "QuotaExceededError false");
    p.host.full = false;
    p.eval("ms.endOfStream(); 0");
    p.turn();
    assert_eq!((p.log(), p.eval("ms.readyState + ms.duration")), ("sourceended".into(), "ended5".into()));
    p.eval("b.appendBuffer(new Uint8Array(5)); 0");
    p.turn();
    assert_eq!(p.log(), "sourceopen b.updatestart");
    // What cannot be read ends it with an error.
    p.says(r#"{"ready":1,"answers":[{"source":1,"offset":0,"error":"bad box"}]}"#);
    assert!(p.log().ends_with("b.error b.updateend sourceended error"));
    assert_eq!(p.eval("v.error.code"), "3");
    p.eval("v.removeAttribute('src'); v.load(); 0");
    p.turn();
    assert!(p.log().contains("emptied sourceclose"));
    assert_eq!(p.eval("[ms.readyState, ms.sourceBuffers.length].join()"), "closed,0");
}

#[test]
fn what_can_be_played_is_what_the_host_plays() {
    let mut p = video(true, "");
    assert_eq!(p.eval("[v.canPlayType('video/mp4'), v.canPlayType('video/ogg'), MediaSource.isTypeSupported('video/mp4; codecs=\"avc1\"'), MediaSource.isTypeSupported('video/x'), MediaSource.isTypeSupported('')].join()"), "maybe,,true,false,false");
    p.eval(
        "navigator.mediaCapabilities.decodingInfo({ type: 'media-source', video: { contentType: 'video/mp4; codecs=\"avc1\"', width: 1920, height: 1080, bitrate: 5e6, framerate: 30 } }).then((i) => log.push(i.supported, i.smooth));\
         navigator.mediaCapabilities.decodingInfo({ type: 'file' }).catch((e) => log.push(e.name));\
         navigator.requestMediaKeySystemAccess('com.widevine.alpha', [{}]).catch((e) => log.push(e.name)); 0",
    );
    p.turn();
    let mut log: Vec<String> = p.log().split(' ').map(str::to_string).collect();
    log.sort();
    assert_eq!(log, ["NotSupportedError", "TypeError", "true", "true"]);
    assert!(p.ops("media.mse").last().unwrap().contains("; width=1920; height=1080; framerate=30"));
    // Bad values, as WebIDL and HTML refuse them.
    assert_eq!(
        p.eval("['volume=2', 'volume=NaN', 'playbackRate=100', 'currentTime=Infinity'].map((s) => { const [k, x] = s.split('='); try { v[k] = Number(x); return 'set'; } catch (e) { return e.name; } }).join()"),
        "IndexSizeError,TypeError,NotSupportedError,TypeError"
    );
}

#[test]
fn frames_are_told_to_their_callbacks() {
    let mut p = video(true, "src=film.mp4 muted");
    p.eval("v.requestVideoFrameCallback((now, m) => log.push('frame', m.presentedFrames, m.mediaTime, m.width)); 0");
    p.says(r#"{"ready":4}"#);
    p.clock += 40.0;
    p.turn();
    p.clock += 40.0;
    p.turn();
    assert!(p.log().ends_with("frame 5 0.2 64"), "{:?}", p.host.asked);
    assert_eq!(p.eval("(() => { const q = v.getVideoPlaybackQuality(); return [q.totalVideoFrames, q.droppedVideoFrames, q instanceof VideoPlaybackQuality].join(); })()"), "72,3,true");
}

#[test]
fn a_host_without_players_plays_nothing_and_says_so() {
    let mut p = Page::new(false, true, &format!("<!doctype html><body>{LOG}<video id=v src=film.mp4></video><script>var v = watch(document.getElementById('v'));</script></body>"));
    p.eval("log.push(v.canPlayType('video/mp4') === '', MediaSource.isTypeSupported('video/mp4')); v.muted = true; v.play().then(() => log.push('played', v.paused)); 0");
    p.turn();
    assert_eq!(p.log(), "true false played false volumechange play");
    assert!(p.ops("media.open").is_empty());
}

/// A media element in a document without a window (a template's contents, DOMParser's, createHTMLDocument's) asks for
/// nothing, whatever way its address came, and one on its way is let go of as it goes in: a page that cleans markup
/// reads it there first. Each line, and which files are asked for, are Chromium 152.0.7977.30's (2026-12-23, a server on
/// this machine counting the requests).
#[test]
fn security_media_without_a_window_ask_for_nothing() {
    for base in ["https://site.test", "https://other.test"] {
        let mut p = Page::new(true, true, "<!doctype html><body></body>");
        let run = include_str!("inert_media.js").trim_end();
        p.eval(&format!("globalThis.said = ''; const run = {run};\nrun('{base}').catch((e) => 'threw ' + e.stack).then((v) => {{ said = v; }}); 0"));
        for _ in 0..200 {
            p.pass(50.0);
        }
        let (said, wanted) = (p.eval("said"), include_str!("inert_media.txt"));
        for (at, (said, wanted)) in said.lines().zip(wanted.lines()).enumerate() {
            assert_eq!(said, wanted, "line {at}, {base}");
        }
        assert_eq!(said.lines().count(), wanted.lines().count(), "{said}");
        let mut files: Vec<String> = p.host.asked.iter().flat_map(|(_, arg)| arg.split(['\t', '"', ' ', '\n'])).filter(|word| word.contains(".wav") || word.contains(".mp4")).map(String::from).collect();
        files.sort();
        files.dedup();
        assert_eq!(files, ["first", "late", "page", "set_out"].map(|name| format!("{base}/{name}.wav")));
    }
}
