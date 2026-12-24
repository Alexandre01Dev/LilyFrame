//! `froglight --batch <plan>`: the fidelity bench's fast mode. One process (one engine, one hidden window, one render
//! target, the faces and glyphs kept) captures a list of pages, each opened afresh from its bundle at its scroll and drawn
//! until it has settled exactly as `--capture` does, then compares the picture with Edge's and the C# host's on the
//! spot: no process started per shot (3 s of start-up each), no PNG written and read again.
//!
//! The plan: one shot a line, tab-separated: name, shot number, bundle (or a picture another host took, .bmp or .png:
//! compared in place of FrogLight's; or a site's folder: its index.html compiled in the process, as `--site` shows
//! it), scroll, Edge's picture, the C# host's picture
//! (PNG or BMP; `-` for none), where to keep FrogLight's picture (`-`: not kept), and optionally the page's site folder (its iframes' pages,
//! as `--site`; never the folder the bundle names). Edge's picture may be `site:<folder>|<page>`: a page FrogLight draws
//! itself as the reference (a WPT reftest's `rel=match`), kept for the next lines that name it. Each shot prints a line:
//! `RESULT name shot fl_vs_edge cs_vs_edge fl_vs_cs ms frames differing max flat` (the share of pixels within 8 on every
//! channel, in %; then against Edge's picture or the reference, the pixels differing at all and the largest difference
//! on a channel, -1 without one; flat 1 when FrogLight's picture is of one colour), or `ERROR name shot why` (`why`
//! begins with `the reference:` when the reference could not be drawn). With `FROGLIGHT_BATCH_BOXES=1`, a line a node with a box-shadow:
//! `BOX name shot node tag name x y width height` (its border box in the page).
//!
//! With `FROGLIGHT_BENCH=<n>`, nothing is compared: each line's page (a site's folder and, last on the line, its page) is
//! opened, compiled, and laid out n times in this process, and two lines say what the first time took and the median of
//! the others, in milliseconds and in millions of instructions (this process's, 0 where the system does not count them):
//! `BENCH name first|warm open layout again open layout nodes` (`again`: a second frame, nothing changed).

use std::time::{Duration, Instant};

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::view::ViewOptions;

use crate::engine::{self, Engine, c};
use crate::{diff, host, renderer, Args};

struct Shot {
    name: String,
    index: String,
    bundle: String,
    scroll: f32,
    edge: Option<String>,
    cs: Option<String>,
    keep: Option<String>,
    /// The page's site folder, for its iframes (as `--site`): given by the plan, never taken from the bundle (C3).
    site: Option<String>,
}

fn plan(path: &str) -> Result<Vec<Shot>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let opt = |s: &str| (s != "-" && !s.is_empty()).then(|| s.to_string());
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 7 {
                return Err(format!("{path}: a line needs 7 fields: {l}"));
            }
            Ok(Shot {
                name: f[0].to_string(),
                index: f[1].to_string(),
                bundle: f[2].to_string(),
                scroll: f[3].parse().map_err(|_| format!("{path}: scroll {}", f[3]))?,
                edge: opt(f[4]),
                cs: opt(f[5]),
                keep: opt(f[6]),
                site: f.get(7).and_then(|s| opt(s)),
            })
        })
        .collect()
}

/// The share of pixels within 8 on every channel, in %, over the area both pictures cover.
fn within8(a: &diff::Picture, b: &diff::Picture) -> f64 {
    let (w, h) = (a.width.min(b.width), a.height.min(b.height));
    if w == 0 || h == 0 {
        return 0.0;
    }
    let mut ok = 0usize;
    for y in 0..h {
        let (ra, rb) = (&a.rgb[y * a.width * 3..][..w * 3], &b.rgb[y * b.width * 3..][..w * 3]);
        for (p, q) in ra.chunks_exact(3).zip(rb.chunks_exact(3)) {
            ok += (p[0].abs_diff(q[0]) <= 8 && p[1].abs_diff(q[1]) <= 8 && p[2].abs_diff(q[2]) <= 8) as usize;
        }
    }
    100.0 * ok as f64 / (w * h) as f64
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Comparison {
    /// The share of pixels within 8 on every channel, in %.
    within8: f64,
    /// Pixels differing at all, and the largest difference on a channel: a WPT reftest's `<meta name=fuzzy>` bounds.
    differing: usize,
    max: u8,
}

/// `a` against `b` over the area both cover; pictures of two sizes differ by every pixel of the larger one's rest.
fn compare(a: &diff::Picture, b: &diff::Picture) -> Comparison {
    let (w, h) = (a.width.min(b.width), a.height.min(b.height));
    if w == 0 || h == 0 {
        return Comparison { within8: 0.0, differing: a.width * a.height, max: 255 };
    }
    let (mut ok, mut differing, mut max) = (0usize, 0usize, 0u8);
    for y in 0..h {
        let (ra, rb) = (&a.rgb[y * a.width * 3..][..w * 3], &b.rgb[y * b.width * 3..][..w * 3]);
        for (p, q) in ra.chunks_exact(3).zip(rb.chunks_exact(3)) {
            let d = p[0].abs_diff(q[0]).max(p[1].abs_diff(q[1])).max(p[2].abs_diff(q[2]));
            ok += usize::from(d <= 8);
            differing += usize::from(d > 0);
            max = max.max(d);
        }
    }
    let outside = (a.width * a.height).max(b.width * b.height) - w * h;
    if outside > 0 {
        max = 255;
    }
    Comparison { within8: 100.0 * ok as f64 / (w * h) as f64, differing: differing + outside, max }
}

/// A picture of one colour: nothing drawn, or a test that draws nothing on purpose.
fn flat(p: &diff::Picture) -> bool {
    p.rgb.len() < 3 || p.rgb.chunks_exact(3).all(|px| px == &p.rgb[..3])
}

/// What a page uploaded, let go of.
fn release(e: &Engine, window: i32, host: &mut host::EngineHost) {
    for t in host.textures.drain().map(|(_, t)| t).chain(host.images.take_textures()) {
        unsafe { (e.texture_delete)(t, window) };
    }
}

pub fn run(args: Args, plan_path: &str) -> Result<(), String> {
    let shots = plan(plan_path)?;
    let path = engine::find().ok_or_else(|| format!("{} not found: set FROG_ENGINE or put it beside froglight", engine::LIBRARY))?;
    let e: &'static Engine = Box::leak(Box::new(Engine::load(&path)?));
    let (width, height) = args.size.unwrap_or((1000, 1000));
    // Under --hot (hot.rs), a DLL after the first: the engine, the window and its render target the first one started,
    // adopted as they are; the plan taken up at the shot the DLL before stopped at.
    let key = format!("batch.next:{plan_path}");
    let first = crate::hot::kept_numbers(&key).and_then(|v| v.first().copied()).unwrap_or(0).max(0) as usize;
    let (window, fbo, (fb_w, fb_h), (win_w, _)) = match crate::hot::kept_numbers("batch.window").filter(|v| v.len() == 6) {
        Some(v) => {
            let window = v[0] as i32;
            unsafe { (e.window_make_context_current)(window) };
            (window, v[1] as u32, (v[2] as i32, v[3] as i32), (v[4] as i32, v[5] as i32))
        }
        None => {
            let started = start(e, &args, width, height)?;
            let (window, fbo, (fb_w, fb_h), (win_w, win_h)) = started;
            let kept = [window.into(), fbo.into(), fb_w.into(), fb_h.into(), win_w.into(), win_h.into()];
            crate::hot::keep_numbers("batch.window", &kept);
            started
        }
    };
    let mut renderer = renderer::Renderer::new(e, window)?;
    let scale = if win_w > 0 { fb_w as f32 / win_w as f32 } else { 1.0 };
    lilyframe_host::set_screen_scale(f64::from(scale));
    let options = ViewOptions {
        states: args.states,
        zoom_enabled: args.page_zoom,
        pinch_zoom: args.pinch_zoom,
        wheel_zoom: args.wheel_zoom,
        ..ViewOptions::default()
    };
    // The faces and glyphs one page made serve the next (the engine's, the same for every page); textures and images
    // are each page's own.
    let mut host = host::EngineHost::new(e, window, scale, ImageStore::new(Default::default()));
    host.images.displayed = args.images_displayed;
    let mut list = DrawList::new();
    let scratch = std::env::temp_dir().join(format!("froglight-batch-{}.bmp", std::process::id()));
    let scratch = scratch.to_string_lossy().into_owned();
    // A reference FrogLight draws itself (`site:<folder>|<page>` in Edge's column: a WPT reftest's `rel=match`), kept for
    // the next lines that name it: the reftests sharing a reference are planned one after the other.
    let mut references: Vec<(String, Result<diff::Picture, String>)> = Vec::new();
    for (at, shot) in shots.iter().enumerate().skip(first) {
        // A newer build of FrogLight ready (--hot): this DLL lets go here, the next one goes on from this shot.
        if crate::hot::newer() {
            crate::hot::keep_numbers(&key, &[at as i64]);
            crate::hot::reload();
            return Ok(());
        }
        let clock = Instant::now();
        if let Some(times) = std::env::var("FROGLIGHT_BENCH").ok().and_then(|v| v.parse::<usize>().ok()) {
            bench(shot, times.max(2), &args, &options, &mut host, &mut list, (fb_w, fb_h), scale)?;
            continue;
        }
        let picture = [".bmp", ".png"].iter().any(|x| shot.bundle.to_ascii_lowercase().ends_with(x));
        let result = if picture {
            diff::read(&shot.bundle).map(|p| (p, 0))
        } else {
            let r = capture(e, window, fbo, (fb_w, fb_h), scale, &args, &options, &mut host, &mut renderer, &mut list, shot, &scratch);
            release(e, window, &mut host);
            r
        };
        let drawn = shot.edge.as_deref().filter(|r| r.starts_with("site:"));
        if let Some(reference) = drawn
            && result.is_ok()
            && !references.iter().any(|(k, _)| k == reference)
        {
            let as_shot = Shot {
                name: shot.name.clone(),
                index: shot.index.clone(),
                bundle: reference.to_string(),
                scroll: 0.0,
                edge: None,
                cs: None,
                keep: None,
                site: None,
            };
            let r = capture(e, window, fbo, (fb_w, fb_h), scale, &args, &options, &mut host, &mut renderer, &mut list, &as_shot, &scratch);
            release(e, window, &mut host);
            if references.len() >= 8 {
                drop(references.remove(0));
            }
            references.push((reference.to_string(), r.map(|(p, _)| p)));
        }
        match result {
            Ok((picture, frames)) => {
                let read = shot.edge.as_deref().filter(|_| drawn.is_none()).and_then(|p| diff::read(p).ok());
                let edge = match drawn {
                    Some(reference) => match references.iter().find(|(k, _)| k == reference).map(|(_, r)| r) {
                        Some(Ok(p)) => Some(p),
                        Some(Err(why)) => {
                            println!("ERROR\t{}\t{}\tthe reference: {why}", shot.name, shot.index);
                            continue;
                        }
                        None => None,
                    },
                    None => read.as_ref(),
                };
                let cs = shot.cs.as_deref().and_then(|p| diff::read(p).ok());
                let against = edge.map(|e| compare(&picture, e));
                let fl_edge = against.map_or(f64::NAN, |c| c.within8);
                let cs_edge = match (&cs, edge) {
                    (Some(c), Some(e)) => within8(c, e),
                    _ => f64::NAN,
                };
                let fl_cs = cs.as_ref().map_or(f64::NAN, |c| within8(&picture, c));
                let (differing, max) = against.map_or((-1, -1), |c| (c.differing as i64, i64::from(c.max)));
                println!(
                    "RESULT\t{}\t{}\t{fl_edge:.4}\t{cs_edge:.4}\t{fl_cs:.4}\t{}\t{frames}\t{differing}\t{max}\t{}",
                    shot.name,
                    shot.index,
                    clock.elapsed().as_millis(),
                    u8::from(flat(&picture))
                );
            }
            Err(why) => println!("ERROR\t{}\t{}\t{why}", shot.name, shot.index),
        }
    }
    crate::hot::keep_numbers(&key, &[]);
    let _ = std::fs::remove_file(&scratch);
    unsafe { (e.window_destroy)(window) };
    Ok(())
}

/// The engine started as `run` starts it for a capture (one thread, the lightest backend, the interface memory profile,
/// Edge's text, no vsync), a hidden window of the plan's size and a render target the window's size: the window, the
/// target, the framebuffer's size and the window's.
#[allow(clippy::type_complexity)]
fn start(e: &Engine, args: &Args, width: i32, height: i32) -> Result<(i32, u32, (i32, i32), (i32, i32)), String> {
    unsafe {
        (e.engine_set_threading_mode)(1);
        let lightest = if cfg!(windows) { 4 } else if cfg!(target_os = "macos") { 2 } else { 0 };
        if let Some(request) = e.optional.engine_request_backend
            && e.optional.engine_set_ui_memory_profile.is_some()
        {
            let wanted = args.renderer.unwrap_or(lightest);
            if wanted != 0 {
                request(wanted);
            }
        }
        if let Some(profile) = e.optional.engine_set_ui_memory_profile {
            profile(args.memory_profile as i32);
        }
        if (e.engine_init)() == 0 {
            return Err("the engine did not start".into());
        }
        (e.font_init)();
        if std::env::var_os("FROG_TEXT_RENDERING").is_none_or(|v| v.is_empty())
            && let Some(preset) = e.optional.font_set_render_preset
        {
            preset(c("edge").as_ptr());
        }
        (e.window_set_hidden_hint)(1);
    }
    let window = unsafe { (e.window_create)(width, height, c("FrogLight batch").as_ptr(), 0) };
    if !crate::window_made(window) {
        return Err("the engine could not open a window".into());
    }
    unsafe {
        (e.window_set_hidden_hint)(0);
        (e.window_make_context_current)(window);
        (e.window_set_vsync)(window, 0);
    }
    let (mut fb_w, mut fb_h, mut win_w, mut win_h) = (0, 0, 0, 0);
    unsafe {
        (e.window_get_framebuffer_size)(window, &mut fb_w, &mut fb_h);
        (e.window_get_size)(window, &mut win_w, &mut win_h);
    }
    let fbo = {
        let (mut fbo, mut tex, mut rbo) = (0u32, 0u32, 0u32);
        let status = unsafe { (e.engine_create_render_target)(fb_w, fb_h, &mut fbo, &mut tex, &mut rbo) };
        if status != 0 {
            return Err("no render target".into());
        }
        fbo
    };
    Ok((window, fbo, (fb_w, fb_h), (win_w, win_h)))
}

/// A site's page opened and laid out `times` times, what the first one took and the median of the others said
/// (`FROGLIGHT_BENCH`).
#[allow(clippy::too_many_arguments)]
fn bench(
    shot: &Shot,
    times: usize,
    args: &Args,
    options: &ViewOptions,
    host: &mut host::EngineHost,
    list: &mut DrawList,
    (fb_w, fb_h): (i32, i32),
    scale: f32,
) -> Result<(), String> {
    let (w, h) = args.size.unwrap_or((1000, 1000));
    let page = shot.site.as_deref().unwrap_or("index.html");
    let bounds = Rect::new(0.0, 0.0, fb_w as f32 / scale, fb_h as f32 / scale);
    let mut runs: Vec<[f64; 5]> = Vec::with_capacity(times);
    let mut nodes = 0;
    for _ in 0..times {
        let mut marks = vec![(Instant::now(), crate::sys::work().0)];
        let mut opened = lilyframe_host::open_site(&shot.bundle, page, f64::from(w), f64::from(h), Some(options.clone()))?;
        marks.push((Instant::now(), crate::sys::work().0));
        host.images = ImageStore::new(std::mem::take(&mut opened.images));
        host.scale = scale;
        let mut view = opened.view;
        nodes = view.page.nodes.len();
        for _ in 0..2 {
            list.clear();
            host.images.begin_frame();
            view.frame(host, list, bounds, scale).map_err(|err| format!("the core refused the page: {}", err.0))?;
            marks.push((Instant::now(), crate::sys::work().0));
        }
        let ms = |k: usize| (marks[k + 1].0 - marks[k].0).as_secs_f64() * 1000.0;
        let million = |k: usize| marks[k + 1].1 - marks[k].1;
        runs.push([ms(0), ms(1), ms(2), million(0), million(1)]);
    }
    let median = |k: usize| {
        let mut values: Vec<f64> = runs[1..].iter().map(|run| run[k]).collect();
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    };
    let warm = [0, 1, 2, 3, 4].map(median);
    for (when, [open, layout, again, open_instructions, layout_instructions]) in [("first", runs[0]), ("warm", warm)] {
        println!(
            "BENCH\t{}\t{when}\topen {open:.1}\tlayout {layout:.1}\tagain {again:.2}\topen {open_instructions:.0} M\tlayout {layout_instructions:.0} M\t{nodes} nodes",
            shot.name
        );
    }
    Ok(())
}

/// One shot: the bundle opened afresh at its scroll, drawn until it has settled as `--capture` waits for it (the frames
/// asked for, nothing easing, no timer of the page due within a second; at most 600 frames more, or 10 s), read back.
#[allow(clippy::too_many_arguments)]
fn capture(
    e: &Engine,
    window: i32,
    fbo: u32,
    (fb_w, fb_h): (i32, i32),
    scale: f32,
    args: &Args,
    options: &ViewOptions,
    host: &mut host::EngineHost,
    renderer: &mut renderer::Renderer,
    list: &mut DrawList,
    shot: &Shot,
    scratch: &str,
) -> Result<(diff::Picture, u64), String> {
    let started = Instant::now();
    // `site:<folder>|<page>` in place of a bundle: the page compiled in the process by the Rust compiler, as `--site`
    // compiles it (the WPT bench's reftests: no C# writer, no bundle file); a site's folder alone: its index.html, its
    // images read from the folder.
    let mut opened = match shot.bundle.strip_prefix("site:").and_then(|s| s.split_once('|')) {
        Some((folder, page)) => {
            let (w, h) = args.size.unwrap_or((1000, 1000));
            lilyframe_host::open_site(folder, page, w as f64, h as f64, Some(options.clone()))?
        }
        // A site's folder: its page compiled in the process (FrogLight --site's way), its images read from the folder.
        None if std::path::Path::new(&shot.bundle).is_dir() => {
            let (w, h) = args.size.unwrap_or((1000, 1000));
            lilyframe_host::open_site(&shot.bundle, "index.html", f64::from(w), f64::from(h), Some(options.clone()))?
        }
        None => lilyframe_host::open(std::path::Path::new(&shot.bundle), Some(options.clone()))?,
    };
    host.images = ImageStore::new(std::mem::take(&mut opened.images));
    host.images.set_site(opened.site.clone());
    host.images.displayed = args.images_displayed;
    let mut view = opened.view;
    if let Some(bar) = args.scrollbar.clone() {
        view.bar_style(bar);
    }
    if shot.scroll > 0.0 {
        view.set_scroll_y(shot.scroll);
    }
    view.frame_site = crate::frame_site(shot.site.as_deref(), "index.html", &shot.bundle, &opened.meta);
    host.images.set_root(view.frame_site.as_ref().map(|s| s.root.as_str()));
    view.motion_virtual_clock = true;
    let soon = Duration::from_secs(1);
    loop {
        unsafe { (e.window_poll_events)() };
        let zoom = view.zoom();
        let s = scale * zoom;
        host.scale = s * view.pinch_raster_scale();
        let bounds = Rect::new(0.0, 0.0, fb_w as f32 / s, fb_h as f32 / s);
        list.clear();
        view.take_css_events();
        view.take_form_inputs();
        view.take_field_inputs();
        host.images.begin_frame();
        view.frame(host, list, bounds, s).map_err(|err| format!("the core refused the page: {}", err.0))?;
        unsafe { (e.engine_bind_render_target)(fbo, fb_w, fb_h) };
        renderer.draw(e, list, fb_w, fb_h, s * view.pinch_scale().0, 0xFFFFFFFF);
        let frames = view.frames;
        let idle = !view.frame_timers_due_within(soon) || started.elapsed().as_secs() >= 10;
        if frames >= args.frames && (!view.settling() || frames >= args.frames + 600) && !crate::media_waits(&view, started) && idle {
            let ok = unsafe { (e.engine_debug_capture_framebuffer)(c(scratch).as_ptr(), fb_w, fb_h) } == 0;
            unsafe { (e.render_swap_buffers)(window) };
            if !ok {
                return Err("not captured".into());
            }
            if let Some(keep) = &shot.keep {
                let _ = std::fs::copy(scratch, keep);
            }
            // FROGLIGHT_BATCH_BOXES=1: each node with a box-shadow, its border box in the page (the bench's proof that a
            // shadow's page differs from Edge's where the box does).
            if std::env::var("FROGLIGHT_BATCH_BOXES").is_ok_and(|v| v == "1") {
                for (n, node) in view.page.nodes.iter().enumerate() {
                    if node.shadows.is_none() {
                        continue;
                    }
                    let b = view.doc.box_of(n);
                    let (x, y, w, h) = b.map_or((f64::NAN, f64::NAN, f64::NAN, f64::NAN), |b| (b.x, b.y, b.width, b.height));
                    println!(
                        "BOX\t{}\t{}\t{n}\t{}\t{}\t{x:.2}\t{y:.2}\t{w:.2}\t{h:.2}",
                        shot.name,
                        shot.index,
                        node.tag.as_deref().unwrap_or(""),
                        node.name.as_deref().unwrap_or("")
                    );
                }
            }
            return diff::read(scratch).map(|p| (p, frames));
        }
        // Presented even off screen: a frame never presented leaves its buffers queued in the driver.
        unsafe { (e.render_swap_buffers)(window) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: usize, height: usize, rgb: &[u8]) -> diff::Picture {
        diff::Picture { width, height, rgb: rgb.repeat(width * height) }
    }

    #[test]
    fn a_reftest_counts_every_differing_pixel_and_the_largest_difference() {
        let a = picture(4, 2, &[10, 20, 30]);
        let mut b = picture(4, 2, &[10, 20, 30]);
        assert_eq!(compare(&a, &b), Comparison { within8: 100.0, differing: 0, max: 0 });
        b.rgb[1] = 25; // one pixel 5 off on green: still within 8
        b.rgb[6 * 3 + 2] = 130; // another 100 off on blue
        let c = compare(&a, &b);
        assert_eq!((c.differing, c.max), (2, 100));
        assert!((c.within8 - 87.5).abs() < 1e-9);
    }

    #[test]
    fn pictures_of_two_sizes_differ_by_what_only_one_covers() {
        let c = compare(&picture(4, 2, &[0, 0, 0]), &picture(4, 3, &[0, 0, 0]));
        assert_eq!((c.differing, c.max), (4, 255));
    }

    #[test]
    fn a_picture_of_one_colour_is_flat() {
        let mut p = picture(3, 3, &[255, 255, 255]);
        assert!(flat(&p));
        p.rgb[8 * 3] = 254;
        assert!(!flat(&p));
        assert!(flat(&diff::Picture { width: 0, height: 0, rgb: Vec::new() }));
    }
}
