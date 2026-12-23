//! An SVG is untrusted data (a site's image, its inline svg): however deep it nests and whatever blur it asks for, the
//! engine answers on a thread of 1 MiB (FrogLight's main thread) in a bounded time, never by overflowing its stack or
//! failing an allocation (the audit of 2026-11-25, E6). Nested past `MAX_DEPTH` (libxml2's under Chromium's
//! XML_PARSE_HUGE) a document is refused; groups past `MAX_DRAWN_DEPTH` are not drawn; σ goes to Skia's 532.
use std::time::{Duration, Instant};

/// Runs `f` on a thread of 1 MiB of stack, as FrogLight's main thread (an overflow aborts the test process).
fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(1 << 20).spawn(f).unwrap().join().unwrap()
}

/// A bound on the wall-clock time of a drawing, in seconds of an optimised build (FrogLight's), ten times that in an
/// unoptimised one, whose raster runs about five times slower (`use_big`'s fan of 5 levels: 1.8 to 2.2 s optimised,
/// 10.2 s not, on the same machine). Either stays far under what the fans these bounds stop took (62 to 290 s optimised).
fn bound(secs: u64) -> Duration {
    Duration::from_secs(if cfg!(debug_assertions) { secs * 10 } else { secs })
}

fn nested(n: usize) -> String {
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'>{}<rect width='8' height='8' fill='red'/>{}</svg>",
        "<g>".repeat(n),
        "</g>".repeat(n)
    )
}

#[test]
fn nested_groups_are_read_and_drawn_on_a_small_stack_in_bounded_time() {
    for n in [300, 2_000, 2_046, 2_047, 10_000, 100_000] {
        let svg = nested(n);
        let (size, picture, took) = on_small_stack(move || {
            let t = Instant::now();
            let size = lilyframe_svg::natural_size(&svg);
            let picture = lilyframe_svg::render(&svg, 8, 8);
            (size, picture, t.elapsed())
        });
        assert!(took < bound(5), "{n} nested groups took {took:?}");
        // The rect is n + 2 deep (the svg at 1).
        if n + 2 <= lilyframe_svg::MAX_DEPTH {
            // Read; drawn where it is not deeper than the drawn depth.
            assert_eq!(size, Some((8.0, 8.0)), "{n}");
            let rgba = picture.expect("a picture");
            let red = rgba[0] == 255 && rgba[3] == 255;
            assert_eq!(red, n < lilyframe_svg::MAX_DRAWN_DEPTH as usize, "{n}");
        } else {
            // Deeper than the parser goes: refused whole, as a parse error.
            assert_eq!((size, picture.is_none()), (None, true), "{n}");
        }
    }
}

#[test]
fn a_blur_of_any_deviation_is_drawn_in_bounded_time() {
    for deviation in ["1e12", "2e5", "533", "inf", "NaN", "-5"] {
        let svg = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='64' height='64'><filter id='f'><feGaussianBlur stdDeviation='{deviation}'/></filter>\
             <rect width='64' height='64' fill='blue' filter='url(#f)'/></svg>"
        );
        let took = on_small_stack(move || {
            let t = Instant::now();
            let _ = lilyframe_svg::render(&svg, 64, 64);
            t.elapsed()
        });
        assert!(took < bound(5), "stdDeviation={deviation} took {took:?}");
    }
}

/// A small generator of the same numbers on every machine (Knuth's MMIX constants).
struct Seeded(u64);

impl Seeded {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % below.max(1)
    }
}

#[test]
fn random_blurs_regions_and_depths_are_drawn_in_bounded_time() {
    // Seeded: deviations of every size (and not numbers), filter regions far larger than the picture, shadows, groups
    // nested around both depths, pictures from 1 to 256 pixels.
    const DEVIATIONS: &[&str] = &["0", "0.01", "1", "3 0", "0 7", "50", "531", "532", "533", "1e4", "2e5", "1e12", "1e308", "-5", "inf", "NaN", "x"];
    const REGIONS: &[&str] = &["", "x='-10%' y='-10%' width='120%' height='120%'", "x='-1e9' y='-1e9' width='2e9' height='2e9'", "filterUnits='userSpaceOnUse' x='-1e7' width='1e8' height='1e8'", "width='0' height='0'"];
    let mut random = Seeded(2026_11_25);
    for case in 0..120 {
        let deviation = DEVIATIONS[random.next(DEVIATIONS.len() as u64) as usize];
        let region = REGIONS[random.next(REGIONS.len() as u64) as usize];
        let depth = [0, 10, 255, 256, 257, 2_046, 2_047, 5_000][random.next(8) as usize];
        let size = 1 + random.next(256) as u32;
        let effect = if random.next(2) == 0 {
            format!("<feGaussianBlur stdDeviation='{deviation}'/>")
        } else {
            format!("<feDropShadow dx='3' dy='3' stdDeviation='{deviation}'/>")
        };
        let svg = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}'><filter id='f' {region}>{effect}</filter>{}<rect width='{size}' height='{size}' fill='green' filter='url(#f)'/>{}</svg>",
            "<g>".repeat(depth),
            "</g>".repeat(depth)
        );
        let took = on_small_stack(move || {
            let t = Instant::now();
            let _ = lilyframe_svg::natural_size(&svg);
            let _ = lilyframe_svg::render(&svg, size, size);
            t.elapsed()
        });
        assert!(took < bound(5), "case {case} (stdDeviation {deviation}, {region}, {depth} groups, {size} px): {took:?}");
    }
}

#[test]
fn use_instances_stop_at_their_budget_in_bounded_time() {
    // The audit of 2026-11-25, N3: a fan-out of <use> (7 levels of 10, 1.5 KB) instanced 10^7 elements in 62 s. One
    // drawing takes at most MAX_INSTANCED elements from instances (drawn, counted or measured); past it they stop.
    use lilyframe_svg::MAX_INSTANCED;
    assert_eq!(MAX_INSTANCED, 100_000);
    on_small_stack(|| {
        let mut fan = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><defs><rect id="l0" width="1" height="1" fill="red"/>"#);
        for level in 1..=7 {
            fan.push_str(&format!(r#"<g id="l{level}" opacity="0.5" fill="url(#p)">{}</g>"#, format!(r##"<use href="#l{}"/>"##, level - 1).repeat(10)));
        }
        fan.push_str(r##"<linearGradient id="p" gradientUnits="objectBoundingBox"><stop offset="0" stop-color="blue"/></linearGradient></defs><use href="#l7"/></svg>"##);
        let t = Instant::now();
        assert!(lilyframe_svg::render(&fan, 8, 8).is_some());
        assert!(t.elapsed() < bound(5), "{:?}", t.elapsed());
        // The budget exactly: 300 more uses of a pixel than it allows, each at its own pixel: the first MAX_INSTANCED drawn.
        let (w, h) = (400usize, 251usize);
        let count = MAX_INSTANCED as usize + 300;
        let mut grid = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><defs><rect id="r" width="1" height="1" fill="red"/></defs>"#);
        for i in 0..count {
            grid.push_str(&format!(r##"<use href="#r" x="{}" y="{}"/>"##, i % w, i / w));
        }
        grid.push_str("</svg>");
        let rgba = lilyframe_svg::render(&grid, w as u32, h as u32).expect("drawn");
        let painted = rgba.chunks(4).filter(|p| p[3] > 128).count();
        assert_eq!(painted, MAX_INSTANCED as usize);
    });
}

#[test]
fn fanned_out_symbols_take_their_viewports_area_from_the_budget() {
    // The audit of 2026-11-25, E-1-bis: each instance of a <symbol> drew its children over a full viewport and counted
    // as one element: 5 levels of 10 took 3.5 s, 7 levels 7.1 s, for 2.5 to 4 KB of image. Its viewport's area now comes
    // out of MAX_INSTANCED as a layer's; a page of small icons is drawn as before.
    on_small_stack(|| {
        for levels in [5usize, 7, 9] {
            let mut svg = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512"><defs><symbol id="s0" viewBox="0 0 10 10"><rect width="10" height="10" fill="red"/></symbol>"#);
            for k in 1..=levels {
                svg.push_str(&format!(r#"<symbol id="s{k}" viewBox="0 0 10 10">{}</symbol>"#, format!(r##"<use href="#s{}" width="10" height="10"/>"##, k - 1).repeat(10)));
            }
            svg.push_str(&format!(r##"</defs><use href="#s{levels}" width="512" height="512"/></svg>"##));
            let t = Instant::now();
            let rgba = lilyframe_svg::render(&svg, 512, 512).expect("drawn");
            assert!(t.elapsed() < bound(1), "{levels} levels ({} bytes): {:?}", svg.len(), t.elapsed());
            // What the budget allowed is drawn: red over the canvas.
            assert!(rgba.chunks(4).any(|p| p[0] > 128 && p[3] > 128), "{levels} levels: nothing drawn");
        }
        // 200 icons of 24 px from one symbol: all drawn.
        let mut icons = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="480" height="240"><defs><symbol id="i" viewBox="0 0 24 24"><rect width="24" height="24" fill="red"/></symbol></defs>"#);
        for k in 0..200 {
            icons.push_str(&format!(r##"<use href="#i" x="{}" y="{}" width="24" height="24"/>"##, (k % 20) * 24, (k / 20) * 24));
        }
        icons.push_str("</svg>");
        let rgba = lilyframe_svg::render(&icons, 480, 240).expect("drawn");
        assert_eq!(rgba.chunks(4).filter(|p| p[3] > 128).count(), 480 * 240);
    });
}

#[test]
fn patterns_masks_and_clip_paths_take_from_the_same_budget_as_uses() {
    // The audit's counter-check of 2026-11-25, E-1: the budget counted only in a <use>. Patterns whose tiles are filled
    // with the next pattern (7 levels of 10, 3.7 KB) took 43.7 s, big tiles (2048 px, 3 levels of 4, 1 KB) 14 s, masks
    // whose content is masked by the next (6 of 10) 135 s, clip paths whose children are clipped by the next (6 of 10)
    // 45.8 s. Each is an instance now: what it draws and each tile, mask or layer it allocates (by its area) come out of
    // the one MAX_INSTANCED of the drawing. And what does not fan out is drawn as before.
    const HEAD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><defs>"#;
    let fan = |kind: &str, n: usize, w: usize| -> String {
        let mut s = String::from(HEAD);
        for level in 0..n {
            let next = level + 1 < n;
            match kind {
                "pattern" | "pattern_big" => {
                    let fill = if next { format!("url(#p{})", level + 1) } else { "red".into() };
                    let (size, scale) = if kind == "pattern" { (1, "") } else { (64, r#" patternTransform="scale(32)""#) };
                    s.push_str(&format!(r#"<pattern id="p{level}" width="{size}" height="{size}" patternUnits="userSpaceOnUse"{scale}>{}</pattern>"#, format!(r#"<rect width="{size}" height="{size}" fill="{fill}"/>"#).repeat(w)));
                }
                "mask" => {
                    let mask = if next { format!(r#" mask="url(#m{})""#, level + 1) } else { String::new() };
                    s.push_str(&format!(r#"<mask id="m{level}">{}</mask>"#, format!(r#"<rect width="64" height="64" fill="white"{mask}/>"#).repeat(w)));
                }
                _ => {
                    let clip = if next { format!(r#" clip-path="url(#c{})""#, level + 1) } else { String::new() };
                    s.push_str(&format!(r#"<clipPath id="c{level}">{}</clipPath>"#, format!(r#"<rect width="64" height="64"{clip}/>"#).repeat(w)));
                }
            }
        }
        let (attr, value) = match kind {
            "pattern" | "pattern_big" => ("fill", "url(#p0)"),
            "mask" => ("mask", "url(#m0)"),
            _ => ("clip-path", "url(#c0)"),
        };
        let fill = if attr == "fill" { String::new() } else { r#" fill="red""#.to_string() };
        s.push_str(&format!(r#"</defs><rect width="64" height="64"{fill} {attr}="{value}"/></svg>"#));
        s
    };
    on_small_stack(move || {
        for (kind, n, w) in [("pattern", 7, 10), ("pattern_big", 3, 4), ("mask", 6, 10), ("clip", 6, 10)] {
            let svg = fan(kind, n, w);
            let t = Instant::now();
            assert!(lilyframe_svg::render(&svg, 64, 64).is_some(), "{kind}");
            eprintln!("{kind}: {:?}", t.elapsed());
            assert!(t.elapsed() < bound(3), "{kind} ({} bytes): {:?}", svg.len(), t.elapsed());
            // Two levels of two: no fan-out to stop, the shape drawn red where every level lets it through.
            let small = fan(kind, 2, 2);
            let rgba = lilyframe_svg::render(&small, 64, 64).expect("drawn");
            let centre = &rgba[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4];
            assert!(centre[0] > 200 && centre[1] < 60 && centre[3] > 200, "{kind}: {centre:?}");
        }
    });
}

/// The audit of 2026-11-26's fans (E-1-ter), `levels` levels of 10 at `px` pixels: plain groups of uses whose leaf is
/// `leaf` (with the id l0), or symbols used at `use_attrs` whose leaf symbol holds a sheet over the canvas.
fn fan(kind: &str, levels: usize, px: u32) -> String {
    let mut s = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{px}" height="{px}" viewBox="0 0 {px} {px}"><defs>"#);
    let groups = |s: &mut String, leaf: &str| {
        s.push_str(leaf);
        for level in 1..=levels {
            s.push_str(&format!(r#"<g id="l{level}">{}</g>"#, format!(r##"<use href="#l{}"/>"##, level - 1).repeat(10)));
        }
        s.push_str(&format!(r##"</defs><use href="#l{levels}"/>"##));
    };
    let symbols = |s: &mut String, use_attrs: &str| {
        s.push_str(&format!(r#"<symbol id="s0"><rect width="{px}" height="{px}" fill="red" fill-opacity="0.5"/></symbol>"#));
        for level in 1..=levels {
            s.push_str(&format!(r#"<symbol id="s{level}">{}</symbol>"#, format!(r##"<use href="#s{}" {use_attrs}/>"##, level - 1).repeat(10)));
        }
        s.push_str(&format!(r##"</defs><use href="#s{levels}" {use_attrs}/>"##));
    };
    match kind {
        // A rectangle over the whole canvas.
        "use_big" => groups(&mut s, &format!(r#"<rect id="l0" width="{px}" height="{px}" fill="red" fill-opacity="0.5"/>"#)),
        // Viewports of one pixel whose leaf overflows them over the canvas.
        "symbols_overflow" => symbols(&mut s, r#"width="1" height="1""#),
        // Viewports of nothing.
        "symbols_zero" => symbols(&mut s, r#"width="0" height="0""#),
        // An svg in each instance, its pixel-sized view box over the canvas.
        "svg_children" => groups(
            &mut s,
            &format!(r#"<g id="l0"><svg width="{px}" height="{px}" viewBox="0 0 1 1"><rect width="1" height="1" fill="red" fill-opacity="0.5"/></svg></g>"#),
        ),
        // A text.
        "use_text" => groups(&mut s, &format!(r#"<text id="l0" y="{}" font-size="{}" fill="red">WWWWWWWWWWWW</text>"#, px / 2, px / 4)),
        // A gradient-filled, dashed circle.
        "use_gradient" => groups(
            &mut s,
            &format!(
                r#"<radialGradient id="gr"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue" stop-opacity="0.3"/></radialGradient><circle id="l0" cx="{0}" cy="{0}" r="{0}" fill="url(#gr)" stroke="green" stroke-width="20" stroke-dasharray="3 2"/>"#,
                px / 2
            ),
        ),
        _ => unreachable!(),
    }
    s.push_str("</svg>");
    s
}

/// Whether this machine has a face for the fans' text (no family named: the engine's fallbacks, Segoe UI then Arial).
/// Without one (a Linux machine with DejaVu alone) a text places no glyph, so it draws and paints nothing: its fan spends
/// `MAX_INSTANCED` alone, and what a text paints cannot be counted there.
fn draws_text() -> bool {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><text y="48" font-size="48" fill="red">WW</text></svg>"#;
    lilyframe_svg::render(svg, 64, 64).is_some_and(|rgba| rgba.chunks(4).any(|p| p[3] > 0))
}

#[test]
fn what_instances_paint_takes_its_area_from_the_budget() {
    // The audit of 2026-11-26, E-1-ter: the budget counted elements and viewports, not what they paint. 5 levels of 10
    // uses of a rect over a canvas of 512 px (1.1 KB) painted 10^5 times 262,144 pixels in 290 s; 9 levels 296 s;
    // symbols of 1×1 whose leaf overflows them 236 s, of 0×0 220 s; an svg in each instance 215 s; a text 27.7 s. What
    // the raster walks for each fill, stroke and clip in an instance (its box on the canvas, at most the canvas), and a
    // text's box, now come out of MAX_PAINTED: each fan stops there, both budgets spent (fail closed), in a fraction of
    // a second; a viewport of nothing draws nothing.
    use lilyframe_svg::{MAX_INSTANCED, MAX_PAINTED};
    on_small_stack(|| {
        let text = draws_text();
        for (kind, levels) in [("use_big", 5), ("use_big", 9), ("symbols_overflow", 5), ("symbols_zero", 5), ("svg_children", 5), ("use_text", 5), ("use_gradient", 5)] {
            let svg = fan(kind, levels, 512);
            let t = Instant::now();
            let (rgba, (instanced, painted)) = lilyframe_svg::render_with_budgets(&svg, 512, 512).expect("drawn");
            let took = t.elapsed();
            eprintln!("{kind}, {levels} levels ({} bytes): {took:?}, {instanced} instanced, {painted} pixels painted", svg.len());
            assert!(took < bound(5), "{kind}, {levels} levels: {took:?}");
            let drawn = rgba.chunks(4).filter(|p| p[3] > 0).count();
            if kind == "symbols_zero" {
                // A viewport of nothing shows nothing of what it holds (its overflow hidden, as Blink's svg.css), its
                // uses not followed: nothing fans out.
                assert_eq!((drawn, painted), (0, 0), "{kind}");
                assert!(instanced < 10, "{kind}: {instanced}");
            } else if kind == "use_text" && !text {
                // No face for the text here: no glyph placed, nothing painted, the fan stopped by MAX_INSTANCED alone.
                assert_eq!((instanced, painted, drawn), (MAX_INSTANCED, 0, 0), "{kind}, {levels} levels, no face for the text");
            } else {
                assert_eq!((instanced, painted), (MAX_INSTANCED, MAX_PAINTED), "{kind}, {levels} levels: the budgets not spent");
                // What the budget allowed is drawn.
                assert!(drawn > 0, "{kind}, {levels} levels: nothing drawn");
            }
        }
    });
}

#[test]
fn a_thousand_instances_painting_the_canvas_spend_the_budget() {
    // E-1-ter's counter: 3 levels of 10 (1,111 elements, far under MAX_INSTANCED) each paint the whole canvas of 512 px,
    // 262,144 pixels a paint: what they paint spends MAX_PAINTED. Counted as elements only (the hole), they took about
    // 1,111 of the budget and painted 1,000 canvases (2.9 s).
    use lilyframe_svg::{MAX_INSTANCED, MAX_PAINTED};
    on_small_stack(|| {
        let text = draws_text();
        for kind in ["use_big", "symbols_overflow", "svg_children", "use_text", "use_gradient"] {
            if kind == "use_text" && !text {
                eprintln!("{kind}: not checked, no face for the text on this machine");
                continue;
            }
            let svg = fan(kind, 3, 512);
            let (_, spent) = lilyframe_svg::render_with_budgets(&svg, 512, 512).expect("drawn");
            assert_eq!(spent, (MAX_INSTANCED, MAX_PAINTED), "{kind}: what 1,000 instances paint not counted");
        }
        // The same fan of a pixel's rect: drawn whole, its pixels a small part of the budget.
        let mut small = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512"><defs><rect id="l0" width="1" height="1" fill="red"/>"#);
        for level in 1..=3 {
            small.push_str(&format!(r#"<g id="l{level}">{}</g>"#, format!(r##"<use href="#l{}"/>"##, level - 1).repeat(10)));
        }
        small.push_str(r##"</defs><use href="#l3"/></svg>"##);
        let (rgba, (instanced, painted)) = lilyframe_svg::render_with_budgets(&small, 512, 512).expect("drawn");
        assert!(instanced < 3_000 && painted < 100_000, "{instanced} instanced, {painted} painted");
        assert!(rgba[0] > 200 && rgba[3] > 200, "{:?}", &rgba[..4]);
        // 200 icons of 24 px from one symbol, each a path of 4 curves and a circle: a small part of both budgets.
        let mut icons = String::from(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="480" height="240"><defs><symbol id="i" viewBox="0 0 24 24"><path d="M2 12C2 6 6 2 12 2S22 6 22 12 18 22 12 22 2 18 2 12Z" fill="red"/><circle cx="12" cy="12" r="4" fill="blue"/></symbol></defs>"#,
        );
        for k in 0..200 {
            icons.push_str(&format!(r##"<use href="#i" x="{}" y="{}" width="24" height="24"/>"##, (k % 20) * 24, (k / 20) * 24));
        }
        icons.push_str("</svg>");
        let (rgba, (instanced, painted)) = lilyframe_svg::render_with_budgets(&icons, 480, 240).expect("drawn");
        assert!(instanced < MAX_INSTANCED / 4 && painted < MAX_PAINTED / 4, "{instanced} instanced, {painted} painted");
        // The last icon's circle is drawn.
        let at = ((9 * 24 + 12) * 480 + 19 * 24 + 12) * 4;
        assert!(rgba[at + 2] > 200 && rgba[at] < 60, "{:?}", &rgba[at..at + 4]);
    });
}

#[test]
fn a_symbols_viewport_takes_at_most_the_canvas_from_the_budget() {
    // The audit's S3: a viewport's area is capped at the canvas's, as a layer's: a symbol used ten million pixels wide
    // takes the canvas's area, not 10^14 pixels, and is drawn, the budget far from spent.
    use lilyframe_svg::MAX_INSTANCED;
    on_small_stack(|| {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><defs><symbol id="s" viewBox="0 0 10 10"><rect width="10" height="10" fill="red"/></symbol></defs><use href="#s" width="1e7" height="1e7"/><use href="#s" width="1e7" height="1e7"/></svg>"##;
        let (rgba, (instanced, _)) = lilyframe_svg::render_with_budgets(svg, 64, 64).expect("drawn");
        assert!(instanced < MAX_INSTANCED / 10, "{instanced}");
        assert!(rgba[0] > 200 && rgba[3] > 200, "{:?}", &rgba[..4]);
    });
}

#[test]
fn an_empty_view_box_or_a_hidden_viewport_of_nothing_draws_nothing() {
    // SVG 2 §8.6 and Blink's SVGContainerPainter::Paint: an empty view box disables rendering; a symbol's viewport of no
    // width or height, its overflow hidden (svg.css), shows nothing. Beside them a rect is drawn.
    on_small_stack(|| {
        for case in [
            r##"<symbol id="s"><rect width="64" height="64" fill="red"/></symbol><use href="#s" width="0" height="64"/>"##,
            r##"<symbol id="s" viewBox="0 0 0 10"><rect width="64" height="64" fill="red"/></symbol><use href="#s" width="64" height="64"/>"##,
            r##"<symbol id="s" viewBox="0 0 10 10"><rect width="64" height="64" fill="red"/></symbol><use href="#s" width="64" height="0"/>"##,
            r##"<svg viewBox="0 0 10 0"><rect width="64" height="64" fill="red"/></svg>"##,
        ] {
            let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64">{case}<rect x="60" y="60" width="4" height="4" fill="blue"/></svg>"##);
            let rgba = lilyframe_svg::render(&svg, 64, 64).expect("drawn");
            let red = rgba.chunks(4).filter(|p| p[0] > 128 && p[2] < 100 && p[3] > 0).count();
            let blue = rgba.chunks(4).filter(|p| p[2] > 128 && p[0] < 100 && p[3] > 0).count();
            assert_eq!((red, blue), (0, 16), "{case}");
        }
    });
}

#[test]
fn a_long_text_sheet_or_selector_list_is_read_in_bounded_time() {
    // Each was read again from every ampersand, moved at every comment, or copied for every selector.
    let ampersands = format!("<desc>{}</desc>", "&".repeat(2_000_000));
    let comments = format!("<style>{}rect{{fill:lime}}</style>", "/**/".repeat(500_000));
    let names: String = (0..2_000).map(|i| format!("p{i}:1;")).collect();
    let selectors = format!("<style>{}b{{{names}}}rect{{fill:lime}}</style>", "a,".repeat(200_000));
    for (what, inside) in [("ampersands", ampersands), ("comments", comments), ("selectors", selectors)] {
        let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'>{inside}<rect width='8' height='8' fill='red'/></svg>");
        let (rgba, took) = on_small_stack(move || {
            let t = Instant::now();
            (lilyframe_svg::render(&svg, 8, 8).expect("drawn"), t.elapsed())
        });
        assert!(took < bound(2), "{what} took {took:?}");
        assert_eq!(rgba[..4], if what == "ampersands" { [255, 0, 0, 255] } else { [0, 255, 0, 255] }, "{what}");
    }
}
