//! H4.4's ABI: a frame in one call (`lfh_view_render`) and a batch of input in one (`lfh_view_events`), for a host's
//! frame of at most three calls with none per element (H4.7's contract for games). The one-call frame is the
//! per-table one; a batch is its events given one by one; the picture's number changes only with the picture; a HUD of
//! 500 elements stays within the frame budget.

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

fn render(view: *mut LfhView, host: &LfhHost, w: f32, h: f32) -> LfhFrame {
    let mut out = LfhFrame::default();
    // SAFETY: a live view and table; the output's size set.
    assert_eq!(unsafe { lfh_view_render(view, host, 0.0, 0.0, w, h, 1.0, &mut out) }, LFH_OK);
    out
}

const HUD: usize = 500;

fn hud() -> String {
    let mut s = String::from("<!doctype html><html><body style='margin:0'>");
    for i in 0..HUD {
        s.push_str(&format!(
            "<div style='position:absolute;left:{}px;top:{}px;width:60px;height:18px;background:#{:06x};border-radius:4px'></div>",
            (i % 25) * 64,
            (i / 25) * 22,
            0x203040 + i * 97
        ));
    }
    s + "</body></html>"
}

#[test]
fn the_one_call_frame_is_the_per_table_one() {
    if !fonts() {
        return;
    }
    let page = "<!doctype html><html><body><p style='opacity:.5;filter:blur(2px)'>text</p><div style='transform:rotate(10deg);width:50px;height:50px;background:red'></div></body></html>";
    let dir = site("render", &[("index.html", page)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", None, "");
    frames(view, &host, 1);
    let out = render(view, &host, 400.0, 300.0);
    assert_eq!(out.status, LFH_OK);
    assert!(out.item_count > 0 && out.matrix_count > 0 && out.filter_count > 0, "{out:?}");
    // The per-table calls read the same tables.
    let mut info = LfhFrameInfo::default();
    // SAFETY: a live view; pointers valid until its next frame.
    unsafe {
        assert_eq!(lfh_view_frame_info(view, &mut info), LFH_OK);
        assert_eq!((info.flags, info.matrix_count, info.filter_count, info.filter_op_count), (out.flags, out.matrix_count, out.filter_count, out.filter_op_count));
        assert_eq!((lfh_view_items(view), lfh_view_clips(view)), (out.items, out.clips));
        assert_eq!((lfh_view_matrices(view), lfh_view_filters(view), lfh_view_filter_ops(view)), (out.matrices, out.filters, out.filter_ops));
        assert_eq!(lfh_view_cursor(view), out.cursor);
    }
    // The same picture: the same number; scrolled: another.
    let again = render(view, &host, 400.0, 300.0);
    assert_eq!(again.picture, out.picture);
    // SAFETY: a live view.
    unsafe { lfh_view_set_scroll_y(view, 40.0) };
    let tall = "<!doctype html><html><body><div style='height:3000px;background:linear-gradient(red,blue)'></div></body></html>";
    destroy(view);
    std::fs::write(dir.join("tall.html"), tall).unwrap();
    let view = open(&dir, "tall.html", None, "");
    let first = render(view, &host, 400.0, 300.0);
    // SAFETY: a live view.
    unsafe { lfh_view_set_scroll_y(view, 500.0) };
    let scrolled = render(view, &host, 400.0, 300.0);
    assert_ne!(scrolled.picture, first.picture, "scrolled: another picture");
    assert_eq!(scrolled.scroll_y, 500.0);
    // A short table is refused.
    let mut short = LfhFrame { size: 16, ..LfhFrame::default() };
    // SAFETY: as above; the library reads the size first.
    assert_eq!(unsafe { lfh_view_render(view, &host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut short) }, LFH_INVALID_ARGUMENT);
    // SAFETY: as above.
    assert_eq!(unsafe { lfh_view_render(view, &host, 0.0, 0.0, 400.0, 300.0, 1.0, std::ptr::null_mut()) }, LFH_INVALID_ARGUMENT);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_batch_is_its_events_given_one_by_one_and_refused_whole() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let page = r#"<!doctype html><html><body style="margin:0">
<button id=b style="position:absolute;left:10px;top:10px;width:100px;height:40px">go</button>
<script>
const log = [];
document.getElementById('b').addEventListener('click', () => { log.push('click'); document.title = log.join(','); });
addEventListener('keydown', (e) => { if (e.key === 'q') { log.push('q'); document.title = log.join(','); e.preventDefault(); } });
document.title = 'ready';
</script></body></html>"#;
    let dir = site("events", &[("index.html", page)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    assert_eq!(until_title(view, &host, "ready", 50), "ready");
    let at = |code: u32| LfhEvent { kind: LFH_EVENT_POINTER, code, x: 60.0, y: 30.0, ..LfhEvent::default() };
    let batch = [
        at(1),
        at(2),
        at(3),
        LfhEvent { kind: LFH_EVENT_KEY, code: 81, action: 1, typed: 'q' as u32, ..LfhEvent::default() },
        LfhEvent { kind: LFH_EVENT_TEXT, code: 'q' as u32, ..LfhEvent::default() },
        LfhEvent { kind: LFH_EVENT_KEY, code: 87, action: 1, typed: 'w' as u32, ..LfhEvent::default() },
    ];
    let mut taken = [9u8; 6];
    // SAFETY: a live view and table; the batch and its flags of the same length.
    unsafe {
        // A bad event refuses the whole batch: nothing given.
        let mut bad = batch;
        bad[2].kind = 99;
        assert_eq!(lfh_view_events(view, &host, bad.as_ptr(), bad.len() as u32, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_events(view, &host, std::ptr::null(), 3, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_events(view, &host, batch.as_ptr(), LFH_MAX_EVENTS + 1, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_events(view, &host, std::ptr::null(), 0, std::ptr::null_mut()), LFH_OK, "an empty batch");
        assert_eq!(lfh_view_events(view, &host, batch.as_ptr(), batch.len() as u32, taken.as_mut_ptr()), LFH_OK);
    }
    assert_eq!(taken, [0, 0, 0, 1, 0, 0], "the page took q only");
    assert_eq!(until_title(view, &host, "click,q", 30), "click,q", "the bad batch gave nothing; the good one, in order");
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// H4.7's contract for games: a HUD of 500 elements in a frame of at most three calls, within 0.2 ms of CPU at rest
/// (its picture unchanged). Measured in release; a debug build only checks that it runs.
#[test]
fn a_hud_of_500_elements_stays_within_the_frame_budget() {
    if !fonts() {
        return;
    }
    let dir = site("hud", &[("index.html", &hud())]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", None, "");
    let first = render(view, &host, 1600.0, 500.0);
    assert!(first.item_count as usize >= HUD, "{} items", first.item_count);
    for _ in 0..20 {
        render(view, &host, 1600.0, 500.0);
    }
    let mut times = Vec::new();
    for _ in 0..200 {
        let start = std::time::Instant::now();
        // SAFETY: a live view and table (one call: no input this frame).
        let mut out = LfhFrame::default();
        unsafe { lfh_view_render(view, &host, 0.0, 0.0, 1600.0, 500.0, 1.0, &mut out) };
        times.push(start.elapsed().as_secs_f64() * 1e6);
        assert_eq!(out.picture, first.picture, "at rest: the same picture");
    }
    times.sort_by(f64::total_cmp);
    let (median, p95) = (times[times.len() / 2], times[times.len() * 95 / 100]);
    eprintln!("HUD of {HUD} elements: lfh_view_render median {median:.1} us, p95 {p95:.1} us ({} items)", first.item_count);
    if !cfg!(debug_assertions) {
        assert!(median < 200.0, "a frame of the HUD at rest takes {median:.1} us (budget 200)");
    }
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The host's glyph callback, counting its calls (the context is the counter).
unsafe extern "C" fn counted_glyph(context: *mut std::ffi::c_void, _file: *const std::ffi::c_char, size: i32, _codepoint: u32, out: *mut LfhGlyph) -> i32 {
    // SAFETY: the context is the test's counter, alive for the view's frames.
    let calls = unsafe { &*(context as *const std::sync::atomic::AtomicU32) };
    calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let s = size as f32;
    // SAFETY: the library gives a glyph to write.
    unsafe { *out = LfhGlyph { texture: 7, width: s * 0.5, height: s * 0.7, bearing_x: 0.0, bearing_y: s * 0.7, ..LfhGlyph::default() } };
    1
}

/// Colour-page questions asked (one test uses it).
static COLOR_CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

unsafe extern "C" fn counted_color(_context: *mut std::ffi::c_void, _texture: u32) -> i32 {
    COLOR_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    0
}

/// H4.7: a host's glyph callback is asked once a glyph, not at each frame (a managed host allocates nothing at rest);
/// forgotten (`lfh_view_forget_glyphs`), the glyphs are asked again as drawn. Whether a texture is a colour page: asked
/// once a texture.
#[test]
fn the_host_is_asked_for_a_glyph_once() {
    if !fonts() {
        return;
    }
    let page = "<!doctype html><html><body><p>Hello glyphs, hello again</p><p style='font-size:30px'>Hello</p></body></html>";
    let dir = site("glyphs", &[("index.html", page)]);
    let calls = std::sync::atomic::AtomicU32::new(0);
    let mut host = LfhHost::new();
    host.context = &calls as *const _ as *mut std::ffi::c_void;
    host.glyph = Some(counted_glyph);
    host.texture_is_color = Some(counted_color);
    let view = open(&dir, "index.html", None, "");
    let first = render(view, &host, 400.0, 300.0);
    assert!(first.item_count > 0);
    let asked = calls.load(std::sync::atomic::Ordering::Relaxed);
    assert!(asked > 0, "the first frame asks for its glyphs");
    // "Hello glyphs, hello again" and "Hello" at another size: fewer calls than characters drawn.
    assert!(asked < 30, "{asked} calls: one a glyph and size, not one a character");
    for _ in 0..5 {
        render(view, &host, 400.0, 300.0);
    }
    // SAFETY: a live view.
    unsafe { lfh_view_set_scroll_y(view, 1.0) };
    render(view, &host, 400.0, 300.0);
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), asked, "later frames ask for nothing");
    assert_eq!(COLOR_CALLS.load(std::sync::atomic::Ordering::Relaxed), 1, "one texture: asked once whether it is a colour page");
    // SAFETY: a live view.
    assert_eq!(unsafe { lfh_view_forget_glyphs(view) }, LFH_OK);
    render(view, &host, 400.0, 300.0);
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), asked * 2, "forgotten: asked again, once each");
    // SAFETY: a null view is refused.
    assert_ne!(unsafe { lfh_view_forget_glyphs(std::ptr::null_mut()) }, LFH_OK);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// H4.7's open point, measured: a HUD of 500 text labels (about 1,400 glyphs from the host) at rest. Each frame lays
/// its list out again (its glyphs from the view's cache): reported, not yet held to the 0.2 ms budget.
#[test]
fn a_hud_of_500_labels_is_measured() {
    if !fonts() {
        return;
    }
    let mut s = String::from("<!doctype html><html><body style='margin:0'>");
    for i in 0..HUD {
        s.push_str(&format!(
            "<div style='position:absolute;left:{}px;top:{}px;width:60px;height:18px;background:#{:06x};font:12px sans-serif'>{i}</div>",
            (i % 25) * 64,
            (i / 25) * 22,
            0x203040 + i * 97
        ));
    }
    let dir = site("labels", &[("index.html", &(s + "</body></html>"))]);
    let calls = std::sync::atomic::AtomicU32::new(0);
    let mut host = LfhHost::new();
    host.context = &calls as *const _ as *mut std::ffi::c_void;
    host.glyph = Some(counted_glyph);
    let view = open(&dir, "index.html", None, "");
    let first = render(view, &host, 1600.0, 500.0);
    for _ in 0..20 {
        render(view, &host, 1600.0, 500.0);
    }
    let asked = calls.load(std::sync::atomic::Ordering::Relaxed);
    let mut times = Vec::new();
    for _ in 0..200 {
        let start = std::time::Instant::now();
        let out = render(view, &host, 1600.0, 500.0);
        times.push(start.elapsed().as_secs_f64() * 1e6);
        assert_eq!(out.picture, first.picture);
    }
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), asked, "no glyph asked at rest");
    times.sort_by(f64::total_cmp);
    eprintln!("HUD of {HUD} labels: lfh_view_render median {:.1} us, p95 {:.1} us ({} items)", times[100], times[190], first.item_count);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}
