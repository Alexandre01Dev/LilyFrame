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

/// What a test host was asked for (`glyph_variant`) and the flags its faces have.
struct Variants {
    asked: std::sync::Mutex<Vec<(f32, u32, u32)>>,
    flags: u32,
}

unsafe extern "C" fn variant_glyph(
    context: *mut std::ffi::c_void,
    _file: *const std::ffi::c_char,
    size: f32,
    codepoint: u32,
    variant: u32,
    out: *mut LfhGlyphVariant,
) -> i32 {
    // SAFETY: the context is the test's record, alive for the view's frames.
    let record = unsafe { &*(context as *const Variants) };
    record.asked.lock().unwrap().push((size, codepoint, variant));
    let color = codepoint == 'c' as u32;
    // Its plain glyphs on texture 7, the grayscale ones on 8, the colour one on 9.
    let texture = if color { 9 } else if variant & LFH_VARIANT_GRAYSCALE != 0 { 8 } else { 7 };
    let glyph = LfhGlyph { texture, width: size * 0.5, height: size * 0.7, bearing_x: 0.0, bearing_y: size * 0.7, ..LfhGlyph::default() };
    // SAFETY: the library gives a variant to write.
    unsafe { *out = LfhGlyphVariant { glyph, flags: record.flags | if color { LFH_GLYPH_COLOR } else { 0 } } };
    1
}

/// H4.4: a host's glyph variants. At the page's fractional size; a face at quarter-pixel pens has its glyphs on whole
/// pixels, each pen's quarter its variant; a filtered layer's text in grayscale; a colour glyph drawn as an image; each
/// variant asked once. A face without quarter pens at 2x: on half pixels.
#[test]
fn a_hosts_glyph_variants_are_placed_as_its_faces_say() {
    if !fonts() {
        return;
    }
    let page = "<!doctype html><html><body style='margin:0;font-family:Arial'><p style='font-size:13.333px'>abba abba</p><p style='filter:blur(1px);font-size:16px'>bb</p><p>c</p></body></html>";
    let dir = site("variants", &[("index.html", page)]);
    let record = Variants { asked: std::sync::Mutex::new(Vec::new()), flags: LFH_GLYPH_QUARTER_PENS | LFH_GLYPH_CORRECTED };
    let mut host = LfhHost::new();
    host.context = &record as *const _ as *mut std::ffi::c_void;
    host.glyph_variant = Some(variant_glyph);
    host.flags = LFH_HOST_BLURS_LAYERS;
    let view = open(&dir, "index.html", None, "");
    let out = render(view, &host, 400.0, 300.0);
    // SAFETY: the frame's tables, valid until the view's next frame.
    let items = unsafe { std::slice::from_raw_parts(out.items, out.item_count as usize) };
    let glyphs: Vec<&lilyframe_host::draw::Item> = items.iter().filter(|i| i.kind == lilyframe_host::draw::ItemKind::Glyph).collect();
    assert!(glyphs.len() >= 10, "{} glyphs", glyphs.len());
    for g in &glyphs {
        assert_eq!(g.rect.x, g.rect.x.round(), "a quarter-pixel pen's glyph on a whole pixel: {}", g.rect.x);
    }
    assert!(glyphs.iter().any(|g| g.texture == 8), "the filtered paragraph's text in grayscale");
    assert!(glyphs.iter().any(|g| g.texture == 7));
    assert!(items.iter().any(|i| i.kind == lilyframe_host::draw::ItemKind::Image && i.texture == 9), "the colour glyph drawn as an image");
    let asked = record.asked.lock().unwrap().clone();
    assert!(asked.iter().any(|&(s, _, _)| (s - 13.33).abs() < 0.01), "the fractional size asked: {asked:?}");
    assert!(asked.iter().any(|&(_, _, v)| v & 3 != 0), "a pen's quarter asked: {asked:?}");
    assert!(asked.iter().any(|&(_, _, v)| v & LFH_VARIANT_GRAYSCALE != 0));
    let mut unique = asked.clone();
    unique.sort_by(|a, b| a.partial_cmp(b).unwrap());
    unique.dedup();
    assert_eq!(unique.len(), asked.len(), "each variant asked once");
    render(view, &host, 400.0, 300.0);
    assert_eq!(record.asked.lock().unwrap().len(), asked.len(), "nothing asked at rest");
    destroy(view);

    // A face without quarter pens, at 2x: its glyphs on half pixels, no quarter asked.
    let plain = Variants { asked: std::sync::Mutex::new(Vec::new()), flags: 0 };
    host.context = &plain as *const _ as *mut std::ffi::c_void;
    let view = open(&dir, "index.html", None, "");
    let mut out = LfhFrame::default();
    // SAFETY: a live view and table.
    assert_eq!(unsafe { lfh_view_render(view, &host, 0.0, 0.0, 400.0, 300.0, 2.0, &mut out) }, LFH_OK);
    // SAFETY: as above.
    let items = unsafe { std::slice::from_raw_parts(out.items, out.item_count as usize) };
    for g in items.iter().filter(|i| i.kind == lilyframe_host::draw::ItemKind::Glyph) {
        assert_eq!(g.rect.x * 2.0, (g.rect.x * 2.0).round(), "on the device's pixels at 2x: {}", g.rect.x);
        assert_eq!(g.texture, 7, "no grayscale variant for a face not corrected");
    }
    assert!(plain.asked.lock().unwrap().iter().all(|&(_, _, v)| v == 0));
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The host's texture callback, counting its uploads (the context is the counter); each a new texture.
unsafe extern "C" fn counted_texture(context: *mut std::ffi::c_void, _key: *const std::ffi::c_char, _w: u32, _h: u32, _rgba: *const u8) -> u32 {
    // SAFETY: the context is the test's counter, alive for the view's frames.
    let calls = unsafe { &*(context as *const std::sync::atomic::AtomicU32) };
    100 + calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// H4.4: the textures a page's shadows and gradients need are made once a key (the view keeps them, as FrogLight's host
/// does): a C ABI host uploaded them at every frame.
#[test]
fn a_pages_textures_are_made_once() {
    if !fonts() {
        return;
    }
    let page = "<!doctype html><html><body><div style='width:120px;height:60px;box-shadow:0 4px 12px rgba(0,0,0,.5);border-radius:8px;background:linear-gradient(red,blue)'></div><div style='width:90px;height:90px;border-radius:50%;background:radial-gradient(#fff,#09c)'></div></body></html>";
    let dir = site("textures", &[("index.html", page)]);
    let calls = std::sync::atomic::AtomicU32::new(0);
    let mut host = LfhHost::new();
    host.context = &calls as *const _ as *mut std::ffi::c_void;
    host.texture = Some(counted_texture);
    let view = open(&dir, "index.html", None, "");
    render(view, &host, 400.0, 300.0);
    let made = calls.load(std::sync::atomic::Ordering::Relaxed);
    assert!(made > 0, "the shadow and the gradients need textures");
    for _ in 0..5 {
        render(view, &host, 400.0, 300.0);
    }
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), made, "none made again at rest");
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// H4.4: a view's virtual clock (lfh_view_set_virtual_clock): its animations where a 60th of a second a frame puts them,
/// whatever time passes between frames (a capture's under load); the real clock, where the time does.
#[test]
fn a_virtual_clock_counts_frames_not_time() {
    if !fonts() {
        return;
    }
    let page = "<!doctype html><html><head><style>@keyframes slide { from { left: 0 } to { left: 600px } } .b { position: absolute; top: 0; width: 20px; height: 20px; background: #c00; animation: slide 10s linear infinite }</style></head><body style='margin:0'><div class=b></div></body></html>";
    let dir = site("clock", &[("index.html", page)]);
    let host = LfhHost::new();
    let x_after = |virtual_clock: bool, pause_ms: u64| -> f32 {
        let view = open(&dir, "index.html", None, "");
        // SAFETY: a live view.
        assert_eq!(unsafe { lfh_view_set_virtual_clock(view, u32::from(virtual_clock)) }, LFH_OK);
        let mut x = f32::NAN;
        for _ in 0..30 {
            let out = render(view, &host, 800.0, 200.0);
            // SAFETY: the frame's items, valid until its next one.
            let items = unsafe { std::slice::from_raw_parts(out.items, out.item_count as usize) };
            x = items.iter().filter(|i| i.rgba == 0xCC00_00FF).map(|i| i.rect.x).next().unwrap_or(f32::NAN);
            std::thread::sleep(std::time::Duration::from_millis(pause_ms));
        }
        destroy(view);
        x
    };
    // Thirty frames of a 60th: half a second of a 10 s slide of 600 px, 30 px; the same with 20 ms between frames.
    let (quick, slow) = (x_after(true, 0), x_after(true, 20));
    assert!((quick - 30.0).abs() <= 2.0, "{quick}");
    assert_eq!(quick, slow, "the virtual clock counts frames, not time");
    // The real clock: 30 frames 20 ms apart, about 0.6 s at least: further.
    let real = x_after(false, 20);
    assert!(real > quick + 4.0, "real {real}, virtual {quick}");
    // SAFETY: a null view and a value out of range are refused.
    unsafe {
        assert_ne!(lfh_view_set_virtual_clock(std::ptr::null_mut(), 1), LFH_OK);
        let view = open(&dir, "index.html", None, "");
        assert_eq!(lfh_view_set_virtual_clock(view, 2), LFH_INVALID_ARGUMENT);
        destroy(view);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// H4.4: a bundle's view given its site by its host (lfh_view_set_site): only an absolute local folder that exists, a
/// relative page in it; a share, a device path, a relative or missing folder, a page out of it refused.
#[test]
fn a_bundles_site_is_the_hosts_explicit_folder() {
    let dir = site("set-site", &[("index.html", "<!doctype html><p>p</p>"), ("sub/page.html", "<!doctype html><p>q</p>")]);
    let view = open(&dir, "index.html", None, "");
    let c = |s: &str| std::ffi::CString::new(s).unwrap();
    let folder = plain(&dir);
    // SAFETY: a live view, NUL-terminated strings.
    unsafe {
        assert_eq!(lfh_view_set_site(view, c(&folder).as_ptr(), c("index.html").as_ptr()), LFH_OK);
        assert_eq!(lfh_view_set_site(view, c(&folder).as_ptr(), c("sub/page.html?x#y").as_ptr()), LFH_OK);
        for refused_folder in [r"\\127.0.0.1\C$", "//127.0.0.1/C$", r"\\?\C:\", r"\\.\C:", "relative", &format!("{folder}-missing")] {
            assert_eq!(lfh_view_set_site(view, c(refused_folder).as_ptr(), c("index.html").as_ptr()), LFH_INVALID_ARGUMENT, "{refused_folder}");
        }
        for refused_page in ["", "../index.html", "sub/../../x.html", r"C:\x.html", "/index.html", r"\\host\x.html"] {
            assert_eq!(lfh_view_set_site(view, c(&folder).as_ptr(), c(refused_page).as_ptr()), LFH_INVALID_ARGUMENT, "{refused_page}");
        }
        assert_eq!(lfh_view_set_site(view, std::ptr::null(), c("index.html").as_ptr()), LFH_INVALID_ARGUMENT);
        assert_ne!(lfh_view_set_site(std::ptr::null_mut(), c(&folder).as_ptr(), c("index.html").as_ptr()), LFH_OK);
        // A page not there yet is one of the folder's; one reached through a junction leading out of it is not (the rule
        // of lfh_view_open_site's page, the host-live audit's M1).
        assert_eq!(lfh_view_set_site(view, c(&folder).as_ptr(), c("later/page.html").as_ptr()), LFH_OK);
        #[cfg(windows)]
        {
            let outside = dir.with_extension("outside");
            std::fs::create_dir_all(&outside).unwrap();
            std::fs::write(outside.join("page.html"), "<!doctype html><p>out</p>").unwrap();
            let link = dir.join("link");
            let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &plain(&link), &plain(&outside)]).output().is_ok_and(|o| o.status.success());
            if made {
                assert_eq!(lfh_view_set_site(view, c(&folder).as_ptr(), c("link/page.html").as_ptr()), LFH_INVALID_ARGUMENT);
                std::fs::remove_dir(&link).unwrap();
            } else {
                eprintln!("(no junction made: that case not run)");
            }
            let _ = std::fs::remove_dir_all(&outside);
        }
    }
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}
