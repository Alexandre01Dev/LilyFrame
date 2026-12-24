//! Boxes of small pages, each with what Chromium 152 gives them (`font: 16px/20px Arial` but where a page says otherwise).
use lilyframe_host::view::View;

/// The boxes of the page's nodes whose name is one letter (their `id`, or without one their tag), in the order they are laid out
/// (a <details>'s summary first).
fn boxes(name: &str, style: &str, content: &str) -> Vec<[f64; 4]> {
    let dir = std::env::temp_dir().join(format!("lf-css2-boxes-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let picture = "<svg xmlns='http://www.w3.org/2000/svg' width='32' height='32'><rect width='32' height='32' fill='#084'/></svg>";
    std::fs::write(dir.join("sq.svg"), picture).unwrap();
    std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{style}</style>{content}")).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 1000.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    // (Nothing has a box before the first layout.)
    view.resize_viewport(1000.0, 1000.0);
    view.reflow();
    let nodes = &view.page.nodes;
    let named = (0..nodes.len()).filter(|&node| nodes[node].name.as_deref().is_some_and(|name| name.len() == 1));
    named.filter_map(|node| view.doc.box_of(node).map(|at| [at.x, at.y, at.width, at.height])).collect()
}

/// What is still laid out otherwise than in Chromium 152, by its check's name: what is told for it is Chromium's all the same. One
/// that comes right fails its test until it is taken off this list.
#[rustfmt::skip]
const LEFT: &[(&str, &str)] = &[
    // The lines beside a column spanner, trimmed as Chromium balances them.
    ("spanners", "<section><div id=a>x<b id=b>x</b>x<br>x<br>x<br>x<b id=c>x</b>x</div></section>"),
    ("spanners", "<section><div id=a><b id=b>x</b>x<br>x<br>x<br>x</div></section>"),
    // A float in the middle of a word's line that does not fit there.
    ("starts-line", "<section style='width:90px'><div id=a class=w style='width:70px;height:50px'></div>abc <s id=b><div id=c class=w style='width:15px'></div>defghijk</s></section>"),
    // A float in a right-to-left line, after an empty box at its start.
    ("turned-floats", "<section>aaa <i id=a></i><f id=b style='width:140px'></f>fff ggg</section>"),
    // An inline box whose first line has a smaller font than its second.
    ("first-line", "<section>ab <s id=a class=b>cd<br>ef</s></section>"),
    // An absolute box after one word too long for its line.
    ("space", "<section><div id=a>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa<b id=b></b></div></section>"),
    // Floats and lines of no height beside an outside marker.
    ("empty-markers", "<section><li id=a class=c><f id=b>a</f></li></section>"),
    ("empty-markers", "<section><li id=a class=e style='line-height:0'></li></section>"),
    // A box raised by what it holds, to a quarter of a pixel.
    ("held", "<section><s id=a>abc</s> <span id=b class=m><i id=c class=o></i>x</span></section>"),
    // The end edge of an empty box between two ideographs.
    ("past", "<section>漢字漢字漢字<s id=a></s>漢</section>"),
    // A time field's parts at twice their size.
    ("dates", "<section><input id=a type=time style='zoom:2'></section>"),
    ("dates", "<section><input id=a type=time style='zoom:2;writing-mode:vertical-rl'></section>"),
    // An empty box beside blocks whose margins go through it.
    ("margins", "<section><div id=a><span id=b><p id=c style='margin:20px 0 0'></p></span>abc<span id=d><p id=e style='margin:20px 0 10px'></p><p id=f style='margin:100px 0 0'></p>text</span></div></section>"),
    ("margins", "<section><div id=a><span id=b><p id=c style='margin:20px 0 40px'>a</p> <b id=d></b> <p id=e style='margin:10px 0 60px'></p> <p id=f style='margin:100px 0 0'>b</p>text</span></div></section>"),
    ("margins1", "<section><div id=a>a<span id=b><p id=c style='margin:10px 0 0'></p><p id=d style='margin:20px 0 0'></p><i id=e></i><p id=f style='margin:100px 0 0'></p>b</span></div></section>"),
    // `border: revert` on a table with a `border` attribute.
    ("revert-hints", "<section><table id=a border=5 style='border:revert'><td id=b>ab</table></section>"),
    // A <details> made inline.
    ("details", "<section><details id=a style='display:inline'><summary id=b class=m>ab</summary>text</details><p id=c>x</p></section>"),
    // A <wbr> has no box at all.
    ("nowrap", "<section><n id=a>abc<wbr id=b></n><n id=c>defghijkl</n></section>"),
];

/// Each content's boxes are as told, to a twentieth of a pixel, but those of `LEFT`.
fn check(name: &str, style: &str, contents: &[(&str, &[[f64; 4]])]) {
    let mut wrong = Vec::new();
    let left: Vec<&str> = LEFT.iter().filter(|left| left.0 == name).map(|left| left.1).collect();
    assert!(left.iter().all(|left| contents.iter().any(|(content, _)| content == left)), "a content of LEFT is not in {name}");
    // (A Chinese letter comes from a font of the system, which the engine gives.)
    let system_fonts = std::env::var_os("FROG_ENGINE").is_some();
    for (index, (content, expected)) in contents.iter().enumerate() {
        if !system_fonts && content.chars().any(|letter| ('\u{3000}'..'\u{a000}').contains(&letter)) {
            println!("not checked, FROG_ENGINE names no engine: {content}");
            continue;
        }
        let found = boxes(&format!("{name}-{index}"), style, content);
        let same = found.len() == expected.len() && found.iter().flatten().zip(expected.iter().flatten()).all(|(found, told)| (found - told).abs() < 0.05);
        if left.contains(content) {
            if same {
                wrong.push(format!("{content}\n  comes right: take it off LEFT"));
            }
        } else if !same {
            wrong.push(format!("{content}\n  found {found:?}\n  told  {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), contents.len(), wrong.join("\n"));
}

/// A float whose margins leave it no width takes no room, where a box or its lines start before it or end after it too.
#[test]
fn a_float_of_no_width_takes_no_room() {
    check(
        "nowidth",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:200px;border-top:1px solid}i{float:left;width:60px;height:50px}.n{margin-left:-60px}.r{float:right}p{margin:0}.b{overflow:hidden}",
        &[
            ("<section><i id=a class=n></i><p id=b class=b style='width:200px'>ab</p></section>", &[[-60.0, 1.0, 60.0, 50.0], [0.0, 1.0, 200.0, 20.0]]),
            ("<section><i id=a class='r' style='margin:0 -60px 0 0'></i><p id=b class=b style='width:240px'>ab</p></section>", &[[200.0, 1.0, 60.0, 50.0], [0.0, 1.0, 240.0, 20.0]]),
            ("<section><i id=a style='margin:0 -30px 0 -30px'></i><p id=b class=b style='margin-left:-20px'>ab</p></section>", &[[-30.0, 1.0, 60.0, 50.0], [-20.0, 1.0, 220.0, 20.0]]),
            ("<section><i id=a style='margin:0 -30px 0 -30px'></i><p id=b style='text-indent:-10px;margin-left:-20px'><b id=c>ab</b></p></section>", &[[-30.0, 1.0, 60.0, 50.0], [-20.0, 1.0, 220.0, 20.0], [-30.0, 2.0, 18.672, 17.0]]),
            ("<section><i id=a class='r' style='margin:0 -30px 0 -30px'></i><p id=b style='margin-right:-60px;text-align:right'><b id=c>ab</b></p></section>", &[[170.0, 1.0, 60.0, 50.0], [0.0, 1.0, 260.0, 20.0], [241.328, 2.0, 18.672, 17.0]]),
            ("<section><i id=a style='margin:0 -30px 0 -30px'></i><p id=b style='margin-left:-20px'><b id=c>ab</b></p></section>", &[[-30.0, 1.0, 60.0, 50.0], [-20.0, 1.0, 220.0, 20.0], [-20.0, 2.0, 18.672, 17.0]]),
            ("<section><i id=a style='margin:0 -40px 0 -30px'></i><p id=b style='margin-left:-20px'><b id=c>ab</b></p></section>", &[[-30.0, 1.0, 60.0, 50.0], [-20.0, 1.0, 220.0, 20.0], [-20.0, 2.0, 18.672, 17.0]]),
            ("<section><i id=a style='margin:0 -30px 0 -30px'></i><p id=b style='margin-left:-20px'><i id=c></i></p></section>", &[[-30.0, 1.0, 60.0, 50.0], [-20.0, 1.0, 220.0, 0.0], [-20.0, 1.0, 60.0, 50.0]]),
            ("<section><i id=a style='width:0'></i><p id=b style='margin-left:-20px'><b id=c>ab</b></p></section>", &[[0.0, 1.0, 0.0, 50.0], [-20.0, 1.0, 220.0, 20.0], [-20.0, 2.0, 18.672, 17.0]]),
        ],
    );
}

/// An inline box goes from where its line is at its start edge to where it is at its end edge: what a negative margin takes out
/// of there is out of it.
#[test]
fn an_inline_box_is_between_its_edges_on_the_line() {
    check(
        "sides",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:400px;margin-left:100px;border-top:1px solid}i{display:inline-block;width:40px;height:10px}span{background:#ccc}",
        &[
            ("<section><span id=a><i id=b style=margin-left:-30px></i>abc</span></section>", &[[100.0, 2.0, 35.797, 17.0], [70.0, 6.0, 40.0, 10.0]]),
            ("<section><span id=a><b id=b style=margin-left:-30px>x</b>abc</span></section>", &[[100.0, 2.0, 4.703, 17.0], [70.0, 2.0, 8.906, 17.0]]),
            ("<section><span id=a>abc<i id=b style=margin-right:-30px></i></span></section>", &[[100.0, 2.0, 35.797, 17.0], [125.797, 6.0, 40.0, 10.0]]),
            ("<section><span id=a>abc<b id=b style=margin-right:-30px>xyzxyz</b></span></section>", &[[100.0, 2.0, 47.391, 17.0], [125.797, 2.0, 51.594, 17.0]]),
            ("<section><span id=a>abc<b id=b style=margin-right:-90px>xyz</b></span>def</section>", &[[100.0, 2.0, 0.0, 17.0], [125.797, 2.0, 25.797, 17.0]]),
            ("<section><span id=a>abc<b id=b style=margin-right:-10px>xyz</b>def</span></section>", &[[100.0, 2.0, 63.844, 17.0], [125.797, 2.0, 25.797, 17.0]]),
            ("<section><span id=a>abc<b id=b style=margin:-10px>xyz</b>def<br>def<b id=c style=margin:-10px>xyz</b></span></section>", &[[100.0, 2.0, 53.844, 37.0], [115.797, 2.0, 25.797, 17.0], [112.25, 22.0, 25.797, 17.0]]),
            ("<section><span id=a><i id=b style=margin-left:-30px></i><br>abc</span></section>", &[[100.0, 2.0, 25.797, 37.0], [70.0, 6.0, 40.0, 10.0]]),
            ("<section><span id=a><i id=b style=margin-left:-30px></i></span></section>", &[[100.0, 2.0, 10.0, 17.0], [70.0, 6.0, 40.0, 10.0]]),
            ("<section><span id=a style=padding:3px><i id=b style=margin-left:-30px></i></span></section>", &[[100.0, -1.0, 16.0, 23.0], [73.0, 6.0, 40.0, 10.0]]),
            ("<section><span id=a style=padding:3px>a<i id=b style=margin-right:-60px></i></span></section>", &[[100.0, -1.0, 0.0, 23.0], [111.906, 6.0, 40.0, 10.0]]),
            ("<section dir=rtl><span id=a>abc<b id=b style=margin-right:-30px>xyzxyz</b></span></section>", &[[452.609, 2.0, 47.391, 17.0], [478.406, 2.0, 51.594, 17.0]]),
            ("<section dir=rtl><span id=a>abc<b id=b style=margin-left:-30px>xyzxyz</b></span></section>", &[[452.609, 2.0, 47.391, 17.0], [448.406, 2.0, 51.594, 17.0]]),
            ("<section dir=rtl><span id=a><i id=b style=margin-left:-30px></i>abc</span></section>", &[[464.203, 2.0, 35.797, 17.0], [460.0, 6.0, 40.0, 10.0]]),
            ("<section><span id=a style=letter-spacing:-5px>abcdef</span></section>", &[[100.0, 2.0, 18.047, 17.0]]),
            ("<section><span id=a><b id=b><i id=c style=margin-left:-30px></i>abc</b></span></section>", &[[100.0, 2.0, 37.578, 17.0], [100.0, 2.0, 37.578, 17.0], [70.0, 6.0, 40.0, 10.0]]),
            ("<section><span id=a style=margin-left:-10px><b id=b><i id=c style=margin-left:-30px></i>abc</b></span></section>", &[[90.0, 2.0, 37.578, 17.0], [90.0, 2.0, 37.578, 17.0], [60.0, 6.0, 40.0, 10.0]]),
        ],
    );
}

/// A positioned inline box on no line is a containing block all the same, of no size; so is one around a float.
#[test]
fn an_empty_inline_box_is_a_containing_block() {
    check(
        "absolute",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:400px;margin-left:100px;border-top:1px solid;padding:30px}b{position:absolute;right:3px;top:-5px;width:10px;height:10px}span{position:relative}",
        &[
            ("<section><div id=a><span id=b><b id=c></b></span></div></section>", &[[130.0, 31.0, 400.0, 0.0], [130.0, 31.0, 0.0, 0.0], [117.0, 26.0, 10.0, 10.0]]),
            ("<section><div id=a>abc<span id=b><b id=c></b></span></div></section>", &[[130.0, 31.0, 400.0, 20.0], [155.797, 32.0, 0.0, 17.0], [142.797, 27.0, 10.0, 10.0]]),
            ("<section><div id=a>abc <span id=b><b id=c></b></span></div></section>", &[[130.0, 31.0, 400.0, 20.0], [155.797, 32.0, 0.0, 17.0], [142.797, 27.0, 10.0, 10.0]]),
            ("<section><div id=a>abc<br><span id=b><b id=c></b></span></div></section>", &[[130.0, 31.0, 400.0, 20.0], [130.0, 51.0, 0.0, 0.0], [117.0, 46.0, 10.0, 10.0]]),
            ("<section><div id=a>abc<br> <span id=b> <b id=c></b> </span> </div></section>", &[[130.0, 31.0, 400.0, 20.0], [130.0, 51.0, 0.0, 0.0], [117.0, 46.0, 10.0, 10.0]]),
            ("<section><div id=a><span id=b><span id=c><b id=d></b></span></span></div></section>", &[[130.0, 31.0, 400.0, 0.0], [130.0, 31.0, 0.0, 0.0], [130.0, 31.0, 0.0, 0.0], [117.0, 26.0, 10.0, 10.0]]),
            ("<section><div id=a><span id=b><i id=c style=position:static><b id=d></b></i></span></div></section>", &[[130.0, 31.0, 400.0, 0.0], [130.0, 31.0, 0.0, 0.0], [130.0, 31.0, 0.0, 0.0], [117.0, 26.0, 10.0, 10.0]]),
            ("<section><div id=a><span id=b style=padding-left:5px><b id=c></b></span></div></section>", &[[130.0, 31.0, 400.0, 20.0], [130.0, 32.0, 5.0, 17.0], [122.0, 27.0, 10.0, 10.0]]),
            ("<section><div id=a><span id=b style='border-left:5px solid'><b id=c></b></span></div></section>", &[[130.0, 31.0, 400.0, 20.0], [130.0, 32.0, 5.0, 17.0], [122.0, 27.0, 10.0, 10.0]]),
            ("<section><div id=a style=text-align:center><span id=b><b id=c></b></span></div></section>", &[[130.0, 31.0, 400.0, 0.0], [330.0, 31.0, 0.0, 0.0], [317.0, 26.0, 10.0, 10.0]]),
            ("<section><div id=a style=text-align:center><span id=b style=padding:1px><b id=c></b></span></div></section>", &[[130.0, 31.0, 400.0, 20.0], [329.0, 31.0, 2.0, 19.0], [318.0, 26.0, 10.0, 10.0]]),
            ("<section><div id=a><p id=b style=margin:0>a</p><span id=c><b id=d></b></span><p id=e style=margin:0>a</p></div></section>", &[[130.0, 31.0, 400.0, 40.0], [130.0, 31.0, 400.0, 20.0], [130.0, 51.0, 0.0, 0.0], [117.0, 46.0, 10.0, 10.0], [130.0, 51.0, 400.0, 20.0]]),
            ("<section><div id=a><p id=b style='margin:0 0 10px'>a</p><span id=c><b id=d></b></span><p id=e style=margin:0>a</p></div></section>", &[[130.0, 31.0, 400.0, 50.0], [130.0, 31.0, 400.0, 20.0], [130.0, 61.0, 0.0, 0.0], [117.0, 56.0, 10.0, 10.0], [130.0, 61.0, 400.0, 20.0]]),
            ("<section><div id=a><span id=b><b id=c style=top:auto></b></span></div></section>", &[[130.0, 31.0, 400.0, 0.0], [130.0, 31.0, 0.0, 0.0], [117.0, 31.0, 10.0, 10.0]]),
            ("<section><div id=a><span id=b><b id=c style=right:auto></b></span></div></section>", &[[130.0, 31.0, 400.0, 0.0], [130.0, 31.0, 0.0, 0.0], [130.0, 26.0, 10.0, 10.0]]),
            ("<section><div id=a><i id=b style=float:left;width:20px;height:20px></i><span id=c><b id=d></b></span></div></section>", &[[130.0, 31.0, 400.0, 0.0], [130.0, 31.0, 20.0, 20.0], [150.0, 31.0, 0.0, 0.0], [137.0, 26.0, 10.0, 10.0]]),
            ("<section><div id=a><span id=b style=position:absolute;left:7px><span id=c><b id=d></b></span></span></div></section>", &[[130.0, 31.0, 400.0, 0.0], [7.0, 31.0, 0.0, 0.0], [7.0, 31.0, 0.0, 0.0], [-6.0, 26.0, 10.0, 10.0]]),
            ("<section><div id=a dir=rtl><span id=b><b id=c></b></span></div></section>", &[[130.0, 31.0, 400.0, 0.0], [530.0, 31.0, 0.0, 0.0], [517.0, 26.0, 10.0, 10.0]]),
            ("<section><div id=a style=padding-top:7px><span id=b><div id=c style=float:left><b id=d></b></div></span></div></section>", &[[130.0, 31.0, 400.0, 7.0], [130.0, 38.0, 0.0, 0.0], [130.0, 38.0, 0.0, 0.0], [117.0, 33.0, 10.0, 10.0]]),
            ("<section><div id=a><span id=b><p id=c style=margin:0></p><b id=d></b></span></div></section>", &[[130.0, 31.0, 400.0, 0.0], [130.0, 31.0, 0.0, 0.0], [130.0, 31.0, 400.0, 0.0], [117.0, 26.0, 10.0, 10.0]]),
            ("<section><div id=a><span id=b><b id=c></b><p id=d style=margin:0>a</p></span></div></section>", &[[130.0, 31.0, 400.0, 20.0], [130.0, 31.0, 400.0, 20.0], [517.0, 26.0, 10.0, 10.0], [130.0, 31.0, 400.0, 20.0]]),
            ("<section><div id=a><span id=b><p id=c style=margin:0>a</p><b id=d></b></span></div></section>", &[[130.0, 31.0, 400.0, 20.0], [130.0, 31.0, 400.0, 20.0], [130.0, 31.0, 400.0, 20.0], [517.0, 26.0, 10.0, 10.0]]),
        ],
    );
    check(
        "absolute1",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:400px;margin-left:100px;border-top:1px solid}",
        &[
            ("<section><div id=a style='width:50px;height:50px;padding-left:50px;padding-top:50px'> <span id=b style=position:relative> <div id=c style='position:absolute;top:-50px;left:-50px;width:100px;height:100px'></div> </span> </div></section>", &[[100.0, 1.0, 100.0, 100.0], [150.0, 51.0, 0.0, 0.0], [100.0, 1.0, 100.0, 100.0]]),
            ("<section><div id=a style='width:50px;height:50px;padding-left:50px;padding-top:50px'> <span id=b style=position:relative><div id=c style='position:absolute;top:-50px;left:-50px;width:100px;height:100px'></div></span></div></section>", &[[100.0, 1.0, 100.0, 100.0], [150.0, 51.0, 0.0, 0.0], [100.0, 1.0, 100.0, 100.0]]),
            ("<section><div id=a style='width:50px;height:50px;padding-left:50px;padding-top:50px'>a <span id=b style=position:relative><div id=c style='position:absolute;top:-50px;left:-50px;width:100px;height:100px'></div></span></div></section>", &[[100.0, 1.0, 100.0, 100.0], [158.906, 52.0, 0.0, 17.0], [108.906, 2.0, 100.0, 100.0]]),
            ("<section><div id=a style='padding:50px'><span id=b style=position:relative><div id=c style='position:absolute;top:0;right:0;width:10px;height:10px'></div></span></div></section>", &[[100.0, 1.0, 400.0, 100.0], [150.0, 51.0, 0.0, 0.0], [140.0, 51.0, 10.0, 10.0]]),
            ("<section><div id=a><span id=b style=position:relative;padding-left:100px><div id=c style=float:left><div id=d style='position:absolute;top:0;left:0;right:0;height:100px'></div></div></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 100.0, 17.0], [100.0, 1.0, 0.0, 0.0], [100.0, 2.0, 100.0, 100.0]]),
            ("<section><div id=a><span id=b style=position:relative;padding-left:100px>abc<div id=c style=float:left><div id=d style='position:absolute;top:0;left:0;right:0;height:100px'></div></div></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 125.797, 17.0], [100.0, 1.0, 0.0, 0.0], [100.0, 2.0, 125.797, 100.0]]),
            ("<section><div id=a><span id=b style=position:relative;padding-left:100px>abc<div id=c style=display:inline-block><div id=d style='position:absolute;top:0;left:0;right:0;height:100px'></div></div></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 125.797, 17.0], [225.797, 16.0, 0.0, 0.0], [100.0, 2.0, 125.797, 100.0]]),
            ("<section><div id=a><span id=b style=position:relative>abc<div id=c style=float:left;margin:5px><div id=d style='position:absolute;bottom:0;right:0;width:10px;height:10px'></div><p id=e style=position:relative;margin:0>d<b id=f style=position:absolute;bottom:0>x</b></div></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [118.906, 2.0, 25.797, 17.0], [105.0, 6.0, 8.906, 20.0], [134.703, 9.0, 10.0, 10.0], [105.0, 6.0, 8.906, 20.0], [113.906, 6.0, 8.906, 20.0]]),
            ("<section><div id=a><span id=b style=position:relative>abc<div id=c style=float:left;margin:5px><div id=d style='position:absolute'>x</div></div></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [110.0, 2.0, 25.797, 17.0], [105.0, 6.0, 0.0, 0.0], [105.0, 6.0, 8.0, 20.0]]),
        ],
    );
}

/// The margins of the blocks in an inline box go through the empty ones, to the block after them and out of the run.
#[test]
fn margins_go_through_empty_blocks_in_an_inline_box() {
    check(
        "margins",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:400px;margin-left:100px;border-top:1px solid}",
        &[
            ("<section><div id=a><span id=b><p id=c style='margin:20px 0 0'></p><p id=d style='margin:100px 0 0'></p>text</span></div></section>", &[[100.0, 101.0, 400.0, 20.0], [100.0, 102.0, 25.797, 17.0], [100.0, 101.0, 400.0, 0.0], [100.0, 101.0, 400.0, 0.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:20px 0 0'></p>text</span></div></section>", &[[100.0, 21.0, 400.0, 20.0], [100.0, 22.0, 25.797, 17.0], [100.0, 21.0, 400.0, 0.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:20px 0 0'></p><p id=d style='margin:100px 0 0'>abc</p>text</span></div></section>", &[[100.0, 101.0, 400.0, 40.0], [100.0, 101.0, 400.0, 38.0], [100.0, 101.0, 400.0, 0.0], [100.0, 101.0, 400.0, 20.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:20px 0 30px'></p><p id=d style='margin:10px 0 0'>abc</p>text</span></div></section>", &[[100.0, 31.0, 400.0, 40.0], [100.0, 31.0, 400.0, 38.0], [100.0, 31.0, 400.0, 0.0], [100.0, 31.0, 400.0, 20.0]]),
            ("<section><div id=a>a<span id=b><p id=c style='margin:20px 0 0'></p><p id=d style='margin:100px 0 0'></p>text</span></div></section>", &[[100.0, 1.0, 400.0, 140.0], [100.0, 122.0, 25.797, 17.0], [100.0, 121.0, 400.0, 0.0], [100.0, 121.0, 400.0, 0.0]]),
            ("<section><div id=a>a<span id=b><p id=c style='margin:20px 0 0'></p><p id=d style='margin:100px 0 0'>abc</p>text</span></div></section>", &[[100.0, 1.0, 400.0, 160.0], [100.0, 121.0, 400.0, 38.0], [100.0, 121.0, 400.0, 0.0], [100.0, 121.0, 400.0, 20.0]]),
            ("<section><div id=a><span id=b>abc<p id=c style='margin:20px 0 0'></p><p id=d style='margin:100px 0 0'></p></span></div>def</section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 25.797, 17.0], [100.0, 121.0, 400.0, 0.0], [100.0, 121.0, 400.0, 0.0]]),
            ("<section><div id=a><span id=b>abc<p id=c style='margin:20px 0 5px'></p></span></div><p id=d style='margin:10px 0 0'>def</section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 25.797, 17.0], [100.0, 41.0, 400.0, 0.0], [100.0, 41.0, 400.0, 20.0]]),
            ("<section><div id=a><span id=b>abc<p id=c style='margin:20px 0 5px'></p><p id=d style='margin:100px 0 7px'></p></span></div><p id=e style='margin:10px 0 0'>def</section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 25.797, 17.0], [100.0, 121.0, 400.0, 0.0], [100.0, 121.0, 400.0, 0.0], [100.0, 121.0, 400.0, 20.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:20px 0 5px'></p><p id=d style='margin:100px 0 7px'></p></span></div><p id=e style='margin:10px 0 0'>def</section>", &[[100.0, 101.0, 400.0, 0.0], [100.0, 101.0, 0.0, 0.0], [100.0, 101.0, 400.0, 0.0], [100.0, 101.0, 400.0, 0.0], [100.0, 101.0, 400.0, 20.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:20px 0 5px'></p></span></div><p id=d style='margin:10px 0 0'>def</section>", &[[100.0, 21.0, 400.0, 0.0], [100.0, 21.0, 0.0, 0.0], [100.0, 21.0, 400.0, 0.0], [100.0, 21.0, 400.0, 20.0]]),
            ("<section><p id=a style='margin:0 0 30px'>def</p><div id=b><span id=c><p id=d style='margin:20px 0 0'></p><p id=e style='margin:100px 0 0'></p>text</span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 121.0, 400.0, 20.0], [100.0, 122.0, 25.797, 17.0], [100.0, 121.0, 400.0, 0.0], [100.0, 121.0, 400.0, 0.0]]),
            ("<section><p id=a style='margin:0 0 30px'>def</p><div id=b><span id=c><p id=d style='margin:20px 0 0'></p>text</span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 51.0, 400.0, 20.0], [100.0, 52.0, 25.797, 17.0], [100.0, 51.0, 400.0, 0.0]]),
            ("<section><p id=a style='margin:0 0 30px'>def</p><div id=b><span id=c><p id=d style='margin:-20px 0 0'></p><p id=e style='margin:-5px 0 0'></p>text</span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 31.0, 400.0, 20.0], [100.0, 32.0, 25.797, 17.0], [100.0, 31.0, 400.0, 0.0], [100.0, 31.0, 400.0, 0.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:20px 0 0'></p></span>abc<span id=d><p id=e style='margin:20px 0 10px'></p><p id=f style='margin:100px 0 0'></p>text</span></div></section>", &[[100.0, 21.0, 400.0, 140.0], [100.0, 22.0, 0.0, 17.0], [100.0, 21.0, 400.0, 0.0], [100.0, 142.0, 25.797, 17.0], [100.0, 141.0, 400.0, 0.0], [100.0, 141.0, 400.0, 0.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:20px 0 40px'>a</p><p id=d style='margin:10px 0 60px'></p><p id=e style='margin:100px 0 0'>b</p>text</span></div></section>", &[[100.0, 21.0, 400.0, 160.0], [100.0, 21.0, 400.0, 158.0], [100.0, 21.0, 400.0, 20.0], [100.0, 81.0, 400.0, 0.0], [100.0, 141.0, 400.0, 20.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:20px 0 40px'>a</p> <b id=d></b> <p id=e style='margin:10px 0 60px'></p> <p id=f style='margin:100px 0 0'>b</p>text</span></div></section>", &[[100.0, 21.0, 400.0, 160.0], [100.0, 21.0, 400.0, 158.0], [100.0, 21.0, 400.0, 20.0], [100.0, 81.0, 0.0, 0.0], [100.0, 141.0, 400.0, 0.0], [100.0, 141.0, 400.0, 20.0]]),
        ],
    );
    check(
        "margins1",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:400px;margin-left:100px;border-top:1px solid}",
        &[
            ("<section><div id=a><span id=b><p id=c style='margin:0'>a</p><p id=d style='margin:10px 0 60px'></p><p id=e style='margin:100px 0 0'>b</p></span></div></section>", &[[100.0, 1.0, 400.0, 140.0], [100.0, 1.0, 400.0, 140.0], [100.0, 1.0, 400.0, 20.0], [100.0, 31.0, 400.0, 0.0], [100.0, 121.0, 400.0, 20.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:0'>a</p><p id=d style='margin:10px 0 0'></p><p id=e style='margin:100px 0 0'>b</p></span></div></section>", &[[100.0, 1.0, 400.0, 140.0], [100.0, 1.0, 400.0, 140.0], [100.0, 1.0, 400.0, 20.0], [100.0, 31.0, 400.0, 0.0], [100.0, 121.0, 400.0, 20.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:0'>a</p><p id=d style='margin:10px 0 0'></p><p id=e style='margin:20px 0 0'></p><p id=f style='margin:100px 0 0'>b</p></span></div></section>", &[[100.0, 1.0, 400.0, 140.0], [100.0, 1.0, 400.0, 140.0], [100.0, 1.0, 400.0, 20.0], [100.0, 31.0, 400.0, 0.0], [100.0, 41.0, 400.0, 0.0], [100.0, 121.0, 400.0, 20.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:0'>a</p><p id=d style='margin:10px 0 0'></p><p id=e style='margin:20px 0 0'></p><p id=f style='margin:100px 0 0'></p>b</span></div></section>", &[[100.0, 1.0, 400.0, 140.0], [100.0, 1.0, 400.0, 138.0], [100.0, 1.0, 400.0, 20.0], [100.0, 31.0, 400.0, 0.0], [100.0, 41.0, 400.0, 0.0], [100.0, 121.0, 400.0, 0.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:0'>a</p><p id=d style='margin:10px 0 0'></p><p id=e style='margin:20px 0 0'></p>b</span></div></section>", &[[100.0, 1.0, 400.0, 60.0], [100.0, 1.0, 400.0, 58.0], [100.0, 1.0, 400.0, 20.0], [100.0, 31.0, 400.0, 0.0], [100.0, 41.0, 400.0, 0.0]]),
            ("<section><div id=a>a<span id=b><p id=c style='margin:10px 0 0'></p><p id=d style='margin:20px 0 0'></p>b</span></div></section>", &[[100.0, 1.0, 400.0, 60.0], [100.0, 42.0, 8.906, 17.0], [100.0, 41.0, 400.0, 0.0], [100.0, 41.0, 400.0, 0.0]]),
            ("<section><div id=a>a<span id=b><p id=c style='margin:10px 0 0'></p>b<p id=d style='margin:20px 0 0'></p>b</span></div></section>", &[[100.0, 1.0, 400.0, 90.0], [100.0, 32.0, 8.906, 57.0], [100.0, 31.0, 400.0, 0.0], [100.0, 71.0, 400.0, 0.0]]),
            ("<section><div id=a>a<span id=b><p id=c style='margin:10px 0 0'></p><p id=d style='margin:20px 0 0'></p><p id=e style='margin:100px 0 0'>b</p></span></div></section>", &[[100.0, 1.0, 400.0, 140.0], [100.0, 121.0, 400.0, 20.0], [100.0, 121.0, 400.0, 0.0], [100.0, 121.0, 400.0, 0.0], [100.0, 121.0, 400.0, 20.0]]),
            ("<section><div id=a>a<span id=b><p id=c style='margin:10px 0 0'></p><p id=d style='margin:20px 0 0'></p><i id=e></i><p id=f style='margin:100px 0 0'></p>b</span></div></section>", &[[100.0, 1.0, 400.0, 140.0], [100.0, 122.0, 8.906, 17.0], [100.0, 41.0, 400.0, 0.0], [100.0, 41.0, 400.0, 0.0], [100.0, 41.0, 0.0, 0.0], [100.0, 121.0, 400.0, 0.0]]),
            ("<section><div id=a><p id=b style='margin:0'>a</p><p id=c style='margin:10px 0 0'></p><p id=d style='margin:20px 0 0'></p><p id=e style='margin:100px 0 0'>b</p></div></section>", &[[100.0, 1.0, 400.0, 140.0], [100.0, 1.0, 400.0, 20.0], [100.0, 31.0, 400.0, 0.0], [100.0, 41.0, 400.0, 0.0], [100.0, 121.0, 400.0, 20.0]]),
            ("<section><div id=a>a<p id=b style='margin:10px 0 0'></p><p id=c style='margin:20px 0 0'></p><p id=d style='margin:100px 0 0'>b</p></div></section>", &[[100.0, 1.0, 400.0, 140.0], [100.0, 31.0, 400.0, 0.0], [100.0, 41.0, 400.0, 0.0], [100.0, 121.0, 400.0, 20.0]]),
            ("<section><div id=a>a<p id=b style='margin:10px 0 0'></p><p id=c style='margin:20px 0 0'></p>b</div></section>", &[[100.0, 1.0, 400.0, 60.0], [100.0, 31.0, 400.0, 0.0], [100.0, 41.0, 400.0, 0.0]]),
            ("<section><p id=a style=margin:5px>x</p><p id=b style='margin:10px 0 0'></p><p id=c style='margin:20px 0 0'></p><p id=d style='margin:100px 0 0'></p></section>", &[[105.0, 6.0, 390.0, 20.0], [100.0, 36.0, 400.0, 0.0], [100.0, 46.0, 400.0, 0.0], [100.0, 126.0, 400.0, 0.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:0'>a</p><p id=d style='margin:10px 0 60px'></p><p id=e style='margin:5px 0 70px'></p><p id=f style='margin:100px 0 0'>b</p></span></div></section>", &[[100.0, 1.0, 400.0, 140.0], [100.0, 1.0, 400.0, 140.0], [100.0, 1.0, 400.0, 20.0], [100.0, 31.0, 400.0, 0.0], [100.0, 81.0, 400.0, 0.0], [100.0, 121.0, 400.0, 20.0]]),
            ("<section><div id=a><span id=b><p id=c style='margin:0'>a</p><p id=d style='margin:-10px 0 0'></p><p id=e style='margin:15px 0 0'></p>b</span></div></section>", &[[100.0, 1.0, 400.0, 45.0], [100.0, 1.0, 400.0, 43.0], [100.0, 1.0, 400.0, 20.0], [100.0, 11.0, 400.0, 0.0], [100.0, 26.0, 400.0, 0.0]]),
        ],
    );
}

/// A float after an inline box's edge that takes room is after something on its line.
#[test]
fn an_inline_box_s_edge_is_before_the_floats_in_it() {
    check(
        "edges",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:400px;margin-left:100px;border-top:1px solid}i{float:left;width:50%;height:10px}",
        &[
            ("<section><div id=a><span id=b style=margin-left:40px><i id=c></i><i id=d></i></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [340.0, 2.0, 0.0, 17.0], [100.0, 1.0, 200.0, 10.0], [100.0, 21.0, 200.0, 10.0]]),
            ("<section><div id=a><span id=b style=margin-left:40px><i id=c></i> <i id=d></i> </span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [340.0, 2.0, 0.0, 17.0], [100.0, 1.0, 200.0, 10.0], [100.0, 21.0, 200.0, 10.0]]),
            ("<section><div id=a><span id=b style=padding-left:40px><i id=c></i><i id=d></i></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [300.0, 2.0, 40.0, 17.0], [100.0, 1.0, 200.0, 10.0], [100.0, 21.0, 200.0, 10.0]]),
            ("<section><div id=a><span id=b style=padding-left:40px><i id=c></i><i id=d></i>abc</span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [300.0, 2.0, 65.797, 17.0], [100.0, 1.0, 200.0, 10.0], [100.0, 21.0, 200.0, 10.0]]),
            ("<section><div id=a><span id=b style=padding-left:40px><i id=c></i></span><i id=d></i></div></section>", &[[100.0, 1.0, 400.0, 20.0], [300.0, 2.0, 40.0, 17.0], [100.0, 1.0, 200.0, 10.0], [100.0, 21.0, 200.0, 10.0]]),
            ("<section><div id=a><span id=b style=padding-right:40px><i id=c></i></span><i id=d></i></div></section>", &[[100.0, 1.0, 400.0, 20.0], [300.0, 2.0, 40.0, 17.0], [100.0, 1.0, 200.0, 10.0], [100.0, 21.0, 200.0, 10.0]]),
            ("<section><div id=a>ab<i id=b></i><i id=c></i></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 1.0, 200.0, 10.0], [100.0, 21.0, 200.0, 10.0]]),
            ("<section><div id=a>ab<i id=b></i><i id=c></i>cd</div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 1.0, 200.0, 10.0], [100.0, 21.0, 200.0, 10.0]]),
            ("<section><div id=a>ab<br><i id=b></i><i id=c></i>cd</div></section>", &[[100.0, 1.0, 400.0, 50.0], [100.0, 21.0, 200.0, 10.0], [300.0, 21.0, 200.0, 10.0]]),
            ("<section><div id=a><span id=b style=margin-left:40px><i id=c></i><i id=d></i><i id=e></i></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [340.0, 2.0, 0.0, 17.0], [100.0, 1.0, 200.0, 10.0], [100.0, 21.0, 200.0, 10.0], [300.0, 21.0, 200.0, 10.0]]),
            ("<section><div id=a><span id=b style=margin-left:40px><i id=c></i><i id=d></i><i id=e></i></span>a</div></section>", &[[100.0, 1.0, 400.0, 20.0], [340.0, 2.0, 0.0, 17.0], [100.0, 1.0, 200.0, 10.0], [100.0, 21.0, 200.0, 10.0], [300.0, 21.0, 200.0, 10.0]]),
            ("<section><div id=a><span id=b style=margin-left:40px><i id=c style=float:right></i><i id=d style=float:right></i><i id=e></i></span>a</div></section>", &[[100.0, 1.0, 400.0, 20.0], [140.0, 2.0, 0.0, 17.0], [300.0, 1.0, 200.0, 10.0], [300.0, 21.0, 200.0, 10.0], [100.0, 21.0, 200.0, 10.0]]),
            ("<section><div id=a><span id=b style=margin-left:-40px><i id=c></i><i id=d></i></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [460.0, 2.0, 0.0, 17.0], [100.0, 1.0, 200.0, 10.0], [300.0, 1.0, 200.0, 10.0]]),
            ("<section><div id=a><span id=b style=margin-left:40px><i id=c style=width:100%></i></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [140.0, 2.0, 0.0, 17.0], [100.0, 21.0, 400.0, 10.0]]),
            ("<section><div id=a><span id=b style=margin-left:40px><i id=c style=width:100%></i></span>abc</div></section>", &[[100.0, 1.0, 400.0, 20.0], [140.0, 2.0, 0.0, 17.0], [100.0, 21.0, 400.0, 10.0]]),
            ("<section><div id=a><b id=b style=display:inline-block;width:0></b><i id=c></i><i id=d></i></div></section>", &[[100.0, 1.0, 400.0, 20.0], [500.0, 16.0, 0.0, 0.0], [100.0, 1.0, 200.0, 10.0], [300.0, 1.0, 200.0, 10.0]]),
            ("<section><div id=a><b id=b style=display:inline-block;width:1px></b><i id=c></i><i id=d></i></div></section>", &[[100.0, 1.0, 400.0, 20.0], [300.0, 16.0, 1.0, 0.0], [100.0, 1.0, 200.0, 10.0], [100.0, 21.0, 200.0, 10.0]]),
        ],
    );
}

/// A caption of its own width, and where its automatic margins put it.
#[test]
fn a_caption_has_its_own_width() {
    check(
        "caption",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:600px;margin-left:100px;border-top:1px solid}caption{padding:0;text-align:left}td{padding:0}table{border-spacing:0}td{width:230px}",
        &[
            ("<section><table id=a><caption id=b style='width:100px'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 40.0], [100.0, 1.0, 100.0, 20.0], [100.0, 21.0, 230.0, 20.0], [100.0, 21.0, 230.0, 20.0]]),
            ("<section><table id=a><caption id=b style='width:100px;margin:0 auto'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 40.0], [165.0, 1.0, 100.0, 20.0], [100.0, 21.0, 230.0, 20.0], [100.0, 21.0, 230.0, 20.0]]),
            ("<section><table id=a><caption id=b style='width:100px;margin-left:auto'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 40.0], [230.0, 1.0, 100.0, 20.0], [100.0, 21.0, 230.0, 20.0], [100.0, 21.0, 230.0, 20.0]]),
            ("<section><table id=a><caption id=b style='width:100px;margin-left:10px'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 40.0], [110.0, 1.0, 100.0, 20.0], [100.0, 21.0, 230.0, 20.0], [100.0, 21.0, 230.0, 20.0]]),
            ("<section><table id=a dir=rtl><caption id=b style='width:100px;margin-left:10px'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 40.0], [230.0, 1.0, 100.0, 20.0], [100.0, 21.0, 230.0, 20.0], [100.0, 21.0, 230.0, 20.0]]),
            ("<section><table id=a><caption id=b style='width:300px;margin-left:10px'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 310.0, 40.0], [110.0, 1.0, 300.0, 20.0], [100.0, 21.0, 310.0, 20.0], [100.0, 21.0, 310.0, 20.0]]),
            ("<section><table id=a><caption id=b style='max-width:100px'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 40.0], [100.0, 1.0, 100.0, 20.0], [100.0, 21.0, 230.0, 20.0], [100.0, 21.0, 230.0, 20.0]]),
            ("<section><table id=a><caption id=b style='min-width:300px'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 300.0, 40.0], [100.0, 1.0, 300.0, 20.0], [100.0, 21.0, 300.0, 20.0], [100.0, 21.0, 300.0, 20.0]]),
            ("<section><table id=a><caption id=b style='width:50%;margin:auto'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 40.0], [157.5, 1.0, 115.0, 20.0], [100.0, 21.0, 230.0, 20.0], [100.0, 21.0, 230.0, 20.0]]),
            ("<section><table id=a><caption id=b style='width:200%'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 40.0], [100.0, 1.0, 460.0, 20.0], [100.0, 21.0, 230.0, 20.0], [100.0, 21.0, 230.0, 20.0]]),
            ("<section><table id=a><caption id=b style='width:fit-content'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 40.0], [100.0, 1.0, 55.156, 20.0], [100.0, 21.0, 230.0, 20.0], [100.0, 21.0, 230.0, 20.0]]),
            ("<section><table id=a><caption id=b style='width:max-content;padding:5px;border:1px solid;box-sizing:border-box'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 52.0], [100.0, 1.0, 67.156, 32.0], [100.0, 33.0, 230.0, 20.0], [100.0, 33.0, 230.0, 20.0]]),
            ("<section><table id=a><caption id=b style='width:100px;padding:5px'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 50.0], [100.0, 1.0, 110.0, 30.0], [100.0, 31.0, 230.0, 20.0], [100.0, 31.0, 230.0, 20.0]]),
            ("<section><table id=a><caption id=b style='width:100px;caption-side:bottom;margin:3px auto'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 46.0], [165.0, 24.0, 100.0, 20.0], [100.0, 1.0, 230.0, 20.0], [100.0, 1.0, 230.0, 20.0]]),
            ("<section><table id=a style='width:500px'><caption id=b style='width:600px;margin:0 auto'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 600.0, 40.0], [100.0, 1.0, 600.0, 20.0], [100.0, 21.0, 600.0, 20.0], [100.0, 21.0, 600.0, 20.0]]),
            ("<section><table id=a style='width:500px'><caption id=b style='max-width:100px;margin:0 auto'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 500.0, 40.0], [300.0, 1.0, 100.0, 20.0], [100.0, 21.0, 500.0, 20.0], [100.0, 21.0, 500.0, 20.0]]),
            ("<section><table id=a style='table-layout:fixed;width:200px'><caption id=b style='width:300px'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 300.0, 40.0], [100.0, 1.0, 300.0, 20.0], [100.0, 21.0, 300.0, 20.0], [100.0, 21.0, 300.0, 20.0]]),
            ("<section><table id=a><caption id=b style='width:100px;height:40px'>Caption with some more words</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 60.0], [100.0, 1.0, 100.0, 40.0], [100.0, 41.0, 230.0, 20.0], [100.0, 41.0, 230.0, 20.0]]),
            ("<section><table id=a style='border:5px solid'><caption id=b style='width:100px;'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 240.0, 50.0], [100.0, 1.0, 100.0, 20.0], [105.0, 26.0, 230.0, 20.0], [105.0, 26.0, 230.0, 20.0]]),
            ("<section style='direction:rtl'><table id=a><caption id=b style='width:100px;'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[470.0, 1.0, 230.0, 40.0], [600.0, 1.0, 100.0, 20.0], [470.0, 21.0, 230.0, 20.0], [470.0, 21.0, 230.0, 20.0]]),
            ("<section style='direction:rtl'><table id=a><caption id=b style='width:300px;'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[400.0, 1.0, 300.0, 40.0], [400.0, 1.0, 300.0, 20.0], [400.0, 21.0, 300.0, 20.0], [400.0, 21.0, 300.0, 20.0]]),
            ("<section><table id=a align=center><caption id=b align=right style='width:100px'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[285.0, 1.0, 230.0, 40.0], [285.0, 1.0, 100.0, 20.0], [285.0, 21.0, 230.0, 20.0], [285.0, 21.0, 230.0, 20.0]]),
            ("<section><table id=a><caption id=b style='aspect-ratio:3;height:20px'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[100.0, 1.0, 230.0, 40.0], [100.0, 1.0, 60.0, 20.0], [100.0, 21.0, 230.0, 20.0], [100.0, 21.0, 230.0, 20.0]]),
            ("<section style='text-align:-webkit-center'><table id=a><caption id=b style='width:100px'>Caption</caption><tr id=c><td id=d>x</table></section>", &[[285.0, 1.0, 230.0, 40.0], [285.0, 1.0, 100.0, 20.0], [285.0, 21.0, 230.0, 20.0], [285.0, 21.0, 230.0, 20.0]]),
        ],
    );
}

/// A generated table whose text waits for the element's children (a quote after them) is no empty table.
#[test]
fn a_generated_table_ending_in_a_quote_holds_its_text() {
    check(
        "late",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:400px;margin-left:100px;border-top:1px solid}.a:after{display:table;content:'After b' close-quote }.b:after{display:table;content:'After bc de' close-quote}.c:after{display:table;content:'After' close-quote}.d:after{display:inline-block;content:'After bc de' close-quote}.e:after{display:block;float:left;content:'After bc de' close-quote}.f:after{display:table-cell;content:'After bc de' close-quote}.g:after{display:table;content:'After bc de' 'x'}.h:after{display:table;content:'After bc de' ''}.i:before{display:table;content:'After bc de' close-quote}.j:before{display:table;content:open-quote 'After bc de' close-quote}.k:after{display:table;content:open-quote 'After bc de' close-quote}.l:after{display:table;content:open-quote 'After bc de'}",
        &[
            ("<section><div id=a class=a>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
            ("<section><div id=a class=b>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
            ("<section><div id=a class=c>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
            ("<section><div id=a class=d>Inner</div></section>", &[[100.0, 1.0, 400.0, 20.0]]),
            ("<section><div id=a class=e>Inner</div></section>", &[[100.0, 1.0, 400.0, 20.0]]),
            ("<section><div id=a class=f>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
            ("<section><div id=a class=g>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
            ("<section><div id=a class=h>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
            ("<section><div id=a class=i>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
            ("<section><div id=a class=j>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
            ("<section><div id=a class=k>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
            ("<section><div id=a class=l>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
        ],
    );
}

/// A generated picture is on a line, also in a flex or a grid box: with the text beside it, one item.
#[test]
fn a_generated_picture_is_on_a_line_in_any_box() {
    check(
        "pictures",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:400px;margin-left:100px;border-top:1px solid}.t:before{display:table;content:'ab'}.t:after{display:table;content:'cd'}.u:before{display:table;content:'ab' 'ef'}.v:before{display:table;content:counter(c) 'ef'}.w:before{display:table;content:url(sq.svg) 'ef'}.x:before{display:table;content:'a' url(sq.svg) 'ef'}.y:before{display:table;content:open-quote 'ef' attr(class)}.z:before{display:table-row;content:'a' url(sq.svg) 'ef'}.f:before{display:flex;content:'a' url(sq.svg) 'ef'}.g:before{display:grid;content:'a' url(sq.svg) 'ef'}.k:before{display:table;content:'a' url(sq.svg) 'ef' attr(class);white-space:normal}.i:before{display:table-cell;content:'a' url(sq.svg) 'ef' attr(class)}",
        &[
            ("<section><div id=a class=t>Inner</div></section>", &[[100.0, 1.0, 400.0, 60.0]]),
            ("<section><div id=a class=u>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
            ("<section><div id=a class=v>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
            ("<section><div id=a class=w>Inner</div></section>", &[[100.0, 1.0, 400.0, 57.0]]),
            ("<section><div id=a class=x>Inner</div></section>", &[[100.0, 1.0, 400.0, 57.0]]),
            ("<section><div id=a class=y>Inner</div></section>", &[[100.0, 1.0, 400.0, 40.0]]),
            ("<section><div id=a class=z>Inner</div></section>", &[[100.0, 1.0, 400.0, 57.0]]),
            ("<section><div id=a class=f>Inner</div></section>", &[[100.0, 1.0, 400.0, 57.0]]),
            ("<section><div id=a class=g>Inner</div></section>", &[[100.0, 1.0, 400.0, 57.0]]),
            ("<section><div id=a class=k>Inner</div></section>", &[[100.0, 1.0, 400.0, 57.0]]),
            ("<section><div id=a class=i>Inner</div></section>", &[[100.0, 1.0, 400.0, 57.0]]),
        ],
    );
    check(
        "pictures1",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:400px;margin-left:100px;border-top:1px solid}.a:before{display:flex;content:url(sq.svg)}.b:before{display:inline-flex;content:url(sq.svg)}.c:before{display:grid;content:url(sq.svg)}.d:before{display:flex;content:url(sq.svg) 'ab'}.e:before{display:flex;flex-direction:column;content:'ab' url(sq.svg)}.f:before{display:flex;height:60px;align-items:center;content:url(sq.svg);vertical-align:top}.g:before{display:flex;justify-content:space-between;content:'ab' url(sq.svg) 'cd'}.h:before{display:flex;line-height:0;content:url(sq.svg)}.i:before{display:inline-grid;content:'ab' url(sq.svg)}.j:before{display:flex;content:'ab' 'cd';gap:20px;float:left}.k:before{display:flex;content:'ab' url(sq.svg) 'cd';gap:20px;float:left}",
        &[
            ("<section><div id=a class=a>Inner</div></section>", &[[100.0, 1.0, 400.0, 57.0]]),
            ("<section><div id=a class=b>Inner</div></section>", &[[100.0, 1.0, 400.0, 37.0]]),
            ("<section><div id=a class=c>Inner</div></section>", &[[100.0, 1.0, 400.0, 57.0]]),
            ("<section><div id=a class=d>Inner</div></section>", &[[100.0, 1.0, 400.0, 57.0]]),
            ("<section><div id=a class=e>Inner</div></section>", &[[100.0, 1.0, 400.0, 57.0]]),
            ("<section><div id=a class=f>Inner</div></section>", &[[100.0, 1.0, 400.0, 80.0]]),
            ("<section><div id=a class=g>Inner</div></section>", &[[100.0, 1.0, 400.0, 57.0]]),
            ("<section><div id=a class=h>Inner</div></section>", &[[100.0, 1.0, 400.0, 52.0]]),
            ("<section><div id=a class=i>Inner</div></section>", &[[100.0, 1.0, 400.0, 37.0]]),
            ("<section><div id=a class=j><b id=b>Inner</b></div></section>", &[[100.0, 1.0, 400.0, 20.0], [134.703, 2.0, 39.125, 17.0]]),
            ("<section><div id=a class=k><b id=b>Inner</b></div></section>", &[[100.0, 1.0, 400.0, 20.0], [166.703, 2.0, 39.125, 17.0]]),
        ],
    );
}

/// A relative size of an absolute one is absolute: `monospace` alone does not make it smaller.
#[test]
fn a_relative_size_of_a_told_one_is_told() {
    check(
        "sizes",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root}b{display:block;height:1em;width:1em}.m{font-family:monospace}.p{font-size:12px}",
        &[
            ("<section><b id=a class=m></b><b id=b class=m style=font-size:150%></b><b id=c class=m style=font-size:15px></b><b id=d style='font:150% monospace'></b></section>", &[[0.0, 0.0, 16.0, 16.0], [0.0, 16.0, 24.0, 24.0], [0.0, 40.0, 15.0, 15.0], [0.0, 55.0, 24.0, 24.0]]),
            ("<section><div id=a class=p><b id=b class=m></b><b id=c class=m style=font-size:150%></b><b id=d class=m style=font-size:1.5em></b><b id=e class=m style=font-size:larger></b><b id=f class=m style=font-size:90%></b></div></section>", &[[0.0, 0.0, 1000.0, 73.188], [0.0, 0.0, 12.0, 12.0], [0.0, 12.0, 18.0, 18.0], [0.0, 30.0, 18.0, 18.0], [0.0, 48.0, 14.391, 14.391], [0.0, 62.391, 10.797, 10.797]]),
            ("<section><div id=a style=font-size:75%><b id=b class=m></b><b id=c class=m style=font-size:150%></b></div></section>", &[[0.0, 0.0, 1000.0, 30.0], [0.0, 0.0, 12.0, 12.0], [0.0, 12.0, 18.0, 18.0]]),
            ("<section><div id=a style=font-size:small><b id=b class=m></b><b id=c class=m style=font-size:150%></b></div></section>", &[[0.0, 0.0, 1000.0, 27.844], [0.0, 0.0, 12.0, 12.0], [0.0, 12.0, 15.844, 15.844]]),
            ("<section><div id=a class='p m'><b id=b style=font-family:serif></b><b id=c style='font:150% serif'></b><b id=d style=font-size:150%></b></div></section>", &[[0.0, 0.0, 1000.0, 48.0], [0.0, 0.0, 12.0, 12.0], [0.0, 12.0, 18.0, 18.0], [0.0, 30.0, 18.0, 18.0]]),
            ("<section><div id=a class=m><b id=b style=font-family:serif></b><b id=c style='font:150% serif'></b><b id=d style=font-size:150%></b></div></section>", &[[0.0, 0.0, 1000.0, 64.0], [0.0, 0.0, 16.0, 16.0], [0.0, 16.0, 24.0, 24.0], [0.0, 40.0, 24.0, 24.0]]),
            ("<section><div id=a class=p><div id=b style=font-size:150%><b id=c class=m></b><b id=d style='font:150% monospace'></b></div></div></section>", &[[0.0, 0.0, 1000.0, 45.0], [0.0, 0.0, 1000.0, 45.0], [0.0, 0.0, 18.0, 18.0], [0.0, 18.0, 27.0, 27.0]]),
            ("<section><div id=a style=font-size:1rem><b id=b class=m></b></div></section>", &[[0.0, 0.0, 1000.0, 16.0], [0.0, 0.0, 16.0, 16.0]]),
            ("<section><div id=a style='font-size:calc(1em + 2px)'><b id=b class=m></b></div></section>", &[[0.0, 0.0, 1000.0, 18.0], [0.0, 0.0, 18.0, 18.0]]),
            ("<section><div id=a style='font-size:min(2em,30px)'><b id=b class=m></b></div></section>", &[[0.0, 0.0, 1000.0, 30.0], [0.0, 0.0, 30.0, 30.0]]),
            ("<section><div id=a style=font-size:2vw><b id=b class=m></b></div></section>", &[[0.0, 0.0, 1000.0, 20.0], [0.0, 0.0, 20.0, 20.0]]),
        ],
    );
    check(
        "sizes1",
        "body{margin:0}section{display:flow-root}b{display:block;height:1em;width:1em}.m{font-family:monospace}.p{font-size:12px}",
        &[
            ("<section><b id=a class=m></b><b id=b class=m style=font-size:150%></b><b id=c class=m style=font-size:15px></b><b id=d style='font:150% monospace'></b></section>", &[[0.0, 0.0, 13.0, 13.0], [0.0, 13.0, 19.5, 19.5], [0.0, 32.5, 15.0, 15.0], [0.0, 47.5, 19.5, 19.5]]),
            ("<section><div id=a class=p><b id=b class=m></b><b id=c class=m style=font-size:150%></b><b id=d class=m style=font-size:1.5em></b><b id=e class=m style=font-size:larger></b><b id=f class=m style=font-size:90%></b></div></section>", &[[0.0, 0.0, 1000.0, 73.188], [0.0, 0.0, 12.0, 12.0], [0.0, 12.0, 18.0, 18.0], [0.0, 30.0, 18.0, 18.0], [0.0, 48.0, 14.391, 14.391], [0.0, 62.391, 10.797, 10.797]]),
            ("<section><div id=a style=font-size:75%><b id=b class=m></b><b id=c class=m style=font-size:150%></b></div></section>", &[[0.0, 0.0, 1000.0, 24.375], [0.0, 0.0, 9.75, 9.75], [0.0, 9.75, 14.625, 14.625]]),
            ("<section><div id=a style=font-size:small><b id=b class=m></b><b id=c class=m style=font-size:150%></b></div></section>", &[[0.0, 0.0, 1000.0, 27.844], [0.0, 0.0, 12.0, 12.0], [0.0, 12.0, 15.844, 15.844]]),
            ("<section><div id=a class='p m'><b id=b style=font-family:serif></b><b id=c style='font:150% serif'></b><b id=d style=font-size:150%></b></div></section>", &[[0.0, 0.0, 1000.0, 48.0], [0.0, 0.0, 12.0, 12.0], [0.0, 12.0, 18.0, 18.0], [0.0, 30.0, 18.0, 18.0]]),
            ("<section><div id=a class=m><b id=b style=font-family:serif></b><b id=c style='font:150% serif'></b><b id=d style=font-size:150%></b></div></section>", &[[0.0, 0.0, 1000.0, 59.5], [0.0, 0.0, 16.0, 16.0], [0.0, 16.0, 24.0, 24.0], [0.0, 40.0, 19.5, 19.5]]),
            ("<section><div id=a class=p><div id=b style=font-size:150%><b id=c class=m></b><b id=d style='font:150% monospace'></b></div></div></section>", &[[0.0, 0.0, 1000.0, 45.0], [0.0, 0.0, 1000.0, 45.0], [0.0, 0.0, 18.0, 18.0], [0.0, 18.0, 27.0, 27.0]]),
            ("<section><div id=a style=font-size:1rem><b id=b class=m></b></div></section>", &[[0.0, 0.0, 1000.0, 16.0], [0.0, 0.0, 16.0, 16.0]]),
            ("<section><div id=a style='font-size:calc(1em + 2px)'><b id=b class=m></b></div></section>", &[[0.0, 0.0, 1000.0, 18.0], [0.0, 0.0, 18.0, 18.0]]),
            ("<section><div id=a style='font-size:min(2em,30px)'><b id=b class=m></b></div></section>", &[[0.0, 0.0, 1000.0, 30.0], [0.0, 0.0, 30.0, 30.0]]),
            ("<section><div id=a style=font-size:2vw><b id=b class=m></b></div></section>", &[[0.0, 0.0, 1000.0, 20.0], [0.0, 0.0, 20.0, 20.0]]),
        ],
    );
}

/// An absolute box after the space that ends a full line is on the next one.
#[test]
fn an_absolute_box_after_a_full_line_is_on_the_next() {
    check(
        "space",
        "body{margin:0;font:12px/16px Arial}section{border-top:1px solid;margin-bottom:4px;display:flow-root}section>div{width:100px}i{display:inline-block;height:12px;width:60px}b{position:absolute;width:5px;height:5px}u{float:left;width:30px;height:10px}",
        &[
            ("<section><div id=a><i id=b style=width:100px></i> <b id=c></b></div></section>", &[[0.0, 1.0, 100.0, 16.0], [0.0, 1.0, 100.0, 12.0], [100.0, 1.0, 5.0, 5.0]]),
            ("<section><div id=a><i id=b style=width:100px></i> <b id=c></b> <i id=d></i></div></section>", &[[0.0, 1.0, 100.0, 32.0], [0.0, 1.0, 100.0, 12.0], [0.0, 17.0, 5.0, 5.0], [0.0, 17.0, 60.0, 12.0]]),
            ("<section><div id=a><i id=b style=width:99px></i> <b id=c></b> <i id=d></i></div></section>", &[[0.0, 1.0, 100.0, 32.0], [0.0, 1.0, 99.0, 12.0], [0.0, 17.0, 5.0, 5.0], [0.0, 17.0, 60.0, 12.0]]),
            ("<section><div id=a><i id=b style=width:99px></i> <b id=c></b></div></section>", &[[0.0, 1.0, 100.0, 16.0], [0.0, 1.0, 99.0, 12.0], [99.0, 1.0, 5.0, 5.0]]),
            ("<section><div id=a><i id=b style=width:80px></i> <b id=c></b> <i id=d></i></div></section>", &[[0.0, 1.0, 100.0, 32.0], [0.0, 1.0, 80.0, 12.0], [80.0, 1.0, 5.0, 5.0], [0.0, 17.0, 60.0, 12.0]]),
            ("<section><div id=a><i id=b style=width:200px></i> <b id=c></b></div></section>", &[[0.0, 1.0, 100.0, 16.0], [0.0, 1.0, 200.0, 12.0], [0.0, 17.0, 5.0, 5.0]]),
            ("<section><div id=a><i id=b style=width:200px></i><b id=c></b> <i id=d></i></div></section>", &[[0.0, 1.0, 100.0, 32.0], [0.0, 1.0, 200.0, 12.0], [0.0, 17.0, 5.0, 5.0], [0.0, 17.0, 60.0, 12.0]]),
            ("<section><div id=a><i id=b style=width:200px></i><b id=c></b> <b id=d></b><i id=e></i></div></section>", &[[0.0, 1.0, 100.0, 32.0], [0.0, 1.0, 200.0, 12.0], [0.0, 17.0, 5.0, 5.0], [0.0, 17.0, 5.0, 5.0], [0.0, 17.0, 60.0, 12.0]]),
            ("<section><div id=a><i id=b style=width:200px></i> <b id=c></b> <b id=d></b><i id=e></i></div></section>", &[[0.0, 1.0, 100.0, 32.0], [0.0, 1.0, 200.0, 12.0], [0.0, 17.0, 5.0, 5.0], [0.0, 17.0, 5.0, 5.0], [0.0, 17.0, 60.0, 12.0]]),
            ("<section><div id=a><i id=b style=width:200px></i> <b id=c></b> <b id=d></b>abc</div></section>", &[[0.0, 1.0, 100.0, 32.0], [0.0, 1.0, 200.0, 12.0], [0.0, 17.0, 5.0, 5.0], [0.0, 17.0, 5.0, 5.0]]),
            ("<section><div id=a>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa <b id=b></b> <b id=c></b>abc</div></section>", &[[0.0, 1.0, 100.0, 32.0], [0.0, 17.0, 5.0, 5.0], [0.0, 17.0, 5.0, 5.0]]),
            ("<section><div id=a>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa <b id=b></b></div></section>", &[[0.0, 1.0, 100.0, 16.0], [0.0, 17.0, 5.0, 5.0]]),
            ("<section><div id=a>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa<b id=b></b></div></section>", &[[0.0, 1.0, 100.0, 16.0], [0.0, 17.0, 5.0, 5.0]]),
            ("<section><div id=a>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa <span id=b><b id=c></b></span></div></section>", &[[0.0, 1.0, 100.0, 16.0], [0.0, 17.0, 0.0, 0.0], [0.0, 17.0, 5.0, 5.0]]),
            ("<section><div id=a><i id=b style=width:200px></i> <u id=c></u></div></section>", &[[0.0, 1.0, 100.0, 16.0], [0.0, 1.0, 200.0, 12.0], [0.0, 17.0, 30.0, 10.0]]),
            ("<section><div id=a><i id=b style=width:200px></i> <u id=c></u><b id=d></b></div></section>", &[[0.0, 1.0, 100.0, 16.0], [0.0, 1.0, 200.0, 12.0], [0.0, 17.0, 30.0, 10.0], [30.0, 17.0, 5.0, 5.0]]),
            ("<section><div id=a><i id=b style=width:200px></i> <b id=c></b><u id=d></u><b id=e></b>abc</div></section>", &[[0.0, 1.0, 100.0, 32.0], [0.0, 1.0, 200.0, 12.0], [30.0, 17.0, 5.0, 5.0], [0.0, 17.0, 30.0, 10.0], [30.0, 17.0, 5.0, 5.0]]),
            ("<section><div id=a><i id=b style=width:200px></i> <span id=c></span><b id=d></b></div></section>", &[[0.0, 1.0, 100.0, 16.0], [0.0, 1.0, 200.0, 12.0], [200.0, 2.0, 0.0, 14.0], [0.0, 17.0, 5.0, 5.0]]),
            ("<section><div id=a><i id=b style=width:200px></i> <b id=c></b><br>abc</div></section>", &[[0.0, 1.0, 100.0, 48.0], [0.0, 1.0, 200.0, 12.0], [0.0, 17.0, 5.0, 5.0]]),
            ("<section><div id=a><i id=b style=width:200px></i> <b id=c></b><p id=d>abc</div></section>", &[[0.0, 1.0, 100.0, 44.0], [0.0, 1.0, 200.0, 12.0], [0.0, 17.0, 5.0, 5.0], [0.0, 29.0, 100.0, 16.0]]),
            ("<section><div id=a style=text-align:right><i id=b style=width:80px></i> <b id=c></b></div></section>", &[[0.0, 1.0, 100.0, 16.0], [20.0, 1.0, 80.0, 12.0], [100.0, 1.0, 5.0, 5.0]]),
            ("<section><div id=a style=text-align:right><i id=b style=width:80px></i> <b id=c></b> <i id=d></i></div></section>", &[[0.0, 1.0, 100.0, 32.0], [20.0, 1.0, 80.0, 12.0], [100.0, 1.0, 5.0, 5.0], [40.0, 17.0, 60.0, 12.0]]),
            ("<section><div id=a style=white-space:nowrap><i id=b style=width:200px></i> <b id=c></b><i id=d></i></div></section>", &[[0.0, 1.0, 100.0, 16.0], [0.0, 1.0, 200.0, 12.0], [203.344, 1.0, 5.0, 5.0], [203.344, 1.0, 60.0, 12.0]]),
            ("<section><div id=a style=white-space:pre-wrap><i id=b style=width:200px></i> <b id=c></b><i id=d></i></div></section>", &[[0.0, 1.0, 100.0, 32.0], [0.0, 1.0, 200.0, 12.0], [0.0, 17.0, 5.0, 5.0], [0.0, 17.0, 60.0, 12.0]]),
            ("<section><div id=a style=white-space:pre-wrap><i id=b style=width:97px></i> <b id=c></b><i id=d></i></div></section>", &[[0.0, 1.0, 100.0, 32.0], [0.0, 1.0, 97.0, 12.0], [0.0, 17.0, 5.0, 5.0], [0.0, 17.0, 60.0, 12.0]]),
        ],
    );
}

/// A float after a forced break is under the line the break ends, in an inline box as in the block.
#[test]
fn a_float_after_a_break_in_an_inline_box_is_under_its_line() {
    check(
        "breaks",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:400px;margin-left:100px;border-top:1px solid}i{float:left;width:50px;height:10px}p{margin:0}",
        &[
            ("<section><div id=a><span id=b><br><i id=c></i></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 0.0, 17.0], [100.0, 21.0, 50.0, 10.0]]),
            ("<section><div id=a><br><i id=b></i></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 21.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b>abc<br><i id=c></i></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 25.797, 17.0], [100.0, 21.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b>abc<br> <i id=c></i> </span> </div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 25.797, 17.0], [100.0, 21.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b>abc<br> <i id=c></i> </span> def</div></section>", &[[100.0, 1.0, 400.0, 40.0], [100.0, 2.0, 25.797, 17.0], [100.0, 21.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b>abc<br><i id=c></i>def</span></div></section>", &[[100.0, 1.0, 400.0, 40.0], [100.0, 2.0, 72.25, 37.0], [100.0, 21.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b><b id=c>abc<br></b><i id=d></i></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 27.578, 17.0], [100.0, 2.0, 27.578, 17.0], [100.0, 21.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b>abc<br></span><b id=c><i id=d></i></b></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 25.797, 17.0], [150.0, 21.0, 0.0, 0.0], [100.0, 21.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b>abc<br><b id=c><i id=d></i></b></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 25.797, 17.0], [150.0, 21.0, 0.0, 0.0], [100.0, 21.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b style=white-space:pre>abc\n<i id=c></i></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 25.797, 17.0], [100.0, 21.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b style=white-space:pre>abc\n<i id=c></i>def</span></div></section>", &[[100.0, 1.0, 400.0, 40.0], [100.0, 2.0, 72.25, 37.0], [100.0, 21.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b>abc<br><p id=c>x</p><i id=d></i></span></div></section>", &[[100.0, 1.0, 400.0, 40.0], [100.0, 2.0, 400.0, 39.0], [100.0, 21.0, 400.0, 20.0], [100.0, 41.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b>abc<p id=c>x</p><i id=d></i></span></div></section>", &[[100.0, 1.0, 400.0, 40.0], [100.0, 2.0, 400.0, 39.0], [100.0, 21.0, 400.0, 20.0], [100.0, 41.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b>abc<p id=c>x</p><i id=d></i>def</span></div></section>", &[[100.0, 1.0, 400.0, 60.0], [100.0, 2.0, 400.0, 57.0], [100.0, 21.0, 400.0, 20.0], [100.0, 41.0, 50.0, 10.0]]),
            ("<section><div id=a><span id=b>abc<br><i id=c><b id=d style=position:absolute>x</b></i></span></div></section>", &[[100.0, 1.0, 400.0, 20.0], [100.0, 2.0, 25.797, 17.0], [100.0, 21.0, 50.0, 10.0], [100.0, 21.0, 8.906, 20.0]]),
            ("<section><div id=a><span id=b>abc<br><i id=c></i><br><i id=d></i></span></div></section>", &[[100.0, 1.0, 400.0, 40.0], [100.0, 2.0, 25.797, 17.0], [100.0, 21.0, 50.0, 10.0], [100.0, 41.0, 50.0, 10.0]]),
        ],
    );
}

/// `middle`, `text-top` and `text-bottom` align an inline box by all it holds on the line, not by its own font alone.
#[test]
fn an_inline_box_is_aligned_by_all_it_holds() {
    check(
        "held",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:400px;margin-left:100px;border-top:1px solid}i{display:inline-block;width:40px;height:40px}.m{vertical-align:middle}.t{vertical-align:text-top}.b{vertical-align:text-bottom}.u{vertical-align:super}.s{vertical-align:sub}.p{vertical-align:50%}.o{vertical-align:top}.e{vertical-align:bottom}",
        &[
            ("<section><s id=a>abc</s> <span id=b class=m><i id=c></i></span></section>", &[[100.0, 13.656, 25.797, 17.0], [130.25, 27.0, 40.0, 17.0], [130.25, 1.0, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=m><i id=c></i>x</span></section>", &[[100.0, 13.656, 25.797, 17.0], [130.25, 27.0, 48.0, 17.0], [130.25, 1.0, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=m><i id=c style=margin:10px></i>x</span></section>", &[[100.0, 23.656, 25.797, 17.0], [130.25, 47.0, 68.0, 17.0], [140.25, 11.0, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=m><i id=c class=m></i>x</span></section>", &[[100.0, 11.156, 25.797, 17.0], [130.25, 11.156, 48.0, 17.0], [130.25, 1.0, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=m><b id=c style=font-size:32px;line-height:40px>x</b></span></section>", &[[100.0, 11.156, 25.797, 17.0], [130.25, 18.0, 17.797, 17.0], [130.25, 3.0, 17.797, 36.0]]),
            ("<section><s id=a>abc</s> <span id=b class=m><b id=c style=vertical-align:10px>x</b></span></section>", &[[100.0, 6.156, 25.797, 17.0], [130.25, 12.0, 8.906, 17.0], [130.25, 2.0, 8.906, 17.0]]),
            ("<section><s id=a>abc</s> <span id=b class=m style=line-height:50px><b id=c style=line-height:10px>x</b></span></section>", &[[100.0, 16.156, 25.797, 17.0], [130.25, 17.0, 8.906, 17.0], [130.25, 17.0, 8.906, 17.0]]),
            ("<section><s id=a>abc</s> <span id=b class=m><i id=c class=o></i>x</span></section>", &[[100.0, 2.0, 25.797, 17.0], [130.25, 2.844, 48.0, 17.0], [130.25, 1.844, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=m><img id=c src=sq.svg></span></section>", &[[100.0, 9.656, 25.797, 17.0], [130.25, 19.0, 32.0, 17.0], [130.25, 1.0, 32.0, 32.0]]),
            ("<section><s id=a>abc</s> <span id=b class=m><span id=c><img id=d src=sq.svg></span></span></section>", &[[100.0, 9.656, 25.797, 17.0], [130.25, 19.0, 32.0, 17.0], [130.25, 19.0, 32.0, 17.0], [130.25, 1.0, 32.0, 32.0]]),
            ("<section><s id=a>abc</s> <span id=b class=m><span id=c class=m><img id=d src=sq.svg></span></span></section>", &[[100.0, 9.656, 25.797, 17.0], [130.25, 9.656, 32.0, 17.0], [130.25, 19.0, 32.0, 17.0], [130.25, 1.0, 32.0, 32.0]]),
            ("<section><s id=a>abc</s> <span id=b class=t><i id=c></i>x</span></section>", &[[100.0, 2.0, 25.797, 17.0], [130.25, 28.0, 48.0, 17.0], [130.25, 2.0, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=t><img id=c src=sq.svg></span></section>", &[[100.0, 2.0, 25.797, 17.0], [130.25, 20.0, 32.0, 17.0], [130.25, 2.0, 32.0, 32.0]]),
            ("<section><s id=a>abc</s> <span id=b class=b><i id=c></i>x</span></section>", &[[100.0, 29.0, 25.797, 17.0], [130.25, 27.0, 48.0, 17.0], [130.25, 1.0, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=b><b id=c style=font-size:32px;line-height:40px>x</b></span></section>", &[[100.0, 24.0, 25.797, 17.0], [130.25, 18.0, 17.797, 17.0], [130.25, 3.0, 17.797, 36.0]]),
            ("<section><s id=a>abc</s> <span id=b class=b><b id=c style=vertical-align:-10px>x</b></span></section>", &[[100.0, 14.0, 25.797, 17.0], [130.25, 2.0, 8.906, 17.0], [130.25, 12.0, 8.906, 17.0]]),
            ("<section><s id=a>abc</s> <span id=b class=u><i id=c></i>x</span></section>", &[[100.0, 33.328, 25.797, 17.0], [130.25, 27.0, 48.0, 17.0], [130.25, 1.0, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=p><i id=c></i>x</span></section>", &[[100.0, 37.0, 25.797, 17.0], [130.25, 27.0, 48.0, 17.0], [130.25, 1.0, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=o><i id=c></i>x</span></section>", &[[100.0, 2.0, 25.797, 17.0], [130.25, 27.0, 48.0, 17.0], [130.25, 1.0, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=e><i id=c></i>x</span></section>", &[[100.0, 27.0, 25.797, 17.0], [130.25, 27.0, 48.0, 17.0], [130.25, 1.0, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=m><i id=c></i><br>x</span></section>", &[[100.0, 13.656, 25.797, 17.0], [100.0, 27.0, 70.25, 37.844], [130.25, 1.0, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=t><i id=c></i><br>x</span></section>", &[[100.0, 2.0, 25.797, 17.0], [100.0, 28.0, 70.25, 38.0], [130.25, 2.0, 40.0, 40.0]]),
            ("<section><s id=a>abc</s> <span id=b class=t><b id=c style=font-size:32px;line-height:40px>x</b><br>x</span></section>", &[[100.0, 2.0, 25.797, 17.0], [100.0, 19.0, 48.047, 42.0], [130.25, 4.0, 17.797, 36.0]]),
            ("<section style=line-height:normal><s id=a>abc</s> <span id=b class=m><img id=c src=sq.svg></span></section>", &[[100.0, 9.156, 25.797, 17.0], [130.25, 19.0, 32.0, 17.0], [130.25, 1.0, 32.0, 32.0]]),
            ("<section style=line-height:normal><s id=a>abc</s> <span id=b class=m><img id=c src=sq.svg class=m></span></section>", &[[100.0, 7.156, 25.797, 17.0], [130.25, 7.156, 32.0, 17.0], [130.25, 1.0, 32.0, 32.0]]),
        ],
    );
}

/// An inline-level absolute box is after the word before it, and after the space there if the line goes on; where the line
/// breaks it stays on it, but in an inline box that opens there.
#[test]
fn an_absolute_box_is_where_it_is_among_the_words() {
    check(
        "places",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:100px;margin-left:100px;border-top:1px solid}i{display:inline-block;width:40px;height:10px}u{position:absolute}",
        &[
            ("<section>here<u id=a>z</u> there</section>", &[[132.031, 1.0, 8.0, 20.0]]),
            ("<section>here<u id=a>z</u> <i id=b></i></section>", &[[132.031, 1.0, 8.0, 20.0], [136.484, 6.0, 40.0, 10.0]]),
            ("<section>here <u id=a>z</u> <i id=b></i></section>", &[[136.469, 1.0, 8.0, 20.0], [136.469, 6.0, 40.0, 10.0]]),
            ("<section>here <u id=a>z</u><i id=b></i></section>", &[[136.469, 1.0, 8.0, 20.0], [136.469, 6.0, 40.0, 10.0]]),
            ("<section>here<u id=a>z</u><i id=b></i></section>", &[[132.031, 1.0, 8.0, 20.0], [132.031, 6.0, 40.0, 10.0]]),
            ("<section>here<b id=a><u id=b>z</u></b> there</section>", &[[132.031, 2.0, 0.0, 17.0], [132.031, 1.0, 8.0, 20.0]]),
            ("<section>here<b id=a><u id=b>z</u> there</b></section>", &[[132.031, 2.0, 43.578, 17.0], [132.031, 1.0, 8.0, 20.0]]),
            ("<section>here<b id=a> <u id=b>z</u> there</b></section>", &[[132.031, 2.0, 43.578, 17.0], [136.484, 1.0, 8.0, 20.0]]),
            ("<section>here<b id=a> <u id=b>z</u></b> there</section>", &[[132.031, 2.0, 4.453, 17.0], [136.484, 1.0, 8.0, 20.0]]),
            ("<section><b id=a>here<u id=b>z</u></b> there</section>", &[[100.0, 2.0, 33.797, 17.0], [133.797, 1.0, 8.0, 20.0]]),
            ("<section><b id=a>here <u id=b>z</u></b> there</section>", &[[100.0, 2.0, 38.25, 17.0], [138.25, 1.0, 8.0, 20.0]]),
            ("<section>here abcdef <u id=a>z</u> there</section>", &[[184.516, 1.0, 8.0, 20.0]]),
            ("<section>here abcdef<u id=a>z</u> there</section>", &[[184.516, 1.0, 8.0, 20.0]]),
            ("<section>here abcdef <u id=a>z</u>there</section>", &[[184.516, 1.0, 8.0, 20.0]]),
            ("<section>here abcdef <b id=a><u id=b>z</u>there</b></section>", &[[100.0, 22.0, 39.125, 17.0], [100.0, 21.0, 8.0, 20.0]]),
            ("<section>here abcdef <b id=a><u id=b>z</u></b> there</section>", &[[100.0, 22.0, 0.0, 17.0], [100.0, 21.0, 8.0, 20.0]]),
            ("<section>here abcdef<b id=a> <u id=b>z</u></b> there</section>", &[[184.516, 2.0, 0.0, 17.0], [184.516, 1.0, 8.0, 20.0]]),
            ("<section>here abcdefghi <u id=a>z</u> there</section>", &[[169.391, 21.0, 8.0, 20.0]]),
            ("<section>here abcdefghi <b id=a><u id=b>z</u></b> there</section>", &[[100.0, 42.0, 0.0, 17.0], [100.0, 41.0, 8.0, 20.0]]),
            ("<section>here abcdef <u id=a>z</u><i id=b></i></section>", &[[184.516, 1.0, 8.0, 20.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section>here abcdef<u id=a>z</u><i id=b></i></section>", &[[184.516, 1.0, 8.0, 20.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section>here abcdef <u id=a>z</u><br>x</section>", &[[184.516, 1.0, 8.0, 20.0]]),
            ("<section>here abcdef<u id=a>z</u><br>x</section>", &[[184.516, 1.0, 8.0, 20.0]]),
            ("<section>here abcdef<br><u id=a>z</u>x</section>", &[[100.0, 21.0, 8.0, 20.0]]),
            ("<section>here abcdef<br> <u id=a>z</u> x</section>", &[[100.0, 21.0, 8.0, 20.0]]),
            ("<section>here abcdef<br><u id=a>z</u></section>", &[[100.0, 21.0, 8.0, 20.0]]),
            ("<section style=text-align:center>here <u id=a>z</u></section>", &[[166.016, 1.0, 8.0, 20.0]]),
            ("<section style=text-align:center>here<u id=a>z</u> there</section>", &[[145.547, 1.0, 8.0, 20.0]]),
            ("<section style=text-align:right>here <u id=a>z</u> <i id=b></i></section>", &[[160.0, 1.0, 8.0, 20.0], [160.0, 6.0, 40.0, 10.0]]),
            ("<section style=text-align:center><u id=a>z</u> here</section>", &[[133.984, 1.0, 8.0, 20.0]]),
            ("<section style=text-align:center><u id=a>z</u></section>", &[[150.0, 1.0, 8.0, 20.0]]),
            ("<section style=text-align:center>here abcdef <u id=a>z</u> there</section>", &[[192.25, 1.0, 8.0, 20.0]]),
            ("<section style=white-space:pre-wrap>here <u id=a>z</u> there</section>", &[[136.469, 1.0, 8.0, 20.0]]),
            ("<section style=white-space:pre-wrap>here abcdef <u id=a>z</u> there</section>", &[[188.953, 1.0, 8.0, 20.0]]),
            ("<section style=white-space:pre-wrap>here abcdef <u id=a>z</u></section>", &[[188.953, 1.0, 8.0, 20.0]]),
            ("<section style=white-space:nowrap>here abcdef <u id=a>z</u> there</section>", &[[188.953, 1.0, 8.0, 20.0]]),
            ("<section style=white-space:nowrap>here abcdef<u id=a>z</u> <i id=b></i></section>", &[[184.516, 1.0, 8.0, 20.0], [188.969, 6.0, 40.0, 10.0]]),
            ("<section><i id=a></i><u id=b>z</u> <i id=c></i></section>", &[[100.0, 6.0, 40.0, 10.0], [140.0, 1.0, 8.0, 20.0], [144.453, 6.0, 40.0, 10.0]]),
            ("<section><i id=a></i> <u id=b>z</u> <i id=c></i> <i id=d></i></section>", &[[100.0, 6.0, 40.0, 10.0], [144.453, 1.0, 8.0, 20.0], [144.453, 6.0, 40.0, 10.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section><i id=a></i> <i id=b></i> <u id=c>z</u> <i id=d></i></section>", &[[100.0, 6.0, 40.0, 10.0], [144.453, 6.0, 40.0, 10.0], [184.453, 1.0, 8.0, 20.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section><i id=a></i> <i id=b></i><u id=c>z</u> <i id=d></i></section>", &[[100.0, 6.0, 40.0, 10.0], [144.453, 6.0, 40.0, 10.0], [184.453, 1.0, 8.0, 20.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section><i id=a></i> <i id=b></i><u id=c>z</u><i id=d></i></section>", &[[100.0, 6.0, 40.0, 10.0], [144.453, 6.0, 40.0, 10.0], [184.453, 1.0, 8.0, 20.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section> <u id=a>z</u> here</section>", &[[100.0, 1.0, 8.0, 20.0]]),
            ("<section> <u id=a>z</u> <i id=b></i></section>", &[[100.0, 1.0, 8.0, 20.0], [100.0, 6.0, 40.0, 10.0]]),
            ("<section><b id=a style=padding:5px><u id=b>z</u></b> here</section>", &[[100.0, -3.0, 10.0, 27.0], [105.0, 1.0, 8.0, 20.0]]),
            ("<section><b id=a style=padding:5px>a</b><u id=b>z</u> here</section>", &[[100.0, -3.0, 18.906, 27.0], [118.906, 1.0, 8.0, 20.0]]),
            ("<section><b id=a style=padding:5px>a <u id=b>z</u></b> here</section>", &[[100.0, -3.0, 23.344, 27.0], [118.344, 1.0, 8.0, 20.0]]),
            ("<section>a <u id=a>z</u><b id=b style=padding:5px>b</b> here</section>", &[[113.344, 1.0, 8.0, 20.0], [113.344, -3.0, 19.781, 27.0]]),
            ("<section>a <u id=a>z</u> <b id=b style=padding:5px> b</b> here</section>", &[[113.344, 1.0, 8.0, 20.0], [113.344, -3.0, 19.781, 27.0]]),
            ("<section>a<u id=a>z</u> <b id=b style=padding:5px> b</b> here</section>", &[[108.906, 1.0, 8.0, 20.0], [113.359, -3.0, 19.781, 27.0]]),
            ("<section>here<i id=a style=float:left></i><u id=b>z</u> there</section>", &[[100.0, 1.0, 40.0, 10.0], [172.031, 1.0, 8.0, 20.0]]),
            ("<section>here <u id=a>z</u><u id=b>y</u> <u id=c>x</u> <i id=d></i></section>", &[[136.469, 1.0, 8.0, 20.0], [136.469, 1.0, 8.0, 20.0], [136.469, 1.0, 8.0, 20.0], [136.469, 6.0, 40.0, 10.0]]),
            ("<section>here<u id=a>z</u> <u id=b>y</u> <u id=c>x</u> <i id=d></i></section>", &[[132.031, 1.0, 8.0, 20.0], [136.484, 1.0, 8.0, 20.0], [136.484, 1.0, 8.0, 20.0], [136.484, 6.0, 40.0, 10.0]]),
            ("<section dir=rtl>here<u id=a>z</u> there</section>", &[[159.078, 1.0, 8.0, 20.0]]),
            ("<section dir=rtl>here <u id=a>z</u> <i id=b></i></section>", &[[155.516, 1.0, 8.0, 20.0], [123.516, 6.0, 40.0, 10.0]]),
            ("<section dir=rtl>אבג<u id=a>z</u> אבג</section>", &[[167.938, 1.0, 8.0, 20.0]]),
            ("<section dir=rtl>אבג <u id=a>z</u> אבג</section>", &[[163.484, 1.0, 8.0, 20.0]]),
            ("<section>אבג<u id=a>z</u> אבג</section>", &[[120.516, 1.0, 8.0, 20.0]]),
            ("<section>here<div id=a style=position:absolute>z</div> there</section>", &[[100.0, 21.0, 8.0, 20.0]]),
            ("<section>here abcdef <span id=a style='position:absolute;right:0'>z</span> there</section>", &[[992.0, 1.0, 8.0, 20.0]]),
        ],
    );
}

/// White space goes at a line's end though inline boxes with edges come after it there, and so do the empty boxes after the
/// space a line breaks at: a box that opens there is on the next line only if it holds something.
#[test]
fn empty_inline_boxes_end_the_line_they_are_on() {
    check(
        "trailing",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:100px;margin-left:100px;border-top:1px solid}p{margin:0}s{text-decoration:none;padding:0 5px}i{display:inline-block;width:40px;height:10px}",
        &[
            ("<section>abc <s id=a></s></section>", &[[125.797, 2.0, 10.0, 17.0]]),
            ("<section>abc <s id=a></s><br>x</section>", &[[125.797, 2.0, 10.0, 17.0]]),
            ("<section>abc <s id=a></s><p id=b>x</p></section>", &[[125.797, 2.0, 10.0, 17.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section><b id=a>abc <s id=b></s><p id=c>x</p></b></section>", &[[100.0, 2.0, 100.0, 39.0], [127.578, 2.0, 10.0, 17.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section><b id=a>abc <s id=b></s><p id=c>x</p> <s id=d></s></b></section>", &[[100.0, 2.0, 100.0, 57.0], [127.578, 2.0, 10.0, 17.0], [100.0, 21.0, 100.0, 20.0], [100.0, 42.0, 10.0, 17.0]]),
            ("<section>abc <s id=a> </s></section>", &[[125.797, 2.0, 10.0, 17.0]]),
            ("<section>abc <s id=a></s> <s id=b></s></section>", &[[125.797, 2.0, 10.0, 17.0], [135.797, 2.0, 10.0, 17.0]]),
            ("<section>abc <s id=a></s> <s id=b></s>d</section>", &[[130.25, 2.0, 10.0, 17.0], [140.25, 2.0, 10.0, 17.0]]),
            ("<section>abc<s id=a></s> <s id=b></s></section>", &[[125.797, 2.0, 10.0, 17.0], [135.797, 2.0, 10.0, 17.0]]),
            ("<section>abc<s id=a> </s></section>", &[[125.797, 2.0, 10.0, 17.0]]),
            ("<section>abc<s id=a> </s><br>x</section>", &[[125.797, 2.0, 10.0, 17.0]]),
            ("<section>abc<s id=a> </s><p id=b>x</p></section>", &[[125.797, 2.0, 10.0, 17.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section><b id=a>abc<s id=b> </s><p id=c>x</p></b></section>", &[[100.0, 2.0, 100.0, 39.0], [127.578, 2.0, 10.0, 17.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section style=text-align:center>abc <s id=a></s></section>", &[[157.891, 2.0, 10.0, 17.0]]),
            ("<section style=text-align:right>abc <s id=a></s></section>", &[[190.0, 2.0, 10.0, 17.0]]),
            ("<section style=text-align:right>abc<s id=a> </s></section>", &[[190.0, 2.0, 10.0, 17.0]]),
            ("<section style=text-align:right>abc<s id=a> </s><br>x</section>", &[[190.0, 2.0, 10.0, 17.0]]),
            ("<section>abc <s id=a></s>defghijkl mnopq</section>", &[[130.25, 2.0, 10.0, 17.0]]),
            ("<section>abc <s id=a></s> defghijkl mnopq</section>", &[[130.25, 2.0, 10.0, 17.0]]),
            ("<section>abc defghi <s id=a></s>jkl</section>", &[[173.844, 2.0, 10.0, 17.0]]),
            ("<section>abc defghi <s id=a></s> jkl</section>", &[[173.844, 2.0, 10.0, 17.0]]),
            ("<section>abc defghi <s id=a> jkl</s></section>", &[[100.0, 22.0, 25.109, 17.0]]),
            ("<section>abc defghi<s id=a> </s>jkl</section>", &[[173.844, 2.0, 10.0, 17.0]]),
            ("<section>abc defghi<s id=a> </s> jkl</section>", &[[173.844, 2.0, 10.0, 17.0]]),
            ("<section><i id=a></i> <s id=b></s></section>", &[[100.0, 6.0, 40.0, 10.0], [140.0, 2.0, 10.0, 17.0]]),
            ("<section><i id=a></i> <s id=b></s><br>x</section>", &[[100.0, 6.0, 40.0, 10.0], [140.0, 2.0, 10.0, 17.0]]),
            ("<section><i id=a></i> <i id=b></i> <s id=c></s> <i id=d></i></section>", &[[100.0, 6.0, 40.0, 10.0], [144.453, 6.0, 40.0, 10.0], [184.453, 2.0, 10.0, 17.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section><i id=a></i> <i id=b></i> <s id=c></s><i id=d></i></section>", &[[100.0, 6.0, 40.0, 10.0], [144.453, 6.0, 40.0, 10.0], [184.453, 2.0, 10.0, 17.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section><i id=a></i> <i id=b></i> <s id=c> <i id=d></i></s></section>", &[[100.0, 6.0, 40.0, 10.0], [144.453, 6.0, 40.0, 10.0], [100.0, 22.0, 50.0, 17.0], [105.0, 26.0, 40.0, 10.0]]),
            ("<section><i id=a></i> <i id=b></i> <s id=c><i id=d></i></s></section>", &[[100.0, 6.0, 40.0, 10.0], [144.453, 6.0, 40.0, 10.0], [100.0, 22.0, 50.0, 17.0], [105.0, 26.0, 40.0, 10.0]]),
            ("<section><b id=a>abc <i id=b style=float:left></i></b></section>", &[[140.0, 2.0, 27.578, 17.0], [100.0, 1.0, 40.0, 10.0]]),
            ("<section><b id=a>abc <i id=b style=float:left></i> </b></section>", &[[140.0, 2.0, 27.578, 17.0], [100.0, 1.0, 40.0, 10.0]]),
            ("<section><b id=a>abc <i id=b style=float:left></i> </b> <br>x</section>", &[[140.0, 2.0, 27.578, 17.0], [100.0, 1.0, 40.0, 10.0]]),
            ("<section><b id=a>abc <i id=b style=float:left></i> </b> <p id=c>x</p></section>", &[[140.0, 2.0, 27.578, 17.0], [100.0, 1.0, 40.0, 10.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section><b id=a>abc <i id=b style=float:left></i> </b> <i id=c></i></section>", &[[140.0, 2.0, 27.578, 17.0], [100.0, 1.0, 40.0, 10.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section><b id=a>abc </b> <i id=b></i><i id=c></i></section>", &[[100.0, 2.0, 32.016, 17.0], [132.016, 6.0, 40.0, 10.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section><b id=a>abc </b> <i id=b></i> <i id=c></i></section>", &[[100.0, 2.0, 32.016, 17.0], [132.016, 6.0, 40.0, 10.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section><b id=a>abc </b><i id=b style=float:left></i></section>", &[[140.0, 2.0, 27.578, 17.0], [100.0, 1.0, 40.0, 10.0]]),
            ("<section><b id=a>abc </b> <i id=b style=float:left></i></section>", &[[140.0, 2.0, 27.578, 17.0], [100.0, 1.0, 40.0, 10.0]]),
            ("<section><b id=a>abc </b> <i id=b style=float:left></i><br>x</section>", &[[140.0, 2.0, 27.578, 17.0], [100.0, 1.0, 40.0, 10.0]]),
            ("<section><b id=a>abc </b> <i id=b style=float:left></i><p id=c>x</p></section>", &[[140.0, 2.0, 27.578, 17.0], [100.0, 1.0, 40.0, 10.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section><b id=a>abc <p id=b>x</p></b></section>", &[[100.0, 2.0, 100.0, 39.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section><b id=a>abc <i id=b style=float:left></i><p id=c>x</p></b></section>", &[[100.0, 2.0, 100.0, 39.0], [100.0, 1.0, 40.0, 10.0], [100.0, 21.0, 100.0, 20.0]]),
        ],
    );
}

/// The same with more after them, and with a break in the box that opens there.
#[test]
fn a_line_s_last_edges_are_past_its_end() {
    check(
        "past",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:100px;margin-left:100px;border-top:1px solid}p{margin:0}s{text-decoration:none;padding:0 20px}i{display:inline-block;width:40px;height:10px}q{quotes:none;padding:0 5px}",
        &[
            ("<section>ab <s id=a>ab ab </s></section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section>ab <s id=a>ab ab </s>cd</section>", &[[122.25, 2.0, 80.047, 17.0]]),
            ("<section>ab <s id=a>ab ab </s> cd</section>", &[[122.25, 2.0, 80.047, 17.0]]),
            ("<section>ab <s id=a>ab ab</s></section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section>ab <s id=a>ab ab</s> cd</section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section>ab <s id=a>ab ab </s><br>x</section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section>ab <s id=a>ab ab </s><p id=b>x</p></section>", &[[100.0, 2.0, 60.047, 37.0], [100.0, 41.0, 100.0, 20.0]]),
            ("<section>ab ab <q id=a>ab ab </q>cd</section>", &[[144.484, 2.0, 50.047, 17.0]]),
            ("<section>ab ab <q id=a>ab ab </q></section>", &[[144.484, 2.0, 50.047, 17.0]]),
            ("<section>ab ab <q id=a>ab ab </q> cd</section>", &[[144.484, 2.0, 50.047, 17.0]]),
            ("<section>ab ab ab <q id=a>ab </q>cd</section>", &[[166.734, 2.0, 27.797, 17.0]]),
            ("<section>ab ab ab <q id=a>ab </q></section>", &[[166.734, 2.0, 27.797, 17.0]]),
            ("<section>ab ab ab ab<q id=a> </q>cd</section>", &[[184.531, 2.0, 10.0, 17.0]]),
            ("<section>ab ab ab ab<q id=a> </q></section>", &[[184.531, 2.0, 10.0, 17.0]]),
            ("<section>ab ab ab ab <q id=a></q></section>", &[[184.531, 2.0, 10.0, 17.0]]),
            ("<section>ab ab ab ab <s id=a></s></section>", &[[184.531, 2.0, 40.0, 17.0]]),
            ("<section>ab ab ab ab <s id=a></s>cd</section>", &[[184.531, 2.0, 40.0, 17.0]]),
            ("<section>ab ab ab ab <s id=a></s><s id=b></s> cd</section>", &[[184.531, 2.0, 40.0, 17.0], [224.531, 2.0, 40.0, 17.0]]),
            ("<section>ab ab ab ab <s id=a><q id=b></q></s> cd</section>", &[[184.531, 2.0, 50.0, 17.0], [204.531, 2.0, 10.0, 17.0]]),
            ("<section>ab ab ab ab <s id=a><q id=b></q>cd</s></section>", &[[100.0, 22.0, 66.906, 17.0], [120.0, 22.0, 10.0, 17.0]]),
            ("<section>ab ab ab ab <s id=a><q id=b></q> cd</s></section>", &[[100.0, 22.0, 66.906, 17.0], [120.0, 22.0, 10.0, 17.0]]),
            ("<section>ab ab ab ab <s id=a><br></s>cd</section>", &[[117.797, 22.0, 40.0, 17.0]]),
            ("<section>ab ab ab ab<s id=a><br>cd</s></section>", &[[100.0, 22.0, 37.797, 37.0]]),
            ("<section>ab ab ab ab <s id=a><br>cd</s></section>", &[[100.0, 22.0, 37.797, 37.0]]),
            ("<section>ab ab <s id=a><br>cd</s></section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section>ab ab<s id=a><br>cd</s></section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section>ab ab <s id=a><br></s>cd</section>", &[[140.047, 2.0, 40.0, 17.0]]),
            ("<section>ab ab <q id=a> <br>cd</q></section>", &[[100.0, 2.0, 45.047, 37.0]]),
            ("<section><i id=a></i><i id=b></i><s id=c></s></section>", &[[100.0, 6.0, 40.0, 10.0], [140.0, 6.0, 40.0, 10.0], [180.0, 2.0, 40.0, 17.0]]),
            ("<section><i id=a></i><i id=b></i><s id=c></s><i id=d></i></section>", &[[100.0, 6.0, 40.0, 10.0], [140.0, 6.0, 40.0, 10.0], [180.0, 2.0, 40.0, 17.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section><i id=a></i><i id=b></i><s id=c><q id=d></q></s><i id=e></i></section>", &[[100.0, 6.0, 40.0, 10.0], [140.0, 6.0, 40.0, 10.0], [180.0, 2.0, 50.0, 17.0], [200.0, 2.0, 10.0, 17.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section><i id=a></i><i id=b></i><s id=c><q id=d></q><i id=e></i></s></section>", &[[100.0, 6.0, 40.0, 10.0], [140.0, 6.0, 40.0, 10.0], [100.0, 22.0, 90.0, 17.0], [120.0, 22.0, 10.0, 17.0], [130.0, 26.0, 40.0, 10.0]]),
            ("<section>漢字漢字漢字<s id=a></s>漢</section>", &[[197.922, 2.0, 40.0, 17.0]]),
            ("<section>漢字漢字漢字<s id=a>漢</s></section>", &[[100.0, 22.0, 56.328, 17.0]]),
            ("<section>漢字漢字漢<s id=a>漢</s>漢</section>", &[[100.0, 22.0, 56.328, 17.0]]),
            ("<section>ab ab ab ab <s id=a><b id=b></b></s><b id=c>cd</b></section>", &[[184.531, 2.0, 40.0, 17.0], [204.531, 2.0, 0.0, 17.0], [100.0, 22.0, 18.672, 17.0]]),
            ("<section>ab ab ab ab <b id=a></b><b id=b>cd</b></section>", &[[184.531, 2.0, 0.0, 17.0], [100.0, 22.0, 18.672, 17.0]]),
            ("<section>ab ab ab abcd <b id=a></b><b id=b>cd</b></section>", &[[139.141, 22.0, 0.0, 17.0], [139.141, 22.0, 18.672, 17.0]]),
            ("<section>ab ab ab ab <b id=a></b><i id=b style=float:left></i><b id=c>cd</b></section>", &[[184.531, 2.0, 0.0, 17.0], [100.0, 21.0, 40.0, 10.0], [140.0, 22.0, 18.672, 17.0]]),
            ("<section>ab ab ab ab <s id=a></s><i id=b style=float:left></i><b id=c>cd</b></section>", &[[184.531, 2.0, 40.0, 17.0], [100.0, 21.0, 40.0, 10.0], [140.0, 22.0, 18.672, 17.0]]),
            ("<section>ab ab ab ab <i id=a style=float:left></i><s id=b></s><b id=c>cd</b></section>", &[[100.0, 21.0, 40.0, 10.0], [184.531, 2.0, 40.0, 17.0], [140.0, 22.0, 18.672, 17.0]]),
            ("<section style=text-align:right>ab ab ab ab <s id=a></s>cd</section>", &[[184.531, 2.0, 40.0, 17.0]]),
            ("<section style=text-align:center>ab ab ab ab <s id=a></s>cd</section>", &[[184.531, 2.0, 40.0, 17.0]]),
            ("<section style=text-align:justify>ab ab ab a <s id=a></s>cd cd</section>", &[[175.625, 2.0, 40.0, 17.0]]),
            ("<section style=text-align:right>ab ab ab a <q id=a></q>cd</section>", &[[190.0, 2.0, 10.0, 17.0]]),
            ("<section dir=rtl>ab ab ab ab <s id=a></s>cd</section>", &[[75.469, 2.0, 40.0, 17.0]]),
            ("<section style=white-space:pre-wrap>ab ab ab ab <s id=a></s>cd</section>", &[[188.969, 2.0, 40.0, 17.0]]),
            ("<section style=white-space:pre-wrap>ab ab ab a <s id=a></s>cd</section>", &[[180.078, 2.0, 40.0, 17.0]]),
            ("<section style=white-space:pre-wrap>ab <s id=a>ab ab </s>cd</section>", &[[122.25, 2.0, 84.5, 17.0]]),
            ("<section style=white-space:nowrap>ab ab ab ab <s id=a></s>cd</section>", &[[188.969, 2.0, 40.0, 17.0]]),
            ("<section>ab ab ab ab <s id=a style=white-space:nowrap></s>cd</section>", &[[184.531, 2.0, 40.0, 17.0]]),
        ],
    );
}

/// End edges after the last space of a paragraph, or of what a break ends, take the word before them to the next line where they
/// have no room; before other content they hang.
#[test]
fn end_edges_with_no_room_take_the_last_word_with_them() {
    check(
        "last",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:100px;margin-left:100px;border-top:1px solid}p{margin:0}s{text-decoration:none;padding:0 20px}i{display:inline-block;width:40px;height:10px}",
        &[
            ("<section style=width:101px>ab <s id=a>ab ab </s></section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section style=width:102px>ab <s id=a>ab ab </s></section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section style=width:103px>ab <s id=a>ab ab </s></section>", &[[122.25, 2.0, 80.047, 17.0]]),
            ("<section style=width:104px>ab <s id=a>ab ab </s></section>", &[[122.25, 2.0, 80.047, 17.0]]),
            ("<section style=width:106px>ab <s id=a>ab ab </s></section>", &[[122.25, 2.0, 80.047, 17.0]]),
            ("<section style=width:107px>ab <s id=a>ab ab </s></section>", &[[122.25, 2.0, 80.047, 17.0]]),
            ("<section style=width:102px>ab <s id=a>ab ab </s><br>x</section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section style=width:104px>ab <s id=a>ab ab </s><br>x</section>", &[[122.25, 2.0, 80.047, 17.0]]),
            ("<section style=width:107px>ab <s id=a>ab ab </s><br>x</section>", &[[122.25, 2.0, 80.047, 17.0]]),
            ("<section style=width:80px>ab <s id=a>cd </s></section>", &[[122.25, 2.0, 56.906, 17.0]]),
            ("<section style=width:84px>ab <s id=a>cd </s></section>", &[[122.25, 2.0, 56.906, 17.0]]),
            ("<section style=width:75px>ab <s id=a>cd </s></section>", &[[100.0, 22.0, 56.906, 17.0]]),
            ("<section style=width:75px>ab <s id=a>cd </s><br>x</section>", &[[100.0, 22.0, 56.906, 17.0]]),
            ("<section>ab <s id=a>ab <b id=b>ab </b></s></section>", &[[100.0, 2.0, 60.047, 37.0], [100.0, 22.0, 18.672, 17.0]]),
            ("<section>ab <s id=a>ab <b id=b>ab </b> </s></section>", &[[100.0, 2.0, 60.047, 37.0], [100.0, 22.0, 18.672, 17.0]]),
            ("<section>ab <s id=a><b id=b>ab ab</b> </s></section>", &[[100.0, 2.0, 60.922, 37.0], [100.0, 2.0, 60.922, 37.0]]),
            ("<section>ab <s id=a>abcdefg </s></section>", &[[100.0, 22.0, 96.938, 17.0]]),
            ("<section><s id=a>abcdefg </s></section>", &[[100.0, 2.0, 96.938, 17.0]]),
            ("<section><s id=a>ab cde </s></section>", &[[100.0, 2.0, 88.047, 17.0]]),
            ("<section>ab <s id=a><i id=b></i> </s></section>", &[[100.0, 22.0, 80.0, 17.0], [120.0, 26.0, 40.0, 10.0]]),
            ("<section>abcd <s id=a><i id=b></i> </s></section>", &[[100.0, 22.0, 80.0, 17.0], [120.0, 26.0, 40.0, 10.0]]),
            ("<section>ab <s id=a>ab ab <b id=b></b></s></section>", &[[122.25, 2.0, 80.047, 17.0], [182.297, 2.0, 0.0, 17.0]]),
            ("<section>ab <s id=a>ab ab </s><b id=b></b></section>", &[[100.0, 2.0, 60.047, 37.0], [137.797, 22.0, 0.0, 17.0]]),
            ("<section>ab <s id=a>ab ab </s> <b id=b></b></section>", &[[100.0, 2.0, 60.047, 37.0], [137.797, 22.0, 0.0, 17.0]]),
            ("<section>ab <s id=a>ab ab </s><i id=b></i></section>", &[[122.25, 2.0, 80.047, 17.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section>ab <s id=a>ab ab </s> <i id=b></i></section>", &[[122.25, 2.0, 80.047, 17.0], [100.0, 26.0, 40.0, 10.0]]),
            ("<section>ab <s id=a>ab ab </s><s id=b></s></section>", &[[100.0, 2.0, 60.047, 37.0], [137.797, 22.0, 40.0, 17.0]]),
            ("<section>ab <s id=a>ab ab </s><i id=b style=position:absolute></i></section>", &[[100.0, 2.0, 60.047, 37.0], [137.797, 21.0, 40.0, 10.0]]),
            ("<section style=white-space:pre-wrap>ab <s id=a>ab ab </s></section>", &[[122.25, 2.0, 84.5, 17.0]]),
            ("<section style=text-align:right>ab <s id=a>ab ab </s></section>", &[[162.203, 2.0, 37.797, 37.0]]),
            ("<section>ab ab <s id=a>漢字 </s></section>", &[[100.0, 2.0, 80.813, 37.0]]),
            ("<section>ab ab <s id=a>漢字</s></section>", &[[100.0, 2.0, 80.813, 37.0]]),
            ("<section>ab <s id=a style=white-space:nowrap>ab ab </s></section>", &[[100.0, 22.0, 80.047, 17.0]]),
            ("<section style=white-space:nowrap>ab <s id=a>ab ab </s></section>", &[[122.25, 2.0, 80.047, 17.0]]),
            ("<section>ab <s id=a>ab ab&#x200b;</s></section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section>ab <s id=a>ab&nbsp;ab </s></section>", &[[100.0, 22.0, 80.047, 17.0]]),
            ("<section>ab <s id=a>ab ab </s><!-- --> </section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section style=display:inline-block;width:auto;max-width:100px>ab <s id=a>ab ab </s></section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section style=float:left;width:min-content>ab <s id=a>ab ab </s></section>", &[[100.0, 22.0, 37.797, 37.0]]),
            ("<section style=float:left;width:max-content>ab <s id=a>ab ab </s></section>", &[[122.25, 2.0, 80.047, 17.0]]),
        ],
    );
}

/// No line breaks at the white space before a forced break, whatever edges are between them; before a block one does.
#[test]
fn edges_before_a_break_stay_with_the_word_before_them() {
    check(
        "before-a-break",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:100px;margin-left:100px;border-top:1px solid}p{margin:0}s{text-decoration:none;padding:0 20px}i{display:inline-block;width:40px;height:10px}",
        &[
            ("<section>ab ab ab ab <s id=a></s><br>x</section>", &[[117.797, 22.0, 40.0, 17.0]]),
            ("<section>ab ab ab ab <s id=a></s><p id=b>x</p></section>", &[[184.531, 2.0, 40.0, 17.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section><b id=a>ab ab ab ab <s id=b></s><p id=c>x</p></b></section>", &[[100.0, 2.0, 128.031, 39.0], [188.031, 2.0, 40.0, 17.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section>ab ab ab ab <s id=a><p id=b>x</p></s></section>", &[[100.0, 22.0, 100.0, 57.0], [100.0, 41.0, 100.0, 20.0]]),
            ("<section>ab ab ab ab<s id=a></s><br>x</section>", &[[117.797, 22.0, 40.0, 17.0]]),
            ("<section>ab ab ab ab <b id=a></b><br>x</section>", &[[184.531, 2.0, 0.0, 17.0]]),
            ("<section>ab ab ab <s id=a></s> <s id=b></s><br>x</section>", &[[117.797, 22.0, 40.0, 17.0], [157.797, 22.0, 40.0, 17.0]]),
            ("<section>ab ab ab <s id=a><br></s> <s id=b></s><br>x</section>", &[[162.281, 2.0, 40.0, 17.0], [100.0, 22.0, 40.0, 17.0]]),
            ("<section>ab <s id=a>ab ab </s> <s id=b></s><br>x</section>", &[[100.0, 2.0, 60.047, 37.0], [137.797, 22.0, 40.0, 17.0]]),
            ("<section>ab <s id=a>ab ab </s><p id=b>x</p></section>", &[[100.0, 2.0, 60.047, 37.0], [100.0, 41.0, 100.0, 20.0]]),
            ("<section><b id=a>ab <s id=b>ab ab </s><p id=c>x</p></b></section>", &[[100.0, 2.0, 100.0, 59.0], [100.0, 2.0, 61.797, 37.0], [100.0, 41.0, 100.0, 20.0]]),
            ("<section><i id=a></i><i id=b></i><s id=c><br></s></section>", &[[100.0, 6.0, 40.0, 10.0], [140.0, 6.0, 40.0, 10.0], [180.0, 2.0, 40.0, 17.0]]),
            ("<section><i id=a></i> <i id=b></i> <s id=c><br></s></section>", &[[100.0, 6.0, 40.0, 10.0], [144.453, 6.0, 40.0, 10.0], [100.0, 22.0, 40.0, 17.0]]),
            ("<section><i id=a></i> <i id=b></i> <s id=c></s><br></section>", &[[100.0, 6.0, 40.0, 10.0], [144.453, 6.0, 40.0, 10.0], [184.453, 2.0, 40.0, 17.0]]),
            ("<section style=white-space:pre-line>ab <s id=a>ab ab </s>\nx</section>", &[[100.0, 2.0, 60.047, 37.0]]),
            ("<section>abcdefghijk <s id=a><br>x</s></section>", &[[100.0, 2.0, 100.953, 37.0]]),
            ("<section>ab abcdefghi <s id=a style=padding:5px><br>x</s></section>", &[[100.0, -3.0, 96.641, 47.0]]),
            ("<section>ab <s id=a><br>x</s></section>", &[[100.0, 2.0, 37.797, 37.0]]),
            ("<section>ab<s id=a><br>x</s></section>", &[[100.0, 2.0, 37.797, 37.0]]),
            ("<section>ab<s id=a><br></s>x</section>", &[[117.797, 2.0, 40.0, 17.0]]),
            ("<section><s id=a><br></s>x</section>", &[[100.0, 2.0, 40.0, 17.0]]),
            ("<section><s id=a><br>x</s></section>", &[[100.0, 2.0, 28.0, 37.0]]),
            ("<section><s id=a><br></s></section>", &[[100.0, 2.0, 40.0, 17.0]]),
            ("<section><s id=a><s id=b><br></s>x</s></section>", &[[100.0, 2.0, 60.0, 37.0], [120.0, 2.0, 40.0, 17.0]]),
            ("<section>ab <s id=a><p id=b>x</p></s></section>", &[[100.0, 2.0, 100.0, 57.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section><s id=a><p id=b>x</p></s></section>", &[[100.0, 2.0, 100.0, 57.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section><s id=a>a<p id=b>x</p></s></section>", &[[100.0, 2.0, 100.0, 57.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section><s id=a>a <p id=b>x</p> b</s></section>", &[[100.0, 2.0, 100.0, 57.0], [100.0, 21.0, 100.0, 20.0]]),
            ("<section><s id=a>a <s id=b><p id=c>x</p></s> b</s></section>", &[[100.0, 2.0, 100.0, 57.0], [100.0, 2.0, 100.0, 57.0], [100.0, 21.0, 100.0, 20.0]]),
        ],
    );
}

/// The end edges after a text are at the end of the widest of its words where a line may break after it, negative margins too, not
/// of its last word; with the last word where something is joined to it.
#[test]
fn end_edges_count_with_the_widest_word_in_a_min_content_width() {
    check(
        "narrow",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;margin-left:100px;border-top:1px solid}div{width:min-content}s{text-decoration:none}.l{padding-left:20px}.r{padding-right:20px}.b{padding:0 20px}.i{display:inline-block;width:30px;height:9px}",
        &[
            ("<section><div id=a><s id=b class=l>abc de fghijk lm n</s></div></section>", &[[100.0, 1.0, 45.797, 80.0], [100.0, 2.0, 45.797, 77.0]]),
            ("<section><div id=a><s id=b class=r>abc de fghijk lm n</s></div></section>", &[[100.0, 1.0, 57.359, 60.0], [100.0, 2.0, 50.234, 57.0]]),
            ("<section><div id=a><s id=b class=b>abc de fghijk lm n</s></div></section>", &[[100.0, 1.0, 57.359, 80.0], [100.0, 2.0, 50.234, 77.0]]),
            ("<section><div id=a><s id=b class=l>fghijk lm n</s></div></section>", &[[100.0, 1.0, 57.359, 40.0], [100.0, 2.0, 57.359, 37.0]]),
            ("<section><div id=a><s id=b class=b>abc</s><s id=c class=b> abc</s></div></section>", &[[100.0, 1.0, 85.797, 40.0], [100.0, 2.0, 65.797, 17.0], [100.0, 2.0, 85.797, 37.0]]),
            ("<section><div id=a><s id=b class=b>abc</s> <s id=c class=b>abc</s></div></section>", &[[100.0, 1.0, 65.797, 40.0], [100.0, 2.0, 65.797, 17.0], [100.0, 22.0, 65.797, 17.0]]),
            ("<section><div id=a><s id=b class=l>abc-de fghijk lm n</s></div></section>", &[[100.0, 1.0, 51.125, 80.0], [100.0, 2.0, 51.125, 77.0]]),
            ("<section><div id=a><s id=b class=r>abc fghijk lm</s>pq</div></section>", &[[100.0, 1.0, 54.672, 60.0], [100.0, 2.0, 37.359, 57.0]]),
            ("<section><div id=a><s id=b class=r>abc fghijk lm</s> pq</div></section>", &[[100.0, 1.0, 37.344, 80.0], [100.0, 2.0, 37.359, 57.0]]),
            ("<section><div id=a><s id=b class=r>abc fghijk lm </s>pq</div></section>", &[[100.0, 1.0, 57.344, 80.0], [100.0, 2.0, 37.359, 57.0]]),
            ("<section><div id=a><s id=b class=r>abc fghijk lm</s><i id=c class=i></i></div></section>", &[[100.0, 1.0, 57.344, 80.0], [100.0, 2.0, 37.359, 57.0], [100.0, 67.0, 30.0, 9.0]]),
            ("<section><div id=a><s id=b class=r>abc fghijk lm</s><br>pq</div></section>", &[[100.0, 1.0, 57.344, 80.0], [100.0, 2.0, 37.359, 57.0]]),
            ("<section><div id=a><s id=b class=b>abc fghijk lm</s></div></section>", &[[100.0, 1.0, 57.344, 60.0], [100.0, 2.0, 45.797, 57.0]]),
            ("<section><div id=a><s id=b class=b><b id=c>abc fghijk lm</b></s></div></section>", &[[100.0, 1.0, 62.672, 60.0], [100.0, 2.0, 47.578, 57.0], [100.0, 2.0, 47.578, 57.0]]),
            ("<section><div id=a><s id=b class=r><s id=c class=r>abc fghijk lm</s></s></div></section>", &[[100.0, 1.0, 77.344, 40.0], [100.0, 2.0, 67.594, 37.0], [100.0, 2.0, 67.594, 37.0]]),
            ("<section><div id=a><s id=b class=r>abc fghijk <b id=c>no lm</b></s></div></section>", &[[100.0, 1.0, 39.547, 80.0], [100.0, 2.0, 38.672, 77.0], [100.0, 42.0, 19.547, 37.0]]),
            ("<section><div id=a><s id=b class=r>abc fghijk-lm</s></div></section>", &[[100.0, 1.0, 62.672, 60.0], [100.0, 2.0, 42.688, 57.0]]),
            ("<section><div id=a><s id=b class=r>abc fghijk&shy;lm</s></div></section>", &[[100.0, 1.0, 62.672, 60.0], [100.0, 2.0, 42.688, 57.0]]),
            ("<section><div id=a><s id=b class=r style='white-space:pre-wrap'>abc fghijk lm </s></div></section>", &[[100.0, 1.0, 57.344, 60.0], [100.0, 2.0, 41.813, 57.0]]),
            ("<section><div id=a><s id=b class=r style='white-space:pre-line'>abc fghijk\nlm n</s></div></section>", &[[100.0, 1.0, 37.344, 80.0], [100.0, 2.0, 37.359, 77.0]]),
            ("<section><div id=a>x <s id=b class=r>abc fghijk lm</s></div></section>", &[[100.0, 1.0, 57.344, 60.0], [100.0, 2.0, 38.25, 57.0]]),
            ("<section><div id=a>wxyzwxyz<s id=b class=r>abc fghijk lm</s></div></section>", &[[100.0, 1.0, 96.906, 40.0], [100.0, 2.0, 96.906, 37.0]]),
            ("<section><div id=a><s id=b class=r>abc fghijk lm</s><s id=c class=l> pq</s></div></section>", &[[100.0, 1.0, 56.875, 80.0], [100.0, 2.0, 37.359, 57.0], [100.0, 42.0, 56.891, 37.0]]),
            ("<section><div id=a><s id=b class=r>abc fghijk lm </s><s id=c class=l>pq</s></div></section>", &[[100.0, 1.0, 57.344, 80.0], [100.0, 2.0, 37.359, 57.0], [100.0, 62.0, 37.797, 17.0]]),
            ("<section><div id=a><s id=b class=r>abc fghijk lm</s><i id=c class=i></i> <s id=d class=r>abc fghijk lm</s></div></section>", &[[100.0, 1.0, 57.344, 140.0], [100.0, 2.0, 37.359, 57.0], [100.0, 67.0, 30.0, 9.0], [100.0, 82.0, 37.359, 57.0]]),
            ("<section><div id=a><s id=b style='margin-right:-20px'>abc fghijk lm</s></div></section>", &[[100.0, 1.0, 17.344, 60.0], [100.0, 2.0, 37.359, 57.0]]),
            ("<section><div id=a><s id=b style='margin-right:-20px'>abc lm fghijk</s></div></section>", &[[100.0, 1.0, 17.344, 60.0], [100.0, 2.0, 37.359, 57.0]]),
            ("<section><div id=a><n id=b><s id=c class=r>abc fghijk lm</s></n></div></section>", &[[100.0, 1.0, 57.344, 60.0], [100.0, 2.0, 37.359, 57.0], [100.0, 2.0, 37.359, 57.0]]),
        ],
    );
}

/// The start edges after a word and before a space are on the word's line, and take the word along where they have no room; end
/// edges with no room take the last character of a word alone on its line that may break anywhere.
#[test]
fn edges_with_no_room_take_what_they_are_joined_to() {
    check(
        "joined",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:100px;margin-left:100px;border-top:1px solid}s{text-decoration:none}.l{padding-left:20px}.r{padding-right:20px}.b{padding:0 20px}.i{display:inline-block;width:30px;height:9px}n{white-space:nowrap}.w{overflow-wrap:break-word}.a{overflow-wrap:anywhere}",
        &[
            ("<section style=width:60px><s id=a class=r>abc fghijk lm</s><s id=b class=l> pq</s></section>", &[[100.0, 2.0, 37.359, 57.0], [100.0, 42.0, 56.891, 37.0]]),
            ("<section style=width:50px>abc lm<s id=a class=l> pq</s></section>", &[[100.0, 22.0, 36.891, 37.0]]),
            ("<section style=width:70px>abc lm<s id=a class=l> pq</s></section>", &[[100.0, 2.0, 67.125, 37.0]]),
            ("<section style=width:20px>lm<s id=a class=l> pq</s></section>", &[[100.0, 22.0, 37.797, 17.0]]),
            ("<section style=width:20px>lm<s id=a class=l> pq</s> rs</section>", &[[100.0, 22.0, 37.797, 17.0]]),
            ("<section style=width:30px>ab lm<s id=a class=l> </s>rs</section>", &[[116.891, 22.0, 20.0, 17.0]]),
            ("<section class=w><s id=a class=r>abcdefghijkl</s></section>", &[[100.0, 2.0, 80.953, 37.0]]),
            ("<section class=w><s id=a class=r>abcdefghijklm</s></section>", &[[100.0, 2.0, 84.5, 37.0]]),
            ("<section class=w><s id=a class=r>abc abcdefghijkl</s></section>", &[[100.0, 2.0, 80.953, 57.0]]),
            ("<section class=w><s id=a class=b>abcdefghi</s></section>", &[[100.0, 2.0, 85.844, 37.0]]),
            ("<section class=w><s id=a class=b>abc abcdefghi</s></section>", &[[100.0, 2.0, 89.391, 37.0]]),
            ("<section class=w><s id=a class=b>abc abcdefghi</s>mn</section>", &[[100.0, 2.0, 89.391, 37.0]]),
            ("<section class=w><s id=a class=b>abc abcdefg</s>mnopqrst</section>", &[[100.0, 2.0, 76.938, 37.0]]),
            ("<section class=a><s id=a class=r>abcdefghijkl</s></section>", &[[100.0, 2.0, 80.953, 37.0]]),
            ("<section style='word-break:break-all'><s id=a class=r>abcdefghijkl</s></section>", &[[100.0, 2.0, 80.953, 37.0]]),
            ("<section><s id=a class=r>abcdefghijkl</s></section>", &[[100.0, 2.0, 104.5, 17.0]]),
            ("<section class=w><s id=a class=r><b id=b>abcdefghijkl</b></s></section>", &[[100.0, 2.0, 88.906, 37.0], [100.0, 2.0, 88.906, 37.0]]),
            ("<section class=w><s id=a class=r>abc <b id=b>abcdefghijkl</b></s></section>", &[[100.0, 2.0, 88.906, 57.0], [100.0, 22.0, 88.906, 37.0]]),
            ("<section class=w><s id=a style='padding-right:120px'>abc</s></section>", &[[100.0, 2.0, 128.0, 37.0]]),
            ("<section class=w><s id=a style='padding-right:120px'>abc def</s></section>", &[[100.0, 2.0, 124.453, 57.0]]),
            ("<section class=w><s id=a class=l>abcdefghijkl</s><i id=b class=i></i></section>", &[[100.0, 2.0, 92.953, 37.0], [111.563, 27.0, 30.0, 9.0]]),
            ("<section class=w><s id=a class=r>abcdefghijkl<br></s></section>", &[[100.0, 2.0, 104.5, 17.0]]),
            ("<section class=w><s id=a class=r>abcdefghijk </s></section>", &[[100.0, 2.0, 72.953, 37.0]]),
            ("<section class=w><s id=a class=r>abcdefghijk </s>x</section>", &[[100.0, 2.0, 100.953, 17.0]]),
        ],
    );
}

/// An inline box on a `::first-line` smaller than its own font is as high there as the font it has on it.
#[test]
fn an_inline_box_has_the_first_line_s_font_there() {
    check(
        "first-line",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:200px;border-top:1px solid;font:40px/normal Arial}section::first-line{font-size:10px}.b::first-line{font-size:60px!important}s{text-decoration:none}.b{border-left:1em solid}",
        &[
            ("<section>ab <s id=a>cd</s></section>", &[[13.906, 28.0, 10.563, 11.0]]),
            ("<section>ab <s id=a>cd<br>ef</s></section>", &[[0.0, 28.0, 33.359, 62.0]]),
            ("<section>ab <s id=a class=b>cd<br>ef</s></section>", &[[0.0, 28.0, 34.469, 62.0]]),
            ("<section>ab <s id=a class=b>cd</s><br>ef</section>", &[[13.906, 28.0, 20.563, 11.0]]),
            ("<section><s id=a>cd<br>ef</s></section>", &[[0.0, 28.0, 33.359, 62.0]]),
            ("<section>ab <s id=a>cd ef gh ij kl mn op cd ef gh ij kl mn op</s></section>", &[[13.906, 28.0, 169.531, 11.0]]),
            ("<section>ab <s id=a style='padding:1em'>cd<br>ef</s></section>", &[[0.0, 6.0, 73.359, 124.0]]),
            ("<section>ab <s id=a><b id=b>cd</b><br>ef</s></section>", &[[0.0, 28.0, 33.359, 62.0], [13.906, 28.0, 11.672, 11.0]]),
            ("<section style='line-height:50px'>ab <s id=a>cd<br>ef</s></section>", &[[0.0, 20.0, 33.359, 78.0]]),
            ("<section>ab <s id=a>cd<br><br>ef</s></section>", &[[0.0, 28.0, 33.359, 107.0]]),
            ("<section class=b>ab <s id=a>cd</s></section>", &[[123.422, 2.0, 63.375, 67.0]]),
            ("<section>ab <s id=a style='background:red'>cd</s></section>", &[[13.906, 28.0, 10.563, 11.0]]),
            ("<section>ab <s id=a style='font-size:20px'>cd</s></section>", &[[13.906, 19.0, 21.125, 22.0]]),
            ("<section class=b>ab <s id=a style='font-size:20px'>cd</s></section>", &[[123.422, 38.0, 21.125, 22.0]]),
            ("<section>ab <s id=a style='font-size:.5em'>cd</s></section>", &[[13.906, 32.0, 5.281, 6.0]]),
        ],
    );
}

/// A float at the start of an inline box that goes to the next line is right under the line before, however wide it is; an empty
/// inline box is nothing before a float.
#[test]
fn a_float_that_starts_a_line_is_under_the_line_before() {
    check(
        "starts-line",
        "body{margin:0;font:16px/20px Arial}section{width:24px;border-top:1px solid;margin-bottom:60px}.w{float:left;width:100px;height:20px}\
         .r{display:flow-root}.i{display:inline-block;width:0;height:10px}",
        &[
        ("<section><s id=no></s><div id=a class=w></div>x</section>", &[[0.0, 1.0, 100.0, 20.0]]),
        ("<section>abc <s id=a><div id=b class=w></div>x</s></section>", &[[0.0, 42.0, 8.0, 17.0], [0.0, 21.0, 100.0, 20.0]]),
        ("<section>abc <s id=a><div id=b class=w></div>x<div id=c class=r>y</div></s></section>", &[[0.0, 42.0, 24.0, 39.0], [0.0, 21.0, 100.0, 20.0], [0.0, 61.0, 24.0, 20.0]]),
        ("<section>abc <s id=a><u id=b><div id=c class=w></div>x</u></s></section>", &[[0.0, 42.0, 8.0, 17.0], [0.0, 42.0, 8.0, 17.0], [0.0, 21.0, 100.0, 20.0]]),
        ("<section>abc <s id=a><div id=b class=w></div><div id=c class=w></div>x</s></section>", &[[0.0, 62.0, 8.0, 17.0], [0.0, 21.0, 100.0, 20.0], [0.0, 41.0, 100.0, 20.0]]),
        ("<section>abc <s id=a><div id=b class=w style='width:20px'></div><div id=c class=w></div>x</s></section>", &[[0.0, 62.0, 8.0, 17.0], [0.0, 21.0, 20.0, 20.0], [0.0, 41.0, 100.0, 20.0]]),
        ("<section><i id=a class=i></i><div id=b class=w></div>x</section>", &[[0.0, 6.0, 0.0, 10.0], [0.0, 21.0, 100.0, 20.0]]),
        ("<section>abc <b id=a></b><div id=b class=w></div><b id=c>x</b></section>", &[[25.797, 2.0, 0.0, 17.0], [0.0, 21.0, 100.0, 20.0], [0.0, 42.0, 8.906, 17.0]]),
        ("<section style='width:90px'><div id=a class=w style='width:40px;height:50px'></div>abc <s id=b><div id=c class=w style='width:45px'></div>defghijk</s></section>", &[[0.0, 1.0, 40.0, 50.0], [0.0, 52.0, 55.156, 17.0], [40.0, 21.0, 45.0, 20.0]]),
        ("<section style='width:90px'><div id=a class=w style='width:40px;height:50px'></div>abc <s id=b style='white-space:nowrap'><div id=c class=w style='width:45px'></div>def ghijk</s></section>", &[[0.0, 1.0, 40.0, 50.0], [0.0, 52.0, 59.594, 17.0], [40.0, 21.0, 45.0, 20.0]]),
        ("<section style='width:90px'><div id=a class=w style='width:70px;height:50px'></div>abc <s id=b><div id=c class=w style='width:15px'></div>defghijk</s></section>", &[[0.0, 1.0, 70.0, 50.0], [15.0, 72.0, 55.156, 17.0], [0.0, 71.0, 15.0, 20.0]]),
        ("<section style='width:90px'><div id=a class=w style='width:30px;height:30px'></div>abc <s id=b><div id=c class=w style='width:15px'></div>defghijk</s></section>", &[[0.0, 1.0, 30.0, 30.0], [0.0, 42.0, 55.156, 17.0], [30.0, 21.0, 15.0, 20.0]]),
        ],
    );
}

/// A box over two lines is bounded by its edges on each, though it holds nothing else on one of them.
#[test]
fn a_box_over_two_lines_holds_its_edges_on_each() {
    check(
        "edges-apart",
        "body{margin:0;font:16px/20px Arial}section{width:60px;border-top:1px solid}",
        &[
        ("<section>ab <s id=a style='padding-left:10px'><br>cd</s></section>", &[[0.0, 2.0, 27.797, 37.0]]),
        ("<section>ab <s id=a style='border-left:7px solid;margin-left:3px'><br>c</s></section>", &[[0.0, 2.0, 27.797, 37.0]]),
        ("<section>abc <s id=a style='padding-right:10px'>d<br></s></section>", &[[30.25, 2.0, 18.906, 17.0]]),
        ("<section>abc <s id=a style='padding-right:10px;margin-right:4px'>d<br></s>e</section>", &[[30.25, 2.0, 18.906, 17.0]]),
        ("<section style='width:min-content'><s id=a style='padding:0 5px'>aaa</s><s id=b style='padding:0 5px'> aaa</s></section>", &[[0.0, 2.0, 36.703, 17.0], [0.0, 2.0, 41.703, 37.0]]),
        ("<section dir=rtl>ab <s id=a style='padding-right:10px'><br>cd</s></section>", &[[32.203, 2.0, 27.797, 37.0]]),
        ("<section>abcd <s id=a style='padding-left:10px'><b id=b style='margin-left:-30px'>x</b></s></section>", &[[39.141, 2.0, 0.0, 17.0], [19.141, 2.0, 8.906, 17.0]]),
        ("<section>ab <s id=a style='padding-left:10px'><u id=b><br>c</u></s></section>", &[[0.0, 2.0, 27.797, 37.0], [0.0, 22.0, 8.0, 17.0]]),
        ("<section>ab <s id=a style='padding-left:10px;padding-right:5px'><u id=b><br>c<br></u></s></section>", &[[0.0, 2.0, 27.797, 37.0], [0.0, 22.0, 8.0, 17.0]]),
        ],
    );
}

/// Between two texts, or a text and an atomic inline, the one before says whether a line may break; a `nowrap` box that ends in
/// one that wraps lets it break there, where the characters do.
#[test]
fn what_ends_a_nowrap_box_may_be_broken_after() {
    check(
        "nowrap",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:80px;border-top:1px solid}n{white-space:nowrap}w{white-space:normal}.i{display:inline-block;width:30px;height:9px}f{float:left;width:9px;height:5px}u{position:absolute}",
        &[
        ("<section><n id=a>abc-</n><n id=b>defghijkl</n></section>", &[[0.0, 2.0, 31.125, 17.0], [0.0, 22.0, 58.703, 17.0]]),
        ("<section><n id=a>abc-</n>defghijkl</section>", &[[0.0, 2.0, 31.125, 17.0]]),
        ("<section>abc-<n id=a>defghijkl</n></section>", &[[0.0, 22.0, 58.703, 17.0]]),
        ("<section><n id=a>abc</n><n id=b>defghijkl</n></section>", &[[0.0, 2.0, 25.797, 17.0], [25.797, 2.0, 58.703, 17.0]]),
        ("<section><n id=a>abc </n><n id=b>defghijkl</n></section>", &[[0.0, 2.0, 30.25, 17.0], [30.25, 2.0, 58.703, 17.0]]),
        ("<section><n id=a>abc<wbr id=b></n><n id=c>defghijkl</n></section>", &[[0.0, 2.0, 25.797, 17.0], [0.0, 22.0, 58.703, 17.0]]),
        ("<section><n id=a>abc&shy;</n><n id=b>defghijkl</n></section>", &[[0.0, 2.0, 25.797, 17.0], [0.0, 22.0, 58.703, 17.0]]),
        ("<section><n id=a>abc<i id=b class=i></i></n><n id=c>defghijkl</n></section>", &[[0.0, 2.0, 55.797, 17.0], [25.797, 7.0, 30.0, 9.0], [0.0, 22.0, 58.703, 17.0]]),
        ("<section><n id=a>abc</n><n id=b><i id=c class=i></i>defghijkl</n></section>", &[[0.0, 2.0, 25.797, 17.0], [0.0, 22.0, 88.703, 17.0], [0.0, 27.0, 30.0, 9.0]]),
        ("<section>abc<n id=a><i id=b class=i></i>defghijkl</n></section>", &[[0.0, 22.0, 88.703, 17.0], [0.0, 27.0, 30.0, 9.0]]),
        ("<section><n id=a>abc<i id=b class=i></i></n>defghijkl</section>", &[[0.0, 2.0, 55.797, 17.0], [25.797, 7.0, 30.0, 9.0]]),
        ("<section><n id=a><i id=b class=i></i></n><n id=c><i id=d class=i></i></n><n id=e><i id=f class=i></i></n></section>", &[[0.0, 2.0, 30.0, 17.0], [0.0, 7.0, 30.0, 9.0], [30.0, 2.0, 30.0, 17.0], [30.0, 7.0, 30.0, 9.0], [0.0, 22.0, 30.0, 17.0], [0.0, 27.0, 30.0, 9.0]]),
        ("<section><n id=a>中</n><n id=b>文文文文文</n></section>", &[[0.0, 2.0, 16.328, 17.0], [0.0, 22.0, 81.609, 17.0]]),
        ("<section><n id=a><n id=b>abc-</n><n id=c>defghijkl</n></n></section>", &[[0.0, 2.0, 89.828, 17.0], [0.0, 2.0, 31.125, 17.0], [31.125, 2.0, 58.703, 17.0]]),
        ("<section><n id=a><b id=b>abc-</b></n><b id=c><n id=d>defghijkl</n></b></section>", &[[0.0, 2.0, 32.906, 17.0], [0.0, 2.0, 32.906, 17.0], [0.0, 22.0, 65.781, 17.0], [0.0, 22.0, 65.781, 17.0]]),
        ("<section style='white-space:nowrap'><a id=a>首页首页</a><a id=b>新闻新闻</a></section>", &[[0.0, 2.0, 65.281, 17.0], [65.281, 2.0, 65.281, 17.0]]),
        ("<section><n id=a><a id=b>首页首页</a><a id=c>新闻新闻</a></n></section>", &[[0.0, 2.0, 130.563, 17.0], [0.0, 2.0, 65.281, 17.0], [65.281, 2.0, 65.281, 17.0]]),
        ("<section><n id=a><a id=b>首页首页</a></n><n id=c><a id=d>新闻新闻</a></n></section>", &[[0.0, 2.0, 65.281, 17.0], [0.0, 2.0, 65.281, 17.0], [0.0, 22.0, 65.281, 17.0], [0.0, 22.0, 65.281, 17.0]]),
        ("<section style='white-space:nowrap'><i id=a class=i></i><i id=b class=i></i><i id=c class=i></i></section>", &[[0.0, 7.0, 30.0, 9.0], [30.0, 7.0, 30.0, 9.0], [60.0, 7.0, 30.0, 9.0]]),
        ("<section style='white-space:nowrap'><b id=a><i id=b class=i></i></b><b id=c><i id=d class=i></i><i id=e class=i></i></b></section>", &[[0.0, 2.0, 30.0, 17.0], [0.0, 7.0, 30.0, 9.0], [30.0, 2.0, 60.0, 17.0], [30.0, 7.0, 30.0, 9.0], [60.0, 7.0, 30.0, 9.0]]),
        ("<section><n id=a><i id=b class=i></i><i id=c class=i></i><i id=d class=i></i></n></section>", &[[0.0, 2.0, 90.0, 17.0], [0.0, 7.0, 30.0, 9.0], [30.0, 7.0, 30.0, 9.0], [60.0, 7.0, 30.0, 9.0]]),
        ("<section style='white-space:nowrap'><w id=a><i id=b class=i></i></w><w id=c><i id=d class=i></i></w><i id=e class=i></i></section>", &[[0.0, 2.0, 30.0, 17.0], [0.0, 7.0, 30.0, 9.0], [30.0, 2.0, 30.0, 17.0], [30.0, 7.0, 30.0, 9.0], [0.0, 27.0, 30.0, 9.0]]),
        ("<section style='white-space:nowrap'><div id=a style='white-space:normal'><n id=b><a id=c>首页首页</a></n><a id=d>新闻新闻</a></div></section>", &[[0.0, 1.0, 80.0, 40.0], [0.0, 2.0, 65.281, 17.0], [0.0, 2.0, 65.281, 17.0], [0.0, 22.0, 65.281, 17.0]]),
        ("<section><n id=a><b id=b><i id=c class=i></i></b> <b id=d><i id=e class=i></i></b> <b id=f><i id=g class=i></i></b></n></section>", &[[0.0, 2.0, 98.906, 17.0], [0.0, 2.0, 30.0, 17.0], [0.0, 7.0, 30.0, 9.0], [34.453, 2.0, 30.0, 17.0], [34.453, 7.0, 30.0, 9.0], [68.906, 2.0, 30.0, 17.0], [68.906, 7.0, 30.0, 9.0]]),
        ("<section>ab <n id=a><i id=b class=i></i></n><b id=c>.xyzuv</b></section>", &[[0.0, 22.0, 30.0, 17.0], [0.0, 27.0, 30.0, 9.0], [30.0, 22.0, 48.922, 17.0]]),
        ("<section style='white-space:nowrap'>abc-<w id=a>defghijkl</w></section>", &[[31.125, 2.0, 58.703, 17.0]]),
        ("<section style='white-space:nowrap'><w id=a>abc-</w>defghijkl</section>", &[[0.0, 2.0, 31.125, 17.0]]),
        ("<section style='white-space:nowrap'>abcdefghi<w id=a><i id=b class=i></i></w>defgh</section>", &[[69.391, 2.0, 30.0, 17.0], [69.391, 7.0, 30.0, 9.0]]),
        ("<section><n id=a>abc-<f id=b></f></n><n id=c>defghijkl</n></section>", &[[9.0, 2.0, 31.125, 17.0], [0.0, 1.0, 9.0, 5.0], [0.0, 22.0, 58.703, 17.0]]),
        ("<section><n id=a>abc-</n><f id=b></f><n id=c>defghijkl</n></section>", &[[9.0, 2.0, 31.125, 17.0], [0.0, 1.0, 9.0, 5.0], [0.0, 22.0, 58.703, 17.0]]),
        ("<section><n id=a>abc-<u id=b></u></n><n id=c>defghijkl</n></section>", &[[0.0, 2.0, 31.125, 17.0], [31.125, 1.0, 0.0, 0.0], [0.0, 22.0, 58.703, 17.0]]),
        ("<section><n id=a>abc</n><n id=b><b id=c><i id=d class=i></i></b>defghijkl</n></section>", &[[0.0, 2.0, 25.797, 17.0], [0.0, 22.0, 88.703, 17.0], [0.0, 22.0, 30.0, 17.0], [0.0, 27.0, 30.0, 9.0]]),
        ("<section>abc<n id=a style='padding:0 5px'><i id=b class=i></i>defghijkl</n></section>", &[[0.0, 22.0, 98.703, 17.0], [5.0, 27.0, 30.0, 9.0]]),
        ("<section><n id=a style='padding:0 5px'>abc-</n><n id=b style='padding:0 5px'>defghijkl</n></section>", &[[0.0, 2.0, 41.125, 17.0], [0.0, 22.0, 68.703, 17.0]]),
        ("<section>ab abc<n id=a><i id=b class=i></i></n></section>", &[[48.047, 2.0, 30.0, 17.0], [48.047, 7.0, 30.0, 9.0]]),
        ("<section><q id=a style='white-space:nowrap'>abc</q><n id=b><i id=c class=i></i>defgh</n></section>", &[[0.0, 2.0, 36.453, 17.0], [36.453, 2.0, 70.047, 17.0], [36.453, 7.0, 30.0, 9.0]]),
        ("<section style='width:60px'><n id=a>abcde</n><i id=b class=i></i>x</section>", &[[0.0, 2.0, 43.594, 17.0], [0.0, 27.0, 30.0, 9.0]]),
        ("<section style='width:60px'><n id=a>abcd(</n><i id=b class=i></i>x</section>", &[[0.0, 2.0, 40.031, 17.0], [40.031, 7.0, 30.0, 9.0]]),
        ("<section style='width:60px'><n id=a>abcd&quot;</n><i id=b class=i></i>x</section>", &[[0.0, 2.0, 40.375, 17.0], [40.375, 7.0, 30.0, 9.0]]),
        ("<section style='width:60px'><n id=a>abcd/</n><i id=b class=i></i>x</section>", &[[0.0, 2.0, 39.141, 17.0], [0.0, 27.0, 30.0, 9.0]]),
        ("<section style='width:60px'><n id=a>abcd&nbsp;</n><i id=b class=i></i>x</section>", &[[0.0, 2.0, 39.141, 17.0], [39.141, 7.0, 30.0, 9.0]]),
        ("<section style='width:60px'><n id=a>abcd </n><i id=b class=i></i>x</section>", &[[0.0, 2.0, 39.141, 17.0], [39.141, 7.0, 30.0, 9.0]]),
        ("<section style='width:60px'>ab <n id=a><i id=b class=i></i></n>.xyzuv</section>", &[[0.0, 22.0, 30.0, 17.0], [0.0, 27.0, 30.0, 9.0]]),
        ("<section style='width:60px'>ab <n id=a><i id=b class=i></i></n>?xyzuv</section>", &[[0.0, 22.0, 30.0, 17.0], [0.0, 27.0, 30.0, 9.0]]),
        ("<section style='width:60px'>ab <n id=a><i id=b class=i></i></n>-xyzuv</section>", &[[22.25, 2.0, 30.0, 17.0], [22.25, 7.0, 30.0, 9.0]]),
        ("<section style='width:60px'>ab <n id=a><i id=b class=i></i></n>&nbsp;xyzuv</section>", &[[0.0, 22.0, 30.0, 17.0], [0.0, 27.0, 30.0, 9.0]]),
        ("<section style='width:60px'>ab <n id=a><i id=b class=i></i></n>(xyzuv</section>", &[[22.25, 2.0, 30.0, 17.0], [22.25, 7.0, 30.0, 9.0]]),
        ("<section style='width:60px'>ab <n id=a><i id=b class=i></i></n>—xyzuv</section>", &[[22.25, 2.0, 30.0, 17.0], [22.25, 7.0, 30.0, 9.0]]),
        ("<section style='width:60px'>ab <n id=a><i id=b class=i></i></n>xxyzuv</section>", &[[22.25, 2.0, 30.0, 17.0], [22.25, 7.0, 30.0, 9.0]]),
        ("<section style='width:60px'>ab <n id=a><i id=b class=i></i></n> xyzuv</section>", &[[22.25, 2.0, 30.0, 17.0], [22.25, 7.0, 30.0, 9.0]]),
        ("<section style='width:min-content;float:left;clear:left'><n id=a>abc-</n><n id=b>defghijkl</n></section>", &[[0.0, 2.0, 31.125, 17.0], [0.0, 22.0, 58.703, 17.0]]),
        ("<section style='width:min-content;float:left;clear:left'><n id=a>ab <i id=b class=i></i></n><n id=c>ab <i id=d class=i></i></n></section>", &[[0.0, 2.0, 52.25, 17.0], [22.25, 7.0, 30.0, 9.0], [0.0, 22.0, 52.25, 17.0], [22.25, 27.0, 30.0, 9.0]]),
        ],
    );
}

/// A float after the last break of a block is under its last line as that one is trimmed.
#[test]
fn a_float_after_the_last_break_is_under_the_trimmed_line() {
    check(
        "under-trimmed",
        "body{margin:0}section{display:flow-root;width:100px;font:20px/40px Arial;margin-bottom:9px}.t{text-box:trim-both cap alphabetic}f{float:left;width:20px;height:10px}u{position:absolute;width:5px;height:5px}k{display:block;height:3px}",
        &[
        ("<section><div id=a class=t>abc<br><f id=b></f></div><k id=c></k></section>", &[[0.0, 0.0, 100.0, 14.328], [0.0, 14.328, 20.0, 10.0], [0.0, 14.328, 100.0, 3.0]]),
        ("<section><div id=a class=t>abc<br><f id=b></f><f id=c></f></div><k id=d></k></section>", &[[0.0, 0.0, 100.0, 14.328], [0.0, 14.328, 20.0, 10.0], [20.0, 14.328, 20.0, 10.0], [0.0, 14.328, 100.0, 3.0]]),
        ("<section><div id=a class=t>abc<br>de<br><f id=b></f></div><k id=c></k></section>", &[[0.0, 0.0, 100.0, 54.328], [0.0, 54.328, 20.0, 10.0], [0.0, 54.328, 100.0, 3.0]]),
        ("<section><div id=a class=t>abc<br><u id=b></u></div><k id=c></k></section>", &[[0.0, 0.0, 100.0, 14.328], [0.0, 14.329, 5.0, 5.0], [0.0, 14.329, 100.0, 3.0]]),
        ("<section><div id=a class=t>abc<br><u id=b style='display:inline'></u></div><k id=c></k></section>", &[[0.0, 0.0, 100.0, 14.328], [0.0, 14.328, 5.0, 5.0], [0.0, 14.328, 100.0, 3.0]]),
        ("<section><div id=a style='text-box:trim-end cap alphabetic'>abc<br><f id=b></f></div><k id=c></k></section>", &[[0.0, 0.0, 100.0, 27.0], [0.0, 27.0, 20.0, 10.0], [0.0, 27.0, 100.0, 3.0]]),
        ("<section><div id=a style='text-box:trim-start cap alphabetic'>abc<br><f id=b></f></div><k id=c></k></section>", &[[0.0, 0.0, 100.0, 27.328], [0.0, 27.328, 20.0, 10.0], [0.0, 27.328, 100.0, 3.0]]),
        ("<section><div id=a>abc<br><f id=b></f></div><k id=c></k></section>", &[[0.0, 0.0, 100.0, 40.0], [0.0, 40.0, 20.0, 10.0], [0.0, 40.0, 100.0, 3.0]]),
        ("<section><div id=a class=t><f id=b></f>abc<br><f id=c></f></div><k id=d></k></section>", &[[0.0, 0.0, 100.0, 14.328], [0.0, -12.672, 20.0, 10.0], [0.0, 14.328, 20.0, 10.0], [0.0, 14.328, 100.0, 3.0]]),
        ("<section><div id=a class=t>abc<br><s id=b><f id=c></f></s></div><k id=d></k></section>", &[[0.0, 0.0, 100.0, 14.328], [20.0, 14.328, 0.0, 0.0], [0.0, 14.328, 20.0, 10.0], [0.0, 14.328, 100.0, 3.0]]),
        ("<section><div id=a class=t>abc<f id=b></f><br><f id=c></f></div><k id=d></k></section>", &[[0.0, 0.0, 100.0, 14.328], [0.0, -12.672, 20.0, 10.0], [0.0, 14.328, 20.0, 10.0], [0.0, 14.328, 100.0, 3.0]]),
        ("<section><div id=a class=t>abc<br><f id=b></f>x</div><k id=c></k></section>", &[[0.0, 0.0, 100.0, 54.328], [0.0, 27.328, 20.0, 10.0], [0.0, 54.328, 100.0, 3.0]]),
        ("<section><div id=a class=t style='line-height:10px'>abc<br><f id=b></f></div><k id=c></k></section>", &[[0.0, 0.0, 100.0, 14.328], [0.0, 14.328, 20.0, 10.0], [0.0, 14.328, 100.0, 3.0]]),
        ],
    );
}

/// The lines beside a column spanner are not trimmed there, but the first and the last ones of the container.
#[test]
fn a_container_s_trims_are_not_those_beside_its_spanners() {
    check(
        "spanners",
        "body{margin:0;font:10px/20px Arial}section{display:flow-root}div{columns:3;text-box-trim:trim-both;orphans:1;widows:1;width:300px}b{display:block;column-span:all;font-weight:400}p{margin:0}",
        &[
        ("<section><div id=a><b id=b>x</b></div></section>", &[[0.0, 0.0, 300.0, 11.0], [0.0, 0.0, 300.0, 11.0]]),
        ("<section><div id=a><b id=b>x</b><b id=c>x</b></div></section>", &[[0.0, 0.0, 300.0, 31.0], [0.0, 0.0, 300.0, 16.0], [0.0, 16.0, 300.0, 15.0]]),
        ("<section><div id=a><b id=b>x</b>x<b id=c>x</b></div></section>", &[[0.0, 0.0, 300.0, 51.0], [0.0, 0.0, 300.0, 16.0], [0.0, 36.0, 300.0, 15.0]]),
        ("<section><div id=a>x<b id=b>x</b>x<b id=c>x</b></div></section>", &[[0.0, 0.0, 300.0, 71.0], [0.0, 16.0, 300.0, 20.0], [0.0, 56.0, 300.0, 15.0]]),
        ("<section><div id=a>x<b id=b>x</b>x<b id=c>x</b>x</div></section>", &[[0.0, 0.0, 300.0, 91.0], [0.0, 16.0, 300.0, 20.0], [0.0, 56.0, 300.0, 20.0]]),
        ("<section><div id=a>x<b id=b>x</b>x<br>x<br>x<b id=c>x</b>x</div></section>", &[[0.0, 0.0, 300.0, 91.0], [0.0, 16.0, 300.0, 20.0], [0.0, 56.0, 300.0, 20.0]]),
        ("<section><div id=a>x<b id=b>x</b>x<br>x<br>x<br>x<b id=c>x</b>x</div></section>", &[[0.0, 0.0, 300.0, 106.0], [0.0, 16.0, 300.0, 20.0], [0.0, 71.0, 300.0, 20.0]]),
        ("<section><div id=a>x<br>x<br>x<br>x<b id=b>x</b></div></section>", &[[0.0, 0.0, 300.0, 46.0], [0.0, 31.0, 300.0, 15.0]]),
        ("<section><div id=a>x<br>x<br>x<br>x<b id=b>x</b>x</div></section>", &[[0.0, 0.0, 300.0, 66.0], [0.0, 31.0, 300.0, 20.0]]),
        ("<section><div id=a><b id=b>x</b>x<br>x<br>x<br>x</div></section>", &[[0.0, 0.0, 300.0, 51.0], [0.0, 0.0, 300.0, 16.0]]),
        ("<section><div id=a><p id=b>x</p><b id=c>x</b><p id=d>x</p><b id=e>x</b></div></section>", &[[0.0, 0.0, 300.0, 71.0], [0.0, 0.0, 93.328, 16.0], [0.0, 16.0, 300.0, 20.0], [0.0, 36.0, 93.328, 20.0], [0.0, 56.0, 300.0, 15.0]]),
        ("<section><div id=a style='text-box-trim:trim-start'><b id=b>x</b>x<b id=c>x</b></div></section>", &[[0.0, 0.0, 300.0, 56.0], [0.0, 0.0, 300.0, 16.0], [0.0, 36.0, 300.0, 20.0]]),
        ("<section><div id=a style='text-box-trim:trim-end'><b id=b>x</b>x<b id=c>x</b></div></section>", &[[0.0, 0.0, 300.0, 55.0], [0.0, 0.0, 300.0, 20.0], [0.0, 40.0, 300.0, 15.0]]),
        ("<section><div id=a style='text-box-trim:trim-end'>x<b id=b>x</b></div></section>", &[[0.0, 0.0, 300.0, 35.0], [0.0, 20.0, 300.0, 15.0]]),
        ],
    );
}

/// An outside marker of no text holds the line of an item without content, of the item's font; beside a block it is nothing.
#[test]
fn an_empty_marker_holds_the_line_of_an_empty_item() {
    check(
        "empty-markers",
        "body{margin:0;font:16px Arial}section{display:flow-root;width:200px;border-top:1px solid}li{margin-left:30px;list-style:none}ul,ol{margin:0;padding:0}p{margin:3px 0}f{float:left}u{position:absolute}.e::marker{content:''}.b::marker{content:'';font-size:40px}.c::marker{content:'x';font-size:40px}.n::marker{content:none}",
        &[
        ("<section><li id=a class=e></li></section>", &[[30.0, 1.0, 170.0, 18.0]]),
        ("<section><li id=a class=e>a</li></section>", &[[30.0, 1.0, 170.0, 18.0]]),
        ("<section><li id=a class=e><div id=b>a</div></li></section>", &[[30.0, 1.0, 170.0, 18.0], [30.0, 1.0, 170.0, 18.0]]),
        ("<section><li id=a class=e><div id=b></div></li></section>", &[[30.0, 1.0, 170.0, 0.0], [30.0, 1.0, 170.0, 0.0]]),
        ("<section><li id=a class=e><div id=b style='height:5px'></div></li></section>", &[[30.0, 1.0, 170.0, 5.0], [30.0, 1.0, 170.0, 5.0]]),
        ("<section><li id=a class=e><p id=b>a</p></li></section>", &[[30.0, 4.0, 170.0, 18.0], [30.0, 4.0, 170.0, 18.0]]),
        ("<section><li id=a class=e><ul id=b><li id=c class=e>a</li></ul></li></section>", &[[30.0, 1.0, 170.0, 18.0], [30.0, 1.0, 170.0, 18.0], [60.0, 1.0, 140.0, 18.0]]),
        ("<section><li id=a class=e><div id=b style='display:flex'>a</div></li></section>", &[[30.0, 1.0, 170.0, 18.0], [30.0, 1.0, 170.0, 18.0]]),
        ("<section><li id=a class=e><img id=b style='display:block;width:9px;height:9px'></li></section>", &[[30.0, 1.0, 170.0, 9.0], [30.0, 1.0, 9.0, 9.0]]),
        ("<section><li id=a class=e><f id=b>a</f></li></section>", &[[30.0, 1.0, 170.0, 18.0], [30.0, 1.0, 8.906, 18.0]]),
        ("<section><li id=a class=e><b id=b></b></li></section>", &[[30.0, 1.0, 170.0, 18.0], [30.0, 1.0, 0.0, 17.0]]),
        ("<section><li id=a class=b></li></section>", &[[30.0, 1.0, 170.0, 18.0]]),
        ("<section><li id=a class=b>a</li></section>", &[[30.0, 1.0, 170.0, 18.0]]),
        ("<section><li id=a class=b><div id=b>a</div></li></section>", &[[30.0, 1.0, 170.0, 18.0], [30.0, 1.0, 170.0, 18.0]]),
        ("<section><li id=a class=b><f id=b>a</f></li></section>", &[[30.0, 1.0, 170.0, 18.0], [30.0, 1.0, 8.906, 18.0]]),
        ("<section><li id=a class=b><b id=b></b></li></section>", &[[30.0, 1.0, 170.0, 18.0], [30.0, 1.0, 0.0, 17.0]]),
        ("<section><li id=a class=c></li></section>", &[[30.0, 1.0, 170.0, 40.0]]),
        ("<section><li id=a class=c>a</li></section>", &[[30.0, 1.0, 170.0, 40.0]]),
        ("<section><li id=a class=c><div id=b>a</div></li></section>", &[[30.0, 1.0, 170.0, 40.0], [30.0, 23.0, 170.0, 18.0]]),
        ("<section><li id=a class=c><p id=b>a</p></li></section>", &[[30.0, 4.0, 170.0, 40.0], [30.0, 26.0, 170.0, 18.0]]),
        ("<section><li id=a class=c><div id=b style='display:flex'>a</div></li></section>", &[[30.0, 1.0, 170.0, 40.0], [30.0, 23.0, 170.0, 18.0]]),
        ("<section><li id=a class=c><f id=b>a</f></li></section>", &[[30.0, 1.0, 170.0, 40.0], [30.0, 23.0, 8.906, 18.0]]),
        ("<section><li id=a class=c><b id=b></b></li></section>", &[[30.0, 1.0, 170.0, 40.0], [30.0, 23.0, 0.0, 17.0]]),
        ("<section><li id=a style=list-style-type:''></li></section>", &[[30.0, 1.0, 170.0, 18.0]]),
        ("<section><li id=a class=e style='overflow:hidden'></li></section>", &[[30.0, 1.0, 170.0, 18.0]]),
        ("<section><li id=a class=e style='line-height:0'></li></section>", &[[30.0, 1.0, 170.0, 0.0]]),
        ("<section><li id=a class=e style='list-style-position:inside'></li></section>", &[[30.0, 1.0, 170.0, 0.0]]),
        ("<section><li id=a class=n></li></section>", &[[30.0, 1.0, 170.0, 0.0]]),
        ("<section><li id=a class=e style='padding:3px'><f id=b>a</f></li></section>", &[[30.0, 1.0, 170.0, 24.0], [33.0, 4.0, 8.906, 18.0]]),
        ("<section><li id=a class=e style='height:5px'></li></section>", &[[30.0, 1.0, 170.0, 5.0]]),
        ("<section><li id=a class=e><u id=b>a</u></li></section>", &[[30.0, 1.0, 170.0, 18.0], [30.0, 1.0, 8.906, 18.0]]),
        ("<section><li id=a class=e> <f id=b>a</f> </li></section>", &[[30.0, 1.0, 170.0, 18.0], [30.0, 1.0, 8.906, 18.0]]),
        ("<section><li id=a class=e><b id=b></b><div id=c>a</div></li></section>", &[[30.0, 1.0, 170.0, 18.0], [30.0, 1.0, 0.0, 0.0], [30.0, 1.0, 170.0, 18.0]]),
        ("<section><li id=a class=e><f id=b>a</f><div id=c>a</div></li></section>", &[[30.0, 1.0, 170.0, 18.0], [30.0, 1.0, 8.906, 18.0], [30.0, 1.0, 170.0, 18.0]]),
        ],
    );
}

/// A float in a right-to-left line is on it when it fits beside what is before it, wherever that is on the line.
#[test]
fn a_float_fits_beside_what_is_before_it_right_to_left() {
    check(
        "turned-floats",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:200px;border-top:1px solid;direction:rtl}f{float:left;height:20px}s{text-decoration:none}.p{padding:0 5px}i{display:inline-block;width:20px;height:9px}",
        &[
        ("<section>aaa bbb ccc ddd eee <f id=a style='width:5px'></f>fff ggg</section>", &[[0.0, 1.0, 5.0, 20.0]]),
        ("<section>aaa bbb ccc ddd eee <f id=a style='width:40px'></f>fff ggg</section>", &[[0.0, 1.0, 40.0, 20.0]]),
        ("<section>aaa bbb ccc <f id=a style='width:60px'></f>fff ggg</section>", &[[0.0, 1.0, 60.0, 20.0]]),
        ("<section>aaa bbb ccc <f id=a style='width:80px'></f>fff ggg</section>", &[[0.0, 1.0, 80.0, 20.0]]),
        ("<section>aaa bbb ccc <f id=a style='width:110px'></f>fff ggg</section>", &[[0.0, 1.0, 110.0, 20.0]]),
        ("<section>aaa bbb ccc <f id=a style='width:120px'></f>fff ggg</section>", &[[0.0, 21.0, 120.0, 20.0]]),
        ("<section>אאא בבב <f id=a style='width:60px'></f>fff ggg</section>", &[[0.0, 1.0, 60.0, 20.0]]),
        ("<section>אאא בבב <f id=a style='width:140px'></f>fff ggg</section>", &[[0.0, 1.0, 140.0, 20.0]]),
        ("<section>אאא בבב <f id=a style='width:150px'></f>fff ggg</section>", &[[0.0, 21.0, 150.0, 20.0]]),
        ("<section>aaa. <f id=a style='width:150px'></f>fff ggg</section>", &[[0.0, 1.0, 150.0, 20.0]]),
        ("<section>aaa. <f id=a style='width:165px'></f>fff ggg</section>", &[[0.0, 1.0, 165.0, 20.0]]),
        ("<section>aaa. <f id=a style='width:170px'></f>fff ggg</section>", &[[0.0, 21.0, 170.0, 20.0]]),
        ("<section>aaa bbb <s id=a>ccc <f id=b style='width:110px'></f>fff</s> ggg</section>", &[[156.094, 2.0, 43.906, 37.0], [0.0, 1.0, 110.0, 20.0]]),
        ("<section>aaa bbb <s id=a>ccc <f id=b style='width:112px'></f>fff</s> ggg</section>", &[[156.094, 2.0, 43.906, 37.0], [0.0, 1.0, 112.0, 20.0]]),
        ("<section>אאא <s id=a class=p>בבב <f id=b style='width:60px'></f>fff</s> ggg</section>", &[[84.156, 2.0, 84.375, 17.0], [0.0, 1.0, 60.0, 20.0]]),
        ("<section>אאא <s id=a class=p>בבב <f id=b style='width:120px'></f>fff</s> ggg</section>", &[[137.516, 2.0, 31.344, 37.0], [0.0, 1.0, 120.0, 20.0]]),
        ("<section>אאא <s id=a class=p>בבב <f id=b style='width:140px'></f>fff</s> ggg</section>", &[[84.156, 2.0, 84.375, 17.0], [0.0, 21.0, 140.0, 20.0]]),
        ("<section>אאא <s id=a class=p>בבב</s> <f id=b style='width:120px'></f>fff ggg</section>", &[[132.516, 2.0, 36.016, 17.0], [0.0, 1.0, 120.0, 20.0]]),
        ("<section>אאא <s id=a class=p>בבב</s> <f id=b style='width:130px'></f>fff ggg</section>", &[[132.516, 2.0, 36.016, 17.0], [0.0, 1.0, 130.0, 20.0]]),
        ("<section><s id=a class=p><f id=b style='width:180px'></f>fff</s> ggg</section>", &[[177.234, 2.0, 22.766, 17.0], [0.0, 1.0, 180.0, 20.0]]),
        ("<section><s id=a class=p><f id=b style='width:192px'></f>fff</s> ggg</section>", &[[177.234, 2.0, 22.766, 17.0], [0.0, 1.0, 192.0, 20.0]]),
        ("<section style='text-align:center'>aaa bbb ccc <f id=a style='width:80px'></f>fff ggg</section>", &[[0.0, 1.0, 80.0, 20.0]]),
        ("<section style='text-align:left'>aaa bbb ccc <f id=a style='width:80px'></f>fff ggg</section>", &[[0.0, 1.0, 80.0, 20.0]]),
        ("<section style='direction:ltr'>אאא בבב <f id=a style='width:100px'></f>fff ggg</section>", &[[0.0, 1.0, 100.0, 20.0]]),
        ("<section>aaa <i id=a></i><f id=b style='width:140px'></f>fff ggg</section>", &[[180.0, 7.0, 20.0, 9.0], [0.0, 1.0, 140.0, 20.0]]),
        ("<section>aaa bbb ccc <f id=a style='width:80px;float:right'></f>fff ggg</section>", &[[120.0, 1.0, 80.0, 20.0]]),
        ("<section>aaa bbb ccc ddd eee fff <f id=a style='width:20px'></f>ggg hhh iii</section>", &[[0.0, 1.0, 20.0, 20.0]]),
        ],
    );
}

/// Math functions: calc()'s first name, progress(), an infinite length and what is not a number.
#[test]
fn a_length_may_be_infinite_or_no_number() {
    check(
        "math",
        "body{margin:0;font:16px/20px Arial;--n:0}section{display:flow-root;width:300px;border-top:1px solid}i{display:block;height:5px;width:20px}",
        &[
        ("<section><i id=a style='width:-webkit-calc(50px + 10px)'></i><i id=b style='width:-webkit-calc(100% - 20px)'></i><i id=c style='width:calc(10px + -webkit-calc(2 * 5px))'></i><i id=d style='margin-left:-webkit-calc(50% - 10px)'></i><i id=e style='width:-moz-calc(10px + 1px)'></i></section>", &[[0.0, 1.0, 60.0, 5.0], [0.0, 6.0, 280.0, 5.0], [0.0, 11.0, 20.0, 5.0], [140.0, 16.0, 20.0, 5.0], [0.0, 21.0, 20.0, 5.0]]),
        ("<section><i id=a style='width:calc(progress(5, 0, 10) * 100px)'></i><i id=b style='width:calc(progress(1em, 0px, 32px) * 100px)'></i><i id=c style='width:calc(progress(5px, 0, 10) * 100px)'></i><i id=d style='width:calc(progress(30deg, 0deg, 90deg) * 90px)'></i><i id=e style='width:calc(10px + 90px * progress(100vw, 500px, 1500px))'></i></section>", &[[0.0, 1.0, 50.0, 5.0], [0.0, 6.0, 50.0, 5.0], [0.0, 11.0, 20.0, 5.0], [0.0, 16.0, 30.0, 5.0], [0.0, 21.0, 55.0, 5.0]]),
        ("<section><i id=a style='max-width:calc(infinity * 1px)'></i><i id=b style='padding-left:calc(-infinity * 1px)'></i><i id=c style='margin-left:min(infinity * 1px, 30px)'></i><i id=d style='width:min(100% / var(--n), 60px)'></i><i id=e style='width:calc(NaN * 1px)'></i><i id=f style='width:clamp(10px, infinity * 1px, 40px)'></i><i id=g style='width:calc(100% - infinity * 1px)'></i><i id=h style='width:min(100%, infinity * 1px)'></i><i id=i style='height:min(infinity * 1px, 12px)'></i></section>", &[[0.0, 1.0, 20.0, 5.0], [0.0, 6.0, 20.0, 5.0], [30.0, 11.0, 20.0, 5.0], [0.0, 16.0, 60.0, 5.0], [0.0, 21.0, 0.0, 5.0], [0.0, 26.0, 40.0, 5.0], [0.0, 31.0, 0.0, 5.0], [0.0, 36.0, 300.0, 5.0], [0.0, 41.0, 20.0, 12.0]]),
        ("<section><div id=a style='display:grid;gap:calc(NaN * 1px);grid-template-columns:min(infinity*1px,40px) 1fr'><i id=b></i><i id=c></i></div></section>", &[[0.0, 1.0, 300.0, 5.0], [0.0, 1.0, 20.0, 5.0], [40.0, 1.0, 20.0, 5.0]]),
        ],
    );
}

/// A <details>: its first summary first, one of its own when it has none, and what else it holds in a block of its own, one
/// item of a flex or a grid container and under what the summary's line has. Closed, that block is empty but there: the
/// margin under the summary is over it.
#[test]
fn what_a_details_holds_is_in_a_block_under_its_summary() {
    check(
        "details",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:300px;border-top:1px solid}p{margin:0}.g{display:grid;gap:10px}.f{display:flex;gap:10px}.c{flex-direction:column}.m{margin:0 0 10px}.z::after{content:'z'}.q::before{content:'b'}",
        &[
            ("<section><details id=a>text</details><p id=b>x</p></section>", &[[0.0, 1.0, 300.0, 20.0], [0.0, 21.0, 300.0, 20.0]]),
            ("<section><details id=a open>text</details><p id=b>x</p></section>", &[[0.0, 1.0, 300.0, 40.0], [0.0, 41.0, 300.0, 20.0]]),
            ("<section><details id=a open></details><p id=b>x</p></section>", &[[0.0, 1.0, 300.0, 20.0], [0.0, 21.0, 300.0, 20.0]]),
            ("<section><details id=a open><p id=b style='margin:16px 0'>text</p></details></section>", &[[0.0, 1.0, 300.0, 56.0], [0.0, 37.0, 300.0, 20.0]]),
            ("<section><details id=a open style='font-size:30px;line-height:1'><b id=b>text</b></details></section>", &[[0.0, 1.0, 300.0, 60.0], [0.0, 29.0, 53.359, 33.0]]),
            ("<section><details id=a open style='padding:10px;text-indent:20px;text-align:center'><b id=b>text</b></details></section>", &[[0.0, 1.0, 300.0, 60.0], [145.766, 32.0, 28.453, 17.0]]),
            ("<section style='width:40px'><details id=a open><b id=b>text</b></details></section>", &[[0.0, 1.0, 40.0, 60.0], [0.0, 42.0, 28.453, 17.0]]),
            ("<section><details id=a style='float:left'></details><b id=b>a</b></section>", &[[0.0, 1.0, 65.844, 20.0], [65.844, 2.0, 8.906, 17.0]]),
            ("<section><details id=a open><div id=b><summary id=c>ab</summary></div></details></section>", &[[0.0, 1.0, 300.0, 40.0], [0.0, 21.0, 300.0, 20.0], [0.0, 21.0, 300.0, 20.0]]),
            ("<section><details id=a open style='direction:rtl;text-indent:30px'><b id=b>text</b></details></section>", &[[0.0, 1.0, 300.0, 40.0], [241.547, 22.0, 28.453, 17.0]]),
            ("<section><details id=a class=q open><b id=b>text</b></details></section>", &[[0.0, 1.0, 300.0, 60.0], [0.0, 42.0, 28.453, 17.0]]),
            ("<section><details id=a open style='display:contents'>y <b id=b>z</b></details><p id=c>a</p></section>", &[[0.0, 0.0, 0.0, 0.0], [12.453, 22.0, 8.0, 17.0], [0.0, 41.0, 300.0, 20.0]]),
            ("<section><details id=a open style='writing-mode:vertical-rl'><p id=b>text</p></details><p id=c>x</p></section>", &[[0.0, 1.0, 40.0, 65.844], [0.0, 1.0, 20.0, 65.844], [0.0, 66.844, 300.0, 20.0]]),
            ("<section><details id=a open><p id=b>x</p><summary id=c>ab</summary><p id=d>y</p><summary id=e>cd</summary></details></section>", &[[0.0, 1.0, 300.0, 80.0], [0.0, 1.0, 300.0, 20.0], [0.0, 21.0, 300.0, 20.0], [0.0, 41.0, 300.0, 20.0], [0.0, 61.0, 300.0, 20.0]]),
            ("<section><details id=a open><i id=b style='float:left'>x</i><summary id=c>ab</summary><p id=d>y</p></details></section>", &[[0.0, 1.0, 300.0, 40.0], [0.0, 1.0, 300.0, 20.0], [0.0, 21.0, 8.0, 20.0], [0.0, 21.0, 300.0, 20.0]]),
            ("<section><details id=a><summary id=b class=m>ab</summary>text</details><p id=c>x</p></section>", &[[0.0, 1.0, 300.0, 30.0], [0.0, 1.0, 300.0, 20.0], [0.0, 31.0, 300.0, 20.0]]),
            ("<section><details id=a><summary id=b class=m>ab</summary>text</details><p id=c style='margin:30px 0'>x</p></section>", &[[0.0, 1.0, 300.0, 30.0], [0.0, 1.0, 300.0, 20.0], [0.0, 61.0, 300.0, 20.0]]),
            ("<section><details id=a style='margin:20px 0'><summary id=b class=m>ab</summary>text</details><p id=c>x</p></section>", &[[0.0, 21.0, 300.0, 30.0], [0.0, 21.0, 300.0, 20.0], [0.0, 71.0, 300.0, 20.0]]),
            ("<section><details id=a><summary id=b class=m>ab</summary></details><p id=c>x</p></section>", &[[0.0, 1.0, 300.0, 30.0], [0.0, 1.0, 300.0, 20.0], [0.0, 31.0, 300.0, 20.0]]),
            ("<section><details id=a open><summary id=b class=m>ab</summary></details><p id=c style='margin:30px 0'>x</p></section>", &[[0.0, 1.0, 300.0, 20.0], [0.0, 1.0, 300.0, 20.0], [0.0, 51.0, 300.0, 20.0]]),
            ("<section><details id=a open><summary id=b class=m>ab</summary><p id=c style='margin:15px 0'>y</p></details><p id=d>x</p></section>", &[[0.0, 1.0, 300.0, 55.0], [0.0, 1.0, 300.0, 20.0], [0.0, 36.0, 300.0, 20.0], [0.0, 71.0, 300.0, 20.0]]),
            ("<section><details id=a style='display:inline'><summary id=b class=m>ab</summary>text</details><p id=c>x</p></section>", &[[0.0, 1.0, 300.0, 30.0], [0.0, 1.0, 300.0, 20.0], [0.0, 31.0, 300.0, 20.0]]),
            ("<section><details id=a><summary id=b style='margin:-5px 0'>ab</summary>text</details><p id=c>x</p></section>", &[[0.0, -4.0, 300.0, 15.0], [0.0, -4.0, 300.0, 20.0], [0.0, 11.0, 300.0, 20.0]]),
            ("<section><details id=a><summary id=b style='margin:10px 0'>ab</summary></details><details id=c><summary id=d style='margin:10px 0'>ab</summary></details><p id=e>x</p></section>", &[[0.0, 11.0, 300.0, 30.0], [0.0, 11.0, 300.0, 20.0], [0.0, 51.0, 300.0, 30.0], [0.0, 51.0, 300.0, 20.0], [0.0, 81.0, 300.0, 20.0]]),
            ("<section><details id=a class=z><summary id=b class=m>ab</summary>text</details><p id=c>x</p></section>", &[[0.0, 1.0, 300.0, 50.0], [0.0, 1.0, 300.0, 20.0], [0.0, 51.0, 300.0, 20.0]]),
            ("<section><details id=a class=z open><summary id=b class=m>ab</summary>text</details><p id=c>x</p></section>", &[[0.0, 1.0, 300.0, 70.0], [0.0, 1.0, 300.0, 20.0], [0.0, 71.0, 300.0, 20.0]]),
            ("<section><details id=a open><summary id=b style='display:inline-block'>ab</summary> y <b id=c>z</b></details></section>", &[[0.0, 1.0, 300.0, 40.0], [0.0, 1.0, 17.797, 20.0], [12.453, 22.0, 8.0, 17.0]]),
            ("<section><details id=a open><summary id=b style='display:inline'>ab</summary> y <b id=c>z</b></details></section>", &[[0.0, 1.0, 300.0, 40.0], [0.0, 2.0, 17.797, 17.0], [12.453, 22.0, 8.0, 17.0]]),
            ("<section><details id=a open><summary id=b style='float:left'>ab</summary> y <b id=c>z</b></details></section>", &[[0.0, 1.0, 300.0, 20.0], [0.0, 1.0, 34.734, 20.0], [47.188, 2.0, 8.0, 17.0]]),
            ("<section><details id=a open style='display:inline'><summary id=b>ab</summary> y <b id=c>z</b></details> <b id=d>k</b></section>", &[[0.0, 1.0, 300.0, 40.0], [0.0, 1.0, 300.0, 20.0], [12.453, 22.0, 8.0, 17.0], [0.0, 42.0, 8.906, 17.0]]),
            ("<section><details id=a class=g><summary id=b>ab</summary>text</details></section>", &[[0.0, 1.0, 300.0, 30.0], [0.0, 1.0, 300.0, 20.0]]),
            ("<section><details id=a class='f c'><summary id=b>ab</summary>text</details></section>", &[[0.0, 1.0, 300.0, 30.0], [0.0, 1.0, 300.0, 20.0]]),
            ("<section><details id=a class=g open><summary id=b>ab</summary></details></section>", &[[0.0, 1.0, 300.0, 30.0], [0.0, 1.0, 300.0, 20.0]]),
            ("<section><details id=a class='f c' open><summary id=b>ab</summary><p id=c>text</p><p id=d>text</p></details></section>", &[[0.0, 1.0, 300.0, 70.0], [0.0, 1.0, 300.0, 20.0], [0.0, 31.0, 300.0, 20.0], [0.0, 51.0, 300.0, 20.0]]),
            ("<section><details id=a class='f c' open><summary id=b>ab</summary>one <b id=c>two</b> three<p id=d style='margin:5px'>text</p><p id=e>text</p></details></section>", &[[0.0, 1.0, 300.0, 100.0], [0.0, 1.0, 300.0, 20.0], [31.141, 32.0, 27.547, 17.0], [5.0, 56.0, 290.0, 20.0], [0.0, 81.0, 300.0, 20.0]]),
            ("<section><details id=a class=g open style='grid-template-columns:100px 1fr'><summary id=b>ab</summary>one <b id=c>two</b> three<p id=d style='margin:5px'>text</p><p id=e>text</p></details></section>", &[[0.0, 1.0, 300.0, 70.0], [0.0, 1.0, 100.0, 70.0], [141.141, 2.0, 27.547, 17.0], [115.0, 26.0, 180.0, 20.0], [110.0, 51.0, 190.0, 20.0]]),
            ("<section><details id=a class=f open><summary id=b style='flex:1'>ab</summary><p id=c style='flex:1'>x</p><p id=d>y</p></details></section>", &[[0.0, 1.0, 300.0, 40.0], [0.0, 1.0, 282.0, 40.0], [292.0, 1.0, 8.0, 20.0], [292.0, 21.0, 8.0, 20.0]]),
            ("<section><details id=a class=f open><b id=b>text</b></details></section>", &[[0.0, 1.0, 300.0, 20.0], [75.844, 2.0, 28.453, 17.0]]),
            ("<section><details id=a open style='display:inline-flex'><summary id=b>ab</summary><p id=c>text</p></details><p id=d>x</p></section>", &[[0.0, 1.0, 60.531, 20.0], [0.0, 1.0, 34.734, 20.0], [34.734, 1.0, 25.797, 20.0], [0.0, 21.0, 300.0, 20.0]]),
        ],
    );
}

/// A time field's clock is 1.05em and 2 px, a date field's calendar 1em, with their padding and the fields', all zoomed. Their
/// parts are those of the system's language: told for English with AM and PM, by Chromium 152, and for French with 24
/// hours, by Edge 159 on Windows, whose clock is 1.2em less 2 px: only the sizes where both clocks come to the same.
#[test]
fn date_and_time_fields_are_zoomed() {
    let (language, date, time) = lilyframe_compiler::dates::platform_formats();
    match (language.as_str(), date.as_str(), time.as_str()) {
        ("en", ..) if time.contains('t') => {}
        ("fr", "dd/MM/yyyy", "HH:mm") => {
            check(
                "dates-fr",
                "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:900px;border-top:1px solid}input{vertical-align:top}",
                &[
                    ("<section><input id=a type=time></section>", &[[0.0, 1.0, 74.0, 24.0]]),
                    ("<section><input id=a type=time style='zoom:.5'></section>", &[[0.0, 1.0, 39.5, 12.0]]),
                    ("<section><input id=a type=date></section>", &[[0.0, 1.0, 116.328, 21.328]]),
                    ("<section><input id=a type=date style='font-size:20px'></section>", &[[0.0, 1.0, 167.0, 29.0]]),
                    ("<section><input id=a type=date style='zoom:2'></section>", &[[0.0, 1.0, 226.656, 44.0]]),
                    ("<section><input id=a type=datetime-local style='padding:5px;zoom:3'></section>", &[[0.0, 1.0, 500.0, 95.0]]),
                ],
            );
            return;
        }
        _ => {
            println!("not checked, no sizes told for {language}, {date}, {time}");
            return;
        }
    }
    check(
        "dates",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:900px;border-top:1px solid}input{vertical-align:top}",
        &[
            ("<section><input id=a type=time></section>", &[[0.0, 1.0, 104.0, 24.0]]),
            ("<section><input id=a type=time style='font-size:10px'></section>", &[[0.0, 1.0, 84.5, 20.5]]),
            ("<section><input id=a type=time style='font-size:20px'></section>", &[[0.0, 1.0, 143.0, 31.0]]),
            ("<section><input id=a type=time style='font-size:40px;line-height:1'></section>", &[[0.0, 1.0, 260.0, 52.0]]),
            ("<section><input id=a type=time style='zoom:2'></section>", &[[0.0, 1.0, 201.0, 48.0]]),
            ("<section><input id=a type=time style='zoom:.5'></section>", &[[0.0, 1.0, 55.5, 12.0]]),
            ("<section><input id=a type=time style='zoom:2;writing-mode:vertical-rl'></section>", &[[0.0, 1.0, 48.0, 201.0]]),
            ("<section><input id=a type=date style='font-size:20px'></section>", &[[0.0, 1.0, 180.0, 30.0]]),
            ("<section><input id=a type=date style='zoom:2'></section>", &[[0.0, 1.0, 243.656, 43.0]]),
            ("<section><input id=a type=datetime-local style='padding:5px;zoom:3'></section>", &[[0.0, 1.0, 636.0, 94.0]]),
        ],
    );
}

/// An input's button in the theme's look has its font's own lines, whatever its line-height; one whose border or background
/// is the page's, and a <button>, have those they are given.
#[test]
fn an_input_button_of_the_theme_has_its_fonts_lines() {
    // (Times is Times New Roman on Windows: Edge 159 gives its button 40 there.)
    let times = if cfg!(windows) { 40.0 } else { 42.0 };
    check(
        "input-buttons",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:300px;border-top:1px solid}input,button{line-height:40px}",
        &[
            ("<section><input id=a type=submit value='ab cd'></section>", &[[0.0, 1.0, 48.609, 21.0]]),
            ("<section><input id=a type=reset></section>", &[[0.0, 1.0, 50.828, 21.0]]),
            ("<section><input id=a type=button></section>", &[[0.0, 1.0, 16.0, 21.0]]),
            ("<section><button id=a>ab cd</button></section>", &[[0.0, 1.0, 48.609, 46.0]]),
            ("<section><input id=a type=submit value='ab cd' style='appearance:none'></section>", &[[0.0, 1.0, 48.609, 46.0]]),
            ("<section><input id=a type=submit value='ab cd' style='appearance:button'></section>", &[[0.0, 1.0, 48.609, 46.0]]),
            ("<section><input id=a type=submit value='ab cd' style='background:none'></section>", &[[0.0, 1.0, 48.609, 46.0]]),
            ("<section><input id=a type=submit value='ab cd' style='border:2px outset buttonborder'></section>", &[[0.0, 1.0, 48.609, 46.0]]),
            ("<section><input id=a type=submit value='ab cd' style='border-radius:4px'></section>", &[[0.0, 1.0, 48.609, 46.0]]),
            ("<section><input id=a type=submit value='ab cd' style='padding:0;color:red;box-shadow:0 0 1px red'></section>", &[[0.0, 2.0, 36.609, 19.0]]),
            ("<section><input id=a type=submit value='ab cd' style='font:inherit'></section>", &[[0.0, 1.0, 55.141, 24.0]]),
            ("<section><input id=a type=submit value='ab cd' style='font:30px/1 Times'></section>", &[[0.0, 1.0, 80.141, times]]),
            ("<section><input id=a type=submit value='ab cd' style='line-height:5px'></section>", &[[0.0, 1.0, 48.609, 21.0]]),
            ("<section><input id=a type=submit value='ab cd' style='zoom:2'></section>", &[[0.0, 1.0, 97.219, 43.0]]),
            ("<section><input id=a type=submit value='ab cd' style='white-space:normal;width:30px'></section>", &[[0.0, 1.0, 30.0, 36.0]]),
            ("<section><b id=a style='font-size:30px'>a</b><input id=b type=submit value=ab></section>", &[[0.0, -6.0, 16.688, 33.0], [16.688, 6.0, 30.828, 21.0]]),
            ("<section style='display:flex'><input id=a type=submit value=ab><i id=b>x</i></section>", &[[0.0, 1.0, 30.828, 21.0], [30.828, 1.0, 8.0, 21.0]]),
        ],
    );
}

/// A block's content is aligned in it from its start when it is higher, but where `align-content` says `unsafe`.
#[test]
fn an_unsafe_content_goes_over_its_blocks_start() {
    check(
        "unsafe-content",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:300px;border-top:1px solid;padding:60px 0}.t{height:10px}.f{float:right;height:20px;width:30px}.i{margin-top:10px}",
        &[
            ("<section><div id=a class=t style='align-content:unsafe center'><div id=b class=f></div><div id=c class=i></div><div id=d class=i><div id=e class=f></div><b id=f>x</b></div></div></section>", &[[0.0, 61.0, 300.0, 10.0], [270.0, 51.0, 30.0, 20.0], [0.0, 61.0, 300.0, 0.0], [0.0, 61.0, 300.0, 20.0], [240.0, 61.0, 30.0, 20.0], [0.0, 62.0, 8.906, 17.0]]),
            ("<section><div id=a class=t style='align-content:unsafe end'><div id=b class=f></div><div id=c class=i></div><div id=d class=i><div id=e class=f></div><b id=f>x</b></div></div></section>", &[[0.0, 61.0, 300.0, 10.0], [270.0, 41.0, 30.0, 20.0], [0.0, 51.0, 300.0, 0.0], [0.0, 51.0, 300.0, 20.0], [240.0, 51.0, 30.0, 20.0], [0.0, 52.0, 8.906, 17.0]]),
            ("<section><div id=a class=t style='align-content:center'><div id=b class=i>x</div></div></section>", &[[0.0, 61.0, 300.0, 10.0], [0.0, 71.0, 300.0, 20.0]]),
            ("<section><div id=a class=t style='align-content:safe end'><div id=b class=i>x</div></div></section>", &[[0.0, 61.0, 300.0, 10.0], [0.0, 71.0, 300.0, 20.0]]),
            ("<section><div id=a class=t style='align-content:unsafe start'><div id=b class=i>x</div></div></section>", &[[0.0, 61.0, 300.0, 10.0], [0.0, 71.0, 300.0, 20.0]]),
            ("<section><div id=a class=t style='align-content:unsafe end'><p id=b style='margin:10px 0'>x</p></div></section>", &[[0.0, 61.0, 300.0, 10.0], [0.0, 41.0, 300.0, 20.0]]),
            ("<section><div id=a class=t style='align-content:unsafe center'>a<br><b id=b>b</b></div></section>", &[[0.0, 61.0, 300.0, 10.0], [0.0, 67.0, 9.781, 17.0]]),
            ("<section><div id=a class=t style='align-content:unsafe end;overflow:hidden'><b id=b>x</b><br>y</div></section>", &[[0.0, 61.0, 300.0, 10.0], [0.0, 32.0, 8.906, 17.0]]),
            ("<section><div id=a class=t style='align-content:unsafe end;display:inline-block'><b id=b>x</b><br>y</div><i id=c>z</i></section>", &[[0.0, 71.0, 8.906, 10.0], [0.0, 42.0, 8.906, 17.0], [8.906, 62.0, 8.0, 17.0]]),
            ("<section><div id=a class=t style='align-content:unsafe end;height:auto;max-height:10px;padding:5px;border:1px solid'><b id=b>x</b><br>y</div></section>", &[[0.0, 61.0, 300.0, 22.0], [6.0, 38.0, 8.906, 17.0]]),
            ("<section><div id=a class=t style='align-content:unsafe end;writing-mode:vertical-rl;height:auto;width:10px'><b id=b>x</b><br>y</div></section>", &[[0.0, 61.0, 10.0, 8.906], [22.0, 61.0, 17.0, 8.906]]),
            ("<section><div id=a class=t style='align-content:unsafe end'><i id=b style='position:absolute'>q</i><b id=c>y</b><br><i id=d style='position:absolute'>q</i></div></section>", &[[0.0, 61.0, 300.0, 10.0], [0.0, 51.0, 8.906, 20.0], [0.0, 52.0, 8.906, 17.0], [0.0, 71.0, 8.906, 20.0]]),
            ("<section><div id=a class=t style='align-content:unsafe end;height:60px'><b id=b>y</b></div></section>", &[[0.0, 61.0, 300.0, 60.0], [0.0, 102.0, 8.906, 17.0]]),
            ("<section><div id=a class=t style='align-content:unsafe end;display:flex;flex-wrap:wrap'><p id=b>y</p></div></section>", &[[0.0, 61.0, 300.0, 10.0], [0.0, 35.0, 8.0, 20.0]]),
            ("<section><div id=a class=t style='align-content:unsafe end;display:grid'><p id=b style='margin:0'>y</p></div></section>", &[[0.0, 61.0, 300.0, 10.0], [0.0, 51.0, 300.0, 20.0]]),
        ],
    );
}

/// `revert` rolls the page's rules back to the browser's, HTML's presentational attributes with them; `revert-layer` stops
/// at these.
#[test]
fn revert_goes_past_the_presentational_attributes() {
    check(
        "revert-hints",
        "body{margin:0;font:16px/20px Arial}section{display:flow-root;width:300px}@layer a{.la{width:revert}.ll{width:revert-layer}.lh{width:30px}}.r{width:revert}.s{width:revert-layer}.r.t{width:40px}.i{width:revert!important}.al{all:revert}.all{all:revert-layer}table{border-spacing:0}td{padding:0}.l2{width:20px}@layer a{.l3{width:20px;width:revert-layer}}",
        &[
            ("<section><table id=a width=100><td id=b>ab</table></section>", &[[0.0, 0.0, 100.0, 20.0], [0.0, 0.0, 100.0, 20.0]]),
            ("<section><table id=a width=100 style='width:revert'><td id=b>ab</table></section>", &[[0.0, 0.0, 17.797, 20.0], [0.0, 0.0, 17.797, 20.0]]),
            ("<section><table id=a width=100 style='width:revert-layer'><td id=b>ab</table></section>", &[[0.0, 0.0, 100.0, 20.0], [0.0, 0.0, 100.0, 20.0]]),
            ("<section><table id=a width=100 class=r><td id=b>ab</table></section>", &[[0.0, 0.0, 17.797, 20.0], [0.0, 0.0, 17.797, 20.0]]),
            ("<section><table id=a width=100 class=la><td id=b>ab</table></section>", &[[0.0, 0.0, 17.797, 20.0], [0.0, 0.0, 17.797, 20.0]]),
            ("<section><table id=a width=100 class=ll><td id=b>ab</table></section>", &[[0.0, 0.0, 100.0, 20.0], [0.0, 0.0, 100.0, 20.0]]),
            ("<section><table id=a width=100 class='r t'><td id=b>ab</table></section>", &[[0.0, 0.0, 40.0, 20.0], [0.0, 0.0, 40.0, 20.0]]),
            ("<section><table id=a width=100 class=i style='width:50px'><td id=b>ab</table></section>", &[[0.0, 0.0, 17.797, 20.0], [0.0, 0.0, 17.797, 20.0]]),
            ("<section><table id=a width=100 class=al><td id=b>ab</table></section>", &[[0.0, 0.0, 21.797, 24.0], [2.0, 2.0, 17.797, 20.0]]),
            ("<section><table id=a width=100 class=all><td id=b>ab</table></section>", &[[0.0, 0.0, 100.0, 24.0], [2.0, 2.0, 96.0, 20.0]]),
            ("<section><table id=a width=100 class='lh r'><td id=b>ab</table></section>", &[[0.0, 0.0, 17.797, 20.0], [0.0, 0.0, 17.797, 20.0]]),
            ("<section><table id=a><td id=b height=50 style='height:revert'>ab</table></section>", &[[0.0, 0.0, 17.797, 20.0], [0.0, 0.0, 17.797, 20.0]]),
            ("<section><table id=a><td id=b height=50 style='height:revert-layer'>ab</table></section>", &[[0.0, 0.0, 17.797, 50.0], [0.0, 0.0, 17.797, 50.0]]),
            ("<section><p id=a align=right style='text-align:revert;margin:0'><b id=b>ab</b></p></section>", &[[0.0, 0.0, 300.0, 20.0], [0.0, 1.0, 18.672, 17.0]]),
            ("<section><p id=a align=right style='text-align:revert-layer;margin:0'><b id=b>ab</b></p></section>", &[[0.0, 0.0, 300.0, 20.0], [281.328, 1.0, 18.672, 17.0]]),
            ("<section><table id=a border=5 style='border:revert'><td id=b>ab</table></section>", &[[0.0, 0.0, 19.797, 22.0], [0.0, 0.0, 19.797, 22.0]]),
            ("<section><table id=a border=5 style='border-width:revert'><td id=b>ab</table></section>", &[[0.0, 0.0, 25.797, 28.0], [3.0, 3.0, 19.797, 22.0]]),
            ("<section><iframe id=a width=44 height=33 style='width:revert;height:revert'></iframe></section>", &[[0.0, 0.0, 304.0, 154.0]]),
            ("<section><iframe id=a width=44 height=33 class=al></iframe></section>", &[[0.0, 0.0, 304.0, 154.0]]),
        ],
    );
}

/// On a first line that is fitted, an inline box is as high as its fitted font, that of the `::first-line` where it has one.
#[test]
fn an_inline_box_is_fitted_on_the_first_line() {
    let found = |style: &str, content: &str| boxes("fitted-first", &format!("body{{margin:0;font:16px/20px Arial}}section{{display:flow-root;width:200px;text-fit:grow per-line-all;border-top:1px solid}}section::first-line{{color:gray}}b{{font-weight:normal}}{style}"), content);
    // (Chromium 152 fits to a 64th of a pixel of the text's size, this to the line's width: a third of a pixel over a font six
    // times as large.)
    let near = |found: Vec<[f64; 4]>, told: &[[f64; 4]]| {
        let same = found.len() == told.len() && found.iter().flatten().zip(told.iter().flatten()).all(|(found, told)| (found - told).abs() < 0.4);
        assert!(same, "found {found:?}, told {told:?}");
    };
    near(found("", "<section>ab<b id=a>cd</b></section>"), &[[102.563, -38.0, 97.422, 97.953]]);
    near(
        found("", "<section>ab<b id=a style='border:1px solid'>c<u id=b>d</u></b></section>"),
        &[[101.531, -39.0, 98.453, 98.984], [148.172, -38.0, 50.813, 96.984]],
    );
    near(
        found("section::first-line{font-size:8px}", "<section style='line-height:normal'>ab<b id=a>cd</b></section>"),
        &[[102.609, 86.641, 97.375, 103.672]],
    );
}

/// A combined text (`text-combine-upright`) is a letter of its line: no break beside it but where one is between letters.
#[test]
fn a_combined_text_is_a_letter_among_the_others() {
    check(
        "combined",
        "body{margin:0;font:16px/20px Arial}section{writing-mode:vertical-rl;height:48px;border-top:1px solid}s{text-decoration:none;text-combine-upright:all}u{text-decoration:none}",
        &[
            ("<section>XXXXX<s id=a>12</s>XXXXX</section>", &[[2.0, 54.359, 17.0, 16.0]]),
            ("<section>XXXXX<s id=a>1 2</s><u id=b>XXXXX</u></section>", &[[2.0, 54.359, 17.0, 16.0], [2.0, 70.359, 17.0, 53.359]]),
            ("<section>ab <s id=a>12</s><u id=b>cd</u></section>", &[[2.0, 1.0, 17.0, 16.0], [2.0, 17.0, 17.0, 16.906]]),
            ("<section><s id=a>12</s><u id=b>abcdefg</u></section>", &[[2.0, 1.0, 17.0, 16.0], [2.0, 17.0, 17.0, 56.938]]),
        ],
    );
}

/// A caption's sides, its margins and its size are those of its table's writing mode: as long as a vertical table when it
/// has no height, its automatic margins above and below it (Chromium 152).
#[test]
fn a_caption_is_laid_out_in_its_table_s_writing_mode() {
    check(
        "cv",
        "body{margin:0;font:16px/20px Arial} section{height:200px;margin:0 0 10px} table{border-spacing:0;writing-mode:vertical-lr} td{padding:0} caption{height:auto} .r{writing-mode:vertical-rl}.d{width:30px;height:120px}",
        &[
            ("<section><table id=a><caption id=b style='width:20px'></caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 50.0, 120.0], [0.0, 0.0, 20.0, 120.0], [20.0, 0.0, 30.0, 120.0], [20.0, 0.0, 30.0, 120.0], [20.0, 0.0, 30.0, 120.0]]),
            ("<section><table id=a><caption id=b style='width:20px;height:50px'></caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 50.0, 120.0], [0.0, 0.0, 20.0, 50.0], [20.0, 0.0, 30.0, 120.0], [20.0, 0.0, 30.0, 120.0], [20.0, 0.0, 30.0, 120.0]]),
            ("<section><table id=a class=r><caption id=b style='width:20px;height:50px;margin:auto 0'></caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 50.0, 120.0], [30.0, 35.0, 20.0, 50.0], [0.0, 0.0, 30.0, 120.0], [0.0, 0.0, 30.0, 120.0], [0.0, 0.0, 30.0, 120.0]]),
            ("<section><table id=a><caption id=b style='width:20px;margin:10px 5px 15px 3px'></caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 58.0, 120.0], [3.0, 10.0, 20.0, 95.0], [28.0, 0.0, 30.0, 120.0], [28.0, 0.0, 30.0, 120.0], [28.0, 0.0, 30.0, 120.0]]),
            ("<section><table id=a class=r><caption id=b style='width:20px;margin:10px 5px 15px 3px;caption-side:bottom'></caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 58.0, 120.0], [3.0, 10.0, 20.0, 95.0], [28.0, 0.0, 30.0, 120.0], [28.0, 0.0, 30.0, 120.0], [28.0, 0.0, 30.0, 120.0]]),
            ("<section><table id=a><caption id=b style='width:20px;height:50px;margin:auto 4px 10px'></caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 58.0, 120.0], [4.0, 60.0, 20.0, 50.0], [28.0, 0.0, 30.0, 120.0], [28.0, 0.0, 30.0, 120.0], [28.0, 0.0, 30.0, 120.0]]),
            ("<section><table id=a class=r><caption id=b style='width:20px;height:150px'></caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 50.0, 150.0], [30.0, 0.0, 20.0, 150.0], [0.0, 0.0, 30.0, 150.0], [0.0, 0.0, 30.0, 150.0], [0.0, 0.0, 30.0, 120.0]]),
            ("<section><table id=a><caption id=b style='width:20px;margin:0 10% 0 20%'></caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 86.0, 120.0], [24.0, 0.0, 20.0, 120.0], [56.0, 0.0, 30.0, 120.0], [56.0, 0.0, 30.0, 120.0], [56.0, 0.0, 30.0, 120.0]]),
            ("<section><table id=a style='writing-mode:horizontal-tb'><caption id=b style='writing-mode:vertical-lr;height:30px;width:20px'></caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 30.0, 150.0], [0.0, 0.0, 20.0, 30.0], [0.0, 30.0, 30.0, 120.0], [0.0, 30.0, 30.0, 120.0], [0.0, 30.0, 30.0, 120.0]]),
            ("<section><table id=a style='writing-mode:horizontal-tb'><caption id=b style='writing-mode:vertical-lr;margin:0 auto 5px 3px'>ab</caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 30.0, 142.797], [3.0, 0.0, 27.0, 17.797], [0.0, 22.797, 30.0, 120.0], [0.0, 22.797, 30.0, 120.0], [0.0, 22.797, 30.0, 120.0]]),
            ("<section><table id=a><caption id=b style='writing-mode:horizontal-tb;width:20px'>ab</caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 50.0, 120.0], [0.0, 0.0, 20.0, 120.0], [20.0, 0.0, 30.0, 120.0], [20.0, 0.0, 30.0, 120.0], [20.0, 0.0, 30.0, 120.0]]),
            ("<section><table id=a style='writing-mode:vertical-rl;direction:rtl'><caption id=b style='width:20px;height:50px;margin:0 2px 10px 0'></caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 52.0, 120.0], [30.0, 60.0, 20.0, 50.0], [0.0, 0.0, 30.0, 120.0], [0.0, 0.0, 30.0, 120.0], [0.0, 0.0, 30.0, 120.0]]),
            ("<section><table id=a><caption id=b style='width:20px;height:50px;margin:100px 0 0'></caption><tr id=c><td id=d><div id=e class=d></div></table></section>", &[[0.0, 0.0, 50.0, 150.0], [0.0, 100.0, 20.0, 50.0], [20.0, 0.0, 30.0, 150.0], [20.0, 0.0, 30.0, 150.0], [20.0, 0.0, 30.0, 120.0]]),
            ("<section><table id=a><caption id=b style='width:20px;height:50px;margin:0 0 0 100px'></caption><tr id=c><td id=d><div id=e class=d style='height:60px'></div></table></section>", &[[0.0, 0.0, 150.0, 60.0], [100.0, 0.0, 20.0, 50.0], [120.0, 0.0, 30.0, 60.0], [120.0, 0.0, 30.0, 60.0], [120.0, 0.0, 30.0, 60.0]]),
        ],
    );
}

/// A list item's first line trimmed by the item or by what is around it (`text-box-trim`) does not go down for the item's
/// outside marker; one trimmed in a block of its own does (Chromium 152).
#[test]
fn a_marker_does_not_move_a_trimmed_line() {
    check(
        "tla",
        "body{margin:0;font:20px/40px Arial} section{width:300px;margin:0 0 30px;padding-left:60px} ul{list-style-type:'X';margin:0;padding:0} .t{text-box-trim:trim-both;text-box-edge:text} .s{text-box-trim:trim-start;text-box-edge:text} .e{text-box-trim:trim-end;text-box-edge:text}",
        &[
            ("<section><ul id=a class=t><li id=b class=t><ul id=c class=t><li id=d class=t>X</ul></ul></section>", &[[60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0]]),
            ("<section><ul id=a><li id=b class=t><ul id=c><li id=d>X</ul></ul></section>", &[[60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0]]),
            ("<section><ul id=a class=t><li id=b><ul id=c><li id=d>X</ul></ul></section>", &[[60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0]]),
            ("<section><ul id=a><li id=b><ul id=c class=t><li id=d class=t>X</ul></ul></section>", &[[60.0, 0.0, 300.0, 31.0], [60.0, 0.0, 300.0, 31.0], [60.0, 9.0, 300.0, 22.0], [60.0, 9.0, 300.0, 22.0]]),
            ("<section><ul id=a><li id=b><ul id=c><li id=d class=t>X</ul></ul></section>", &[[60.0, 0.0, 300.0, 31.0], [60.0, 0.0, 300.0, 31.0], [60.0, 9.0, 300.0, 22.0], [60.0, 9.0, 300.0, 22.0]]),
            ("<section><ul id=a><li id=b class=t><div id=c>X</div></ul></section>", &[[60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0]]),
            ("<section><ul id=a><li id=b><div id=c class=t>X</div></ul></section>", &[[60.0, 0.0, 300.0, 31.0], [60.0, 0.0, 300.0, 31.0], [60.0, 9.0, 300.0, 22.0]]),
            ("<section><ul id=a><li id=b class=t><div id=c class=t>X</div></ul></section>", &[[60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0]]),
            ("<section><ul id=a><li id=b class=t style='font-size:30px'><div id=c style='font-size:20px'>X</div></ul></section>", &[[60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0]]),
            ("<section><ul id=a><li id=b style='font-size:30px'><div id=c class=t style='font-size:20px'>X</div></ul></section>", &[[60.0, 0.0, 300.0, 34.0], [60.0, 0.0, 300.0, 34.0], [60.0, 12.0, 300.0, 22.0]]),
            ("<section><ul id=a><li id=b class=t style='line-height:70px'><div id=c style='line-height:40px'>X</div></ul></section>", &[[60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0]]),
            ("<section><ul id=a><li id=b class=s style='line-height:20px'><div id=c style='line-height:40px'>X</div></ul></section>", &[[60.0, 0.0, 300.0, 31.0], [60.0, 0.0, 300.0, 31.0], [60.0, 0.0, 300.0, 31.0]]),
            ("<section><ul id=a><li id=b style='line-height:60px'><div id=c class=t style='line-height:40px'>X</div></ul></section>", &[[60.0, 0.0, 300.0, 41.0], [60.0, 0.0, 300.0, 41.0], [60.0, 19.0, 300.0, 22.0]]),
            ("<section><ul id=a><li id=b class=e><div id=c>X</div></ul></section>", &[[60.0, 0.0, 300.0, 31.0], [60.0, 0.0, 300.0, 31.0], [60.0, 0.0, 300.0, 31.0]]),
            ("<section><ul id=a class=t><li id=b class=t><div id=c style='display:flex'><p id=d style='margin:0'>X</p></div></ul></section>", &[[60.0, 0.0, 300.0, 40.0], [60.0, 0.0, 300.0, 40.0], [60.0, 0.0, 300.0, 40.0], [60.0, 0.0, 13.344, 40.0]]),
            ("<section><ul id=a class=t><li id=b class=t><div id=c style='display:flex'><p id=d class=t style='margin:0'>X</p></div></ul></section>", &[[60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 13.344, 22.0]]),
            ("<section><ul id=a class=t><li id=b class=t><div id=c style='display:flex;padding-top:3px'><p id=d class=t style='margin:0'>X</p></div></ul></section>", &[[60.0, 0.0, 300.0, 25.0], [60.0, 0.0, 300.0, 25.0], [60.0, 0.0, 300.0, 25.0], [60.0, 3.0, 13.344, 22.0]]),
            ("<section><ul id=a class=t style='padding-top:2px'><li id=b style='padding-top:3px'><div id=c>X</div></ul></section>", &[[60.0, 0.0, 300.0, 36.0], [60.0, 2.0, 300.0, 34.0], [60.0, 5.0, 300.0, 31.0]]),
            ("<section><ul id=a><li id=b class=t><h id=c1 style='margin:7px 0;font-size:16px;line-height:18px'>X</h1></ul></section>", &[[60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0]]),
            ("<section><ul id=a class=t><li id=b><div id=c>X</div><li id=d style='font-size:30px'><div id=e style='font-size:20px'>X</div></ul></section>", &[[60.0, 0.0, 300.0, 65.0], [60.0, 0.0, 300.0, 31.0], [60.0, 0.0, 300.0, 31.0], [60.0, 31.0, 300.0, 34.0], [60.0, 34.0, 300.0, 31.0]]),
            ("<section><ul id=a class=t><li id=b style='font-size:30px;line-height:50px'><div id=c style='font-size:20px;line-height:22px'>X</div></ul></section>", &[[60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0]]),
            ("<section><ul id=a class=t><li id=b style='list-style-position:inside'><div id=c>X</div></ul></section>", &[[60.0, 0.0, 300.0, 62.0], [60.0, 0.0, 300.0, 62.0], [60.0, 31.0, 300.0, 31.0]]),
            ("<section><ul id=a class=t><li id=b><div id=c></div><div id=d>X</div></ul></section>", &[[60.0, 0.0, 300.0, 31.0], [60.0, 0.0, 300.0, 31.0], [60.0, 0.0, 300.0, 0.0], [60.0, 0.0, 300.0, 31.0]]),
            ("<section><ul id=a class=t><li id=b><i id=c style='float:left;width:10px;height:10px'></i><div id=d>X</div></ul></section>", &[[60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 300.0, 22.0], [60.0, 0.0, 10.0, 10.0], [60.0, 0.0, 300.0, 22.0]]),
        ],
    );
}

/// A selector's namespaces: a prefix the sheet declares, any (`*|`), none (`|`), an undeclared one (no rule), and attributes'.
#[test]
fn a_selector_names_the_namespace_of_a_type() {
    check(
        "namespaces",
        "@namespace svg url(http://www.w3.org/2000/svg);@namespace h 'http://www.w3.org/1999/xhtml'; @namespace x url('http://www.w3.org/1999/xlink'); section{width:400px;margin:0 0 5px} p{margin:0;height:5px;width:10px} *|p{height:10px} h|p{width:20px} svg|p{width:300px} |p{width:290px} q|p{width:280px} *|*.a{height:15px} h|*.a{margin-left:3px} svg|*.a{margin-left:33px} |*.a{margin-left:43px} p:not(svg|*).b{width:30px} p:not(h|*).b{width:270px} :is(h|p).c{height:25px} [*|title].d{width:40px} [|title].d{height:12px} [h|title].d{width:260px} [title|=a].e{width:50px} [*|title|=a].e{height:13px} h|p.b{width:60px} svg|svg{display:block;width:70px;height:20px} h|svg{width:250px} svg|svg svg|a{} foreignobject h|p{width:44px} foreignobject svg|p{width:240px}",
        &[
            ("<section><p id=a></p></section>", &[[8.0, 8.0, 20.0, 10.0]]),
            ("<section><p id=a class=a></p></section>", &[[11.0, 8.0, 20.0, 15.0]]),
            ("<section><p id=a class=b></p></section>", &[[8.0, 8.0, 60.0, 10.0]]),
            ("<section><p id=a class=c></p></section>", &[[8.0, 8.0, 20.0, 25.0]]),
            ("<section><p id=a class=d title=x></p></section>", &[[8.0, 8.0, 40.0, 12.0]]),
            ("<section><p id=a class=e title=a-b></p></section>", &[[8.0, 8.0, 50.0, 13.0]]),
            ("<section><svg id=a></svg></section>", &[[8.0, 8.0, 70.0, 20.0]]),
        ],
    );
}

/// The default namespace is that of a type with no prefix and of a compound with no type, but for the element that `:is()` and
/// `:not()` ask about. A `@namespace` after another rule declares nothing, and one is its own sheet's only.
#[test]
fn the_default_namespace_is_that_of_a_selector_with_no_prefix() {
    let more = "<style>@layer q; @namespace 'http://www.w3.org/2000/svg'; @media all{ p{width:1px} } @namespace h url(http://www.w3.org/1999/xhtml); h|p.b{width:2px}</style><style>*|p.g{width:60px}</style>";
    let style = "@import 'none.css'; @namespace url(http://www.w3.org/2000/svg); section{width:4px} p{width:10px} *|p{margin:0} .a{height:5px} *|*.a{width:30px} *|p.b{height:6px} *|p:not(.c).d{height:7px} *|p:is(.e){height:8px} *|p:not(p).f{height:9px} svg{width:50px} *|p:is(p).g{height:10px} *|section{margin:0 0 5px} .h1{height:11px} *|p:is(.x .h2){height:12px}";
    let rows: &[(&str, &[[f64; 4]])] = &[
        ("<section><p id=a class=a></p></section>", &[[8.0, 8.0, 30.0, 0.0]]),
        ("<section><p id=a class=b></p></section>", &[[8.0, 8.0, 984.0, 6.0]]),
        ("<section><p id=a class=d></p></section>", &[[8.0, 8.0, 984.0, 7.0]]),
        ("<section><p id=a class=e></p></section>", &[[8.0, 8.0, 984.0, 8.0]]),
        ("<section><p id=a class=f></p></section>", &[[8.0, 8.0, 984.0, 9.0]]),
        ("<section><p id=a class=g></p></section>", &[[8.0, 8.0, 60.0, 0.0]]),
        ("<section><p id=a class=h1></p></section>", &[[8.0, 8.0, 984.0, 0.0]]),
        ("<section class=x><p id=a class=h2></p></section>", &[[8.0, 8.0, 984.0, 0.0]]),
    ];
    let contents: Vec<String> = rows.iter().map(|(content, _)| format!("{more}{content}")).collect();
    let told: Vec<(&str, &[[f64; 4]])> = contents.iter().zip(rows).map(|(content, (_, boxes))| (content.as_str(), *boxes)).collect();
    check("namespace", style, &told);
}
