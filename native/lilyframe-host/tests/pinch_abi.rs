//! H4.5's pinch over the C ABI (`LFH_EVENT_PINCH`, `lfh_view_pinch`): a trackpad's pinch given in a batch magnifies the
//! view as FrogLight's does (its layout kept, the point under the fingers kept under them), a host reads how much to
//! draw it; a page that takes the pinch (its wheel with Ctrl held, cancelled) keeps the view as it is. Rule 6b: an event
//! out of its domain (no phase, unknown bits, a scale not finite or not above 0, a position not finite) refuses the
//! whole batch, nothing given; a null output is refused.

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

const PAGE: &str = "<!doctype html><html><body style='margin:0'><div style='position:absolute;left:100px;top:100px;width:50px;height:50px;background:#c03'></div><p style='margin-top:200px'>text</p></body></html>";

fn pinch_of(view: *const LfhView) -> [f32; 3] {
    let mut out = [f32::NAN; 3];
    // SAFETY: a live view, three floats.
    assert_eq!(unsafe { lfh_view_pinch(view, out.as_mut_ptr()) }, LFH_OK);
    out
}

fn step(phases: u32, scale: f32, x: f32, y: f32) -> LfhEvent {
    LfhEvent { kind: LFH_EVENT_PINCH, code: phases, x, y, notches: scale, ..LfhEvent::default() }
}

/// A whole pinch around (100, 100): began, the fingers twice as far apart, lifted.
fn twice_around_100() -> [LfhEvent; 3] {
    [step(1, 1.0, 100.0, 100.0), step(2, 2.0, 100.0, 100.0), step(4, 1.0, 100.0, 100.0)]
}

fn events(view: *mut LfhView, host: &LfhHost, batch: &[LfhEvent]) -> u32 {
    // SAFETY: a live view and table; the batch of its length; no flags wanted.
    unsafe { lfh_view_events(view, host, batch.as_ptr(), batch.len() as u32, std::ptr::null_mut()) }
}

fn render(view: *mut LfhView, host: &LfhHost) -> LfhFrame {
    let mut out = LfhFrame::default();
    // SAFETY: a live view and table; the output's size set.
    assert_eq!(unsafe { lfh_view_render(view, host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut out) }, LFH_OK);
    out
}

#[test]
fn a_pinch_magnifies_the_view_around_the_fingers() {
    if !fonts() {
        return;
    }
    let dir = site("pinch", &[("index.html", PAGE)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", None, "");
    let before = render(view, &host);
    assert_eq!(pinch_of(view), [1.0, 0.0, 0.0], "not magnified");
    assert_eq!(events(view, &host, &twice_around_100()), LFH_OK);
    // Twice as large, the point under the fingers (100, 100) still under them: the part shown starts at (50, 50).
    assert_eq!(pinch_of(view), [2.0, 50.0, 50.0]);
    let after = render(view, &host);
    assert_ne!(after.picture, before.picture, "the list moved for the magnification");
    // Lifted barely magnified: back to as it is.
    assert_eq!(events(view, &host, &[step(1, 1.0, 10.0, 10.0), step(2, 0.3, 10.0, 10.0), step(4, 1.0, 10.0, 10.0)]), LFH_OK);
    assert_eq!(pinch_of(view), [1.0, 0.0, 0.0], "pinched back to 1");
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pinch_out_of_its_domain_refuses_the_batch_whole() {
    if !fonts() {
        return;
    }
    let dir = site("pinch-refused", &[("index.html", PAGE)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", None, "");
    render(view, &host);
    let bad = [
        step(0, 2.0, 100.0, 100.0),
        step(8, 2.0, 100.0, 100.0),
        step(0xffff_ffff, 2.0, 100.0, 100.0),
        step(2, f32::NAN, 100.0, 100.0),
        step(2, 0.0, 100.0, 100.0),
        step(2, -2.0, 100.0, 100.0),
        step(2, f32::INFINITY, 100.0, 100.0),
        step(2, 2.0, f32::NAN, 100.0),
        step(2, 2.0, 100.0, f32::NEG_INFINITY),
    ];
    for (i, wrong) in bad.iter().enumerate() {
        // A good pinch first: refused with the bad step after it, nothing magnified.
        let mut batch = twice_around_100().to_vec();
        batch.insert(2, *wrong);
        assert_eq!(events(view, &host, &batch), LFH_INVALID_ARGUMENT, "bad step {i}: {wrong:?}");
        assert_eq!(pinch_of(view), [1.0, 0.0, 0.0], "bad step {i}: nothing given");
    }
    // A null output, a null view.
    // SAFETY: a live view; the library checks the output first.
    assert_eq!(unsafe { lfh_view_pinch(view, std::ptr::null_mut()) }, LFH_INVALID_ARGUMENT);
    let mut out = [0f32; 3];
    // SAFETY: a null view is refused.
    assert_eq!(unsafe { lfh_view_pinch(std::ptr::null(), out.as_mut_ptr()) }, LFH_INVALID_ARGUMENT);
    // The same events, valid, still work.
    assert_eq!(events(view, &host, &twice_around_100()), LFH_OK);
    assert_eq!(pinch_of(view)[0], 2.0);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_page_that_takes_the_pinch_keeps_the_view_as_it_is() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let page = r#"<!doctype html><html><body style="margin:0;height:2000px">
<script>
let taken = 0;
addEventListener('wheel', (e) => { if (e.ctrlKey && document.body.dataset.take) { e.preventDefault(); taken++; document.title = 'taken ' + taken; } }, { passive: false });
document.title = 'ready';
</script></body></html>"#;
    let dir = site("pinch-page", &[("index.html", page)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    assert_eq!(until_title(view, &host, "ready", 50), "ready");
    // A page that does not cancel it: magnified.
    assert_eq!(events(view, &host, &twice_around_100()), LFH_OK);
    frames_at(view, &host, 2, 400.0, 300.0);
    assert_eq!(pinch_of(view)[0], 2.0, "not taken: magnified");
    destroy(view);
    // One that cancels it: the page zooms what it likes, the view stays as it is.
    let taking = page.replace("<body style=\"margin:0;height:2000px\">", "<body data-take=1 style=\"margin:0;height:2000px\">");
    std::fs::write(dir.join("index.html"), taking).unwrap();
    let view = open(&dir, "index.html", Some(&bridge), "");
    assert_eq!(until_title(view, &host, "ready", 50), "ready");
    assert_eq!(events(view, &host, &twice_around_100()), LFH_OK);
    assert_eq!(until_title(view, &host, "taken 1", 30), "taken 1", "the page heard the pinch's step");
    assert_eq!(pinch_of(view), [1.0, 0.0, 0.0], "taken: not magnified");
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}
