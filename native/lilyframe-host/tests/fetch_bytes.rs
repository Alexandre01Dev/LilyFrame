//! A page's `fetch` and `XMLHttpRequest` take a body as the bytes the main process sent (`REPLY_BYTES`, or in pieces,
//! `REPLY_START`; `fetch.body`), never as base64 in the answer's text: exact whatever the bytes, an empty one, one of
//! several megabytes, two whose pieces come mixed; one that fails midway a failed fetch; an answer in the older form
//! still read; an aborted fetch's body nobody's. Through the C ABI and the JS bridge `LFH_JSBRIDGE`
//! names (skipped without it), the test playing the main process, as `later_fetch.rs`.
#![cfg(unix)]

#[path = "support/lfh.rs"]
mod lfh;

use std::os::unix::net::UnixStream;

use lfh::*;
use lilyframe_host::electron::{REPLY_BYTES, REPLY_END, REPLY_PIECE, REPLY_START, connect_streams, read_frame, write_frame};
use lilyframe_host::ffi::*;

const REQUEST: u8 = 3;
const REPLY: u8 = 3;
const INIT: u8 = 4;
const LARGE: usize = 3 * 1024 * 1024 + 7;

const PAGE: &str = r#"<!doctype html><html><head><title>start</title></head><body><script>
const get = (name, init) => fetch('https://api.test/' + name, init);
const bytes = async (name) => { const a = await (await get(name)).arrayBuffer(); return a instanceof ArrayBuffer ? new Uint8Array(a) : null; };
const wrong = (b, length) => { if (!b || b.length !== length) return 'length'; for (let i = 0; i < length; i++) if (b[i] !== (i & 255)) return 'at' + i; return 'ok'; };
const xhr = (name, type) => new Promise((done) => { const x = new XMLHttpRequest(); x.open('GET', 'https://api.test/' + name); x.responseType = type; x.onload = () => done(x); x.onerror = () => done(null); x.send(); });
(async () => {
  const said = [];
  said.push('all:' + wrong(await bytes('all'), 256));
  said.push('large:' + wrong(await bytes('large'), LARGE));
  const none = await get('empty');
  said.push('empty:' + none.status + (await none.arrayBuffer()).byteLength);
  said.push('text:' + await (await get('text')).text());
  said.push('twice:' + await get('text').then(async (r) => { const c = r.clone(); return (await r.text()).length + (await c.text()).length; }));
  said.push('old:' + wrong(new Uint8Array([0, 1, ...(await bytes('old')).subarray(2)]), 4));
  said.push('blob:' + (await (await get('all')).blob()).size);
  const x = await xhr('large', 'arraybuffer');
  said.push('xhr:' + wrong(new Uint8Array(x.response), LARGE));
  said.push('xhrtext:' + (await xhr('text', 'text')).responseText);
  said.push('refused:' + await get('refused').then(() => 'no', (e) => e.name));
  said.push('cut:' + await get('cut').then(() => 'no', (e) => e.name));
  said.push('pieces:' + (await Promise.all([bytes('pieces1'), bytes('pieces2')])).map((b) => wrong(b, LARGE)));
  said.push('failed:' + await get('failed').then(() => 'no', (e) => e.name));
  const ac = new AbortController();
  const gone = get('all', { signal: ac.signal }).then(() => 'no', (e) => e.name);
  ac.abort();
  said.push('aborted:' + await gone, 'after:' + wrong(await bytes('all'), 256));
  document.title = said.join(' ');
})().catch((e) => { document.title = 'failed: ' + e; });
</script></body></html>"#;

fn main_process(mut main: UnixStream) {
    read_frame(&mut main).unwrap().unwrap();
    write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
    let mut first = Vec::new();
    while let Ok(Some((kind, body))) = read_frame(&mut main) {
        if kind != REQUEST || body.len() < 8 {
            continue;
        }
        let (id, text) = (&body[..8], String::from_utf8_lossy(&body[8..]));
        let mut plain = |answer: &str| write_frame(&mut main, REPLY, &[id, answer.as_bytes()].concat()).unwrap();
        if !text.contains(r#""t":"protocol-fetch""#) {
            plain("{}");
            continue;
        }
        assert!(text.contains(r#""raw":true"#), "asked for its bytes: {text}");
        let counted = |n: usize| (0..n).map(|i| i as u8).collect::<Vec<u8>>();
        let named = |name: &str| text.contains(&format!("https://api.test/{name}\""));
        let sent = if named("all") {
            counted(256)
        } else if named("large") {
            counted(LARGE)
        } else if named("empty") {
            Vec::new()
        } else if named("text") {
            "h\u{e9}!".into()
        } else if named("old") {
            plain(r#"{"status":200,"statusText":"OK","headers":{},"body64":"/v8CAw==","type":"cors"}"#);
            continue;
        } else if named("cut") {
            // (A text said longer than its frame.)
            write_frame(&mut main, REPLY_BYTES, &[id, &u32::MAX.to_le_bytes(), b"{}"].concat()).unwrap();
            continue;
        } else if named("pieces1") {
            // (Sent with the other's, below.)
            first = id.to_vec();
            continue;
        } else if named("pieces2") {
            let whole = counted(LARGE);
            // (One's length said, the other's not.)
            for (id, length) in [(&first[..], LARGE as u32), (id, 0)] {
                write_frame(&mut main, REPLY_START, &[id, &2u32.to_le_bytes(), &length.to_le_bytes(), b"{}"].concat()).unwrap();
            }
            for piece in whole.chunks(700_001) {
                write_frame(&mut main, REPLY_PIECE, &[id, piece].concat()).unwrap();
                write_frame(&mut main, REPLY_PIECE, &[&first, piece].concat()).unwrap();
            }
            write_frame(&mut main, REPLY_END, &[id, &[1]].concat()).unwrap();
            write_frame(&mut main, REPLY_END, &[&first[..], &[1]].concat()).unwrap();
            continue;
        } else if named("failed") {
            write_frame(&mut main, REPLY_START, &[id, &2u32.to_le_bytes(), &0u32.to_le_bytes(), b"{}"].concat()).unwrap();
            write_frame(&mut main, REPLY_PIECE, &[id, b"half"].concat()).unwrap();
            write_frame(&mut main, REPLY_END, &[id, &[0]].concat()).unwrap();
            continue;
        } else {
            plain("null");
            continue;
        };
        let said = br#"{"status":200,"statusText":"OK","headers":{"content-type":"application/octet-stream"},"type":"cors"}"#;
        let frame = [id, &(said.len() as u32).to_le_bytes(), said, &sent].concat();
        write_frame(&mut main, REPLY_BYTES, &frame).unwrap();
        // (A second answer to the same request: to none that waits, dropped.)
        write_frame(&mut main, REPLY_BYTES, &frame).unwrap();
    }
}

#[test]
fn a_page_takes_a_body_as_the_bytes_sent() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    // As unbound-electron runs FrogLight: no time budget for a script's call.
    // SAFETY: before any thread of this test's process is started.
    unsafe { std::env::set_var("LFJS_BUDGET_MS", "0") };
    let (window_side, main) = UnixStream::pair().unwrap();
    std::thread::spawn(move || main_process(main));
    connect_streams(Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", 1).unwrap();
    let dir = site("fetch-bytes", &[("index.html", &PAGE.replace("LARGE", &LARGE.to_string()))]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "all:ok large:ok empty:2000 text:h\u{e9}! twice:6 old:ok blob:256 xhr:ok xhrtext:h\u{e9}! refused:TypeError cut:TypeError pieces:ok,ok failed:TypeError aborted:AbortError after:ok";
    let got = until_title(view, &host, want, 4000);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(got, want);
}
