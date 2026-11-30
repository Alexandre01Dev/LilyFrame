//! The pointer's cursor follows the page as Chromium's does: a state rule's cursor (`:hover`), and one a script gives
//! (an inline style, a class, a stylesheet, `pointer-events`), show where the pointer rests without another move, over
//! the page and over an iframe's page. Chromium: LayoutObject::StyleDidChange schedules a cursor update when the cursors
//! differ (EventHandler::ScheduleCursorUpdate), which hit-tests the last mouse position (EventHandler::UpdateCursor).
//! Here `Page::assign` tells the core a node's pointer values changed, and `View::update_cursor` runs at each frame.

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

/// `lfh_view_cursor`'s values: 0 the arrow, else the CSS keyword's number from 1 (`LF_UI_CURSOR_*`).
const ARROW: u32 = 0;
const POINTER: u32 = 6;
const CROSSHAIR: u32 = 10;
const NOT_ALLOWED: u32 = 17;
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

const HOVER: &str = r#"<!doctype html><html><head><style>body{margin:0;font:16px sans-serif}
#d{position:absolute;left:10px;top:10px;width:150px;height:80px;background:#eee}
#d:hover{cursor:pointer}</style></head><body><div id=d>dd</div></body></html>"#;

#[test]
fn a_hover_rules_cursor_reaches_the_core_over_the_box_and_its_text() {
    if !fonts() {
        return;
    }
    let dir = site("cursor-hover", &[("index.html", HOVER)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", None, "");
    frames(view, &host, 2);
    // Over the box away from its text: the hover applied at the frame after the first move, the second asks the core.
    move_to(view, &host, 140.0, 80.0);
    frames(view, &host, 2);
    move_to(view, &host, 141.0, 80.0);
    assert_eq!(cursor(view), POINTER, "the core was not told the hover's cursor");
    // Over its text: the text's leaf has its element's cursor.
    move_to(view, &host, 14.0, 18.0);
    frames(view, &host, 2);
    move_to(view, &host, 15.0, 18.0);
    assert_eq!(cursor(view), POINTER, "the text keeps the cursor it had before the hover");
    // Out of the box: the arrow again.
    move_to(view, &host, 300.0, 250.0);
    frames(view, &host, 2);
    assert_eq!(cursor(view), ARROW);
    destroy(view);
}

#[test]
fn a_hover_rules_cursor_shows_without_another_move() {
    if !fonts() {
        return;
    }
    let dir = site("cursor-hover-once", &[("index.html", HOVER)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", None, "");
    frames(view, &host, 2);
    move_to(view, &host, 140.0, 80.0);
    assert_eq!(until_cursor(view, &host, POINTER, 4), POINTER, "the hover's cursor waited for another move");
    destroy(view);
}

/// A page whose box `#j` changes its cursor `how` once the pointer entered it (a moment after, so that the move's own
/// cursor is the one before), its title then `done`.
fn scripted(how: &str) -> String {
    format!(
        r#"<!doctype html><html><head><title>start</title><style>body{{margin:0}}
#j{{position:absolute;left:10px;top:10px;width:150px;height:80px;background:#eee}}
.hand{{cursor:pointer}}</style></head><body><div id=j></div><script>
const j = document.getElementById('j');
j.addEventListener('mouseenter', () => setTimeout(() => {{ {how}; document.title = 'done'; }}, 150));
document.title = 'ready';
</script></body></html>"#
    )
}

/// The cursor once a script changed it as `how` says, the pointer resting over `#j` since before.
fn cursor_after_script(name: &str, how: &str, want: u32) -> Option<u32> {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return None;
    };
    let dir = site(name, &[("index.html", &scripted(how))]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    assert_eq!(until_title(view, &host, "ready", 50), "ready");
    move_to(view, &host, 140.0, 80.0);
    frames(view, &host, 2);
    assert_eq!(cursor(view), ARROW, "the box has no cursor of its own before the script");
    assert_eq!(until_title(view, &host, "done", 100), "done");
    let now = until_cursor(view, &host, want, 10);
    destroy(view);
    Some(now)
}

#[test]
fn a_scripts_inline_style_cursor_shows_without_another_move() {
    if let Some(now) = cursor_after_script("cursor-inline", "j.style.cursor = 'grab'", GRAB) {
        assert_eq!(now, GRAB);
    }
}

#[test]
fn a_scripts_class_cursor_shows_without_another_move() {
    if let Some(now) = cursor_after_script("cursor-class", "j.classList.add('hand')", POINTER) {
        assert_eq!(now, POINTER);
    }
}

#[test]
fn a_scripts_stylesheet_cursor_shows_without_another_move() {
    // A stylesheet added: the page compiled again (`View::replace_page`), the pointer where it was.
    let how = "const s = document.createElement('style'); s.textContent = '#j { cursor: crosshair }'; document.head.appendChild(s)";
    if let Some(now) = cursor_after_script("cursor-sheet", how, CROSSHAIR) {
        assert_eq!(now, CROSSHAIR);
    }
}

#[test]
fn a_cursor_a_click_changes_shows_without_another_move() {
    // A press and a release start and end a text selection on the way (the view's own): the pointer rests all the same.
    if let Some(now) = cursor_after_click("cursor-click", "j.style.cursor = 'not-allowed'", NOT_ALLOWED) {
        assert_eq!(now, NOT_ALLOWED);
    }
}

/// The cursor once a script changed it as `how` says a moment after a click on `#j`, the pointer resting there.
fn cursor_after_click(name: &str, how: &str, want: u32) -> Option<u32> {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return None;
    };
    let page = format!(
        r#"<!doctype html><html><head><title>start</title><style>body{{margin:0}}
#j{{position:absolute;left:10px;top:10px;width:150px;height:80px;background:#eee}}</style></head><body><div id=j>some text</div><script>
const j = document.getElementById('j');
j.addEventListener('click', () => setTimeout(() => {{ {how}; document.title = 'done'; }}, 50));
document.title = 'ready';
</script></body></html>"#
    );
    let dir = site(name, &[("index.html", &page)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    assert_eq!(until_title(view, &host, "ready", 50), "ready");
    click(view, &host, 140.0, 80.0);
    frames(view, &host, 1);
    assert_eq!(cursor(view), ARROW);
    assert_eq!(until_title(view, &host, "done", 100), "done");
    let now = until_cursor(view, &host, want, 10);
    destroy(view);
    Some(now)
}

#[test]
fn pointer_events_a_script_gives_back_reach_the_core() {
    // A cover with pointer-events: none over a box with a pointer; the script gives the cover its pointer events back:
    // the cover's crosshair, which the core went on hitting through before.
    let page = r#"<!doctype html><html><head><title>start</title><style>body{margin:0}
#under{position:absolute;left:10px;top:10px;width:150px;height:80px;cursor:pointer}
#cover{position:absolute;left:10px;top:10px;width:150px;height:80px;cursor:crosshair;pointer-events:none}</style></head>
<body><div id=under></div><div id=cover></div><script>
document.addEventListener('keydown', () => { document.getElementById('cover').style.pointerEvents = 'auto'; document.title = 'done'; });
document.title = 'ready';
</script></body></html>"#;
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site("cursor-pointer-events", &[("index.html", page)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    assert_eq!(until_title(view, &host, "ready", 50), "ready");
    move_to(view, &host, 140.0, 80.0);
    frames(view, &host, 2);
    assert_eq!(cursor(view), POINTER, "through the cover");
    // SAFETY: a live view and table.
    unsafe {
        assert_eq!(lfh_view_key(view, &host, 65, 1, 0, 'a' as u32, std::ptr::null_mut()), LFH_OK);
        assert_eq!(lfh_view_key(view, &host, 65, 0, 0, 0, std::ptr::null_mut()), LFH_OK);
    }
    assert_eq!(until_title(view, &host, "done", 100), "done");
    frames(view, &host, 2);
    // Another move: what the core hits, whatever runs at the frames.
    move_to(view, &host, 141.0, 80.0);
    assert_eq!(cursor(view), CROSSHAIR, "the core still hits through the cover");
    destroy(view);
}

#[test]
fn an_iframes_hover_cursor_shows_without_another_move() {
    // The iframe's page works its cursor out at its frame (its hover applied there), the page around takes it.
    let page = r#"<!doctype html><html><head><style>body{margin:0}</style></head><body>
<iframe style="position:absolute;left:0;top:0;width:300px;height:200px;border:0" srcdoc="<style>body{margin:0} #x{height:200px} #x:hover{cursor:grab}</style><div id=x></div>"></iframe>
</body></html>"#;
    if !fonts() {
        return;
    }
    let dir = site("cursor-iframe-hover", &[("index.html", page)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", None, "");
    frames(view, &host, 3);
    move_to(view, &host, 150.0, 100.0);
    assert_eq!(cursor(view), ARROW, "the hover applies at the next frame");
    assert_eq!(until_cursor(view, &host, GRAB, 4), GRAB, "the iframe's hover cursor waited for another move");
    destroy(view);
}

#[test]
fn an_iframes_cursor_its_script_changes_shows_without_another_move() {
    // (A click: an iframe's page hears presses, releases and clicks; its script changes the cursor a moment after.)
    let page = r#"<!doctype html><html><head><title>start</title><style>body{margin:0}</style></head><body>
<iframe style="position:absolute;left:0;top:0;width:300px;height:200px;border:0" srcdoc="<body style='margin:0'><div id=x style='height:200px'></div><script>
const x = document.getElementById('x');
x.addEventListener('click', () => setTimeout(() => { x.style.cursor = 'grab'; parent.postMessage('grab', '*'); }, 20));
</script></body>"></iframe>
<script>addEventListener('message', (e) => { document.title = e.data; }); document.title = 'ready';</script></body></html>"#;
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site("cursor-iframe", &[("index.html", page)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    assert_eq!(until_title(view, &host, "ready", 50), "ready");
    // The iframe's page loaded and its script run.
    for _ in 0..20 {
        frames(view, &host, 1);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    click(view, &host, 150.0, 100.0);
    frames(view, &host, 1);
    assert_eq!(cursor(view), ARROW);
    assert_eq!(until_title(view, &host, "grab", 100), "grab", "the iframe's page heard the click");
    assert_eq!(until_cursor(view, &host, GRAB, 10), GRAB, "the iframe's new cursor waited for another move");
    destroy(view);
}
