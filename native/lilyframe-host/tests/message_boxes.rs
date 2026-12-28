//! Who may show a box of the system's (`alert`, `confirm`, `prompt`): not a page within another site's, nor through an iframe
//! it makes for itself, whose realm knows nothing of the pages around; not a page being left. `LILYFRAME_DIALOG_ANSWER`
//! answers those shown (`Ann`), one refused is null. The JS bridge is `LFH_JSBRIDGE`'s (skipped without it).

#[path = "support/fake_host.rs"]
mod fake_host;
#[path = "support/lfh.rs"]
mod lfh;

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use fake_host::FakeHost;
use lfh::*;
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::ffi::*;
use lilyframe_host::scripts::Scripts;

/// The bridge, the boxes answered from now on.
fn answered() -> Option<String> {
    static SET: OnceLock<()> = OnceLock::new();
    // SAFETY: the same value for every test of this program, set once before any reads it.
    SET.get_or_init(|| unsafe { std::env::set_var("LILYFRAME_DIALOG_ANSWER", "Ann") });
    let bridge = bridge().filter(|_| fonts());
    if bridge.is_none() {
        eprintln!("LFH_JSBRIDGE not set: skipped");
    }
    bridge
}

static ROOT: OnceLock<String> = OnceLock::new();

/// The files of https://page.test.
fn files(address: &str) -> Option<String> {
    Some(format!("{}/{}", ROOT.get()?, address.strip_prefix("https://page.test/")?))
}

#[test]
fn a_page_within_another_sites_shows_no_box_through_an_iframe_of_its_own() {
    let Some(bridge) = answered() else { return };
    // What the page is answered, then an about:blank iframe it makes.
    let asks = "const inner = document.body.appendChild(document.createElement('iframe')).contentWindow; \
        const said = [prompt('a'), inner.prompt('b'), inner.confirm('c')].map(String).join(' ');";
    let page = format!(
        "<!doctype html><html><head><title>start</title></head><body><iframe src='frame.html'></iframe>\
         <iframe src=\"data:text/html,<body><script>{asks} parent.postMessage('foreign ' + said, '*')</script>\"></iframe>\
         <script>const heard = []; addEventListener('message', (e) => {{ heard.push(e.data); if (heard.length === 2) document.title = heard.sort().join(', ') + ', own ' + said; }}); {asks}</script></body></html>"
    );
    let frame = format!("<!doctype html><html><body><script>{asks} parent.postMessage('same ' + said, '*')</script></body></html>");
    let dir = site("boxes", &[("index.html", &page), ("frame.html", &frame)]);
    ROOT.set(plain(&dir)).unwrap();
    lilyframe_compiler::site::set_scheme_files(files);
    lilyframe_compiler::site::set_scheme_site(&lilyframe_compiler::site::full_path(&plain(&dir)), "https://page.test");
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "foreign null null false, same Ann Ann true, own Ann Ann true";
    assert_eq!(until_title(view, &host, want, 600), want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_page_being_left_shows_no_box() {
    let Some(bridge) = answered() else { return };
    let page = "<!doctype html><title>start</title><body><script>
        const inner = document.body.appendChild(document.createElement('iframe')).contentWindow;
        const ask = (when) => console.log('PROBE', when, prompt('?'), inner.prompt('?'), confirm('?'));
        for (const type of ['beforeunload', 'pagehide', 'unload', 'visibilitychange'])
            (type === 'visibilitychange' ? document : window).addEventListener(type, () => { ask(type); Promise.resolve().then(() => ask(type + ' then')); });
        inner.addEventListener('unload', () => ask('inner'));
        function again() { ask('again'); }
        function goes() { location.href = 'two.html'; ask('gone'); }
        </script></body>";
    let dir = site("boxes-left", &[("index.html", page), ("two.html", "<!doctype html><p>two</p>")]);
    let api = lilyframe_host::jsbridge::load(std::path::Path::new(&bridge)).unwrap();
    let mut world = lilyframe_host::jsbridge::World::open(api, "", None).unwrap();
    let mut opened = lilyframe_host::open_site(&plain(&dir), "index.html", 400.0, 300.0, None).unwrap();
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    let (view, dom) = (&mut opened.view, opened.dom.take().unwrap());
    let mut scripts = Scripts::start_with(&mut world, view, &dom, &[], (400.0, 300.0), opened.live.take());
    let mut told = 0;
    let mut said = |scripts: &Scripts| {
        let all: Vec<String> = scripts.messages().into_iter().filter_map(|(_, text)| Some(text.strip_prefix("PROBE ")?.to_owned())).collect();
        all[std::mem::replace(&mut told, all.len())..].join(", ")
    };
    scripts.call_function(&mut world, view, "again", "");
    assert_eq!(said(&scripts), "again Ann Ann true");
    // Asked to go: the page is still there after.
    scripts.asked_to_go(&mut world, view, true);
    assert_eq!(said(&scripts), "beforeunload null null false, beforeunload then null null false");
    scripts.call_function(&mut world, view, "again", "");
    assert_eq!(said(&scripts), "again Ann Ann true");
    // By its own script.
    scripts.call_function(&mut world, view, "goes", "");
    let own = said(&scripts);
    assert!(own.starts_with("beforeunload null null false") && own.contains("gone Ann Ann true"), "{own}");
    scripts.page_left(&mut world, view, Instant::now() + Duration::from_secs(5));
    let last = said(&scripts);
    for event in ["pagehide", "pagehide then", "visibilitychange", "unload", "unload then", "inner"] {
        assert!(last.contains(&format!("{event} null null false")), "{event}: {last}");
    }
    assert!(!last.contains("Ann"), "{last}");
    let _ = std::fs::remove_dir_all(&dir);
}
