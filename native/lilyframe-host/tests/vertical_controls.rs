//! Sliders and gauges along the lines of their writing mode, from where these start.
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::View;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

const ACCENT: u32 = 0x0075FFFF;

fn draw(name: &str, css: &str, body: &str, look: impl FnOnce(&View, &DrawList)) {
    let dir = std::env::temp_dir().join(format!("lf-vertical-controls-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = format!("<!doctype html><html><head><style>:root {{ color-scheme: only light }} {css}</style></head><body>{body}</body></html>");
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut site = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
    let mut list = DrawList::new();
    site.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).unwrap();
    look(&site.view, &list);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The accent's parts of the control `id`, from its content box's corner.
fn parts(view: &View, list: &DrawList, id: &str) -> Vec<[f32; 4]> {
    let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no {id}"));
    let (b, _) = view.doc.read_box(n).unwrap();
    let (x, y, right, bottom) = (b.x as f32, b.y as f32, (b.x + b.width) as f32, (b.y + b.height) as f32);
    let within = |r: &Rect| r.x >= x - 0.01 && r.y >= y - 0.01 && r.x + r.w <= right + 0.01 && r.y + r.h <= bottom + 0.01;
    let accent = list.items.iter().filter(|i| i.rgba == ACCENT && within(&i.rect));
    accent.map(|i| [i.rect.x - x, i.rect.y - y, i.rect.w, i.rect.h]).collect()
}

/// The box around parts that fill one bar: one whose ends differ is drawn in several.
fn around(parts: &[[f32; 4]]) -> [f32; 4] {
    let least = |k: usize| parts.iter().map(|p| p[k]).fold(f32::INFINITY, f32::min);
    let most = |k: usize| parts.iter().map(|p| p[k] + p[k + 2]).fold(f32::NEG_INFINITY, f32::max);
    [least(0), least(1), most(0) - least(0), most(1) - least(1)]
}

#[test]
fn a_slider_goes_along_its_lines() {
    let modes = [
        ("a", "horizontal-tb", "ltr"),
        ("b", "horizontal-tb", "rtl"),
        ("c", "vertical-lr", "ltr"),
        ("d", "vertical-rl", "rtl"),
        ("e", "sideways-lr", "ltr"),
        ("f", "sideways-lr", "rtl"),
    ];
    let body: String = modes
        .iter()
        .map(|(id, mode, direction)| format!("<input type=\"range\" id=\"{id}\" value=\"25\" style=\"writing-mode: {mode}; direction: {direction}\">"))
        .collect();
    draw("slider", "", &body, |view, list| {
        // A quarter of the 113 px its thumb's middle goes: at 36.25 px, the thumb in the middle of a box of 16
        // px put on whole ones; the groove starts a pixel in its box (Edge 159).
        let (fill, thumb) = ([1.0, 4.0, 35.25, 8.0], [28.5, 0.5, 15.0, 15.0]);
        let back = |[x, y, w, h]: [f32; 4]| [129.0 - x - w, y, w, h];
        let down = |[x, y, w, h]: [f32; 4]| [y, x, h, w];
        for (id, turned) in [
            ("a", [fill, thumb]),
            ("b", [back(fill), back(thumb)]),
            ("c", [down(fill), down(thumb)]),
            ("d", [down(back(fill)), down(back(thumb))]),
            ("e", [down(back(fill)), down(back(thumb))]),
            ("f", [down(fill), down(thumb)]),
        ] {
            // (What fills its groove, then its thumb.)
            let all = parts(view, list, id);
            let (last, bar) = all.split_last().expect("its parts");
            let drawn = [around(bar), *last];
            let near = !bar.is_empty() && drawn.iter().flatten().zip(turned.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.01);
            assert!(near, "{id}: {drawn:?}, not {turned:?}");
        }
    });
}

#[test]
fn a_progress_bar_goes_along_its_lines() {
    let css = "progress { width: 20px; height: 100px; writing-mode: vertical-lr }";
    let body = "<progress id=\"p\" value=\"0.3\"></progress><progress id=\"q\" value=\"0.3\" style=\"direction: rtl\"></progress>";
    draw("progress", css, body, |view, list| {
        for (id, bar) in [("p", [5.0, 0.0, 10.0, 30.0]), ("q", [5.0, 70.0, 10.0, 30.0])] {
            let drawn = around(&parts(view, list, id));
            assert!(drawn.iter().zip(bar).all(|(a, b): (&f32, f32)| (a - b).abs() < 0.01), "{id}: {drawn:?}, not {bar:?}");
        }
    });
}
