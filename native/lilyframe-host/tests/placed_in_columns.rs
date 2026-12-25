//! What the columns took to a later one is there for scripts and for a press: an inline box, whose place is its line's; a
//! box broken in several, whose client rects are its fragments and whose gaps are not it. Each row a page of 1000 px, the
//! element Chromium 152 has at points of it (`elementFromPoint`), and each element's `getBoundingClientRect` and
//! `getClientRects`.

use lilyframe_host::view::View;

const STYLE: &str =
    "body { margin: 0; font: 16px/20px Arial } p { margin: 0 } section { columns: 4; column-gap: 10px; column-fill: auto; width: 430px; height: 100px }";

fn open(name: &str, body: &str) -> View {
    let dir = std::env::temp_dir().join(format!("lf-placed-in-columns-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), format!("<!doctype html><meta charset=utf-8><style>{STYLE}</style>{body}")).unwrap();
    let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 1000.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    view.resize_viewport(1000.0, 1000.0);
    view.reflow();
    view
}

/// The letter that names the element at a point, or the nearest one with such a name around it.
fn at(view: &View, x: i32, y: i32) -> char {
    let mut at = view.node_at(x as f32, y as f32);
    while let Some(n) = at {
        if let Some(name) = view.page.nodes[n].name.as_deref().filter(|name| name.len() == 1) {
            return name.chars().next().unwrap();
        }
        at = view.page.nodes[n].parent;
    }
    '-'
}

fn named(view: &View, name: char) -> usize {
    view.page.nodes.iter().position(|node| node.name.as_deref().is_some_and(|own| own.chars().eq([name]))).unwrap()
}

fn same(a: &[[f64; 4]], b: &[[f64; 4]]) -> bool {
    a.len() == b.len() && a.iter().flatten().zip(b.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.05)
}

/// An element, the box around it, and each of its boxes.
type Told = (char, [f64; 4], &'static [[f64; 4]]);

#[rustfmt::skip]
const PAGES: &[(&str, &[(i32, i32, char)], &[Told])] = &[
    // A link over two columns.
    (
        "<section id=s><p id=p>a<br>b<br>c<br>d<br>eee <a id=l>fff fff fffff hhh hh</a><br>g</p></section>",
        &[(47, 43, 'p'), (57, 88, 'l'), (137, 7, 'l'), (167, 22, 'p'), (282, 55, 's')],
        &[('p', [0.0, 0.0, 210.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 40.0]]), ('l', [31.141, 1.0, 127.797, 97.0], &[[31.141, 81.0, 55.484, 17.0], [110.0, 1.0, 48.938, 17.0]])],
    ),
    // A link in the second column.
    (
        "<section id=s><p id=p>a<br>b<br>c<br>d<br>e<br>f<br><a id=l>gggg</a> hh</p></section>",
        &[(47, 49, 'p'), (127, 28, 'l'), (167, 16, 'p'), (282, 55, 's')],
        &[('p', [0.0, 0.0, 210.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 40.0]]), ('l', [110.0, 21.0, 35.594, 17.0], &[[110.0, 21.0, 35.594, 17.0]])],
    ),
    // A block over three columns.
    (
        "<section id=s><div id=d style='height:250px'></div></section>",
        &[(47, 49, 'd'), (157, 49, 'd'), (267, 25, 'd'), (342, 58, 's')],
        &[('d', [0.0, 0.0, 320.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 100.0], [220.0, 0.0, 100.0, 50.0]])],
    ),
    // With edges, a block in it.
    (
        "<section id=s><div id=d style='height:230px;padding:5px;border:3px solid'><p id=p style='height:130px'></p></div></section>",
        &[(52, 4, 'd'), (52, 52, 'p'), (162, 19, 'p'), (162, 70, 'd'), (267, 22, 'd'), (337, 58, 's')],
        &[('d', [0.0, 0.0, 320.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 100.0], [220.0, 0.0, 100.0, 46.0]]), ('p', [8.0, 0.0, 194.0, 100.0], &[[8.0, 8.0, 84.0, 92.0], [118.0, 0.0, 84.0, 38.0]])],
    ),
    // A link in another inline box.
    (
        "<section id=s><p id=p>a<br>b<br>c<br><b id=b>dd dd <a id=l>e e e e e e e e e e e e e e e</a> ff</b><br>g</p></section>",
        &[(22, 67, 'b'), (47, 88, 'l'), (52, 31, 'p'), (72, 67, 'l'), (137, 7, 'l'), (167, 7, 'b'), (167, 25, 'p'), (282, 55, 's')],
        &[('p', [0.0, 0.0, 210.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 40.0]]), ('b', [0.0, 1.0, 174.047, 97.0], &[[0.0, 61.0, 96.922, 17.0], [0.0, 81.0, 88.969, 17.0], [110.0, 1.0, 64.047, 17.0]]), ('l', [0.0, 1.0, 158.938, 97.0], &[[47.984, 61.0, 48.938, 17.0], [0.0, 81.0, 88.969, 17.0], [110.0, 1.0, 48.938, 17.0]])],
    ),
    // A paragraph that is itself the columns.
    (
        "<p id=p style='columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px'>a<br>b<br>c<br>d<br>eee <a id=l>fff fff fffff hhh hh</a><br>g</p>",
        &[(57, 88, 'l'), (137, 7, 'l'), (222, 49, 'p')],
        &[('p', [0.0, 0.0, 430.0, 100.0], &[[0.0, 0.0, 430.0, 100.0]]), ('l', [31.141, 1.0, 127.797, 97.0], &[[31.141, 81.0, 55.484, 17.0], [110.0, 1.0, 48.938, 17.0]])],
    ),
    // A link with edges.
    (
        "<section id=s><p id=p>a<br>b<br>c<br>d<br>eee <a id=l style='padding:2px 5px;border:1px solid'>fff fff fffff hhh hh</a><br>g</p></section>",
        &[(47, 40, 'p'), (62, 91, 'l'), (137, 10, 'l'), (172, 22, 'p'), (282, 55, 's')],
        &[('p', [0.0, 0.0, 210.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 40.0]]), ('l', [31.141, -2.0, 133.797, 103.0], &[[31.141, 78.0, 61.484, 23.0], [110.0, -2.0, 54.938, 23.0]])],
    ),
    // An inline-block in the link.
    (
        "<section id=s><p id=p>a<br>b<br>c<br>d<br>e<br><a id=l>gg <i id=i style='display:inline-block;width:30px;height:30px'></i></a> hh</p></section>",
        &[(47, 49, 'p'), (122, 43, 'l'), (147, 34, 'i'), (172, 22, 'p'), (292, 55, 's')],
        &[('p', [0.0, 0.0, 210.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 55.0]]), ('l', [110.0, 36.0, 52.25, 17.0], &[[110.0, 36.0, 52.25, 17.0]]), ('i', [132.25, 20.0, 30.0, 30.0], &[[132.25, 20.0, 30.0, 30.0]])],
    ),
    // Columns in columns.
    (
        "<section id=s><div id=d style='columns:2;column-gap:4px;column-fill:auto'><p id=p>a<br>b<br>c<br>d<br>e<br>f<br>g<br>h<br>i<br>j<br>k<br><a id=l>mm</a> n</p></div></section>",
        &[(47, 49, 'p'), (122, 28, 'l'), (137, 16, 'p'), (187, 19, 'd'), (282, 55, 's')],
        &[('d', [0.0, 0.0, 210.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 40.0]]), ('p', [0.0, 0.0, 158.0, 100.0], &[[0.0, 0.0, 48.0, 100.0], [52.0, 0.0, 48.0, 100.0], [110.0, 0.0, 48.0, 40.0]]), ('l', [110.0, 21.0, 26.656, 17.0], &[[110.0, 21.0, 26.656, 17.0]])],
    ),
    // Before and after a spanner.
    (
        "<section id=s style='height:auto'><p id=p>a<br>b<br>c<br><a id=l>dd</a></p><h1 id=h style='column-span:all;margin:0;height:20px'></h1><p id=q>e<br>f<br><a id=m>gg gg gg gg gg</a><br>h</p></section>",
        &[(12, 124, 'm'), (42, 109, 'm'), (52, 19, 'p'), (52, 85, 'q'), (122, 28, 'l'), (162, 19, 'p'), (212, 49, 'h'), (262, 94, 's')],
        &[('p', [0.0, 0.0, 210.0, 40.0], &[[0.0, 0.0, 100.0, 40.0], [110.0, 0.0, 100.0, 40.0]]), ('l', [110.0, 21.0, 17.797, 17.0], &[[110.0, 21.0, 17.797, 17.0]]), ('h', [0.0, 40.0, 430.0, 20.0], &[[0.0, 40.0, 430.0, 20.0]]), ('q', [0.0, 60.0, 100.0, 100.0], &[[0.0, 60.0, 100.0, 100.0]]), ('m', [0.0, 101.0, 84.531, 37.0], &[[0.0, 101.0, 84.531, 17.0], [0.0, 121.0, 17.797, 17.0]])],
    ),
    // In a box that clips.
    (
        "<div id=o style='overflow:hidden;width:430px;height:100px'><section id=s><p id=p>a<br>b<br>c<br>d<br>e<br>f<br><a id=l>gggg</a> hh</p></section></div>",
        &[(47, 49, 'p'), (127, 28, 'l'), (167, 16, 'p'), (282, 55, 's')],
        &[('p', [0.0, 0.0, 210.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 40.0]]), ('l', [110.0, 21.0, 35.594, 17.0], &[[110.0, 21.0, 35.594, 17.0]])],
    ),
    // Vertical columns.
    (
        "<section id=s style='writing-mode:vertical-rl;height:430px;width:100px'><p id=p>a<br>b<br>c<br>d<br>eee <a id=l>fff fff fffff hhh hh</a><br>g</p></section>",
        &[(12, 58, 'l'), (37, 112, 's'), (57, 46, 'p'), (72, 118, 'p'), (92, 118, 'l')],
        &[('p', [0.0, 0.0, 100.0, 210.0], &[[0.0, 0.0, 100.0, 100.0], [60.0, 110.0, 40.0, 100.0]]), ('l', [2.0, 31.141, 97.0, 127.797], &[[2.0, 31.141, 17.0, 55.484], [82.0, 110.0, 17.0, 48.938]])],
    ),
    // A forced break in it.
    (
        "<section id=s><p id=p>a<br>b<br>c<br>d<br><a id=l>e<br id=r>f</a><br>g</p></section>",
        &[(52, 49, 'p'), (162, 19, 'p'), (282, 55, 's')],
        &[('p', [0.0, 0.0, 210.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 40.0]]), ('l', [0.0, 1.0, 114.453, 97.0], &[[0.0, 81.0, 8.906, 17.0], [110.0, 1.0, 4.453, 17.0]])],
    ),
    // In a table broken by its rows.
    (
        "<section id=s><table id=t cellspacing=0 cellpadding=0><tr id=a><td id=c>a<br>b<br>c<br>d<tr id=e><td id=f>e<br>f<br><a id=l>gggg</a></table></section>",
        &[(17, 40, 'c'), (17, 88, 't'), (127, 19, 'f'), (127, 49, 'l'), (242, 49, 's')],
        &[('t', [0.0, 0.0, 145.594, 100.0], &[[0.0, 0.0, 35.594, 100.0], [110.0, 0.0, 35.594, 60.0]]), ('a', [0.0, 0.0, 35.594, 80.0], &[[0.0, 0.0, 35.594, 80.0]]), ('c', [0.0, 0.0, 35.594, 80.0], &[[0.0, 0.0, 35.594, 80.0]]), ('e', [110.0, 0.0, 35.594, 60.0], &[[110.0, 0.0, 35.594, 60.0]]), ('f', [110.0, 0.0, 35.594, 60.0], &[[110.0, 0.0, 35.594, 60.0]]), ('l', [110.0, 41.0, 35.594, 17.0], &[[110.0, 41.0, 35.594, 17.0]])],
    ),
    // In a flex item.
    (
        "<section id=s><div id=d style='display:flex'><p id=p>a<br>b<br>c<br>d<br>e<br>f<br><a id=l>gggg</a></p><p id=q>x</p></div></section>",
        &[(17, 49, 'p'), (72, 49, 'd'), (127, 10, 'p'), (127, 28, 'l'), (182, 19, 'd'), (282, 55, 's')],
        &[('d', [0.0, 0.0, 210.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 40.0]]), ('p', [0.0, 0.0, 145.594, 100.0], &[[0.0, 0.0, 35.594, 100.0], [110.0, 0.0, 35.594, 40.0]]), ('l', [110.0, 21.0, 35.594, 17.0], &[[110.0, 21.0, 35.594, 17.0]]), ('q', [35.594, 0.0, 118.0, 100.0], &[[35.594, 0.0, 8.0, 100.0], [145.594, 0.0, 8.0, 40.0]])],
    ),
    // An absolute box in it.
    (
        "<section id=s><p id=p>a<br>b<br>c<br>d<br>e<br>f<br><a id=l style='position:relative'>gg<u id=u style='position:absolute;left:3px;top:15px;width:20px;height:10px'></u></a></p></section>",
        &[(47, 49, 'p'), (122, 28, 'l'), (127, 40, 'u'), (162, 19, 'p'), (282, 55, 's')],
        &[('p', [0.0, 0.0, 210.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 40.0]]), ('l', [110.0, 21.0, 17.797, 17.0], &[[110.0, 21.0, 17.797, 17.0]]), ('u', [113.0, 36.0, 20.0, 10.0], &[[113.0, 36.0, 20.0, 10.0]])],
    ),
    // Raised on both lines.
    (
        "<section id=s><p id=p>a<br>b<br>c<br>d<br>e<br>f <a id=l style='vertical-align:super'>gggg gggg gggg</a></p></section>",
        &[(47, 49, 'p'), (127, 34, 'l'), (157, 7, 'l'), (172, 34, 'p'), (292, 55, 's')],
        &[('p', [0.0, 0.0, 210.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 52.656]]), ('l', [110.0, 1.0, 84.531, 43.328], &[[118.891, 1.0, 75.641, 17.0], [110.0, 27.328, 35.594, 17.0]])],
    ),
    // A stacking context.
    (
        "<section id=s><p id=p>a<br>b<br>c<br>d<br>e<br>f<br><a id=l style='opacity:.5'>gggg</a> hh</p></section>",
        &[(47, 49, 'p'), (127, 28, 'l'), (167, 16, 'p'), (282, 55, 's')],
        &[('p', [0.0, 0.0, 210.0, 100.0], &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 40.0]]), ('l', [110.0, 21.0, 35.594, 17.0], &[[110.0, 21.0, 35.594, 17.0]])],
    ),
];

#[test]
fn a_press_in_a_later_column_is_on_what_is_there() {
    let mut wrong = String::new();
    for (index, &(content, points, _)) in PAGES.iter().enumerate() {
        let still = open(&format!("still-{index}"), content);
        // The same in a page scrolled 100 px under a box fixed in the window: there the host looks for the point itself.
        let held = "<div style='position:fixed;left:900px;top:0;width:20px;height:20px'></div>";
        let mut scrolled = open(&format!("scrolled-{index}"), &format!("<div style='height:100px'></div>{content}<div style='height:2000px'></div>{held}"));
        scrolled.set_scroll_y(100.0);
        for (view, how) in [(&still, "still"), (&scrolled, "scrolled")] {
            let found: Vec<_> = points.iter().map(|&(x, y, _)| (x, y, at(view, x, y))).collect();
            if found != points {
                wrong.push_str(&format!("{content}\n  {how}: {found:?}\n  Chromium: {points:?}\n"));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}

/// The boxes scripts read; and nothing is left under the columns to scroll to, where the lines were set before they moved.
#[test]
fn what_is_in_a_later_column_is_told_there() {
    let mut wrong = String::new();
    for (index, &(content, _, told)) in PAGES.iter().enumerate() {
        let mut view = open(&format!("told-{index}"), content);
        for &(name, around, boxes) in told {
            let node = named(&view, name);
            let (shown, rects) = (view.box_shown(node).unwrap(), view.doc.client_rects(node));
            if !same(&[shown], &[around]) || !same(&rects, boxes) {
                wrong.push_str(&format!("{content}\n  {name}: {shown:?} {rects:?}\n  Chromium: {around:?} {boxes:?}\n"));
            }
        }
        if content.contains("id=o") {
            assert_eq!(view.doc.scroll_state(named(&view, 'o')).map(|scroll| scroll.max_y), Some(0.0));
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}

/// A `column-span: all` block spans no column out of a box that holds fixed boxes: it is broken in its columns as another (in two of
/// them 50 high, and not 100 over both). One with an opacity or a clip lets it out.
#[test]
fn a_box_that_holds_fixed_boxes_keeps_its_spanners() {
    for (index, (style, height)) in [
        ("transform:rotate(45deg)", 50.0),
        ("transform:translate(3px,4px)", 50.0),
        ("transform:scale(1)", 50.0),
        ("will-change:transform", 50.0),
        ("perspective:100px", 50.0),
        ("filter:blur(0)", 50.0),
        ("contain:paint", 50.0),
        ("", 100.0),
        ("position:relative", 100.0),
        ("overflow:clip", 100.0),
        ("opacity:.5", 100.0),
    ]
    .into_iter()
    .enumerate()
    {
        let content = format!("<section id=s style='columns:2;column-fill:balance;height:auto;width:110px'><div style='{style}'><div><p style='column-span:all;height:100px'></p></div></div></section>");
        let mut view = open(&format!("spanner-{index}"), &content);
        let section = named(&view, 's');
        assert_eq!(view.box_shown(section).unwrap()[3], height, "{style}");
    }
}
