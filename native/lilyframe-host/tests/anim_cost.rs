//! TEMPORARY probe (replaced by the tests of the fix): what a frame costs while N boxes animate a property.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};
use std::time::Instant;

struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
    }
    fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
        None
    }
    fn image_size(&self, _: &str) -> Option<(u32, u32)> {
        None
    }
    fn has_image(&self, _: &str) -> bool {
        false
    }
    fn is_svg(&self, _: &str) -> bool {
        false
    }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

fn open(page: &str, name: &str) -> Option<View> {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-anim-cost-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
    let _ = std::fs::remove_dir_all(&dir);
    Some(view)
}

fn animated(n: usize, base: &str, from: &str, to: &str, seconds: f64, text: &str) -> String {
    let boxes: String = (0..n)
        .map(|k| format!("<div class=a style=\"left:{}px;top:{}px;animation-delay:-{:.3}s\">{text}</div>", (k % 40) * 20, (k / 40 % 30) * 20, k as f64 * seconds / n as f64))
        .collect();
    format!(
        "<!doctype html><html><body style=\"margin: 0\"><style>@keyframes m {{ from {{ {from} }} to {{ {to} }} }} .a {{ position:absolute;{base};animation:m {seconds}s linear infinite alternate }}</style>{boxes}</body></html>"
    )
}

fn run(label: &str, n: usize, page: &str, frames: usize) {
    let Some(mut view) = open(page, &label.replace(|c: char| !c.is_ascii_alphanumeric(), "_")) else { return };
    view.motion_virtual_clock = true;
    let mut host = FakeHost;
    let mut list = DrawList::new();
    let (mut times, mut steps) = (Vec::new(), Vec::new());
    for _ in 0..frames {
        list.clear();
        let before = lilyframe_ui::retained::style_chain_steps();
        let t = Instant::now();
        if let Err(e) = view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0) {
            println!("PROBE {label} n={n}: FRAME {} ERROR {e:?}", times.len());
            return;
        }
        times.push(t.elapsed().as_secs_f64() * 1e3);
        steps.push(lilyframe_ui::retained::style_chain_steps() - before);
        if let Ok(dir) = std::env::var("PROBE_DUMP") {
            std::fs::create_dir_all(&dir).unwrap();
            let text: String = list.items.iter().map(|i| format!("{i:?}\n")).collect::<String>()
                + &format!("clips {:?}\nmatrices {:?}\nlayers {} backdrops {} blends {} filters {}\n", list.clips, list.matrices, list.has_layers, list.has_backdrops, list.has_blends, list.filters.len());
            std::fs::write(std::path::Path::new(&dir).join(format!("{label}-{n}-frame{}.txt", times.len() - 1)), text).unwrap();
        }
    }
    let (first, first_steps) = (times[0], steps[0]);
    let mut rest: Vec<f64> = times[1..].to_vec();
    rest.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut rest_steps: Vec<u64> = steps[1..].to_vec();
    rest_steps.sort_unstable();
    println!(
        "PROBE {label} n={n}: first {first:.1} ms ({first_steps} steps); then median {:.2} ms, worst {:.2} ms, median {} steps; items {}; animating {}",
        rest.get(rest.len() / 2).copied().unwrap_or(0.0),
        rest.last().copied().unwrap_or(0.0),
        rest_steps.get(rest_steps.len() / 2).copied().unwrap_or(0),
        list.items.len(),
        view.animating(),
    );
}

/// What starting transitions on N boxes costs (the hover's frame), then their frames.
#[test]
fn probe_transition() {
    if std::env::var("PROBE_TRANSITION").is_err() {
        return;
    }
    for n in [500usize, 1000, 2000, 4000] {
        let boxes: String = (0..n).map(|k| format!("<div class=a style=\"left:{}px;top:{}px\"></div>", (k % 40) * 20, (k / 40 % 30) * 20)).collect();
        let page = format!(
            "<!doctype html><html><head><style>.a {{ position:absolute;width:90px;height:70px;border:2px solid blue;border-radius:1px;transition:border-radius 100s linear }} body:hover .a {{ border-radius:30px }}</style></head><body style=\"margin: 0\"><div style=\"height:600px\"></div>{boxes}</body></html>"
        );
        let Some(mut view) = open(&page, &format!("transition-{n}")) else { return };
        view.motion_virtual_clock = true;
        let mut host = FakeHost;
        let mut list = DrawList::new();
        let mut times = Vec::new();
        for f in 0..8 {
            if f == 2 {
                view.pointer(&mut host, lilyframe_host::Pointer { kind: lilyframe_host::PointerKind::Move, x: 400.0, y: 300.0, button: 0, notches: 0.0, shift: false });
            }
            list.clear();
            let t = Instant::now();
            view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
            times.push(format!("{:.1}", t.elapsed().as_secs_f64() * 1e3));
        }
        println!("PROBE transition n={n}: frames (the pointer comes before the third) {} ms", times.join(", "));
    }
}

#[test]
fn probe() {
    if std::env::var("PROBE_TRANSITION").is_ok() {
        return;
    }
    let sizes: Vec<usize> = std::env::var("PROBE_N").ok().map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_else(|| vec![300, 1000, 3000]);
    let frames: usize = std::env::var("PROBE_FRAMES").ok().and_then(|s| s.parse().ok()).unwrap_or(8);
    let only = |label: &str| std::env::var("PROBE_ONLY").map_or(true, |o| o.split(',').any(|p| p == label));
    let sized = "border:3px solid blue;width:900px;height:700px";
    let cases = [
        ("radius", sized, "border-radius:4px", "border-radius:400px", ""),
        ("border-width", "border-style:solid;border-color:blue;width:900px;height:700px", "border-width:1px", "border-width:40px", ""),
        ("padding", "background:rgba(0,0,255,.01);width:900px;height:700px", "padding:4px", "padding:400px", ""),
        ("size", "border:2px solid blue", "width:1500px;height:1500px", "width:2500px;height:2500px", ""),
        ("margin", sized, "margin:0px", "margin:300px", ""),
        ("inset", "border:3px solid blue;width:900px;height:700px;right:0;bottom:0", "right:0px;bottom:0px", "right:300px;bottom:300px", ""),
        ("transform", sized, "transform:translate(0px,0px)", "transform:translate(300px,200px)", ""),
        ("min-height", "border:3px solid blue;width:900px", "min-height:10px", "min-height:600px", ""),
        ("max-height", sized, "max-height:10px", "max-height:600px", ""),
        ("gap", "border:3px solid blue;width:900px;height:700px;display:flex", "gap:0px", "gap:300px", ""),
        ("background", sized, "background-color:#000", "background-color:#fff", ""),
        ("border-color", sized, "border-color:#000", "border-color:#fff", ""),
        ("opacity", sized, "opacity:0.2", "opacity:1", ""),
        ("font-size", "width:90px;height:70px", "font-size:10px", "font-size:60px", "x"),
        ("letter-spacing", "width:90px;height:70px", "letter-spacing:0px", "letter-spacing:30px", "xy"),
        ("line-height", "width:90px;height:70px", "line-height:10px", "line-height:60px", "x"),
        ("color", "width:90px;height:70px", "color:#000", "color:#fff", "x"),
    ];
    for &n in &sizes {
        for (label, base, from, to, text) in cases {
            if only(label) {
                let seconds: f64 = std::env::var("PROBE_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(997.0);
                run(label, n, &animated(n, base, from, to, seconds, text), frames);
            }
        }
        // Still pages: N boxes that differ by one thing only.
        let still = |style: &dyn Fn(usize) -> String, wrap: (&str, &str)| -> String {
            let boxes: String = (0..n).map(|k| format!("<div style=\"{}\"></div>", style(k))).collect();
            format!("<!doctype html><html><body style=\"margin: 0\">{}{boxes}{}</body></html>", wrap.0, wrap.1)
        };
        if only("still-inset") {
            run("still-inset", n, &still(&|k| format!("position:absolute;width:9px;height:7px;background:blue;left:{}px;top:{}px", k % 100 * 8, k / 100 * 8), ("", "")), 3);
        }
        if only("still-same") {
            run("still-same", n, &still(&|_| "position:absolute;width:9px;height:7px;background:blue;left:8px;top:8px".to_string(), ("", "")), 3);
        }
        if only("still-width") {
            run("still-width", n, &still(&|k| format!("position:absolute;width:{}px;height:7px;background:blue;left:8px;top:8px", 9.0 + k as f64 / 16.0), ("", "")), 3);
        }
        if only("still-grid") {
            run(
                "still-grid",
                n,
                &still(&|k| format!("background:blue;grid-row:{};grid-column:{}", k / 100 + 1, k % 100 + 1), ("<div style=\"display:grid;grid-auto-rows:6px;grid-auto-columns:6px\">", "</div>")),
                3,
            );
        }
        if only("still-ratio") {
            run("still-ratio", n, &still(&|k| format!("float:left;width:9px;background:blue;aspect-ratio:{}", 1.0 + k as f64 / 4096.0), ("", "")), 3);
        }
        if only("still-radius") {
            run("still-radius", n, &still(&|k| format!("float:left;width:90px;height:70px;border:1px solid blue;border-radius:{}px", k as f64 / 128.0), ("", "")), 3);
        }
    }
}
