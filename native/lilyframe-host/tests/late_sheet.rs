//! A style sheet a script adds to a page from the web is not waited for: the page goes on (its timers, its frames)
//! without it, then has its rules, and its link's `load` is sent once they apply; the window's `load` waits for it, as a
//! browser's does. Before, the page stood still from the link's insertion to its file's answer (Le Monde, Wikipedia and
//! Apple add theirs so). And a page kept from scrolling and let scroll again by its body's `overflow` (what a site does
//! under a dialog) is changed in place, never compiled whole. Through the C ABI (`lfh_view_open_site`), the JS bridge
//! `LFH_JSBRIDGE` names (skipped without it), the test playing the window's main process.
#![cfg(unix)]

#[path = "support/lfh.rs"]
mod lfh;

use std::os::unix::net::UnixStream;

use lfh::*;
use lilyframe_host::electron::{connect_streams, read_frame, write_frame};
use lilyframe_host::ffi::LfhHost;

// The link's frames (electron.rs): from the window, HELLO and REQUEST; from the main process, INIT and REPLY.
const HELLO: u8 = 0;
const REQUEST: u8 = 3;
const REPLY: u8 = 3;
const INIT: u8 = 4;

const PAGE: &str = r#"<!doctype html><html><head><title>start</title><style>#a { color: rgb(1, 1, 1) }</style></head>
<body><p id=a>a</p><p id=b>b</p><script>
const said = [];
let ticks = 0, frames = 0;
const colour = (id) => getComputedStyle(document.getElementById(id)).color.replace(/\s/g, '');
const beat = setInterval(() => ticks++, 5);
const frame = () => { frames++; requestAnimationFrame(frame); };
requestAnimationFrame(frame);
const add = (href) => {
  const l = document.createElement('link');
  l.rel = 'stylesheet';
  l.href = href;
  l.onload = () => said.push('load ' + colour('a') + ' ' + (ticks >= 10 && frames >= 5 ? 'alive' : 'still ' + ticks + ' ' + frames));
  l.onerror = () => said.push('error');
  document.head.append(l);
};
add('https://cdn.test/late.css');
said.push('added ' + colour('a'));
add('https://cdn.test/missing.css');
addEventListener('load', () => {
  said.push('window ' + colour('a') + ' ' + colour('b'));
  document.body.style.overflow = 'hidden';
  requestAnimationFrame(() => {
    said.push(getComputedStyle(document.body).overflow);
    document.body.style.overflow = '';
    requestAnimationFrame(() => { document.title = said.join('; '); });
  });
});
</script></body></html>"#;

/// The main process: HELLO answered with INIT (a page from the web), the sheets' files 400 ms after they were asked (one
/// in `folder`, one there is none of), any other request at once.
fn main_process(mut main: UnixStream, folder: String) {
    std::thread::spawn(move || {
        let (kind, _) = read_frame(&mut main).unwrap().unwrap();
        assert_eq!(kind, HELLO);
        write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
        while let Ok(Some((kind, body))) = read_frame(&mut main) {
            if kind != REQUEST || body.len() < 8 {
                continue;
            }
            let text = String::from_utf8_lossy(&body[8..]).into_owned();
            let (late, missing) = (text.contains("https://cdn.test/late.css"), text.contains("https://cdn.test/missing.css"));
            let answer = if late { format!(r#"{{"path":"{folder}/late.css"}}"#) } else { "{}".to_owned() };
            let reply = [&body[..8], answer.as_bytes()].concat();
            let mut writer = main.try_clone().unwrap();
            let mut answer = move || write_frame(&mut writer, REPLY, &reply).unwrap();
            if late || missing {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    answer();
                });
            } else {
                answer();
            }
        }
    });
}

#[test]
fn a_sheet_a_script_adds_does_not_stop_the_page() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    // SAFETY: before any thread of this test's process is started.
    unsafe { std::env::set_var("LFJS_BUDGET_MS", "0") };
    let dir = site("late-sheet", &[("index.html", PAGE), ("late.css", "#a { color: rgb(2, 2, 2) } #b { color: rgb(3, 3, 3) }")]);
    let (window_side, main) = UnixStream::pair().unwrap();
    main_process(main, plain(&dir));
    connect_streams(Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", 1).unwrap();
    lilyframe_host::electron::show_before_pictures();
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let mut got = String::new();
    for _ in 0..2000 {
        frames(view, &host, 1);
        got = title(view);
        if got.starts_with("added") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
    let mut said: Vec<&str> = got.split("; ").collect();
    // (The two answers come at the same time, in either order.)
    said[1..3].sort();
    assert_eq!(
        said,
        ["added rgb(1,1,1)", "error", "load rgb(2,2,2) alive", "window rgb(2,2,2) rgb(3,3,3)", "hidden"],
        "{got}"
    );
}
