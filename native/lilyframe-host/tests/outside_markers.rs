//! A list item's outside marker: on the first line of the item's boxes, no higher than the item.
use lilyframe_host::view::View;

/// The boxes of the page's nodes `named`, in document order.
fn boxes(name: &str, content: &str, named: impl Fn(&str) -> bool) -> Vec<[f64; 4]> {
    let dir = std::env::temp_dir().join(format!("lf-outside-markers-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let style = "body{margin:0;font:16px/20px Arial}body>div{display:flow-root}li{margin-left:40px}ul{margin:0;padding:0}\
                 .s{font:10px/10px Arial;margin:0}.t{font:10px/40px Arial;margin:0}#g::marker{font:30px/40px Arial}";
    std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{style}</style><div>{content}</div>")).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 600.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    // (Nothing has a box before the first layout.)
    view.resize_viewport(1000.0, 600.0);
    view.reflow();
    let nodes = &view.page.nodes;
    let found = (0..nodes.len()).filter(|&node| nodes[node].name.as_deref().is_some_and(&named)).filter_map(|node| {
        let at = view.doc.box_of(node)?;
        Some([at.x, at.y, at.width, at.height].map(|side| (side * 1000.0).round() / 1000.0))
    });
    let found: Vec<_> = found.collect();
    assert!(!found.is_empty(), "{name}: no box");
    found
}

/// The first box with a baseline goes down where the marker's line reaches higher over it, the item with it (Chromium 152,
/// each of these): `<li><p>` in a smaller font is no closer to the item before it than its marker is.
#[test]
fn an_item_s_first_line_is_as_low_as_its_marker_asks() {
    let mut wrong = Vec::new();
    // (Of each element with an id, its top and its height.)
    for (index, (content, expected)) in [
        ("<li id=l><p id=p class=s>abc</p></li>", &[(0.0, 17.0), (7.0, 10.0)][..]),
        ("<li id=l style=list-style-type:decimal><p id=p class=s>abc</p></li>", &[(0.0, 17.0), (7.0, 10.0)]),
        ("<li id=l><p id=p class=t>abc</p></li>", &[(0.0, 40.0), (0.0, 40.0)]),
        ("<li id=l style=list-style-type:none><p id=p class=s>abc</p></li>", &[(0.0, 10.0), (0.0, 10.0)]),
        ("<li id=l><p id=p class=s style='margin:5px 0'>abc</p>def</li>", &[(5.0, 42.0), (12.0, 10.0)]),
        ("<li id=l><div id=d style=height:7px></div><div id=e><p id=p class=s>abc</p><p id=q class=s>abc</p></div></li>", &[(0.0, 34.0), (0.0, 7.0), (14.0, 20.0), (14.0, 10.0), (24.0, 10.0)]),
        ("<li id=l><div id=d class=s style=display:flex>abc</div></li>", &[(0.0, 17.0), (7.0, 10.0)]),
        ("<li id=l style=list-style-type:decimal><div id=d class=s style=display:flex>abc</div><p id=p class=s>abc</p></li>", &[(0.0, 27.0), (7.0, 10.0), (17.0, 10.0)]),
        ("<li id=l><div id=d class=s style=display:table>abc</div></li>", &[(0.0, 17.0), (7.0, 10.0)]),
        ("<li id=l><div id=d class=s style=overflow:hidden>abc</div></li>", &[(0.0, 17.0), (7.0, 10.0)]),
        ("<li id=l><div id=d><div id=e class=s style=display:grid>abc</div></div></li>", &[(0.0, 17.0), (7.0, 10.0), (7.0, 10.0)]),
        ("<li id=l><ul id=u><li id=m class=s>abc</li></ul></li>", &[(0.0, 17.0), (7.0, 10.0), (7.0, 10.0)]),
        ("<li id=l><ul id=u><li id=m><p id=p class=s>abc</p></li></ul></li>", &[(0.0, 17.0), (0.0, 17.0), (0.0, 17.0), (7.0, 10.0)]),
        ("<li id=l style=min-height:12px;padding-top:2px><p id=p class=s>abc</p></li>", &[(0.0, 19.0), (9.0, 10.0)]),
        ("<div id=d style=display:flex><li id=l><p id=p class=s>abc</p></li><li id=m style=min-height:min-content;height:0><p id=q class=s>abc</p></li></div>", &[(0.0, 17.0), (0.0, 17.0), (7.0, 10.0), (0.0, 17.0), (7.0, 10.0)]),
        ("<li id=g style=font-size:10px><p id=p class=s>abc</p></li>", &[(0.0, 32.0), (22.0, 10.0)]),
    ]
    .iter()
    .enumerate()
    {
        let found: Vec<(f64, f64)> = boxes(&index.to_string(), content, |name| name.len() == 1).iter().map(|&[_, y, _, height]| (y, height)).collect();
        if found != *expected {
            wrong.push(format!("{content}\n  {found:?}, not {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The marker of an item whose first line is not a block's own (a flex box's, a table's) is on that line, not at the item's
/// top: where it is beside a paragraph's.
#[test]
fn a_marker_beside_a_flex_box_is_on_its_first_line() {
    for (index, kind) in ["disc", "circle", "square", "decimal", "disclosure-closed"].iter().enumerate() {
        for (at, font) in ["s", "t"].iter().enumerate() {
            let marker = |display: &str| {
                let content = format!("<li style=list-style-type:{kind}><div class={font} style=display:{display}>abc</div></li>");
                let found = boxes(&format!("m{index}-{at}-{display}"), &content, |name| name.starts_with("::marker"));
                *found.last().unwrap_or_else(|| panic!("no marker: {content}"))
            };
            let beside = marker("block");
            for display in ["flex", "grid", "table", "flow-root"] {
                let found = marker(display);
                assert_eq!((found[0], found[1]), (beside[0], beside[1]), "{kind}, {font}, {display}: {found:?}, not {beside:?}");
            }
        }
    }
}
