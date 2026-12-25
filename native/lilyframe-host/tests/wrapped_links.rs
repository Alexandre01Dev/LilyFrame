//! An inline box that goes over several lines is on each of them where its text is, not all over the rectangle that holds
//! them: what is beside its first line and its last is not on it. Each row a page of 1000 px, the element Chromium 152 has at
//! points of it (`elementFromPoint`), and the boxes of the link (`getClientRects`).

use lilyframe_host::view::View;

const STYLE: &str = "body { margin: 0; font: 16px/20px Arial } p { margin: 0; width: 200px }";

fn open(name: &str, body: &str) -> View {
    let dir = std::env::temp_dir().join(format!("lf-wrapped-links-{name}-{}", std::process::id()));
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

#[rustfmt::skip]
const PAGES: &[(&str, &[(i32, i32, char)], &[[f64; 4]])] = &[
    // A link over two lines.
    (
        "<p id=p>aaaa aaaa aaaa <a id=l>bbbb bbbb bbbb bbbb</a> cccc</p>",
        &[(2, 7, 'p'), (77, 16, 'p'), (162, 7, 'l'), (37, 22, 'l'), (82, 31, 'p'), (137, 37, 'p')],
        &[[120.125, 1.0, 75.641, 17.0], [0.0, 21.0, 75.641, 17.0]],
    ),
    // Lines higher than its text.
    (
        "<p id=p style='line-height:40px'>aaaa aaaa aaaa <a id=l>bbbb bbbb bbbb bbbb</a> cccc</p>",
        &[(77, 16, 'p'), (127, 19, 'l'), (2, 43, 'p'), (37, 55, 'l'), (82, 55, 'p')],
        &[[120.125, 11.0, 75.641, 17.0], [0.0, 51.0, 75.641, 17.0]],
    ),
    // With edges.
    (
        "<p id=p>aaaa aaaa aaaa <a id=l style='padding:2px 5px;border:1px solid red;margin:0 3px'>bbbb bbbb bbbb bbbb</a> cccc</p>",
        &[(62, 13, 'p'), (147, 16, 'l'), (2, 31, 'l'), (62, 37, 'l'), (147, 37, 'p')],
        &[[123.125, -2.0, 41.594, 23.0], [0.0, 18.0, 121.672, 23.0]],
    ),
    // A box in it.
    (
        "<p id=p>aaaa aaaa <a id=l>bbbb <b id=b>dddd dddd dddd</b> bbbb bbbb</a> cccc</p>",
        &[(2, 7, 'p'), (102, 7, 'l'), (142, 7, 'b'), (42, 22, 'b'), (122, 22, 'l'), (177, 31, 'p')],
        &[[80.078, 1.0, 79.141, 17.0], [0.0, 21.0, 162.719, 17.0]],
    ),
    // A forced break in it.
    (
        "<p id=p>aaaa <a id=l>bbbb<br id=r>bbbb bbbb</a> cccc</p>",
        &[(2, 16, 'p'), (47, 16, 'l'), (2, 31, 'l'), (102, 31, 'p')],
        &[[40.047, 1.0, 35.594, 17.0], [0.0, 21.0, 75.641, 17.0]],
    ),
    // An inline-block in it.
    (
        "<p id=p>aaaa aaaa <a id=l>bbbb <i id=i style='display:inline-block;width:60px;height:30px'></i> bbbb bbbb</a> cccc</p>",
        &[(42, 19, 'p'), (97, 31, 'l'), (122, 22, 'i'), (37, 49, 'l'), (82, 52, 'p')],
        &[[80.078, 16.0, 100.047, 17.0], [0.0, 36.0, 75.641, 17.0]],
    ),
    // A block in it, on a line of its own.
    (
        "<div id=p style='width:200px'>aaaa <a id=l>bbbb<span id=d style='display:block;width:50px;height:20px'></span>bbbb</a> cccc</div>",
        &[(2, 7, 'p'), (62, 7, 'l'), (27, 22, 'd'), (127, 22, 'l'), (17, 52, 'l'), (42, 46, 'p')],
        &[[40.047, 1.0, 35.594, 17.0], [0.0, 20.0, 200.0, 20.0], [0.0, 41.0, 35.594, 17.0]],
    ),
    // Beside a float.
    (
        "<div id=p style='width:200px'><i id=f style='float:left;width:50px;height:30px'></i>aaaa aaaa <a id=l>bbbb bbbb bbbb bbbb</a> cccc</div>",
        &[(52, 7, 'p'), (152, 7, 'l'), (107, 22, 'l'), (27, 16, 'f'), (182, 31, 'p')],
        &[[130.078, 1.0, 35.594, 17.0], [50.0, 21.0, 115.672, 17.0]],
    ),
    // Lines from the right.
    (
        "<p id=p dir=rtl>aaaa aaaa aaaa <a id=l>bbbb bbbb bbbb bbbb</a> cccc</p>",
        &[(92, 7, 'p'), (162, 7, 'l'), (127, 22, 'l'), (167, 31, 'p')],
        &[[124.359, 1.0, 75.641, 17.0], [87.906, 21.0, 75.641, 17.0]],
    ),
    // Words of both directions.
    (
        "<p id=p>aaaa aaaa <a id=l>bbbb &#x5d0;&#x5d1;&#x5d2; dddd &#x5d3;&#x5d4;&#x5d5; ee</a> &#x5d5;&#x5d5; cccc</p>",
        &[(52, 16, 'p'), (132, 7, 'l'), (167, 7, 'l'), (32, 22, 'l'), (47, 31, 'p')],
        &[[80.078, 1.0, 104.157, 17.0], [0.0, 21.0, 43.969, 17.0]],
    ),
    // Vertical lines.
    (
        "<p id=p style='writing-mode:vertical-rl;height:200px;width:auto'>aaaa aaaa aaaa <a id=l>bbbb bbbb bbbb bbbb</a> cccc</p>",
        &[(22, 43, 'p'), (22, 127, 'l'), (7, 43, 'l'), (7, 118, 'p')],
        &[[22.0, 120.125, 17.0, 75.641], [2.0, 0.0, 17.0, 75.641]],
    ),
    // Moved from its place.
    (
        "<p id=p>aaaa aaaa aaaa <a id=l style='position:relative;top:5px;left:7px'>bbbb bbbb bbbb bbbb</a> cccc</p>",
        &[(7, 10, 'p'), (132, 10, 'l'), (47, 31, 'l'), (87, 31, 'p'), (142, 37, 'p')],
        &[[127.125, 6.0, 75.641, 17.0], [7.0, 26.0, 75.641, 17.0]],
    ),
    // A stacking context.
    (
        "<p id=p>aaaa aaaa aaaa <a id=l style='opacity:.5'>bbbb bbbb bbbb bbbb</a> cccc</p>",
        &[(77, 16, 'p'), (162, 7, 'l'), (37, 22, 'l'), (82, 31, 'p')],
        &[[120.125, 1.0, 75.641, 17.0], [0.0, 21.0, 75.641, 17.0]],
    ),
    // Raised on both lines.
    (
        "<p id=p>aaaa aaaa aaaa <a id=l style='vertical-align:super'>bbbb bbbb bbbb bbbb</a> cccc</p>",
        &[(37, 16, 'p'), (127, 16, 'l'), (157, 28, 'p'), (127, 22, 'p'), (37, 40, 'l'), (137, 40, 'p')],
        &[[120.125, 1.0, 75.641, 17.0], [0.0, 27.328, 75.641, 17.0]],
    ),
    // A larger font in it.
    (
        "<p id=p>aaaa aaaa aaaa <a id=l>bbbb <big id=b style='font-size:24px'>bbbb bbbb</big> bbbb</a> cccc</p>",
        &[(67, 13, 'p'), (142, 7, 'l'), (57, 37, 'b'), (132, 37, 'l'), (2, 19, 'b')],
        &[[120.125, 1.0, 35.594, 17.0], [0.0, 24.0, 153.5, 17.0]],
    ),
    // In a scaled box.
    (
        "<div id=t style='transform:scale(2);transform-origin:0 0;width:200px'><p id=p>aaaa aaaa aaaa <a id=l>bbbb bbbb bbbb bbbb</a> cccc</p></div>",
        &[(122, 7, 'p'), (317, 7, 'l'), (2, 55, 'l'), (157, 55, 'p')],
        &[[240.25, 2.0, 151.281, 34.0], [0.0, 42.0, 151.281, 34.0]],
    ),
    // A first line of its own font.
    (
        "<style>#p::first-line{font-size:24px}</style><p id=p>aaaa aaaa <a id=l>bbbb bbbb bbbb bbbb</a> cccc</p>",
        &[(2, 7, 'p'), (147, 16, 'l'), (57, 22, 'l'), (122, 31, 'p')],
        &[[120.125, -4.0, 53.391, 27.0], [0.0, 21.0, 115.672, 17.0]],
    ),
    // Edges on each line.
    (
        "<p id=p>aaaa aaaa aaaa <a id=l style='padding:0 5px;box-decoration-break:clone;-webkit-box-decoration-break:clone'>bbbb bbbb bbbb bbbb</a> cccc</p>",
        &[(17, 16, 'p'), (147, 7, 'l'), (62, 22, 'l'), (132, 31, 'p')],
        &[[120.125, 1.0, 45.594, 17.0], [0.0, 21.0, 125.672, 17.0]],
    ),
];

#[test]
fn a_press_beside_a_wrapped_link_is_not_on_it() {
    let mut wrong = String::new();
    for (index, page) in PAGES.iter().enumerate() {
        let (content, points) = (page.0, page.1);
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

/// `getClientRects`: a box for each line the link is on. (Chromium gives one for each piece of an inline box that has nothing
/// to draw, `b` and what is beside it apart in `<a>bbbb <b>dddd</b></a>`; here as for a box with a border, one a line.)
#[test]
fn a_wrapped_link_has_a_client_rect_for_each_line() {
    let mut wrong = String::new();
    for (index, &(content, _, told)) in PAGES.iter().enumerate() {
        let view = open(&format!("rects-{index}"), content);
        let link = view.page.nodes.iter().position(|node| node.name.as_deref() == Some("l")).unwrap();
        let rects = view.doc.client_rects(link);
        let same = rects.len() == told.len() && rects.iter().flatten().zip(told.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.05);
        if !same {
            wrong.push_str(&format!("{content}\n  {rects:?}\n  Chromium: {told:?}\n"));
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}
