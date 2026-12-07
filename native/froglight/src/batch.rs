//! `froglight --batch <plan>`: the fidelity bench's fast mode. One process (one engine, one hidden window, one render
//! target, the faces and glyphs kept) captures a list of pages, each opened afresh from its bundle at its scroll and drawn
//! until it has settled exactly as `--capture` does, then compares the picture with Edge's and the C# host's on the
//! spot: no process started per shot (3 s of start-up each), no PNG written and read again.
//!
//! The plan: one shot a line, tab-separated: name, shot number, bundle (or a picture another host took, .bmp or .png:
//! compared in place of FrogLight's; or a site's folder: its index.html compiled in the process, as `--site` shows
//! it), scroll, Edge's picture, the C# host's picture
//! (PNG or BMP; `-` for none), where to keep FrogLight's picture (`-`: not kept), and optionally the page's site folder (its iframes' pages,
//! as `--site`; never the folder the bundle names). Each shot prints a line:
//! `RESULT name shot fl_vs_edge cs_vs_edge fl_vs_cs ms frames` (the share of pixels within 8 on every channel, in %), or
//! `ERROR name shot why`. With `FROGLIGHT_BATCH_BOXES=1`, a line a node with a box-shadow:
//! `BOX name shot node tag name x y width height` (its border box in the page).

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

pub fn run(args: Args, plan_path: &str) -> Result<(), String> {
    let shots = plan(plan_path)?;
    let path = engine::find().ok_or_else(|| format!("{} not found: set FROG_ENGINE or put it beside froglight", engine::LIBRARY))?;
    let e: &'static Engine = Box::leak(Box::new(Engine::load(&path)?));
    let (width, height) = args.size.unwrap_or((1000, 1000));
    // As `run` starts the engine for a capture: one thread, the lightest backend, the interface memory profile, Edge's
    // text, a hidden window, no vsync, a render target the window's size.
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
    if window < 0 {
        return Err("the engine could not open a window".into());
    }
    unsafe {
        (e.window_set_hidden_hint)(0);
        (e.window_make_context_current)(window);
        (e.window_set_vsync)(window, 0);
    }
    let mut renderer = renderer::Renderer::new(e, window)?;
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
    let scale = if win_w > 0 { fb_w as f32 / win_w as f32 } else { 1.0 };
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
    for shot in &shots {
        let clock = Instant::now();
        let picture = [".bmp", ".png"].iter().any(|x| shot.bundle.to_ascii_lowercase().ends_with(x));
        let result = if picture {
            diff::read(&shot.bundle).map(|p| (p, 0))
        } else {
            capture(e, window, fbo, (fb_w, fb_h), scale, &args, &options, &mut host, &mut renderer, &mut list, shot, &scratch)
        };
        // What the page uploaded, let go of.
        for t in host.textures.drain().map(|(_, t)| t).chain(host.images.take_textures()) {
            unsafe { (e.texture_delete)(t, window) };
        }
        match result {
            Ok((picture, frames)) => {
                let edge = shot.edge.as_deref().and_then(|p| diff::read(p).ok());
                let cs = shot.cs.as_deref().and_then(|p| diff::read(p).ok());
                let fl_edge = edge.as_ref().map_or(f64::NAN, |e| within8(&picture, e));
                let cs_edge = match (&cs, &edge) {
                    (Some(c), Some(e)) => within8(c, e),
                    _ => f64::NAN,
                };
                let fl_cs = cs.as_ref().map_or(f64::NAN, |c| within8(&picture, c));
                println!(
                    "RESULT\t{}\t{}\t{fl_edge:.4}\t{cs_edge:.4}\t{fl_cs:.4}\t{}\t{frames}",
                    shot.name,
                    shot.index,
                    clock.elapsed().as_millis()
                );
            }
            Err(why) => println!("ERROR\t{}\t{}\t{why}", shot.name, shot.index),
        }
    }
    let _ = std::fs::remove_file(&scratch);
    unsafe { (e.window_destroy)(window) };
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
