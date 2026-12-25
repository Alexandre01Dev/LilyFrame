//! Blocks in inline boxes among floats: laid out as the same blocks in the container itself.
use lilyframe_host::view::View;

/// A page's elements with an id: each one's box, in the page.
fn boxes(name: &str, content: &str) -> Vec<(String, [f64; 4])> {
    let dir = std::env::temp_dir().join(format!("lf-inline-blocks-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let style = "body{margin:0;font:16px/20px Arial}#c{display:flow-root;width:200px}.f{float:left;width:60px;height:50px}\
                 .g{float:left;width:30px;height:20px}.r{float:right}p{margin:0}.b{display:flow-root}";
    std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{style}</style><div id=c>{content}</div>")).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 600.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    // (Nothing has a box before the first layout.)
    view.resize_viewport(400.0, 600.0);
    view.reflow();
    let nodes = &view.page.nodes;
    let found = (0..nodes.len()).filter_map(|node| {
        let id = nodes[node].name.as_deref().filter(|name| name.len() == 1)?.to_string();
        let at = view.doc.box_of(node)?;
        Some((id, [at.x, at.y, at.width, at.height].map(|side| (side * 64.0).round() / 64.0)))
    });
    let found: Vec<_> = found.collect();
    assert!(!found.is_empty(), "{name}: no box");
    found
}

/// `<i float>` beside `<span><p>text</p></span>`: the text goes round the float, the block's own floats beside the others,
/// what follows the block round its floats, and a box that floats do not enter beside them. (Chromium 152 gives each of these
/// contents the same boxes with the span and without it.)
#[test]
fn a_block_in_an_inline_box_is_laid_out_among_its_container_s_floats() {
    let text = "ab cd ef gh ij kl mn op qr st uv wx";
    let cases = [
        format!("<i class=f id=f></i>@<p id=p><b id=b>{text}</b></p>/"),
        format!("@<i class=f id=f></i><p id=p><b id=b>{text}</b></p>/"),
        format!("<i class=f id=f></i>@<p id=p><b id=b>ab</b></p><p id=q><b id=d>{text}</b></p>/"),
        format!("@<p id=p><b id=b>ab</b><i class=f id=f></i></p>/<p id=q><b id=d>{text}</b></p>"),
        format!("@<p id=p><b id=b>ab</b><i class=f id=f></i></p><p id=q><b id=d>{text}</b></p>/"),
        format!("@<p id=p><i class=f id=f></i>ab</p><b id=b>{text}</b>/"),
        format!("@<p id=p><i class=f id=f></i>ab</p>/<b id=b>{text}</b>"),
        "@<i class=f id=f></i><p id=p>ab<i class=g id=g></i></p>/".into(),
        "@<i class='f r' id=f></i><p id=p>ab<i class='g r' id=g></i></p>/".into(),
        "@<i class=f id=f></i><p id=p><i class=g id=g style=margin-left:-30px></i></p>/".into(),
        "@<p id=p><i class=g id=g></i></p><i class=f id=f></i><p id=q><i class=g id=h></i></p><i class=g id=i></i>/".into(),
        format!("@<i class=f id=f></i><p id=p class=b><b id=b>{text}</b></p>/"),
        "@<i class=f id=f></i><p id=p class=b style=width:180px>ab</p>/".into(),
        "@<i class=f id=f></i><p id=p>ab</p><p id=q style=clear:left>cd</p><p id=r>ef</p>/".into(),
        "<i class=f id=f></i>@<p id=p style=clear:left;margin-top:80px>ab</p>/<p id=q>cd</p>".into(),
        format!("<i class=f id=f></i>@<p id=p style=margin:10px_0><b id=b>ab</b></p><p id=q style=margin:15px_0><b id=d>{text}</b></p>/<p id=r>ab</p>").replace('_', " "),
        format!("<i class=f id=f></i>@<p id=p>ab</p>/@<p id=q><b id=b>{text}</b></p>/"),
        format!("<i class=f id=f></i>@<div id=d>@<p id=p><b id=b>{text}</b></p>/</div>/"),
        format!("<p id=p>ab</p>@<div id=d>cd<i class=f id=f></i>@<p id=q><b id=b>{text}</b><i class=g id=g></i></p>/</div>/<b id=e>{text}</b>"),
    ];
    let mut wrong = Vec::new();
    for (index, case) in cases.iter().enumerate() {
        // (The `/` of a `</p>` stays: the marks are those before `<`, at the end, or after `>`.)
        let marked = |open: &str, close: &str| {
            let closed = case.replace("</", "\u{1}").replace('/', close).replace('\u{1}', "</");
            closed.replace('@', open)
        };
        let direct = boxes(&format!("{index}-a"), &marked("", ""));
        let inside = boxes(&format!("{index}-b"), &marked("<span>", "</span>"));
        // (Still otherwise: a float after a block of no height is under that block's own float, not beside it.)
        let left = case.contains("<i class=g id=g></i></p><i class=f id=f></i><p id=q>");
        if left == (direct == inside) {
            wrong.push(format!("{case}\n  in the container: {direct:?}\n  in inline boxes:  {inside:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
