//! Sticky boxes in a window that scrolls (`View::place_sticky`): each where Chromium 152 has it.
use crate::draw::{DrawList, Rect};
use crate::held::Part;

/// Eighteen sticky boxes: in a `display: contents` (developer.mozilla.org's column), an inline box, a grid, a column and a table;
/// one with margins, with percentages, held by both edges, and one in another.
const PAGE: &str = "<!doctype html><html><head><style>
body{margin:0;font:16px/20px sans-serif} .s{position:sticky;top:10px;height:30px;background:#9cf} .room{height:300px;margin:0 0 20px}
.c{display:contents} .g{display:grid;grid-template-columns:50px 50px} td{padding:0;height:30px} table{border-spacing:0}
</style></head><body>
<div class=room style='height:120px'><div class=s id=first style='top:0'>f</div></div>
<div class='room g'><div></div><main class=c><aside class=s id=contents>c</aside></main></div>
<div class=room><div class=c><div class=c><div class=s id=contents2>c</div></div></div></div>
<div class=room><div style='height:40px'></div><div class=s id=percent style='top:10%'>p</div></div>
<div class=room><div class=s id=margin style='margin:15px 0 25px'>m</div></div>
<div class=room><div style='height:200px'></div><div class=s id=bottom style='top:auto;bottom:10px;margin-top:12px'>b</div></div>
<div class=room><div style='height:200px'></div><div class=c><div class=s id=bottomc style='top:auto;bottom:10%'>b</div></div></div>
<div class=room><div style='height:100px'></div><div class=s id=both style='bottom:5px'>tb</div></div>
<div class=room><div class=s id=outer style='top:0;height:150px;background:#fc9'><div style='height:20px'></div><div class=s id=inner style='top:40px'>in</div></div></div>
<div class=room><div class=s id=outer2 style='top:0;height:60px'></div><div style='position:sticky;top:70px;height:100px' id=beside><div class=c><div class=s id=inner2 style='top:90px;height:20px'>in</div></div></div></div>
<table class=room><tr class=s id=row style='top:0'><td>a<td class=s id=cell style='top:20px'>b</tr><tr><td colspan=2 style='height:200px'></table>
<div class='room g' style='align-items:start'><div style='height:300px'></div><div class=s id=start>s</div></div>
<div class=room style='display:flex;flex-direction:column'><div style='flex:none;height:50px'></div><div class=s id=column style='flex:none;top:calc(5px + 5%)'>s</div></div>
<div class=room><span class=c><b class=s id=wrap style='display:block'>s</b></span></div>
<div style='height:1500px'></div></body></html>";

/// Each one's top in the page, the window (1280 by 800) scrolled to 0, 230, 460 and so on: Chromium 152's, probed.
const TOPS: [(&str, [f32; 21]); 18] = [
    ("first", [0.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0, 90.0]),
    ("contents", [140.0, 240.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0, 410.0]),
    ("contents2", [460.0, 460.0, 470.0, 700.0, 730.0, 730.0, 730.0, 730.0, 730.0, 730.0, 730.0, 730.0, 730.0, 730.0, 730.0, 730.0, 730.0, 730.0, 730.0, 730.0, 730.0]),
    ("percent", [820.0, 820.0, 820.0, 820.0, 1000.0, 1050.0, 1050.0, 1050.0, 1050.0, 1050.0, 1050.0, 1050.0, 1050.0, 1050.0, 1050.0, 1050.0, 1050.0, 1050.0, 1050.0, 1050.0, 1050.0]),
    ("margin", [1100.0, 1100.0, 1100.0, 1100.0, 1100.0, 1160.0, 1345.0, 1345.0, 1345.0, 1345.0, 1345.0, 1345.0, 1345.0, 1345.0, 1345.0, 1345.0, 1345.0, 1345.0, 1345.0, 1345.0, 1345.0]),
    ("bottom", [1432.0, 1432.0, 1432.0, 1450.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0, 1632.0]),
    ("bottomc", [1740.0, 1740.0, 1740.0, 1740.0, 1740.0, 1840.0, 1940.0, 1940.0, 1940.0, 1940.0, 1940.0, 1940.0, 1940.0, 1940.0, 1940.0, 1940.0, 1940.0, 1940.0, 1940.0, 1940.0, 1940.0]),
    ("both", [2060.0, 2060.0, 2060.0, 2060.0, 2060.0, 2060.0, 2145.0, 2160.0, 2160.0, 2160.0, 2310.0, 2330.0, 2330.0, 2330.0, 2330.0, 2330.0, 2330.0, 2330.0, 2330.0, 2330.0, 2330.0]),
    ("outer", [2380.0, 2380.0, 2380.0, 2380.0, 2380.0, 2380.0, 2380.0, 2380.0, 2380.0, 2380.0, 2380.0, 2530.0, 2530.0, 2530.0, 2530.0, 2530.0, 2530.0, 2530.0, 2530.0, 2530.0, 2530.0]),
    ("inner", [2400.0, 2400.0, 2400.0, 2400.0, 2400.0, 2400.0, 2400.0, 2400.0, 2400.0, 2400.0, 2400.0, 2570.0, 2650.0, 2650.0, 2650.0, 2650.0, 2650.0, 2650.0, 2650.0, 2650.0, 2650.0]),
    ("outer2", [2700.0, 2700.0, 2700.0, 2700.0, 2700.0, 2700.0, 2700.0, 2700.0, 2700.0, 2700.0, 2700.0, 2700.0, 2760.0, 2940.0, 2940.0, 2940.0, 2940.0, 2940.0, 2940.0, 2940.0, 2940.0]),
    ("beside", [2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2830.0, 2900.0, 2900.0, 2900.0, 2900.0, 2900.0, 2900.0, 2900.0, 2900.0]),
    ("inner2", [2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2760.0, 2850.0, 2980.0, 2980.0, 2980.0, 2980.0, 2980.0, 2980.0, 2980.0, 2980.0]),
    ("row", [3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3220.0, 3280.9, 3280.9, 3280.9, 3280.9, 3280.9, 3280.9]),
    ("cell", [3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3020.0, 3240.0, 3280.9, 3280.9, 3280.9, 3280.9, 3280.9, 3280.9]),
    ("start", [3340.0, 3340.0, 3340.0, 3340.0, 3340.0, 3340.0, 3340.0, 3340.0, 3340.0, 3340.0, 3340.0, 3340.0, 3340.0, 3340.0, 3340.0, 3460.0, 3610.0, 3610.0, 3610.0, 3610.0, 3610.0]),
    ("column", [3710.0, 3710.0, 3710.0, 3710.0, 3710.0, 3710.0, 3710.0, 3710.0, 3710.0, 3710.0, 3710.0, 3710.0, 3710.0, 3710.0, 3710.0, 3710.0, 3725.0, 3930.0, 3930.0, 3930.0, 3930.0]),
    ("wrap", [3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 3980.0, 4150.0, 4250.0, 4250.0]),
];

#[test]
fn each_sticky_box_is_where_chromium_has_it() {
    let dir = std::env::temp_dir().join(format!("lf-sticky-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 1280.0, 800.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    let mut list = DrawList::new();
    let mut frame = |view: &mut crate::view::View| {
        list.clear();
        view.frame(&mut crate::test_host::FakeHost, &mut list, Rect::new(0.0, 0.0, 1280.0, 800.0), 1.0).unwrap();
    };
    frame(&mut view);
    let mut wrong = Vec::new();
    for at in 0..TOPS[0].1.len() {
        view.set_scroll_y(230.0 * at as f32);
        frame(&mut view);
        for (id, tops) in &TOPS {
            let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(*id)).unwrap_or_else(|| panic!("no {id}"));
            let top = view.doc.box_of(n).unwrap().y as f32 + view.shift(Some(n)) + view.scroll_y;
            if (top - tops[at]).abs() > 0.5 {
                wrong.push(format!("{id} scrolled to {}: {top}, Chromium {}", view.scroll_y, tops[at]));
            }
        }
    }
    assert!(wrong.is_empty(), "{} places wrong:\n{}", wrong.len(), wrong.join("\n"));
    // A picture held moves each as the page does.
    assert!(matches!(view.part_of(view.page.nodes.iter().position(|n| n.name.as_deref() == Some("inner"))), Part::Sticky(_)));
}
