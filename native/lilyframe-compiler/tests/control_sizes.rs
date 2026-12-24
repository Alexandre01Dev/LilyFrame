//! The size of a drop-down list and of a text area, against Edge 159 on Windows with this computer's own fonts (2026-12-23):
//! ten fonts and sizes, at six zooms of the page and on screens of two scales (`--force-device-scale-factor`).
#![cfg(windows)]
use lilyframe_compiler::compiler::{CompileOptions, compile};
use lilyframe_compiler::{device, site};
use std::rc::Rc;

/// The zoom or the screen's scale (true), the font, its size; a list of the option "abc", its content and its room as wide
/// and as high, then as wide without its appearance (and as high: not checked here, its line's); text areas of 1, 10 and 20
/// columns, one of 20 with `overflow: hidden`, as wide, and two rows high. All in pixels of the screen, without borders.
#[rustfmt::skip]
const EDGE: [(f64, bool, &str, f64, [i32; 4], [i32; 5]); 80] = [
    (1.00, false, "Arial", 11.0, [38, 14, 18, 12], [21, 75, 135, 120, 24]),
    (1.00, false, "Arial", 13.3333, [42, 17, 22, 15], [22, 85, 155, 140, 30]),
    (1.00, false, "Arial", 16.0, [46, 19, 26, 17], [23, 95, 175, 160, 36]),
    (1.00, false, "Arial", 20.0, [53, 24, 33, 22], [25, 115, 215, 200, 46]),
    (1.00, false, "Segoe UI", 15.0, [44, 22, 24, 20], [22, 85, 155, 140, 40]),
    (1.00, false, "Consolas", 13.3333, [42, 17, 22, 15], [23, 89, 162, 147, 30]),
    (1.00, false, "Consolas", 20.0, [53, 25, 33, 23], [26, 125, 235, 220, 46]),
    (1.00, false, "Georgia", 18.0, [48, 23, 28, 21], [25, 106, 197, 182, 42]),
    (1.00, false, "Verdana", 12.0, [41, 17, 21, 15], [23, 87, 158, 143, 30]),
    (1.00, false, "Times New Roman", 16.0, [43, 19, 23, 17], [23, 95, 175, 160, 36]),
    (0.90, false, "Arial", 11.0, [34, 11, 16, 11], [20, 65, 115, 100, 22]),
    (0.90, false, "Arial", 13.3333, [38, 14, 20, 14], [21, 75, 135, 120, 28]),
    (0.90, false, "Arial", 16.0, [42, 16, 24, 16], [23, 87, 159, 144, 32]),
    (0.90, false, "Arial", 20.0, [48, 20, 30, 20], [24, 105, 195, 180, 42]),
    (0.90, false, "Segoe UI", 15.0, [40, 18, 22, 18], [22, 77, 139, 124, 36]),
    (0.90, false, "Consolas", 13.3333, [38, 14, 20, 14], [22, 85, 155, 140, 28]),
    (0.90, false, "Consolas", 20.0, [48, 22, 30, 22], [25, 115, 215, 200, 44]),
    (0.90, false, "Georgia", 18.0, [43, 19, 25, 19], [24, 97, 179, 164, 38]),
    (0.90, false, "Verdana", 12.0, [37, 13, 19, 13], [22, 79, 143, 128, 26]),
    (0.90, false, "Times New Roman", 16.0, [38, 16, 20, 16], [23, 87, 159, 144, 34]),
    (1.10, false, "Arial", 11.0, [41, 16, 20, 14], [22, 76, 136, 121, 28]),
    (1.10, false, "Arial", 13.3333, [45, 18, 24, 16], [23, 89, 162, 147, 32]),
    (1.10, false, "Arial", 16.0, [50, 22, 29, 20], [24, 105, 195, 180, 42]),
    (1.10, false, "Arial", 20.0, [57, 27, 36, 25], [26, 125, 235, 220, 52]),
    (1.10, false, "Segoe UI", 15.0, [47, 24, 26, 22], [23, 95, 175, 160, 44]),
    (1.10, false, "Consolas", 13.3333, [46, 19, 25, 17], [24, 96, 177, 162, 34]),
    (1.10, false, "Consolas", 20.0, [58, 28, 37, 26], [28, 136, 257, 242, 52]),
    (1.10, false, "Georgia", 18.0, [52, 24, 31, 22], [25, 115, 215, 200, 44]),
    (1.10, false, "Verdana", 12.0, [45, 18, 24, 16], [23, 95, 175, 160, 32]),
    (1.10, false, "Times New Roman", 16.0, [46, 22, 25, 20], [24, 105, 195, 180, 42]),
    (1.25, false, "Arial", 11.0, [48, 17, 23, 15], [22, 85, 155, 140, 30]),
    (1.25, false, "Arial", 13.3333, [52, 21, 27, 19], [24, 99, 182, 167, 40]),
    (1.25, false, "Arial", 16.0, [58, 24, 33, 22], [25, 115, 215, 200, 46]),
    (1.25, false, "Arial", 20.0, [66, 30, 41, 28], [28, 145, 275, 260, 58]),
    (1.25, false, "Segoe UI", 15.0, [55, 27, 30, 25], [24, 105, 195, 180, 50]),
    (1.25, false, "Consolas", 13.3333, [53, 21, 28, 19], [25, 107, 199, 184, 38]),
    (1.25, false, "Consolas", 20.0, [67, 31, 42, 29], [29, 155, 295, 280, 58]),
    (1.25, false, "Georgia", 18.0, [60, 28, 35, 26], [27, 129, 243, 228, 52]),
    (1.25, false, "Verdana", 12.0, [52, 20, 27, 18], [24, 105, 195, 180, 36]),
    (1.25, false, "Times New Roman", 16.0, [53, 24, 28, 22], [25, 115, 215, 200, 46]),
    (1.50, false, "Arial", 11.0, [57, 20, 27, 18], [24, 98, 180, 165, 38]),
    (1.50, false, "Arial", 13.3333, [63, 24, 33, 22], [25, 115, 215, 200, 46]),
    (1.50, false, "Arial", 16.0, [69, 29, 39, 27], [27, 135, 255, 240, 56]),
    (1.50, false, "Arial", 20.0, [79, 35, 49, 33], [30, 165, 315, 300, 68]),
    (1.50, false, "Segoe UI", 15.0, [66, 32, 36, 30], [26, 119, 222, 207, 60]),
    (1.50, false, "Consolas", 13.3333, [63, 25, 33, 23], [26, 125, 235, 220, 46]),
    (1.50, false, "Consolas", 20.0, [80, 38, 50, 36], [32, 180, 345, 330, 72]),
    (1.50, false, "Georgia", 18.0, [71, 33, 41, 31], [29, 155, 295, 280, 62]),
    (1.50, false, "Verdana", 12.0, [62, 24, 32, 22], [26, 125, 235, 220, 44]),
    (1.50, false, "Times New Roman", 16.0, [64, 28, 34, 26], [27, 135, 255, 240, 54]),
    (2.00, false, "Arial", 11.0, [76, 29, 36, 25], [26, 125, 235, 220, 52]),
    (2.00, false, "Arial", 13.3333, [83, 34, 43, 30], [29, 149, 282, 267, 62]),
    (2.00, false, "Arial", 16.0, [92, 40, 52, 36], [31, 175, 335, 320, 74]),
    (2.00, false, "Arial", 20.0, [105, 48, 65, 44], [35, 215, 415, 400, 90]),
    (2.00, false, "Segoe UI", 15.0, [87, 44, 47, 40], [29, 155, 295, 280, 80]),
    (2.00, false, "Consolas", 13.3333, [84, 36, 44, 32], [30, 165, 315, 300, 64]),
    (2.00, false, "Consolas", 20.0, [106, 51, 66, 47], [37, 235, 455, 440, 94]),
    (2.00, false, "Georgia", 18.0, [95, 45, 55, 41], [34, 197, 379, 364, 82]),
    (2.00, false, "Verdana", 12.0, [82, 33, 42, 29], [30, 158, 300, 285, 58]),
    (2.00, false, "Times New Roman", 16.0, [85, 40, 45, 36], [31, 175, 335, 320, 74]),
    (1.25, true, "Arial", 11.0, [48, 17, 23, 15], [26, 89, 159, 140, 30]),
    (1.25, true, "Arial", 13.3333, [52, 21, 27, 19], [28, 103, 186, 167, 40]),
    (1.25, true, "Arial", 16.0, [58, 24, 33, 22], [29, 119, 219, 200, 46]),
    (1.25, true, "Arial", 20.0, [66, 30, 41, 28], [32, 149, 279, 260, 58]),
    (1.25, true, "Segoe UI", 15.0, [55, 27, 30, 25], [28, 109, 199, 180, 50]),
    (1.25, true, "Consolas", 13.3333, [53, 21, 28, 19], [29, 111, 203, 184, 38]),
    (1.25, true, "Consolas", 20.0, [67, 31, 42, 29], [33, 159, 299, 280, 58]),
    (1.25, true, "Georgia", 18.0, [60, 28, 35, 26], [31, 133, 247, 228, 52]),
    (1.25, true, "Verdana", 12.0, [52, 20, 27, 18], [28, 109, 199, 180, 36]),
    (1.25, true, "Times New Roman", 16.0, [53, 24, 28, 22], [29, 119, 219, 200, 46]),
    (1.50, true, "Arial", 11.0, [57, 20, 27, 18], [32, 106, 188, 165, 38]),
    (1.50, true, "Arial", 13.3333, [63, 24, 33, 22], [33, 123, 223, 200, 46]),
    (1.50, true, "Arial", 16.0, [69, 29, 39, 27], [35, 143, 263, 240, 56]),
    (1.50, true, "Arial", 20.0, [79, 35, 49, 33], [38, 173, 323, 300, 68]),
    (1.50, true, "Segoe UI", 15.0, [66, 32, 36, 30], [34, 127, 230, 207, 60]),
    (1.50, true, "Consolas", 13.3333, [63, 25, 33, 23], [34, 133, 243, 220, 46]),
    (1.50, true, "Consolas", 20.0, [80, 38, 50, 36], [40, 188, 353, 330, 72]),
    (1.50, true, "Georgia", 18.0, [71, 33, 41, 31], [37, 163, 303, 280, 62]),
    (1.50, true, "Verdana", 12.0, [62, 24, 32, 22], [34, 133, 243, 220, 44]),
    (1.50, true, "Times New Roman", 16.0, [64, 28, 34, 26], [35, 143, 263, 240, 54]),
];

#[test]
fn lists_and_text_areas_are_as_large_as_edges() {
    let installed = site::platform_families();
    let mut checked = 0;
    for (scale, screen, family, size, list, area) in EDGE.iter().filter(|e| installed.contains(&e.2.to_lowercase())) {
        // (The screen's scale is the process's, the page's zoom its own: this test is alone in its file.)
        let of_screen = if *screen { *scale } else { 1.0 };
        lilyframe_truetype::set_screen_scale(of_screen);
        device::set_pixel_ratio(of_screen);
        let options = CompileOptions {
            text_width: Some(Rc::new(site::text_width)),
            font_ascent: Some(Rc::new(site::font_ascent)),
            font_metrics: Some(Rc::new(site::font_metrics)),
            pixel_ratio: Some(*scale),
            ..site::desktop_options(800.0, 600.0)
        };
        let areas: String = [1, 10, 20].iter().map(|n| format!("<textarea id=t{n} cols={n}></textarea>")).collect();
        let page = compile(
            &format!(
                "<!doctype html><style>select, textarea {{ font: {size}px \"{family}\" }}</style><select id=list><option>abc</select>\
                 <select id=bare style='appearance: none'><option>abc</select>{areas}<textarea id=hidden style='overflow: hidden'></textarea>"
            ),
            options,
        );
        let content = |id: &str| {
            let s = &page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap().style;
            let room = if id.starts_with('t') || id == "hidden" { (0.0, 0.0) } else { (s.padding.left.value + s.padding.right.value, s.padding.top.value + s.padding.bottom.value) };
            let pixels = |v: f64| {
                assert!((v * scale - (v * scale).round()).abs() < 1e-3, "#{id}: {v} at {scale} is no whole pixels");
                (v * scale).round() as i32
            };
            (pixels(s.contain_intrinsic_width.value + room.0), pixels(s.contain_intrinsic_height.value + room.1))
        };
        let at = format!("{family} {size} px, {} {scale}", if *screen { "a screen of" } else { "zoomed" });
        assert_eq!(content("list"), (list[0], list[1]), "a list, {at}");
        let bare = &page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("bare")).unwrap().style;
        assert_eq!((bare.contain_intrinsic_width.value * scale).round() as i32, list[2], "a list without its appearance, {at}");
        assert_eq!([content("t1").0, content("t10").0, content("t20").0, content("hidden").0, content("t20").1], *area, "text areas, {at}");
        checked += 1;
    }
    assert!(checked >= 60, "this Windows has the usual fonts ({checked} checked)");
}
