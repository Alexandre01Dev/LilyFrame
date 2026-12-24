//! The lazy images of a page from the web (`loading=lazy`): what its network is asked for, and what its scripts are told.
//! Those near the window as the page opens are asked for, those far down it once it is scrolled near them, each once, as
//! Chromium 152 asks (1250 px above and below the window). Before, every image of a page was asked for as it opened: 163
//! of the 169 pictures of a newspaper's front page are lazy. Through the C ABI (`lfh_view_open_site`), the JS bridge
//! `LFH_JSBRIDGE` names (skipped without it), the test playing the window's main process.
#![cfg(unix)]

#[path = "support/lfh.rs"]
mod lfh;

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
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

/// A window of 400 by 300: the images of the page's own site and of another's, down to 1240 px below it, 1260, and far.
const PAGE: &str = r#"<!doctype html><html><head><title>start</title><style>body { margin: 0; height: 30000px } img { position: absolute; width: 10px; height: 10px }</style></head><body>
<img id=eager src="/i/eager.png" style="top: 9000px">
<img id=near loading=lazy src="/i/near.png" style="top: 100px"><img id=edge loading=lazy src="https://cdn.test/i/edge.png" style="top: 1540px">
<img id=past loading=lazy src="/i/past.png" style="top: 1560px"><img id=pastcdn loading=lazy src="https://cdn.test/i/pastcdn.png" style="top: 1560px">
<img id=far loading=lazy src="/i/far.png" style="top: 9000px"><img id=farcdn loading=lazy src="https://cdn.test/i/farcdn.png" style="top: 9000px">
<picture><source srcset="/i/source.png"><img id=chosen loading=lazy src="/i/unused.png" style="top: 9000px"></picture>
<div style="position: absolute; top: 20000px"><img id=last loading=lazy src="/i/last.png"></div>
<script>
const said = [], say = (w) => { said.push(w); document.title = said.join('; '); };
const images = [...document.images], done = () => images.filter((i) => i.complete && i.naturalWidth === 1).map((i) => i.id).join();
for (const i of images) { i.onload = () => { i.told = (i.told ?? 0) + 1; }; i.onerror = () => { i.told = 'error'; }; }
// (What a step asks for is told apart from the step before: a scroll asks in its own frame.)
const pause = () => new Promise((r) => setTimeout(r, 60));
const until = async (ok) => { for (let n = 0; n < 400 && !ok(); n++) await new Promise((r) => setTimeout(r, 5)); await pause(); };
// One a script makes, its address given before it says that it is lazy, as a library does.
const made = new Image(); made.src = '/i/made.png'; made.loading = 'lazy'; made.style.top = '20000px'; document.body.append(made);
addEventListener('load', async () => {
  await until(() => near.complete && edge.complete && eager.complete);
  say('open ' + done());
  await pause();
  scrollTo(0, 8000);
  await until(() => far.complete && farcdn.complete && chosen.complete);
  say('scrolled ' + done());
  await pause();
  last.src = '/i/other.png';
  last.parentNode.style.top = '8000px';
  await until(() => last.complete);
  say('moved ' + done() + ' ' + last.currentSrc.slice(-9));
  say('told ' + images.map((i) => i.told ?? 0).join('') + ' ' + made.complete);
  await pause();
  const held = new Image(); held.onload = () => say('held'); held.src = '/i/held.png';
});
</script></body></html>"#;

/// The main process: HELLO answered with INIT (a page from the web), each picture with its file or its bytes; the
/// pictures asked for so far, in their order.
///
/// The one named "held" is answered after 1.95 s, and that said: an image asks again by itself after 50 ms, then twice as
/// long each time, up to 800 ms, so 1.55 s and 2.35 s after it first did.
fn main_process(mut main: UnixStream, folder: String) -> (Arc<Mutex<Vec<String>>>, Arc<AtomicBool>) {
    let (asked, answered) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
    let (log, held) = (asked.clone(), answered.clone());
    std::thread::spawn(move || {
        let (kind, _) = read_frame(&mut main).unwrap().unwrap();
        assert_eq!(kind, HELLO);
        write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
        while let Ok(Some((kind, body))) = read_frame(&mut main) {
            if kind != REQUEST || body.len() < 8 {
                continue;
            }
            let text = String::from_utf8_lossy(&body[8..]).into_owned();
            let name = text.split_once("/i/").map(|(_, rest)| rest.split(['.', '"']).next().unwrap().to_owned());
            if let Some(name) = &name {
                log.lock().unwrap().push(name.clone());
            }
            if name.as_deref() == Some("held") {
                std::thread::sleep(std::time::Duration::from_millis(1950));
                held.store(true, Ordering::SeqCst);
            }
            if name.is_some() && text.contains(r#""t":"protocol-fetch""#) {
                let said = r#"{"status":200,"statusText":"","headers":{},"type":"opaque"}"#;
                let bytes = lilyframe_host::files::base64_decode(PNG).unwrap();
                write_frame(&mut main, REPLY_BYTES, &[&body[..8], &(said.len() as u32).to_le_bytes(), said.as_bytes(), &bytes].concat()).unwrap();
            } else {
                let answer = if name.is_some() { format!(r#"{{"path":"{folder}/a.png"}}"#) } else { "{}".to_owned() };
                write_frame(&mut main, REPLY, &[&body[..8], answer.as_bytes()].concat()).unwrap();
            }
        }
    });
    (asked, answered)
}

#[test]
fn a_page_of_the_web_asks_for_its_far_lazy_images_once_it_is_scrolled_near_them() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        // (To the process's own output: what a test that passes prints is not shown.)
        writeln!(std::io::stderr(), "SKIPPED, not run: lazy_images, LFH_JSBRIDGE not set").unwrap();
        return;
    };
    // SAFETY: before any thread of this test's process is started.
    unsafe { std::env::set_var("LFJS_BUDGET_MS", "0") };
    let dir = site("lazy-images", &[("index.html", PAGE)]);
    std::fs::write(dir.join("a.png"), lilyframe_host::files::base64_decode(PNG).unwrap()).unwrap();
    let (window_side, main) = UnixStream::pair().unwrap();
    let (asked, answered) = main_process(main, plain(&dir));
    connect_streams(Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", 1).unwrap();
    lilyframe_host::electron::show_before_pictures();
    // (The page's address, and not its folder's: an image a script makes is then one of the web, still to come.)
    lilyframe_compiler::site::set_scheme_site(&lilyframe_compiler::site::full_path(&plain(&dir)), "https://page.test");
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let (mut got, mut steps, mut waited, mut waiting) = (String::new(), Vec::new(), 0, 0);
    for _ in 0..8000 {
        waited += u32::from(answered.load(Ordering::SeqCst));
        waiting += u32::from(asked.lock().unwrap().iter().any(|a| a == "held") && !answered.load(Ordering::SeqCst));
        frames(view, &host, 1);
        let title = title(view);
        // What was asked for by each step of the page's.
        if title != got && title.split("; ").count() > steps.len() && title != "start" {
            let mut names = std::mem::take(&mut *asked.lock().unwrap());
            names.sort();
            steps.push(names.join(" "));
        }
        got = title;
        if got.contains("held") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        got,
        "open eager,near,edge; scrolled eager,near,edge,far,farcdn,chosen; moved eager,near,edge,far,farcdn,chosen,last other.png; told 111001111 false; held"
    );
    // (The page runs while its picture is on its way, and has it as it comes: not some 100 of these frames later, once the
    // image asks again by itself.)
    assert!(waiting > 40 && waited < 40, "{waiting} frames without it, its load {waited} frames after its answer");
    // (Another site's is asked for twice, lazy or not, once to be drawn and once for its script's `load`. Chromium asks once:
    // a fault known, docs/browser-tests.md.)
    assert_eq!(steps[..3], ["eager edge edge near", "far farcdn farcdn source", "other"], "asked for, and when");
}
