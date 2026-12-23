//! Boxes of small pages, each with what Chromium 152 gives them (`font: 16px/20px Arial` but where a page says otherwise).
use lilyframe_host::view::View;

/// The boxes of the page's nodes whose name is one letter (their `id`), in document order.
fn boxes(name: &str, style: &str, content: &str) -> Vec<[f64; 4]> {
    let dir = std::env::temp_dir().join(format!("lf-css2-boxes-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let picture = "<svg xmlns='http://www.w3.org/2000/svg' width='32' height='32'><rect width='32' height='32' fill='#084'/></svg>";
    std::fs::write(dir.join("sq.svg"), picture).unwrap();
    std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{style}</style>{content}")).unwrap();
    let view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 1000.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    let nodes = &view.page.nodes;
    let named = (0..nodes.len()).filter(|&node| nodes[node].name.as_deref().is_some_and(|name| name.len() == 1));
    named.filter_map(|node| view.doc.box_of(node).map(|at| [at.x, at.y, at.width, at.height])).collect()
}

/// Each content's boxes are as told, to a twentieth of a pixel.
fn check(name: &str, style: &str, contents: &[(&str, &[[f64; 4]])]) {
    let mut wrong = Vec::new();
    for (index, (content, expected)) in contents.iter().enumerate() {
        let found = boxes(&format!("{name}-{index}"), style, content);
        let same = found.len() == expected.len() && found.iter().flatten().zip(expected.iter().flatten()).all(|(found, told)| (found - told).abs() < 0.05);
        if !same {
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
