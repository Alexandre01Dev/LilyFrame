//! An iframe's storage and cookies as Chromium has them, from the `sandbox` attribute to the page's script, through the
//! C ABI (`lfh_view_open_site`) and the JS bridge `LFH_JSBRIDGE` names (skipped without it): in a frame of an opaque
//! origin (a sandbox without allow-same-origin, a data: URL's document, a sandboxed srcdoc), reading localStorage,
//! sessionStorage or caches, reading or setting document.cookie, and indexedDB.open are SecurityErrors; a frame of the
//! page's origin (allow-same-origin) has its storage and its cookies.
//!
//! What LilyFrame does not have there, unlike Chromium, and says: CacheStorage (`caches` is undefined outside an opaque
//! origin's page), and IndexedDB in any iframe's world (the host grants an iframe's world no `storage` capability:
//! indexedDB.open is a SecurityError there, sandbox or not).

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

/// Each frame's script: what each access gives (its value, or its error's name), posted to the page under its name.
const PROBE: &str = r#"const tried = (f) => { try { return 'ok ' + f(); } catch (e) { return e.name; } };
parent.postMessage(window.name + ': ' + [
  tried(() => localStorage.length),
  tried(() => sessionStorage.length),
  tried(() => JSON.stringify(document.cookie)),
  tried(() => { document.cookie = 'set=1'; return 'set'; }),
  tried(() => typeof caches),
  tried(() => typeof indexedDB.open('db')),
].join(' | '), '*');"#;

/// A page of `frames` iframes; its title, once each has said what it got, their answers by name.
fn page(frames: &str, n: usize) -> String {
    format!(
        r#"<!doctype html><html><head><title>start</title></head><body>{frames}
<script>
const seen = {{}};
addEventListener('message', (e) => {{
  seen[String(e.data).split(':')[0]] = String(e.data);
  const names = Object.keys(seen).sort();
  document.title = (names.length === {n} ? '' : 'partial ') + names.map((k) => seen[k]).join(' // ');
}});
</script></body></html>"#
    )
}

/// The system's fonts, as the core lays text out with them: Windows', macOS's, or a Linux machine's (the agents VM).
fn any_fonts() -> bool {
    fonts() || std::path::Path::new("/usr/share/fonts").exists()
}

/// The site's page opened, its title once every frame answered.
fn answers(name: &str, frames: &str, n: usize, want: &str) -> Option<String> {
    let (Some(bridge), true) = (bridge(), any_fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return None;
    };
    let frame = "<!doctype html><html><body><script src=probe.js></script></body></html>";
    let dir = site(name, &[("index.html", &page(frames, n)), ("frame.html", frame), ("probe.js", PROBE)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let title = until_title(view, &host, want, 600);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
    Some(title)
}

const REFUSED: &str = "SecurityError | SecurityError | SecurityError | SecurityError | SecurityError | SecurityError";

/// Chromium's parity in a frame of an opaque origin, and a frame of the page's origin that keeps its storage.
#[test]
fn a_sandboxed_iframe_refuses_storage_cookies_caches_and_indexeddb_and_allow_same_origin_keeps_them() {
    let frames = r#"<iframe name=sandboxed sandbox="allow-scripts" src="frame.html"></iframe>
<iframe name=same sandbox="allow-scripts allow-same-origin" src="frame.html"></iframe>"#;
    let want = format!("same: ok 0 | ok 0 | ok \"\" | ok set | ok undefined | SecurityError // sandboxed: {REFUSED}");
    let Some(title) = answers("frame-storage-sandbox", frames, 2, &want) else { return };
    assert_eq!(title, want);
}

/// A text percent-encoded for a data: URL (every byte but letters and digits).
fn percent(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// A data: URL's document (an opaque origin whatever its sandbox: HTML §7.1.1, here with none) and a sandboxed srcdoc
/// are refused the same way. (A srcdoc with allow-same-origin is the page's origin's: the page's world holds its
/// document, and its scripts run only where the host turns frameScripts on, which this host does not, so it says
/// nothing here; a frame of the page's origin keeps its storage in the test above.)
#[test]
fn a_data_iframe_and_a_sandboxed_srcdoc_are_refused_the_same() {
    let data = format!("data:text/html,{}", percent(&format!("<script>{PROBE}</script>")));
    let frames = format!(
        r#"<iframe name=data src="{data}"></iframe>
<iframe name=srcdoc sandbox="allow-scripts" srcdoc="<script src=probe.js></script>"></iframe>"#
    );
    let want = format!("data: {REFUSED} // srcdoc: {REFUSED}");
    let Some(title) = answers("frame-storage-data-srcdoc", &frames, 2, &want) else { return };
    assert_eq!(title, want);
}
