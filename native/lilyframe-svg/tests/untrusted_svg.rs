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
