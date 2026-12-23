//! A page whose network is an Electron app's main process (a page from the web, its frames) runs while its requests
//! are under way, as Chromium's renderer runs while its network service answers: its `fetch`, its asynchronous
//! `XMLHttpRequest` and its images of another origin are sent at once and answered later, its timers and the user's
//! input going on meanwhile, and an aborted fetch rejects at once. Before, each waited for its answer in turn, the
//! whole window with it: Claude's sign-in challenge (an iframe from the web, its pictures fetched one at a time) took
//! a click 5 to 10 s later. A synchronous `XMLHttpRequest` still waits, as it does in a browser. Through the C ABI
//! (`lfh_view_open_site`), the JS bridge `LFH_JSBRIDGE` names (skipped without it), the window's link to its main
//! process over a pair of sockets, the test playing the main process (each answer 600 ms after it was asked).
#![cfg(unix)]

#[path = "support/lfh.rs"]
mod lfh;

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use lfh::*;
use lilyframe_host::electron::{connect_streams, read_frame, write_frame};
use lilyframe_host::ffi::*;

// The link's frames (electron.rs): from the window, HELLO and REQUEST; from the main process, INIT and REPLY.
const HELLO: u8 = 0;
const REQUEST: u8 = 3;
const REPLY: u8 = 3;
const REPLY_BYTES: u8 = 5;
const INIT: u8 = 4;

/// A 1 by 1 PNG.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

const PAGE: &str = r#"<!doctype html><html><head><title>start</title></head><body><script>
const heard = [];
const say = (w) => {
  heard.push(w);
  if (heard.length < 8) return;
  // All come: a synchronous request still waits for its answer.
  const s = new XMLHttpRequest();
  s.open('GET', 'https://api.test/sync', false);
  s.send();
  document.title = 'first=' + heard[0] + ' second=' + heard[1] + ' rest=' + heard.slice(2).sort().join(',') + ' sync=' + s.responseText;
};
fetch('https://api.test/slow').then((r) => r.text()).then((t) => say('fetch:' + t), (e) => say('fetch-failed:' + e));
const x = new XMLHttpRequest();
x.open('GET', 'https://api.test/xhr');
x.onload = () => say('xhr:' + x.responseText);
x.onerror = () => say('xhr-failed');
x.send();
const img = new Image();
img.onload = () => say('image:' + img.naturalWidth);
img.onerror = () => say('image-failed');
img.src = 'https://img.test/a.png';
// (Answered as bytes: an image the host keeps, and draws into a canvas, tainting it; one that is none; one refused.)
const kept = new Image();
kept.onload = () => {
  const c = document.createElement('canvas');
  c.getContext('2d').drawImage(kept, 0, 0);
  let read = 'read';
  try { c.getContext('2d').getImageData(0, 0, 1, 1); } catch (e) { read = e.name; }
  say('kept:' + kept.naturalWidth + 'x' + kept.naturalHeight + ':' + read);
};
kept.onerror = () => say('kept-failed');
kept.src = 'https://img.test/kept.png';
for (const name of ['none', 'refused']) {
  const i = new Image();
  i.onload = () => say(name + '-loaded');
  i.onerror = () => say(name + ':error');
  i.src = 'https://img.test/' + name;
}
const ac = new AbortController();
fetch('https://api.test/aborted', { signal: ac.signal }).then(() => say('not-aborted'), (e) => say('aborted:' + e.name));
setTimeout(() => { say('timer'); ac.abort(); }, 10);
</script></body></html>"#;

/// The main process: HELLO answered with INIT (a page from the web), each protocol-fetch answered on a thread of its
/// own 600 ms after it was asked (the synchronous one at once), any other request at once; the most requests under way
/// at the same time.
fn main_process(mut main: UnixStream) -> Arc<AtomicUsize> {
    let most = Arc::new(AtomicUsize::new(0));
    let seen = most.clone();
    std::thread::spawn(move || {
        let (kind, _) = read_frame(&mut main).unwrap().unwrap();
        assert_eq!(kind, HELLO);
        write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
        let writer = Arc::new(Mutex::new(main.try_clone().unwrap()));
        let under_way = Arc::new(AtomicUsize::new(0));
        while let Ok(Some((kind, body))) = read_frame(&mut main) {
            if kind != REQUEST || body.len() < 8 {
                continue;
            }
            let id = body[..8].to_vec();
            let number = id.clone();
            let text = String::from_utf8_lossy(&body[8..]).into_owned();
            let answer = |delay: u64, answer: String| {
                let (writer, under_way, seen) = (writer.clone(), under_way.clone(), seen.clone());
                let now = under_way.fetch_add(1, Ordering::SeqCst) + 1;
                seen.fetch_max(now, Ordering::SeqCst);
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(delay));
                    under_way.fetch_sub(1, Ordering::SeqCst);
                    let mut reply = id;
                    reply.extend_from_slice(answer.as_bytes());
                    let mut w = writer.lock().unwrap();
                    let _ = write_frame(&mut *w, REPLY, &reply);
                    let _ = w.flush();
                });
            };
            if !text.contains(r#""t":"protocol-fetch""#) {
                answer(0, "{}".into());
                continue;
            }
            let text_body = |b: &str| format!(r#"{{"status":200,"statusText":"OK","headers":{{"content-type":"text/plain"}},"body":"{b}","type":"cors"}}"#);
            if text.contains("https://api.test/sync") {
                answer(0, text_body("now"));
            } else if text.contains("https://api.test/slow") {
                answer(600, text_body("fetched"));
            } else if text.contains("https://api.test/xhr") {
                answer(600, text_body("sent"));
            } else if text.contains("https://api.test/aborted") {
                answer(600, text_body("late"));
            } else if text.contains("https://img.test/a.png") {
                answer(600, format!(r#"{{"status":200,"statusText":"OK","headers":{{"content-type":"image/png"}},"body64":"{PNG}","type":"opaque"}}"#));
            } else if let Some(name) = ["kept.png", "none", "refused"].into_iter().find(|n| text.contains(&format!("https://img.test/{n}"))) {
                assert!(text.contains(r#""raw":true"#), "asked as bytes: {text}");
                let said = format!(r#"{{"status":{},"statusText":"","headers":{{}},"type":"opaque"}}"#, if name == "refused" { 403 } else { 200 });
                let body = if name == "none" { b"no picture".to_vec() } else { lilyframe_host::files::base64_decode(PNG).unwrap() };
                let reply = [&number[..], &(said.len() as u32).to_le_bytes(), said.as_bytes(), &body].concat();
                write_frame(&mut *writer.lock().unwrap(), REPLY_BYTES, &reply).unwrap();
            } else {
                answer(0, r#"{"status":404,"statusText":"Not Found","headers":{}}"#.into());
            }
        }
    });
    most
}

#[test]
fn a_page_runs_while_its_requests_of_the_web_are_under_way() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    // As unbound-electron runs FrogLight: no time budget for a script's call (froglight.cjs). With the C ABI's (250 ms),
    // the old code's task that waited for an answer was ended at its budget, the answer lost.
    // SAFETY: before any thread of this test's process is started.
    unsafe { std::env::set_var("LFJS_BUDGET_MS", "0") };
    let (window_side, main) = UnixStream::pair().unwrap();
    let most = main_process(main);
    connect_streams(Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", 1).unwrap();
    let dir = site("later-fetch", &[("index.html", PAGE)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "first=timer second=aborted:AbortError rest=fetch:fetched,image:1,kept:1x1:SecurityError,none:error,refused:error,xhr:sent sync=now";
    let got = until_title(view, &host, want, 2000);
    let most = most.load(Ordering::SeqCst);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(got, want, "the timer runs, and the aborted fetch rejects, while the requests are under way");
    assert!(most >= 3, "the requests are under way at the same time: at most {most} were");
}
