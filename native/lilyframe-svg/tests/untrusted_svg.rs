//! An SVG is untrusted data (a site's image, its inline svg): however deep it nests and whatever blur it asks for, the
//! engine answers on a thread of 1 MiB (FrogLight's main thread) in a bounded time, never by overflowing its stack or
//! failing an allocation (the audit of 2026-11-25, E6). Nested past `MAX_DEPTH` (libxml2's under Chromium's
//! XML_PARSE_HUGE) a document is refused; groups past `MAX_DRAWN_DEPTH` are not drawn; σ goes to Skia's 532.
use std::time::{Duration, Instant};

/// Runs `f` on a thread of 1 MiB of stack, as FrogLight's main thread (an overflow aborts the test process).
fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(1 << 20).spawn(f).unwrap().join().unwrap()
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
        assert!(took < Duration::from_secs(5), "{n} nested groups took {took:?}");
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
        assert!(took < Duration::from_secs(5), "stdDeviation={deviation} took {took:?}");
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
        assert!(took < Duration::from_secs(5), "case {case} (stdDeviation {deviation}, {region}, {depth} groups, {size} px): {took:?}");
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
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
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
            assert!(t.elapsed() < Duration::from_secs(1), "{levels} levels ({} bytes): {:?}", svg.len(), t.elapsed());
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
            assert!(t.elapsed() < Duration::from_secs(3), "{kind} ({} bytes): {:?}", svg.len(), t.elapsed());
            // Two levels of two: no fan-out to stop, the shape drawn red where every level lets it through.
            let small = fan(kind, 2, 2);
            let rgba = lilyframe_svg::render(&small, 64, 64).expect("drawn");
            let centre = &rgba[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 4];
            assert!(centre[0] > 200 && centre[1] < 60 && centre[3] > 200, "{kind}: {centre:?}");
        }
    });
}
