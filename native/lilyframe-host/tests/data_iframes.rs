//! An iframe whose `src` is a `data:` URL of HTML shows its document, as Chromium's does: decoded (percent-encoded or
//! base64), laid out and drawn as a page of its own, its cursor shown under the pointer, its origin an opaque one
//! (HTML §7.1.1: a data: URL's document never has its embedder's origin). Before, such an iframe had no page at all:
//! neither a srcdoc nor a file of the site nor an address of the web.

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

/// `lfh_view_cursor`'s values: 0 the arrow, else the CSS keyword's number from 1 (`LF_UI_CURSOR_*`).
const POINTER: u32 = 6;
const GRAB: u32 = 18;

fn cursor(view: *mut LfhView) -> u32 {
    // SAFETY: a live view.
    unsafe { lfh_view_cursor(view) }
}

fn move_to(view: *mut LfhView, host: &LfhHost, x: f32, y: f32) {
    // SAFETY: a live view and table.
    assert_eq!(unsafe { lfh_view_pointer(view, host, 1, x, y, 0, 0.0, 0) }, LFH_OK);
}

/// Frames until the cursor is `want` (at most `limit`, a few milliseconds apart): the cursor then.
fn until_cursor(view: *mut LfhView, host: &LfhHost, want: u32, limit: usize) -> u32 {
    for _ in 0..limit {
        frames(view, host, 1);
        if cursor(view) == want {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    cursor(view)
}

#[test]
fn a_data_iframe_shows_its_document_and_its_cursor() {
    if !fonts() {
        return;
    }
    // One percent-encoded (its `#` written %23, as the URL parser would take it for a fragment), one in base64 (the same
    // page with `#y { cursor: grab }`).
    let page = r#"<!doctype html><html><head><style>body{margin:0}</style></head><body>
<iframe style="position:absolute;left:0;top:0;width:300px;height:200px;border:0" src="data:text/html,<style>body{margin:0}%23x{height:200px;cursor:pointer}</style><div id=x></div>"></iframe>
<iframe style="position:absolute;left:320px;top:0;width:300px;height:200px;border:0" src="data:text/html;base64,PHN0eWxlPmJvZHl7bWFyZ2luOjB9I3l7aGVpZ2h0OjIwMHB4O2N1cnNvcjpncmFifTwvc3R5bGU+PGRpdiBpZD15PjwvZGl2Pg=="></iframe>
</body></html>"#;
    let dir = site("data-iframe-cursor", &[("index.html", page)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", None, "");
    frames(view, &host, 3);
    move_to(view, &host, 150.0, 100.0);
    assert_eq!(until_cursor(view, &host, POINTER, 6), POINTER, "the percent-encoded data: iframe has no page");
    move_to(view, &host, 470.0, 100.0);
    assert_eq!(until_cursor(view, &host, GRAB, 6), GRAB, "the base64 data: iframe has no page");
    destroy(view);
}

#[test]
fn a_data_iframes_page_runs_its_scripts_in_an_opaque_origin() {
    let page = r#"<!doctype html><html><head><title>start</title></head><body>
<iframe src="data:text/html,<script>parent.postMessage(String(origin), '*')</script>"></iframe>
<script>addEventListener('message', (e) => { document.title = 'origin ' + e.data + ', from ' + e.origin; });</script>
</body></html>"#;
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site("data-iframe-origin", &[("index.html", page)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "origin null, from null";
    assert_eq!(until_title(view, &host, want, 100), want, "the data: iframe's page did not run, or not in an opaque origin");
    destroy(view);
}
