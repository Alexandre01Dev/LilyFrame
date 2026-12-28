//! A click on an iframe reaches its page, and its page alone, whatever the page around it lays over or under it: a
//! backdrop under the iframe's box (positioned, of a lower z-index, before or after it), one over it that lets the
//! pointer through (`pointer-events: none`), the box in a container of the page's width, the page scrolled, the box
//! moved by a transform, the box fixed; centred by a percentage translate, scaled, moved in place, shown, faded in or its
//! frame sized once the frame loaded (a backdrop under it). As a dialog lays its frame out (a box over a backdrop that closes it when
//! clicked). The page around it hears none of it but that the pointer left it, as Chromium routes a frame's pointer;
//! a press it heard stays its own until the release, over the frame too. The frame's page hears the pointer as a
//! browser gives it (the pointer events and their mouse ones, what it went over and left, the button the DOM numbers,
//! the modifiers held). Through the C ABI (`lfh_view_open_site`), the JS bridge `LFH_JSBRIDGE` names (skipped without
//! it).

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

/// The iframe's page: a press and a click on it said to the page around it.
const FRAME: &str = r#"<!doctype html><html><body style="margin:0"><div style="height:100vh;background:#cde"></div><script>
addEventListener('mousedown', () => parent.postMessage('frame down', '*'));
addEventListener('click', () => parent.postMessage('frame click', '*'));
parent.postMessage('up', '*');
</script></body></html>"#;

/// The page around it: `body` holds the layout, the frame inside it at 50,40 in the window (200 by 150), unless the
/// case moves it. What the page's own document hears of a press is said too (with its target's id).
fn page(body: &str, script: &str) -> String {
    format!(
        r#"<!doctype html><html><head><title>start</title></head><body style="margin:0">{body}<script>
const heard = [];
const say = () => {{ document.title = heard.join(' '); }};
addEventListener('message', (e) => {{
  if (e.data === 'up') {{ document.title = 'ready'; return; }}
  heard.push(e.data); say();
}});
const on = (e) => e.target.id || e.target.tagName.toLowerCase();
document.addEventListener('mousedown', (e) => {{ heard.push('page down on ' + on(e)); say(); }}, true);
document.addEventListener('mouseup', (e) => {{ heard.push('page up on ' + on(e)); say(); }}, true);
document.addEventListener('mouseout', (e) => {{ if (e.target.id === 'start') {{ heard.push('page out of start'); say(); }} }}, true);
let movedOnFrame = false;
document.addEventListener('mousemove', (e) => {{ if (e.target.id === 'f' && !movedOnFrame) {{ movedOnFrame = true; heard.push('page move on f'); say(); }} }}, true);
{script}
</script></body></html>"#
    )
}

const IFRAME: &str = r#"<iframe id=f src="frame.html" scrolling="no" style="border:0;width:200px;height:150px;display:block;position:relative;z-index:2000000000"></iframe>"#;

fn cases() -> Vec<(&'static str, String)> {
    let boxed = |style: &str| format!(r#"<div id=box style="position:absolute;left:50px;top:40px;background:#fff;{style}">{IFRAME}</div>"#);
    vec![
        (
            "a backdrop under the box, before it",
            page(&format!(r#"<div id=backdrop style="position:fixed;left:0;top:0;width:100%;height:100%;z-index:1;background:rgba(0,0,0,.05)"></div>{}"#, boxed("z-index:2")), ""),
        ),
        (
            "a backdrop under the box, after it",
            page(&format!(r#"{}<div id=backdrop style="position:fixed;left:0;top:0;width:100%;height:100%;z-index:1;background:rgba(0,0,0,.05)"></div>"#, boxed("z-index:2")), ""),
        ),
        (
            "a veil over the box that lets the pointer through",
            page(&format!(r#"{}<div id=veil style="position:fixed;left:0;top:0;width:100%;height:100%;z-index:3;pointer-events:none;background:rgba(0,0,0,.05)"></div>"#, boxed("z-index:2")), ""),
        ),
        (
            "a container of the page's width over a veil, as a challenge's",
            page(
                &format!(
                    r#"<div id=outer style="visibility:visible;position:absolute;width:100%;left:0;top:0;z-index:2147483647;background-color:transparent"><div id=veil style="width:100%;height:100%;position:fixed;pointer-events:none;top:0;left:0;z-index:0;background-color:#fff;opacity:0.05"></div><div id=box style="border:1px solid #ccc;border-radius:4px;background:#fff;position:absolute;z-index:2147483647;left:49px;top:39px">{IFRAME}</div></div>"#
                ),
                "",
            ),
        ),
        (
            "the page scrolled",
            page(&format!(r#"<div style="height:2000px"></div>{}"#, boxed("top:140px;z-index:2")), "scrollTo(0, 100);"),
        ),
        ("the box moved by a transform", page(&boxed("left:40px;top:30px;transform:translate(10px,10px);z-index:2"), "")),
        ("the box fixed", page(&boxed("position:fixed;z-index:2"), "")),
        ("the box centred by a percentage translate", page(&with_backdrop(&boxed("left:150px;top:115px;transform:translate(-50%,-50%);z-index:2")), "")),
        ("the box scaled", page(&with_backdrop(&boxed("transform:scale(0.8);z-index:2")), "")),
        ("the box moved in place once the frame loaded", page(&with_backdrop(&boxed("top:-10000px;z-index:2")), &once_up("document.getElementById('box').style.top = '40px';"))),
        ("the box shown once the frame loaded", page(&with_backdrop(&boxed("visibility:hidden;z-index:2")), &once_up("document.getElementById('box').style.visibility = 'visible';"))),
        ("the box faded in once the frame loaded", page(&with_backdrop(&boxed("opacity:0;transition:opacity .1s;z-index:2")), &once_up("document.getElementById('box').style.opacity = '1';"))),
        (
            "the frame sized once it loaded",
            page(
                &with_backdrop(r#"<div id=box style="position:absolute;left:50px;top:40px;background:#fff;z-index:2"><iframe id=f src="frame.html" scrolling="no" style="border:0;width:0;height:0;display:block"></iframe></div>"#),
                &once_up("const f = document.getElementById('f'); f.style.width = '200px'; f.style.height = '150px';"),
            ),
        ),
    ]
}

/// A fixed backdrop of the window's size under the box (z-index 1), as a dialog's.
fn with_backdrop(boxed: &str) -> String {
    format!(r#"<div id=backdrop style="position:fixed;left:0;top:0;width:100%;height:100%;z-index:1;background:rgba(0,0,0,.05)"></div>{boxed}"#)
}

/// A script run when the frame's page says it is up (after the page around it is told it is ready).
fn once_up(body: &str) -> String {
    format!("addEventListener('message', (e) => {{ if (e.data === 'up') {{ {body} }} }});")
}

#[test]
fn a_click_on_an_iframe_reaches_its_page_whatever_lies_over_or_under_it() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let mut failed = Vec::new();
    for (i, (case, html)) in cases().into_iter().enumerate() {
        let dir = site(&format!("frame-clicks-{i}"), &[("index.html", &html), ("frame.html", FRAME)]);
        let host = LfhHost::new();
        let view = open(&dir, "index.html", Some(&bridge), "");
        let ready = until_title(view, &host, "ready", 600);
        // (A few frames more: the frame drawn where it is, the scroll applied.)
        frames(view, &host, 5);
        click(view, &host, 150.0, 115.0);
        let want = "frame down frame click";
        let got = if ready == "ready" { until_title(view, &host, want, 200) } else { format!("never ready: {ready}") };
        if got != want {
            failed.push(format!("{case}: {got}"));
        }
        destroy(view);
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The pointer goes from the page to the frame: the page hears it leave (`mouseout` of what it hovered), then nothing of
/// what happens in the frame (no `mousemove` on the frame's element). A press begun in the page and released over the frame is the page's (its `mouseup`), the
/// frame hearing no click.
#[test]
fn the_page_around_a_frame_hears_the_pointer_leave_and_keeps_a_press_begun_in_it() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let html = page(&format!(r#"<div id=start style="height:30px;background:#eee"></div><div id=box style="position:absolute;left:50px;top:40px">{IFRAME}</div>"#), "");
    let dir = site("frame-clicks-leave", &[("index.html", &html), ("frame.html", FRAME)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let ready = until_title(view, &host, "ready", 600);
    assert_eq!(ready, "ready");
    frames(view, &host, 5);
    // SAFETY: a live view and table.
    let pointer = |kind: u32, x: f32, y: f32| assert_eq!(unsafe { lfh_view_pointer(view, &host, kind, x, y, 0, 0.0, 0) }, LFH_OK);
    // Over #start, then into the frame (a frame between the moves: the page hears its moves at the frame's turn).
    pointer(1, 20.0, 10.0);
    frames(view, &host, 1);
    pointer(1, 150.0, 115.0);
    frames(view, &host, 1);
    pointer(1, 151.0, 116.0);
    frames(view, &host, 1);
    let left = until_title(view, &host, "page out of start", 100);
    assert_eq!(left, "page out of start", "the page is told the pointer left it, and nothing more");
    // Pressed on #start, released over the frame: the page's mouseup, the frame's page hearing nothing.
    pointer(1, 20.0, 10.0);
    frames(view, &host, 1);
    pointer(2, 20.0, 10.0);
    pointer(1, 150.0, 115.0);
    frames(view, &host, 1);
    pointer(3, 150.0, 115.0);
    // (The drag leaves #start for the frame's element, which the page hears: the pointer is still its own.)
    let want = "page out of start page down on start page out of start page move on f page up on f";
    let got = until_title(view, &host, want, 100);
    assert_eq!(got, want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The frame's page of `the_frames_page_hears_the_pointer_as_a_browser_gives_it`: each event of the pointer it hears (one
/// of a run of the same), with its button when not the main one and Shift when held, said to the page around it.
const HEARING: &str = r#"<!doctype html><html><body style="margin:0"><div style="height:100vh;background:#cde"></div><script>
const heard = [];
for (const t of ['pointerover', 'pointerenter', 'mouseover', 'mouseenter', 'pointermove', 'mousemove', 'pointerdown', 'mousedown',
  'pointerup', 'mouseup', 'click', 'contextmenu', 'pointerout', 'pointerleave', 'mouseout', 'mouseleave']) {
  document.addEventListener(t, (e) => {
    const said = t + (e.button ? ':' + e.button : '') + (e.shiftKey ? '+shift' : '');
    if (heard[heard.length - 1] !== said) { heard.push(said); parent.postMessage(heard.join(' '), '*'); }
  }, true);
}
parent.postMessage('up', '*');
</script></body></html>"#;

/// The pointer goes into a frame, clicks there with the main button, the right one and Shift held, and goes out: the
/// frame's page hears it as a browser gives it, the pointer events with their mouse ones (a canvas's page draws what is
/// pressed on at `pointerdown`), what the pointer went over and left, the right button as the DOM numbers it (2) with its
/// context menu, Shift. It heard only a mousedown, a mouseup and a click: no pointer event, no move, nothing of what it
/// went over, the right button as the middle one, no modifier.
#[test]
fn the_frames_page_hears_the_pointer_as_a_browser_gives_it() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let html = format!(
        r#"<!doctype html><html><head><title>start</title></head><body style="margin:0"><div id=box style="position:absolute;left:50px;top:40px">{IFRAME}</div><script>
addEventListener('message', (e) => {{ document.title = e.data === 'up' ? 'ready' : e.data; }});
</script></body></html>"#
    );
    let dir = site("frame-pointer-heard", &[("index.html", &html), ("frame.html", HEARING)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    assert_eq!(until_title(view, &host, "ready", 600), "ready");
    frames(view, &host, 5);
    // SAFETY: a live view and table.
    let pointer = |kind: u32, x: f32, y: f32, button: u32, mods: u32| {
        assert_eq!(unsafe { lfh_view_pointer(view, &host, kind, x, y, button, 0.0, mods) }, LFH_OK)
    };
    // Into the frame (its page hears the move at its turn); clicks of the main button, of the main one with Shift, of the
    // right one (GLFW's 1); out of the frame, which no button holds any more.
    pointer(1, 150.0, 115.0, 0, 0);
    frames(view, &host, 1);
    for (button, mods) in [(0, 0), (0, 1), (1, 0)] {
        pointer(2, 150.0, 115.0, button, mods);
        pointer(3, 150.0, 115.0, button, mods);
    }
    pointer(1, 20.0, 10.0, 0, 0);
    // (macOS opens the menu at the press, the others at the release.)
    let right = if cfg!(target_os = "macos") { "contextmenu:2 pointerup:2 mouseup:2" } else { "pointerup:2 mouseup:2 contextmenu:2" };
    let want = &format!(
        "pointerover pointerenter mouseover mouseenter pointermove mousemove pointerdown mousedown pointerup mouseup click \
         pointerdown+shift mousedown+shift pointerup+shift mouseup+shift click+shift \
         pointerdown:2 mousedown:2 {right} \
         pointerout pointerleave mouseout mouseleave"
    );
    assert_eq!(&until_title(view, &host, want, 200), want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}
