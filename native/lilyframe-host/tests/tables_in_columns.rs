//! Boxes of tables, grids and blocks broken between columns, each with what Chromium 152 gives them.
use lilyframe_host::view::View;

/// The boxes of the elements whose `id` is one letter, in the content's order.
fn boxes(name: &str, style: &str, content: &str) -> Vec<[f64; 4]> {
    let dir = std::env::temp_dir().join(format!("lf-broken-boxes-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{style}</style>{content}")).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 1000.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    // (Nothing has a box before the first layout.)
    view.resize_viewport(1000.0, 1000.0);
    view.reflow();
    let ids = content.match_indices(" id=").map(|(at, found)| &content[at + found.len()..][..1]);
    let nodes: Vec<usize> = ids.filter_map(|id| view.page.nodes.iter().position(|node| node.name.as_deref() == Some(id))).collect();
    nodes.into_iter().filter_map(|node| view.box_shown(node)).collect()
}

/// Each content's boxes are as told, to a twentieth of a pixel.
fn check(name: &str, style: &str, contents: &[(&str, &[[f64; 4]])]) {
    let mut wrong = Vec::new();
    for (index, (content, told)) in contents.iter().enumerate() {
        let found = boxes(&format!("{name}-{index}"), style, content);
        let same = found.len() == told.len() && found.iter().flatten().zip(told.iter().flatten()).all(|(found, told)| (found - told).abs() < 0.05);
        if !same {
            wrong.push(format!("{content}\n  found {found:?}\n  told  {told:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), contents.len(), wrong.join("\n"));
}

/// Overflow does nothing to a row or a row group: what a row holds goes on in the next column.
#[test]
fn a_table_s_rows_cut_nothing_they_hold() {
    check(
        "rows",
        "body{margin:0;font:16px/20px Arial} section{width:320px;height:100px;columns:4;column-gap:0;column-fill:auto;margin:0 0 150px} .t{display:table;width:80px} .r{display:table-row} .h{height:30px}",
        &[
            (r#"<section><div id=a class=h></div><div id=b class=t><div id=c class=r style="overflow:hidden;height:170px"><div id=d>ab</div></div></div></section>"#, &[[0.0, 0.0, 80.0, 30.0], [0.0, 0.0, 160.0, 100.0], [0.0, 0.0, 160.0, 100.0], [0.0, 30.0, 80.0, 20.0]]),
            (r#"<section><div id=a class=h></div><div id=b class=t><div id=c class=r style="overflow:scroll;height:170px"><div id=d>ab</div></div></div></section>"#, &[[0.0, 0.0, 80.0, 30.0], [0.0, 0.0, 160.0, 100.0], [0.0, 0.0, 160.0, 100.0], [0.0, 30.0, 80.0, 20.0]]),
            (r#"<section><div id=a class=h></div><div id=b class=t><div id=c class=r style="overflow:scroll;height:170px"><div id=d style="display:table-cell">ab</div></div></div></section>"#, &[[0.0, 0.0, 80.0, 30.0], [0.0, 0.0, 160.0, 100.0], [0.0, 0.0, 160.0, 100.0], [0.0, 0.0, 160.0, 100.0]]),
            (r#"<section><div id=a class=h></div><div id=b class=t><div id=c style="display:table-row-group;overflow:scroll"><div id=d class=r style="height:170px"><div id=e style="display:table-cell">ab</div></div></div></div></section>"#, &[[0.0, 0.0, 80.0, 30.0], [0.0, 0.0, 160.0, 100.0], [0.0, 0.0, 160.0, 100.0], [0.0, 0.0, 160.0, 100.0], [0.0, 0.0, 160.0, 100.0]]),
        ],
    );
    check(
        "rows1",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} p{margin:0;width:20px} fieldset{margin:0;padding:0;border:2px solid;min-width:0} legend{padding:0;width:30px} .h{height:10px} table{border-spacing:0} td{padding:0}",
        &[
            (r#"<section><table id=a><tr id=b style="overflow:hidden"><td id=c><p id=d style="height:70px"></p><p id=e style="height:70px;break-inside:avoid"></p></table><p id=f class=h></p></section>"#, &[[0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 20.0, 70.0], [110.0, 70.0, 20.0, 10.0]]),
            (r#"<section><table id=a><tr id=b style="overflow:auto"><td id=c><p id=d style="height:70px"></p><p id=e style="height:70px;break-inside:avoid"></p></table><p id=f class=h></p></section>"#, &[[0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 20.0, 70.0], [110.0, 70.0, 20.0, 10.0]]),
            (r#"<section><table id=a><tr id=b style="overflow:scroll"><td id=c><p id=d style="height:70px"></p><p id=e style="height:70px;break-inside:avoid"></p></table><p id=f class=h></p></section>"#, &[[0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 20.0, 70.0], [110.0, 70.0, 20.0, 10.0]]),
        ],
    );
}

/// A fieldset's legend is not broken between columns, however high it is; what follows it is under it.
#[test]
fn a_legend_is_whole_in_columns() {
    check(
        "legend",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} p{margin:0;width:20px} .h{height:10px} fieldset{margin:0;padding:0;border:2px solid;min-width:0} legend{padding:0;width:30px}",
        &[
            (r#"<section><fieldset><legend id=a><p id=b style="height:60px"></p><p id=c style="height:60px"></p></legend><p id=d class=h></p></fieldset><p id=e class=h></p></section>"#, &[[2.0, 0.0, 30.0, 120.0], [2.0, 0.0, 20.0, 60.0], [2.0, 60.0, 20.0, 60.0], [112.0, 0.0, 20.0, 10.0], [110.0, 12.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:60px"></p><fieldset><legend id=b><p id=c style="height:60px"></p><p id=d style="height:60px"></p></legend><p id=e class=h></p></fieldset><p id=f class=h></p></section>"#, &[[0.0, 0.0, 20.0, 60.0], [112.0, 0.0, 30.0, 120.0], [112.0, 0.0, 20.0, 60.0], [112.0, 60.0, 20.0, 60.0], [222.0, 0.0, 20.0, 10.0], [220.0, 12.0, 20.0, 10.0]]),
        ],
    );
}

/// In vertical columns the edges, heights and offsets of a broken box are those along the columns.
#[test]
fn boxes_in_vertical_columns_have_their_edges_along_them() {
    check(
        "vertical",
        "body{margin:0;font:16px/20px Arial} section{writing-mode:vertical-lr;inline-size:200px;block-size:100px;columns:4;column-fill:auto;column-gap:0;margin:0 0 20px} .l{writing-mode:vertical-rl} .r{position:relative;top:-20px} .q{position:relative;left:10px} .t{transform:translateY(20px)} .u{transform:translate(20px,10px)}",
        &[
            (r#"<section><div id=a style="block-size:50px"></div><div id=b class=r style="block-size:100px"></div><div id=c style="block-size:50px"></div></section>"#, &[[0.0, 0.0, 50.0, 50.0], [0.0, -20.0, 100.0, 100.0], [50.0, 50.0, 50.0, 50.0]]),
            (r#"<section><div id=a style="block-size:50px"></div><div id=b><div id=c class=r style="block-size:100px"></div></div><div id=d style="block-size:50px"></div></section>"#, &[[0.0, 0.0, 50.0, 50.0], [0.0, 0.0, 100.0, 100.0], [0.0, -20.0, 100.0, 100.0], [50.0, 50.0, 50.0, 50.0]]),
            (r#"<section><div id=a style="block-size:50px"></div><div id=b class=q style="block-size:100px"></div><div id=c style="block-size:50px"></div></section>"#, &[[0.0, 0.0, 50.0, 50.0], [10.0, 0.0, 100.0, 100.0], [50.0, 50.0, 50.0, 50.0]]),
            (r#"<section><div id=a style="block-size:50px"></div><div id=b><div id=c class=q style="block-size:100px"></div></div><div id=d style="block-size:50px"></div></section>"#, &[[0.0, 0.0, 50.0, 50.0], [0.0, 0.0, 100.0, 100.0], [10.0, 0.0, 100.0, 100.0], [50.0, 50.0, 50.0, 50.0]]),
            (r#"<section><div id=a style="block-size:50px"></div><div id=b class=t><div id=c class=r style="block-size:100px"></div><div id=d class=r style="block-size:60px"></div></div></section>"#, &[[0.0, 0.0, 50.0, 50.0], [0.0, 20.0, 100.0, 150.0], [0.0, 0.0, 100.0, 100.0], [0.0, 50.0, 100.0, 100.0]]),
            (r#"<section class=l><div id=a style="block-size:50px"></div><div id=b class=r style="block-size:100px"></div><div id=c style="block-size:50px"></div></section>"#, &[[50.0, 0.0, 50.0, 50.0], [0.0, -20.0, 100.0, 100.0], [0.0, 50.0, 50.0, 50.0]]),
            (r#"<section class=l><div id=a style="block-size:50px"></div><div id=b class=q style="block-size:100px"></div><div id=c style="block-size:50px"></div></section>"#, &[[50.0, 0.0, 50.0, 50.0], [10.0, 0.0, 100.0, 100.0], [0.0, 50.0, 50.0, 50.0]]),
            (r#"<section class=l><div id=a style="block-size:50px"></div><div id=b><div id=c class=q style="block-size:100px"></div></div><div id=d style="block-size:50px"></div></section>"#, &[[50.0, 0.0, 50.0, 50.0], [0.0, 0.0, 100.0, 100.0], [10.0, 0.0, 100.0, 100.0], [0.0, 50.0, 50.0, 50.0]]),
            (r#"<section class=l><div id=a style="block-size:50px"></div><div id=b class=t><div id=c class=r style="block-size:100px"></div><div id=d class=r style="block-size:60px"></div></div></section>"#, &[[50.0, 0.0, 50.0, 50.0], [0.0, 20.0, 100.0, 150.0], [0.0, 0.0, 100.0, 100.0], [0.0, 50.0, 100.0, 100.0]]),
            (r#"<section class=l><div id=a style="block-size:50px"></div><div id=b style="border:solid;border-width:5px 7px 9px 11px;padding:1px 2px 3px 4px"><div id=c style="block-size:30px"></div><div id=d style="block-size:60px;break-inside:avoid"></div></div><div id=e style="block-size:20px"></div></section>"#, &[[50.0, 0.0, 50.0, 50.0], [0.0, 0.0, 100.0, 100.0], [11.0, 6.0, 30.0, 32.0], [40.0, 56.0, 60.0, 32.0], [5.0, 50.0, 20.0, 50.0]]),
        ],
    );
}

/// An outline does not keep a box whole.
#[test]
fn an_outlined_box_is_broken_as_another() {
    check(
        "outlined",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} p{margin:0;width:20px} .h{height:10px} .o{outline:3px solid} .r{break-inside:avoid}",
        &[
            (r#"<section><p id=a class=o style="height:150px"></p><p id=b class=h></p></section>"#, &[[0.0, 0.0, 130.0, 100.0], [110.0, 50.0, 20.0, 10.0]]),
            (r#"<section><p id=a class=h></p><div id=b class=o><p id=c style="height:120px"></p><p id=d style="height:30px"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 20.0, 10.0], [0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 100.0], [110.0, 30.0, 20.0, 30.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><div id=a class=o style="padding:5px;outline-offset:4px"><p id=b class=r style="height:70px"></p><p id=c class=r style="height:70px"></p></div><p id=d class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [5.0, 5.0, 20.0, 70.0], [115.0, 0.0, 20.0, 70.0], [110.0, 75.0, 20.0, 10.0]]),
        ],
    );
}

/// With `box-decoration-break: clone` each fragment has the border and padding of both ends, in the height told of a border box.
#[test]
fn a_box_that_clones_its_decorations_ends_in_each_fragment() {
    check(
        "cloned",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .c{box-decoration-break:clone;border:solid;border-width:10px 0 12px;padding:3px 0 5px;} .b{box-sizing:border-box} .r{break-inside:avoid} .m{contain:size} .a{height:10px}",
        &[
            (r#"<section><div id=a class=c style="height:70px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=c style="height:140px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [220.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=c style="height:200px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 320.0, 100.0], [220.0, 90.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=c style="height:210px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 320.0, 100.0], [330.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=c style="height:280px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 430.0, 100.0], [440.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:100px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:101px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [110.0, 1.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:110px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [110.0, 10.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:130px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [110.0, 30.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:150px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [110.0, 50.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:200px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [220.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:210px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 320.0, 100.0], [220.0, 10.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:230px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 320.0, 100.0], [220.0, 30.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:270px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 320.0, 100.0], [220.0, 70.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:300px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 320.0, 100.0], [330.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:330px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 430.0, 100.0], [330.0, 30.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:150px"><p id=b style="margin:0;height:40px"></div><div id=c class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 13.0, 100.0, 40.0], [110.0, 50.0, 100.0, 10.0]]),
            (r#"<section><div id=a class="c b" style="height:200px"><p id=b style="margin:0;height:40px"></div><div id=c class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 13.0, 100.0, 40.0], [220.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=c><div id=b class=m style="height:100px"></div></div><div id=c class=a></div></section>"#, &[[0.0, 0.0, 100.0, 130.0], [0.0, 13.0, 100.0, 100.0], [110.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=c><div id=b class=a></div><div id=c class=m style="height:150px"></div></div><div id=d class=a></div></section>"#, &[[0.0, 0.0, 210.0, 180.0], [0.0, 13.0, 100.0, 10.0], [110.0, 13.0, 100.0, 150.0], [220.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=c><div id=b class=c style="height:200px"></div></div><div id=c class=a></div></section>"#, &[[0.0, 0.0, 540.0, 100.0], [0.0, 13.0, 540.0, 70.0], [550.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=c style="margin-bottom:30px;height:70px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=c style="margin-bottom:30px;height:60px"></div><div id=b class=a></div></section>"#, &[[0.0, 0.0, 100.0, 90.0], [110.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a style="height:60px"></div><div id=b class=c style="height:140px"></div><div id=c class=a></div></section>"#, &[[0.0, 0.0, 100.0, 60.0], [0.0, 0.0, 320.0, 100.0], [220.0, 90.0, 100.0, 10.0]]),
        ],
    );
}

/// A box of a definite height ends as far below its start as it is high, whatever a break took on; one of a least height grows
/// with that. A break before nothing but empty boxes is none, one after a last child comes after what its parent has left.
#[test]
fn a_box_with_a_height_ends_where_that_ends() {
    check(
        "heights",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .s{height:20px} .b{height:20px;break-before:column} .z{break-before:column} .a{break-after:column}",
        &[
            (r#"<section><div id=a class=s></div><div id=b style="height:50px"><div id=c></div><div id=d class=b></div></div><div id=e class=s></div></section>"#, &[[0.0, 0.0, 100.0, 20.0], [0.0, 20.0, 100.0, 50.0], [0.0, 20.0, 100.0, 0.0], [110.0, 0.0, 100.0, 20.0], [0.0, 70.0, 100.0, 20.0]]),
            ("<section><div id=a class=s></div><div id=b><div id=c></div><div id=d></div><div id=e class=z></div><div id=f class=s></div></div></section>", &[[0.0, 0.0, 100.0, 20.0], [0.0, 20.0, 100.0, 20.0], [0.0, 20.0, 100.0, 0.0], [0.0, 20.0, 100.0, 0.0], [0.0, 20.0, 100.0, 0.0], [0.0, 20.0, 100.0, 20.0]]),
            (r#"<section><div id=a class=s></div><div id=b style="height:150px"><div id=c></div><div id=d class=z></div><div id=e class=z></div></div><div id=f class=s></div></section>"#, &[[0.0, 0.0, 100.0, 20.0], [0.0, 0.0, 210.0, 100.0], [0.0, 20.0, 100.0, 0.0], [0.0, 20.0, 100.0, 0.0], [0.0, 20.0, 100.0, 0.0], [110.0, 70.0, 100.0, 20.0]]),
            (r#"<section><div id=a style="height:150px"><div id=b></div><div id=c class=z></div><div id=d class=z></div></div><div id=e class=s></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 100.0, 0.0], [0.0, 0.0, 100.0, 0.0], [0.0, 0.0, 100.0, 0.0], [110.0, 50.0, 100.0, 20.0]]),
            (r#"<section><div id=a style="height:150px"><div id=b class=s></div><div id=c class=z></div><div id=d class=z></div></div><div id=e class=s></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 100.0, 20.0], [110.0, 0.0, 100.0, 0.0], [220.0, 0.0, 100.0, 0.0], [110.0, 50.0, 100.0, 20.0]]),
            (r#"<section><div id=a style="height:150px"><div id=b class=s></div><div id=c class=z></div><div id=d class=z style="height:5px"></div></div><div id=e class=s></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 100.0, 20.0], [110.0, 0.0, 100.0, 0.0], [220.0, 0.0, 100.0, 5.0], [110.0, 50.0, 100.0, 20.0]]),
            ("<section><div id=a><div id=b class=s></div><div id=c class=z></div><div id=d class=z></div></div><div id=e class=s></div></section>", &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 100.0, 20.0], [110.0, 0.0, 100.0, 0.0], [220.0, 0.0, 100.0, 0.0], [220.0, 0.0, 100.0, 20.0]]),
            ("<section><div id=a><div id=b class=s></div><div id=c class=z></div></div><div id=d class=s></div></section>", &[[0.0, 0.0, 100.0, 100.0], [0.0, 0.0, 100.0, 20.0], [110.0, 0.0, 100.0, 0.0], [110.0, 0.0, 100.0, 20.0]]),
            ("<section><div id=a><div id=b class=s></div><div id=c class=z></div></div></section>", &[[0.0, 0.0, 100.0, 100.0], [0.0, 0.0, 100.0, 20.0], [110.0, 0.0, 100.0, 0.0]]),
        ],
    );
    check(
        "heights1",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .g{display:grid;grid-template-columns:20px 20px} .r{break-inside:avoid;height:70px} .a{height:10px}",
        &[
            (r#"<section><div id=a class=g style="line-height:0"><div id=b><i id=c style="display:inline-block;width:20px;height:80px"></i><i id=d style="display:inline-block;width:20px;height:50px"></i></div><div id=e><i id=f style="display:inline-block;width:20px;height:60px"></i><i id=g style="display:inline-block;width:20px;height:60px"></i></div><div id=h class=a style="grid-column:span 2"></div></div><div id=i class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 80.0], [110.0, 0.0, 20.0, 50.0], [20.0, 0.0, 130.0, 100.0], [20.0, 0.0, 20.0, 60.0], [130.0, 0.0, 20.0, 60.0], [110.0, 60.0, 40.0, 10.0], [110.0, 70.0, 100.0, 10.0]]),
        ],
    );
    check(
        "heights2",
        "body{margin:0;font:16px/20px Arial} section{width:320px;height:100px;columns:4;column-gap:0;column-fill:auto;margin:0 0 150px} .g{display:grid} .w{width:60px}",
        &[
            (r#"<section><div id=a class="w"><p id=b style="margin:0;height:10px"></p><p id=c style="margin:0;break-before:column;height:0"></p><p id=d style="margin:0;height:0"></p></div></section>"#, &[[0.0, 0.0, 60.0, 100.0], [0.0, 0.0, 60.0, 10.0], [80.0, 0.0, 60.0, 0.0], [80.0, 0.0, 60.0, 0.0]]),
            (r#"<section><div id=a class="w" style="padding-bottom:10px"><p id=b style="margin:0;height:0"></p><p id=c style="margin:0;break-before:column;height:0"></p></div></section>"#, &[[0.0, 0.0, 60.0, 10.0], [0.0, 0.0, 60.0, 0.0], [0.0, 0.0, 60.0, 0.0]]),
            (r#"<section><div id=a class="w" style="border-top:1px solid"><p id=b style="margin:0;height:0"></p><p id=c style="margin:0;break-before:column;height:0"></p><p id=d style="margin:0;height:0"></p></div></section>"#, &[[0.0, 0.0, 60.0, 100.0], [0.0, 1.0, 60.0, 0.0], [80.0, 0.0, 60.0, 0.0], [80.0, 0.0, 60.0, 0.0]]),
        ],
    );
    check(
        "heights3",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .r{break-inside:avoid} .h{height:10px} p{margin:0;width:20px}",
        &[
            (r#"<section><div id=a style="min-height:120px"><p id=b class=r style="height:80px"></p><p id=c class=r style="height:30px"></p></div><p id=d class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 80.0], [110.0, 0.0, 20.0, 30.0], [110.0, 30.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="display:flex"><div id=b><p id=c class=r style="height:80px"></p><p id=d class=r style="height:30px"></p></div><div id=e><p id=f class=r style="height:70px"></p><p id=g class=r style="height:70px"></p></div><div id=h style="height:160px;width:5px"></div></div><p id=i class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 80.0], [110.0, 0.0, 20.0, 30.0], [20.0, 0.0, 130.0, 100.0], [20.0, 0.0, 20.0, 70.0], [130.0, 0.0, 20.0, 70.0], [40.0, 0.0, 115.0, 100.0], [110.0, 70.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="display:grid;grid-template-columns:20px 20px 20px"><div id=b><p id=c class=r style="height:80px"></p><p id=d class=r style="height:30px"></p></div><div id=e><p id=f class=r style="height:70px"></p><p id=g class=r style="height:70px"></p></div><div id=h style="height:160px;width:5px"></div></div><p id=i class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 80.0], [110.0, 0.0, 20.0, 30.0], [20.0, 0.0, 130.0, 100.0], [20.0, 0.0, 20.0, 70.0], [130.0, 0.0, 20.0, 70.0], [40.0, 0.0, 115.0, 100.0], [110.0, 70.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="display:flex;min-height:150px"><div id=b><p id=c class=r style="height:70px"></p><p id=d class=r style="height:70px"></p></div><div id=e><p id=f class=r style="height:80px"></p><p id=g class=r style="height:30px"></p></div></div><p id=h class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 20.0, 70.0], [20.0, 0.0, 130.0, 100.0], [20.0, 0.0, 20.0, 80.0], [130.0, 0.0, 20.0, 30.0], [110.0, 70.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="min-height:150px">a<br>b<br>c<br>d<br><span id=b style="display:inline-block;height:30px;width:10px"></span></div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [110.0, 20.0, 10.0, 30.0], [110.0, 55.0, 20.0, 10.0]]),
        ],
    );
    check(
        "heights4",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .c{overflow:clip} .g{display:grid} .h{height:10px} p{margin:0;width:20px}",
        &[
            (r#"<section><div id=a style="height:150px"><div id=b class=g><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p><p id=e style="height:60px;break-inside:avoid"></p></div></div><p id=f class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [220.0, 0.0, 20.0, 60.0], [110.0, 50.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:150px"><div id=b class=g style="grid-template-rows:60px 60px 60px;"><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p><p id=e style="height:60px;break-inside:avoid"></p></div></div><p id=f class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [220.0, 0.0, 20.0, 60.0], [110.0, 50.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:80px"><div id=b class=g><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p><p id=e style="height:60px;break-inside:avoid"></p></div></div><p id=f class=h></p></section>"#, &[[0.0, 0.0, 100.0, 80.0], [0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [220.0, 0.0, 20.0, 60.0], [0.0, 80.0, 20.0, 10.0]]),
        ],
    );
    check(
        "heights5",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .h{height:10px} p{margin:0;width:20px}",
        &[
            (r#"<section><div id=a style="height:95px;border-bottom:5px solid"><p id=b style="height:60px"></p><p id=c style="height:60px;break-inside:avoid"></p></div><p id=d class=h></p></section>"#, &[[0.0, 0.0, 100.0, 100.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:95px;margin-bottom:15px"><p id=b style="height:60px"></p><p id=c style="height:60px;break-inside:avoid"></p></div><p id=d class=h></p></section>"#, &[[0.0, 0.0, 100.0, 95.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:95px;border-bottom:5px solid"><div id=b style="break-after:column">x</div></div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 100.0, 100.0], [0.0, 0.0, 100.0, 20.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:95px;margin-bottom:15px"><div id=b style="break-after:column">x</div></div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 100.0, 95.0], [0.0, 0.0, 100.0, 20.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:100px;border-bottom:5px solid"><p id=b style="height:40px"></p></div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 40.0], [110.0, 5.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:100px;border-bottom:5px solid"><p id=b style="height:40px;break-inside:avoid"></p></div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 40.0], [110.0, 5.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:100px;border-bottom:5px solid"><p id=b style="height:60px"></p><p id=c style="height:60px;break-inside:avoid"></p></div><p id=d class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [110.0, 5.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:100px;margin-bottom:15px"><p id=b style="height:60px"></p><p id=c style="height:60px;break-inside:avoid"></p></div><p id=d class=h></p></section>"#, &[[0.0, 0.0, 100.0, 100.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:100px;border-bottom:5px solid">x</div><p id=b class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [110.0, 5.0, 20.0, 10.0]]),
        ],
    );
    check(
        "heights6",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .g{display:grid} .h{height:10px} p{margin:0;width:20px}",
        &[
            (r#"<section><div id=a style="height:80px;"><p id=b style="height:60px;break-inside:avoid"></p><p id=c style="height:60px;break-inside:avoid"></p></div><p id=d class=h></p></section>"#, &[[0.0, 0.0, 100.0, 80.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [0.0, 80.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:80px;border-bottom:5px solid"><p id=b style="height:60px;break-inside:avoid"></p><p id=c style="height:60px;break-inside:avoid"></p></div><p id=d class=h></p></section>"#, &[[0.0, 0.0, 100.0, 85.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [0.0, 85.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b style="height:80px;"><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [0.0, 0.0, 210.0, 100.0], [0.0, 30.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [110.0, 10.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b style="height:80px;border-bottom:5px solid"><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [0.0, 0.0, 210.0, 100.0], [0.0, 30.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [110.0, 15.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:80px;"><p id=b style="height:60px;break-inside:avoid"></p><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 100.0, 80.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [220.0, 0.0, 20.0, 60.0], [0.0, 80.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:80px;border-bottom:5px solid"><p id=b style="height:60px;break-inside:avoid"></p><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 100.0, 85.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [220.0, 0.0, 20.0, 60.0], [0.0, 85.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b style="height:80px;"><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p><p id=e style="height:60px;break-inside:avoid"></p></div><p id=f class=h></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [0.0, 0.0, 210.0, 100.0], [0.0, 30.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [220.0, 0.0, 20.0, 60.0], [110.0, 10.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b style="height:80px;border-bottom:5px solid"><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p><p id=e style="height:60px;break-inside:avoid"></p></div><p id=f class=h></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [0.0, 0.0, 210.0, 100.0], [0.0, 30.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [220.0, 0.0, 20.0, 60.0], [110.0, 15.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:120px;"><p id=b style="height:60px;break-inside:avoid"></p><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [220.0, 0.0, 20.0, 60.0], [110.0, 20.0, 20.0, 10.0]]),
        ],
    );
    check(
        "heights7",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .g{display:grid} .h{height:10px} div{word-spacing:100px} p{margin:0;width:20px}",
        &[
            (r#"<section><div id=a style="height:50px;">a b c d e f g</div><p id=b class=h></p></section>"#, &[[0.0, 0.0, 100.0, 50.0], [0.0, 50.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="max-height:50px;">a b c d e f g</div><p id=b class=h></p></section>"#, &[[0.0, 0.0, 100.0, 50.0], [0.0, 50.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:50px;border-bottom:5px solid">a b c d e f g</div><p id=b class=h></p></section>"#, &[[0.0, 0.0, 100.0, 55.0], [0.0, 55.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:50px;margin-bottom:15px">a b c d e f g</div><p id=b class=h></p></section>"#, &[[0.0, 0.0, 100.0, 50.0], [0.0, 65.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b style="height:50px;">a b c d e f g</div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [0.0, 30.0, 100.0, 50.0], [0.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b style="max-height:50px;">a b c d e f g</div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [0.0, 30.0, 100.0, 50.0], [0.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b style="height:50px;border-bottom:5px solid">a b c d e f g</div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [0.0, 30.0, 100.0, 55.0], [0.0, 85.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b style="height:50px;margin-bottom:15px">a b c d e f g</div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [0.0, 30.0, 100.0, 50.0], [0.0, 0.0, 130.0, 100.0]]),
            (r#"<section><div id=a style="height:70px;">a b c d e f g</div><p id=b class=h></p></section>"#, &[[0.0, 0.0, 100.0, 70.0], [0.0, 70.0, 20.0, 10.0]]),
        ],
    );
    check(
        "heights8",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .b{break-before:column} .h{height:10px} .c{height:180px;overflow:clip} .v{height:180px} .x{overflow-x:clip} .m{contain:size}p{margin:0;width:20px}",
        &[
            ("<section><div id=a class=v><p id=b></p><p id=c class=b></p><p id=d class=b></p></div><p id=e class=h></p></section>", &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 0.0], [0.0, 0.0, 20.0, 0.0], [0.0, 0.0, 20.0, 0.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><div id=a class="v x"><p id=b></p><p id=c class=b></p><p id=d class=b></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 0.0], [0.0, 0.0, 20.0, 0.0], [0.0, 0.0, 20.0, 0.0], [110.0, 80.0, 20.0, 10.0]]),
            ("<section><div id=a class=c><p id=b></p><p id=c class=b></p><p id=d class=b></p></div><p id=e class=h></p></section>", &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 0.0], [0.0, 0.0, 20.0, 0.0], [0.0, 0.0, 20.0, 0.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><div id=a class="v x"><p id=b class=h></p><p id=c class=b></p><p id=d class="b h"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 10.0], [110.0, 0.0, 20.0, 0.0], [220.0, 0.0, 20.0, 10.0], [110.0, 80.0, 20.0, 10.0]]),
        ],
    );
    check(
        "heights9",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .a{break-after:column} .h{height:10px} p{margin:0;width:20px} table{border-collapse:separate;border-spacing:0} td{padding:0} .r{break-inside:avoid}",
        &[
            (r#"<section><div id=a style="height:50px"><p id=b class=a></p></div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 100.0, 50.0], [0.0, 0.0, 20.0, 0.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:50px"><p id=b class="a h"></p></div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 100.0, 50.0], [0.0, 0.0, 20.0, 10.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="min-height:50px"><p id=b class="a h"></p></div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 100.0, 50.0], [0.0, 0.0, 20.0, 10.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="border-bottom:5px solid"><p id=b class="a h"></p></div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 100.0, 15.0], [0.0, 0.0, 20.0, 10.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="height:50px;border-bottom:5px solid"><p id=b class="a h"></p></div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 100.0, 55.0], [0.0, 0.0, 20.0, 10.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="display:grid;height:50px"><p id=b class="a h"></p></div><p id=c class=h></p></section>"#, &[[0.0, 0.0, 100.0, 50.0], [0.0, 0.0, 20.0, 10.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="display:table;height:50px"><div id=b style="display:table-cell"><p id=c class="a h"></p></div><div id=d style="display:table-cell"></div></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 20.0, 50.0], [0.0, 0.0, 20.0, 50.0], [0.0, 0.0, 20.0, 10.0], [20.0, 0.0, 0.0, 50.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><table id=a><tr id=b><td id=c><p id=d class="a h"></p><td id=e style="height:50px"><p id=f></p></table><p id=g class=h></p></section>"#, &[[0.0, 0.0, 40.0, 50.0], [0.0, 0.0, 40.0, 50.0], [0.0, 0.0, 20.0, 50.0], [0.0, 20.0, 20.0, 10.0], [20.0, 0.0, 20.0, 50.0], [20.0, 25.0, 20.0, 0.0], [110.0, 0.0, 20.0, 10.0]]),
        ],
    );
}

/// A table is broken between its rows and in their cells; those that span rows are beside them.
#[test]
fn a_table_is_broken_by_its_rows() {
    check(
        "tables",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .g{display:grid;grid-template-columns:20px 20px} .r{break-inside:avoid;height:70px} .a{height:10px}",
        &[
            (r#"<section><div id=a class=g><div id=b><p id=c style="margin:0;height:30px"></p><p id=d style="margin:0;height:50px;break-before:column"></p></div><div id=e></div><div id=f class=a style="grid-column:span 2"></div></div><div id=g class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 20.0, 50.0], [20.0, 0.0, 130.0, 100.0], [110.0, 50.0, 40.0, 10.0], [110.0, 60.0, 100.0, 10.0]]),
        ],
    );
    check(
        "tables1",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} table{border-spacing:0} td{padding:0;vertical-align:top} .w{width:20px;break-inside:avoid}",
        &[
            (r#"<section><table id=a><tbody id=b><tr id=c style="height:90px"><td id=d><div id=e class=w style="height:70px"></div><div id=f class=w style="height:80px"></div><tr id=g><td id=h>x</table><div id=i style="height:10px"></div></section>"#, &[[0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 20.0, 80.0], [110.0, 80.0, 20.0, 20.0], [110.0, 80.0, 20.0, 20.0], [220.0, 0.0, 100.0, 10.0]]),
            (r#"<section><table id=a style="max-height:120px"><tbody id=b><tr id=c><td id=d><div id=e class=w style="height:70px"></div><div id=f class=w style="height:80px"></div></table><div id=g style="height:10px"></div></section>"#, &[[0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 20.0, 80.0], [110.0, 80.0, 100.0, 10.0]]),
        ],
    );
    check(
        "tables2",
        "body{margin:0;font:16px/20px Arial} section{width:320px;height:100px;columns:4;column-gap:0;column-fill:auto;margin:0 0 150px} .g{display:grid} .w{width:60px}",
        &[
            (r#"<section><div id=a style="display:table"><span id=b><div id=c style="width:25px;height:20px"></div></span><div id=d style="width:25px;height:320px"></div></div></section>"#, &[[0.0, 0.0, 265.0, 100.0], [0.0, 0.0, 25.0, 20.0], [0.0, 0.0, 25.0, 20.0], [0.0, 0.0, 265.0, 100.0]]),
        ],
    );
    check(
        "tables3",
        "body{margin:0;font:16px/20px Arial} section{width:320px;height:100px;columns:4;column-gap:0;column-fill:auto;margin:0 0 150px} .t{display:table;width:80px} .r{display:table-row} .h{height:30px}",
        &[
            (r#"<section><div id=a class=h></div><div id=b class=t><div id=c class=r style="overflow:scroll;height:170px"><br></div></div></section>"#, &[[0.0, 0.0, 80.0, 30.0], [0.0, 0.0, 160.0, 100.0], [0.0, 0.0, 160.0, 100.0]]),
            (r#"<section><div id=a class=h></div><div id=b class=t><div id=c class=r style="height:170px"><br></div></div></section>"#, &[[0.0, 0.0, 80.0, 30.0], [0.0, 0.0, 160.0, 100.0], [0.0, 0.0, 160.0, 100.0]]),
            (r#"<section><div id=a class=h></div><div id=b class=t><div id=c class=r style="height:170px">ab</div></div></section>"#, &[[0.0, 0.0, 80.0, 30.0], [0.0, 0.0, 160.0, 100.0], [0.0, 0.0, 160.0, 100.0]]),
            (r#"<section><table id=a style="border-spacing:0"><tr id=b><td id=c style="padding:0"><div id=d style="height:180px"></div><td id=e rowspan=2 style="padding:0"><div id=f style="height:70px;width:50px;break-inside:avoid"></div><div id=g style="height:100px;break-inside:avoid"></div><tr id=h><td id=i style="padding:0"></table></section>"#, &[[0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [80.0, 0.0, 0.0, 100.0], [80.0, 0.0, 0.0, 80.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 50.0, 70.0], [80.0, 0.0, 50.0, 100.0], [80.0, 100.0, 50.0, 0.0], [80.0, 100.0, 0.0, 0.0]]),
            (r#"<section><table id=a style="border-spacing:0"><tr id=b><td id=c style="padding:0"><div id=d style="height:180px"></div><td id=e rowspan=2 style="padding:0"><div id=f style="height:70px;width:50px"></div><div id=g style="height:80px;break-inside:avoid"></div><tr id=h><td id=i style="padding:0;height:20px"></table></section>"#, &[[0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [80.0, 0.0, 0.0, 80.0], [80.0, 0.0, 0.0, 80.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 50.0, 70.0], [80.0, 0.0, 50.0, 80.0], [80.0, 80.0, 50.0, 20.0], [80.0, 80.0, 0.0, 20.0]]),
            (r#"<section><table id=a style="border-spacing:0"><tr id=b><td id=c style="padding:0"><div id=d style="height:180px"></div><td id=e style="padding:0"><div id=f style="height:70px;width:50px"></div><div id=g style="height:50px;break-inside:avoid"></div></table></section>"#, &[[0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [80.0, 0.0, 0.0, 80.0], [80.0, 0.0, 0.0, 80.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 50.0, 70.0], [80.0, 0.0, 50.0, 50.0]]),
            (r#"<section><table id=a style="border-spacing:0"><tr id=b><td id=c style="padding:0"><div id=d style="height:180px"></div><td id=e style="padding:0"><div id=f style="height:70px;width:50px"></div></table></section>"#, &[[0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [80.0, 0.0, 0.0, 80.0], [80.0, 0.0, 0.0, 80.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 50.0, 70.0]]),
            (r#"<section><table id=a style="border-spacing:0"><tr id=b><td id=c style="padding:0"><div id=d style="height:180px"></div><td id=e style="padding:0;vertical-align:bottom"><div id=f style="height:70px;width:50px"></div></table></section>"#, &[[0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [80.0, 0.0, 0.0, 80.0], [80.0, 0.0, 0.0, 80.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 50.0, 70.0]]),
        ],
    );
    check(
        "tables4",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .c{overflow:clip} .g{display:grid} .h{height:10px} p{margin:0;width:20px}",
        &[
            (r#"<section><div id=a class=g style="height:150px"><p id=b style="height:60px;break-inside:avoid"></p><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [220.0, 0.0, 20.0, 60.0], [110.0, 50.0, 20.0, 10.0]]),
            (r#"<section><div id=a class=g style="grid-template-rows:60px 60px 60px;height:150px"><p id=b style="height:60px;break-inside:avoid"></p><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [220.0, 0.0, 20.0, 60.0], [110.0, 50.0, 20.0, 10.0]]),
            (r#"<section><div id=a class=g style="height:80px"><p id=b style="height:60px"></p><p id=c style="height:60px"></p><p id=d style="height:60px"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 100.0, 80.0], [0.0, 0.0, 20.0, 60.0], [0.0, 0.0, 130.0, 100.0], [110.0, 20.0, 20.0, 60.0], [0.0, 80.0, 20.0, 10.0]]),
            (r#"<section><div id=a class=g style="height:80px"><p id=b style="height:60px;break-inside:avoid"></p><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 100.0, 80.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [220.0, 0.0, 20.0, 60.0], [0.0, 80.0, 20.0, 10.0]]),
            (r#"<section><div id=a class=g style="grid-template-rows:60px 60px 60px;height:80px"><p id=b style="height:60px"></p><p id=c style="height:60px"></p><p id=d style="height:60px"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 100.0, 80.0], [0.0, 0.0, 20.0, 60.0], [0.0, 0.0, 130.0, 100.0], [110.0, 20.0, 20.0, 60.0], [0.0, 80.0, 20.0, 10.0]]),
            (r#"<section><div id=a class=g style="grid-template-rows:60px 60px 60px;height:80px"><p id=b style="height:60px;break-inside:avoid"></p><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 100.0, 80.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [220.0, 0.0, 20.0, 60.0], [0.0, 80.0, 20.0, 10.0]]),
        ],
    );
    check(
        "tables5",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .f{display:flex} .w{width:20px}",
        &[
            (r#"<section><div id=a class=f><div id=b class=f><div id=c class=w style="height:150px"></div><div id=d class=w style="height:60px"></div></div><div id=e><div id=f class=w style="height:130px"></div></div></div><div id=g style="height:10px"></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 130.0, 100.0], [20.0, 0.0, 20.0, 60.0], [40.0, 0.0, 130.0, 100.0], [40.0, 0.0, 130.0, 100.0], [110.0, 50.0, 100.0, 10.0]]),
            (r#"<section><table id=a style="border-spacing:0"><tr id=b><td id=c><div id=d class=f><div id=e class=w style="height:150px"></div><div id=f class=w style="height:60px"></div></div><td id=g><div id=h class=w style="height:130px"></div></table><div id=i style="height:10px"></div></section>"#, &[[0.0, 0.0, 174.0, 100.0], [0.0, 0.0, 174.0, 100.0], [0.0, 0.0, 152.0, 100.0], [1.0, 0.0, 150.0, 100.0], [1.0, 0.0, 130.0, 100.0], [21.0, 1.0, 20.0, 60.0], [42.0, 0.0, 132.0, 100.0], [43.0, 0.0, 130.0, 100.0], [110.0, 52.0, 100.0, 10.0]]),
        ],
    );
    check(
        "tables6",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} p{margin:0;width:20px} fieldset{margin:0;padding:0;border:2px solid;min-width:0} legend{padding:0;width:30px} .h{height:10px} table{border-spacing:0} td{padding:0}",
        &[
            (r#"<section><table id=a><tr id=b style="overflow:hidden;height:50px"><td id=c><p id=d style="height:80px"></p><td id=e><p id=f style="height:150px"></p></table><p id=g class=h></p></section>"#, &[[0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 80.0], [20.0, 0.0, 130.0, 100.0], [20.0, 0.0, 130.0, 100.0], [110.0, 50.0, 20.0, 10.0]]),
            (r#"<section><table id=a><tr id=b style="overflow:auto;height:50px"><td id=c><p id=d style="height:80px"></p><td id=e><p id=f style="height:150px"></p></table><p id=g class=h></p></section>"#, &[[0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 80.0], [20.0, 0.0, 130.0, 100.0], [20.0, 0.0, 130.0, 100.0], [110.0, 50.0, 20.0, 10.0]]),
            (r#"<section><table id=a><tr id=b style="overflow:scroll;height:50px"><td id=c><p id=d style="height:80px"></p><td id=e><p id=f style="height:150px"></p></table><p id=g class=h></p></section>"#, &[[0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 80.0], [20.0, 0.0, 130.0, 100.0], [20.0, 0.0, 130.0, 100.0], [110.0, 50.0, 20.0, 10.0]]),
        ],
    );
    check(
        "tables7",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} table{border-spacing:0} td{padding:0} .r{break-inside:avoid} .w{width:20px}",
        &[
            (r#"<section><table id=a><tr id=b><td id=c><div id=d class=w style="height:180px"></div><td id=e rowspan=2><div id=f class="w r" style="height:70px"></div><div id=g class="w r" style="height:100px"></div><tr id=h><td id=i></table></section>"#, &[[0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0], [20.0, 0.0, 130.0, 100.0], [20.0, 0.0, 20.0, 70.0], [130.0, 0.0, 20.0, 100.0], [110.0, 100.0, 40.0, 0.0], [110.0, 100.0, 20.0, 0.0]]),
            (r#"<section><table id=a><tr id=b><td id=c><div id=d class=w style="height:50px"></div><td id=e rowspan=2><div id=f class="w r" style="height:80px"></div><div id=g class="w r" style="height:80px"></div><tr id=h><td id=i><div id=j class=w style="height:110px"></div></table></section>"#, &[[0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 40.0, 50.0], [0.0, 0.0, 20.0, 50.0], [0.0, 0.0, 20.0, 50.0], [20.0, 0.0, 130.0, 100.0], [20.0, 0.0, 20.0, 80.0], [130.0, 0.0, 20.0, 80.0], [0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0]]),
            (r#"<section><table id=a><tr id=b><td id=c><div id=d class=w style="height:80px"></div><td id=e rowspan=2 style="vertical-align:middle"><div id=f class=w style="height:40px"></div><tr id=g><td id=h><div id=i class=w style="height:80px"></div></table></section>"#, &[[0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 40.0, 80.0], [0.0, 0.0, 20.0, 80.0], [0.0, 0.0, 20.0, 80.0], [20.0, 0.0, 130.0, 100.0], [20.0, 0.0, 20.0, 40.0], [0.0, 0.0, 150.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 130.0, 100.0]]),
        ],
    );
    check(
        "tables8",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .a{break-after:column} .h{height:10px} p{margin:0;width:20px} table{border-collapse:separate;border-spacing:0} td{padding:0} .r{break-inside:avoid}",
        &[
            (r#"<section><table id=a style="border-spacing:20px;border:5px solid"><tr id=b><td id=c><p id=d style="height:60px"></p></table><p id=e class=h></p></section>"#, &[[0.0, 0.0, 70.0, 100.0], [25.0, 25.0, 20.0, 60.0], [25.0, 25.0, 20.0, 60.0], [25.0, 25.0, 20.0, 60.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><table id=a style="border-spacing:30px"><tr id=b><td id=c><p id=d style="height:60px"></p></table><p id=e class=h></p></section>"#, &[[0.0, 0.0, 80.0, 100.0], [30.0, 30.0, 20.0, 60.0], [30.0, 30.0, 20.0, 60.0], [30.0, 30.0, 20.0, 60.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><table id=a style="border-spacing:30px;border:5px solid"><tr id=b><td id=c><p id=d style="height:60px"></p></table><p id=e class=h></p></section>"#, &[[0.0, 0.0, 90.0, 100.0], [35.0, 35.0, 20.0, 60.0], [35.0, 35.0, 20.0, 60.0], [35.0, 35.0, 20.0, 60.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><table id=a style="border-spacing:40px"><tr id=b><td id=c><p id=d style="height:60px"></p></table><p id=e class=h></p></section>"#, &[[0.0, 0.0, 100.0, 100.0], [40.0, 40.0, 20.0, 60.0], [40.0, 40.0, 20.0, 60.0], [40.0, 40.0, 20.0, 60.0], [110.0, 0.0, 20.0, 10.0]]),
        ],
    );
    check(
        "tables9",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} td{padding:0} .w{width:20px}",
        &[
            (r#"<section><table id=a style="border-spacing:5px"><col id=b><col id=c><tr id=d><td id=e><div id=f class=w style="height:60px"></div><td id=g><tr id=h><td id=i><div id=j class=w style="height:150px"></div><td id=k></table></section>"#, &[[0.0, 0.0, 255.0, 100.0], [5.0, 0.0, 240.0, 100.0], [250.0, 5.0, 0.0, 0.0], [5.0, 5.0, 25.0, 60.0], [5.0, 5.0, 20.0, 60.0], [5.0, 5.0, 20.0, 60.0], [30.0, 5.0, 0.0, 60.0], [5.0, 0.0, 245.0, 100.0], [5.0, 0.0, 240.0, 100.0], [5.0, 0.0, 240.0, 100.0], [250.0, 0.0, 0.0, 20.0]]),
        ],
    );
}

/// A grid is broken before a row as a whole; its rows are where they were but for what breaks made those above higher.
#[test]
fn a_grid_is_broken_by_its_rows() {
    check(
        "grids",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .g{display:grid;grid-template-columns:20px 20px} .r{break-inside:avoid;height:70px} .a{height:10px}",
        &[
            (r#"<section><div id=a class=g style="grid-template-rows:140px"><div id=b><p id=c class=r style="margin:0"></p><p id=d class=r style="margin:0"></p></div><div id=e></div><div id=f class=a></div></div><div id=g class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 20.0, 70.0], [20.0, 0.0, 130.0, 100.0], [110.0, 40.0, 20.0, 10.0], [110.0, 50.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=g><div id=b style="grid-row:span 2"><p id=c class=r style="margin:0"></p><p id=d class=r style="margin:0"></p></div><div id=e style="height:30px"></div><div id=f></div><div id=g class=a></div></div><div id=h class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 100.0], [0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 20.0, 70.0], [20.0, 0.0, 20.0, 30.0], [20.0, 0.0, 130.0, 100.0], [110.0, 40.0, 20.0, 10.0], [110.0, 50.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=g><div id=b style="grid-row:span 2"></div><div id=c><p id=d class=r style="margin:0"></p><p id=e class=r style="margin:0"></p></div><div id=f style="height:30px"></div><div id=g class=a></div></div><div id=h class=a></div></section>"#, &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 130.0, 100.0], [20.0, 0.0, 130.0, 100.0], [20.0, 0.0, 20.0, 70.0], [130.0, 0.0, 20.0, 70.0], [130.0, 70.0, 20.0, 30.0], [220.0, 0.0, 20.0, 10.0], [220.0, 10.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=g style="grid-template-rows:50px 100px"><div id=b style="height:100px"></div><div id=c></div><div id=d style="break-inside:avoid"></div><div id=e></div></div><div id=f class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 100.0], [20.0, 0.0, 20.0, 50.0], [110.0, 0.0, 20.0, 100.0], [130.0, 0.0, 20.0, 100.0], [220.0, 0.0, 100.0, 10.0]]),
            (r#"<section><div id=a class=g style="grid-template-rows:50px 60px"><div id=b style="height:150px"></div><div id=c></div><div id=d style="break-inside:avoid"></div><div id=e></div></div><div id=f class=a></div></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 100.0], [20.0, 0.0, 20.0, 50.0], [110.0, 0.0, 20.0, 60.0], [130.0, 0.0, 20.0, 60.0], [110.0, 60.0, 100.0, 10.0]]),
        ],
    );
    check(
        "grids1",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .c{overflow:clip} .g{display:grid} .h{height:10px} p{margin:0;width:20px}",
        &[
            (r#"<section><div id=a class="c g" style="grid-template-rows:60px 60px 60px;height:150px"><p id=b style="height:60px;break-inside:avoid"></p><p id=c style="height:60px;break-inside:avoid"></p><p id=d style="height:60px;break-inside:avoid"></p></div><p id=e class=h></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 60.0], [110.0, 60.0, 20.0, 60.0], [110.0, 50.0, 20.0, 10.0]]),
        ],
    );
    check(
        "grids2",
        "body{margin:0;font:16px/20px Arial} section{width:320px;height:100px;columns:4;column-gap:0;column-fill:auto;margin:0 0 150px} .g{display:grid} .w{width:60px}",
        &[
            (r#"<section><div id=a class="g w" style="grid-template:100px 100px / 50px;grid-template-areas:'a' 'b'"><i id=b style="grid-area:a;margin-top:100px;height:100px"></i></div></section>"#, &[[0.0, 0.0, 140.0, 100.0], [80.0, 0.0, 50.0, 100.0]]),
        ],
    );
    check(
        "grids3",
        "body{margin:0;font:16px/20px Arial} section{width:320px;height:100px;columns:4;column-gap:0;column-fill:auto;margin:0 0 150px} .g{display:grid;grid-template-columns:50px} .w{width:60px}",
        &[
            (r#"<section><div id=a class="g w" style="grid-template-rows:100px 100px"><i id=b style="margin-top:100px;height:100px"></i></div></section>"#, &[[0.0, 0.0, 140.0, 100.0], [80.0, 0.0, 50.0, 100.0]]),
            (r#"<section><div id=a class="g w" style="grid-template-rows:100px 100px"><i id=b style="margin-top:100px;height:60px"></i></div></section>"#, &[[0.0, 0.0, 140.0, 100.0], [80.0, 0.0, 50.0, 60.0]]),
            (r#"<section><div id=a class="g w" style="grid-template-rows:100px 50px"><i id=b style="margin-top:100px;height:100px"></i></div></section>"#, &[[0.0, 0.0, 140.0, 100.0], [80.0, 0.0, 50.0, 100.0]]),
            (r#"<section><div id=a class="g w" style="grid-template-rows:100px 100px"><i id=b style="grid-row:2;height:30px"></i></div></section>"#, &[[0.0, 0.0, 140.0, 100.0], [80.0, 0.0, 50.0, 30.0]]),
        ],
    );
}

/// The rows of a grid that no item is in, between two others or after the last, move with what a break moved: the rows
/// below them start, and the grid ends, that much lower (Edge 159).
#[test]
fn a_broken_grid_keeps_its_empty_rows() {
    check(
        "empty-rows",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .g{display:grid} .h{height:10px} p{margin:0;contain:size}",
        &[
            (
                r#"<section><div id=a class=g style="grid-template-rows:repeat(4,40px)"><p id=b style="height:40px"></p><p id=c style="height:70px"></p></div><div id=d class=h></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 100.0, 40.0], [110.0, 0.0, 100.0, 70.0], [220.0, 20.0, 100.0, 10.0]],
            ),
            (
                r#"<section><div id=a class=g style="grid-template-rows:repeat(4,40px);row-gap:10px"><p id=b style="height:40px"></p><p id=c style="height:70px"></p></div><div id=d class=h></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 100.0, 40.0], [110.0, 0.0, 100.0, 70.0], [220.0, 40.0, 100.0, 10.0]],
            ),
            (
                r#"<section><div id=a class=g style="grid-template-rows:40px 70px 40px;row-gap:10px"><p id=b style="height:40px"></p><p id=c style="grid-row:3;height:60px"></p></div><div id=d class=h></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 100.0, 40.0], [110.0, 30.0, 100.0, 60.0], [110.0, 70.0, 100.0, 10.0]],
            ),
            (
                r#"<section><div id=a class=g style="grid-template-rows:80px 80px 80px"><p id=b style="height:40px"></p><p id=c style="grid-row:3;height:60px"></p></div><div id=d class=h></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 100.0, 40.0], [220.0, 0.0, 100.0, 60.0], [220.0, 80.0, 100.0, 10.0]],
            ),
            (
                r#"<section><div id=a class=g style="grid-template-rows:50px 60px repeat(3,20px 45px);row-gap:10px"><p id=b style="height:50px"></p><p id=c style="height:60px"></p></div><div id=d class=h></div></section>"#,
                &[[0.0, 0.0, 540.0, 100.0], [0.0, 0.0, 100.0, 50.0], [110.0, 0.0, 100.0, 60.0], [440.0, 15.0, 100.0, 10.0]],
            ),
        ],
    );
}

/// An absolute child of a grid in columns, whose containing block is further out, is aligned in the grid's box, as high as
/// the columns made it, and is in the column it reaches down there: not where a grid of no height would have it (Edge 159).
#[test]
fn a_grid_s_absolute_child_is_aligned_in_its_height_in_columns() {
    check(
        "absolute",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} .g{display:grid} i{position:absolute;width:20px;height:30px} p{margin:0;height:60px;contain:size}",
        &[
            (r#"<section style="height:300px"><div class=g style="height:250px;align-items:center"><i id=a></i></div></section>"#, &[[0.0, 110.0, 20.0, 30.0]]),
            (r#"<section><div class=g style="height:250px;align-items:center"><i id=a></i></div></section>"#, &[[110.0, 10.0, 20.0, 30.0]]),
            (r#"<section><div class=g style="height:250px;align-items:end"><i id=a></i></div></section>"#, &[[220.0, 20.0, 20.0, 30.0]]),
            (
                r#"<section><div class=g style="align-items:end;grid-template-rows:50px 80px"><p id=a style="grid-row:2;break-before:column"></p><i id=b style="grid-row:2"></i></div></section>"#,
                &[[110.0, 20.0, 100.0, 60.0], [110.0, 50.0, 20.0, 30.0]],
            ),
            (
                r#"<section><div class=g style="align-items:start;grid-template-rows:50px 80px"><p id=a style="grid-row:2;break-before:column"></p><i id=b style="grid-row:2"></i></div></section>"#,
                &[[110.0, 0.0, 100.0, 60.0], [0.0, 0.0, 20.0, 30.0]],
            ),
        ],
    );
}

/// A box with no height hands its first and last children's forced breaks to its container, a block or a grid; a grid's item
/// kept whole does too, a block's child kept whole does not; nothing breaks after empty rows at a grid's top (Edge 159).
#[test]
fn an_empty_box_hands_on_the_forced_breaks_in_it() {
    let page = |display: &str, before: &str, held: &str| {
        format!(r#"<section><div style="display:{display}">{before}{held}<p id=a></p></div></section>"#)
    };
    let (after, start) = ("<div><div style='break-after:column'></div></div>", "<div><div style='break-before:column'></div></div>");
    let whole = "<div style='contain:size;height:20px'><div style='break-after:column'></div></div>";
    let contents = [
        (page("block", "", after), 110.0, 0.0),
        (page("block", "<p></p>", after), 110.0, 0.0),
        (page("block", "<p></p>", start), 110.0, 0.0),
        (page("block", "<div></div>", start), 0.0, 0.0),
        (page("block", "", whole), 0.0, 20.0),
        (page("grid", "<p></p>", after), 110.0, 0.0),
        (page("grid", "<p></p>", start), 110.0, 0.0),
        (page("grid", "", after), 0.0, 0.0),
        (page("grid;row-gap:10px", "", after), 110.0, 0.0),
        (page("grid", "", whole), 110.0, 0.0),
    ];
    let told: Vec<[[f64; 4]; 1]> = contents.iter().map(|&(_, x, y)| [[x, y, 100.0, 40.0]]).collect();
    let contents: Vec<(&str, &[[f64; 4]])> = contents.iter().zip(&told).map(|(content, told)| (content.0.as_str(), &told[..])).collect();
    check(
        "empty-breaks",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px} p{margin:0;height:40px;contain:size}",
        &contents,
    );
}

/// Before a row of a grid, a flex container or a table, when one of its items has no good place to break in: the whole row
/// goes on in the next column (Edge 159). A break before the row that is to avoid is worse than one `orphans` do not allow.
#[test]
fn a_row_goes_on_whole_when_an_item_has_no_good_break() {
    let style = "body{margin:0;font:10px/10px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin:0 0 20px;orphans:2;widows:2} b{display:block;contain:size} .g{display:grid;grid-template-columns:50px 50px} .f{display:flex} .f>*{width:50px} table{border-spacing:0} td{padding:0;vertical-align:top;width:50px} .n{break-after:avoid;height:20px}";
    let pair = r#"<div class=n></div><b id=a style="height:40px"></b>"#;
    let short = r#"<b id=c style="height:20px"></b>"#;
    let lines = "x<br>x<br>x";
    let (whole, both) = (&[[110.0, 20.0, 50.0, 40.0], [160.0, 0.0, 50.0, 20.0]][..], &[[110.0, 0.0, 50.0, 30.0], [160.0, 0.0, 50.0, 20.0]][..]);
    let kept = &[[0.0, 0.0, 160.0, 100.0]][..];
    let rows = |above: u32, one: &str, two: &str| {
        [
            format!(r#"<section><div style="height:{above}px"></div><div class=g><div>{one}</div><div>{two}</div></div></section>"#),
            format!(r#"<section><div style="height:{above}px"></div><div class=f><div>{one}</div><div>{two}</div></div></section>"#),
            format!(r#"<section><div style="height:{above}px"></div><table><tr><td>{one}<td>{two}</table></section>"#),
        ]
    };
    let mut contents = Vec::new();
    contents.extend(rows(70, pair, short).map(|content| (content, whole)));
    contents.extend(rows(85, &format!("<div id=a>{lines}</div>"), short).map(|content| (content, both)));
    contents.push((format!(r#"<section><div style="height:85px"></div><div class=g><div id=a style="break-before:avoid">{lines}</div></div></section>"#), kept));
    contents.push((format!(r#"<section><div style="height:85px"></div><div id=a style="break-before:avoid;width:50px">{lines}</div></section>"#), kept));
    let contents: Vec<(&str, &[[f64; 4]])> = contents.iter().map(|(content, told)| (content.as_str(), *told)).collect();
    check("whole-rows", style, &contents);
}

/// Columns of a known height are no higher for a box that is not to be cut: it overflows its own, what is beside and after
/// it is cut where they end. A box of a height of its own that fits in its column keeps the first box in it, which overflows
/// it there; those after go on in the next columns (Edge 159; not compared with Chromium 152).
#[test]
fn an_unbreakable_box_makes_no_column_higher() {
    let style = "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 300px} b{display:block;contain:size} p{margin:0;height:5px} .g{display:grid;grid-template-columns:50px 50px} .f{display:flex;align-items:start} .f>*{width:50px}";
    let short = |above: u32, height: u32, children: [u32; 2]| {
        format!(
            r#"<section style="height:75px"><div style="height:{above}px"></div><div id=a style="height:{height}px"><b id=b style="height:{}px"></b><b id=c style="height:{}px"></b></div><p id=d></p></section>"#,
            children[0], children[1]
        )
    };
    let contents = [
        (r#"<section><b style="height:150px"></b><div id=a style="height:120px"></div></section>"#.to_string(), vec![[110.0, 0.0, 210.0, 100.0]]),
        (short(50, 25, [50, 100]), vec![[0.0, 50.0, 100.0, 25.0], [0.0, 50.0, 100.0, 50.0], [110.0, 0.0, 100.0, 100.0], [110.0, 0.0, 100.0, 5.0]]),
        (short(60, 10, [20, 50]), vec![[0.0, 60.0, 100.0, 10.0], [0.0, 60.0, 100.0, 20.0], [110.0, 0.0, 100.0, 50.0], [0.0, 70.0, 100.0, 5.0]]),
        (short(50, 30, [50, 70]), vec![[110.0, 0.0, 100.0, 30.0], [110.0, 0.0, 100.0, 50.0], [220.0, 0.0, 100.0, 70.0], [110.0, 30.0, 100.0, 5.0]]),
        (r#"<section><div id=a class=g><div><b id=b style="height:150px"></b></div><div></div></div><p id=c></p></section>"#.to_string(), vec![[0.0, 0.0, 100.0, 150.0], [0.0, 0.0, 50.0, 150.0], [110.0, 0.0, 100.0, 5.0]]),
        (r#"<section><div class=f><b id=a style="height:150px"></b><div id=b style="height:250px"></div></div><p id=c></p></section>"#.to_string(), vec![[0.0, 0.0, 50.0, 150.0], [50.0, 0.0, 270.0, 100.0], [220.0, 50.0, 100.0, 5.0]]),
    ];
    let contents: Vec<(&str, &[[f64; 4]])> = contents.iter().map(|(content, told)| (content.as_str(), &told[..])).collect();
    check("unbreakable", style, &contents);
}

/// A flex line starts where its container puts it, and each of its items goes on from there at its own offset, a margin or its
/// alignment: one below the line's top breaks there alone, one at its top takes the line along, and the container starts where
/// it does, not where its first item is. An item below a grid's row's top takes the row along (Edge 159; not compared with
/// Chromium 152).
#[test]
fn a_flex_line_is_broken_at_its_items_offsets() {
    check(
        "flex-lines",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block;contain:size} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:100px}",
        &[
            (
                r#"<section><div id=a class=f><div id=b style="height:20px;margin-top:120px"></div><div id=c style="height:10px;margin-top:40px"></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [110.0, 20.0, 20.0, 20.0], [20.0, 40.0, 20.0, 10.0], [110.0, 40.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div id=a class=f style="align-items:end;height:280px"><div id=b style="height:20px"></div><div id=c style="height:10px"></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [220.0, 60.0, 20.0, 20.0], [240.0, 70.0, 20.0, 10.0], [220.0, 80.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div id=a class=x style="align-content:end;height:280px"><div id=b style="height:20px"></div><div id=c style="height:10px"></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [220.0, 50.0, 100.0, 20.0], [220.0, 70.0, 100.0, 10.0], [220.0, 80.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div id=a class=x style="align-content:center;height:280px"><div id=b style="height:20px"></div><div id=c style="height:10px"></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [110.0, 25.0, 100.0, 20.0], [110.0, 45.0, 100.0, 10.0], [220.0, 80.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div id=a class=f><b id=b style="height:90px;margin-top:20px"></b><div id=c style="height:10px;margin-top:40px"></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [110.0, 0.0, 20.0, 90.0], [20.0, 40.0, 20.0, 10.0], [110.0, 90.0, 100.0, 5.0]],
            ),
            (
                r#"<section><p style="height:30px"></p><div id=a class=f><b id=b style="height:90px;margin-top:20px"></b><div id=c style="height:10px;margin-top:40px"></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [110.0, 0.0, 20.0, 90.0], [20.0, 70.0, 20.0, 10.0], [110.0, 90.0, 100.0, 5.0]],
            ),
            (
                r#"<section><p style="height:30px"></p><div id=a class=f><b id=b style="height:90px"></b><div id=c style="height:10px"></div></div><p id=d></p></section>"#,
                &[[110.0, 0.0, 100.0, 90.0], [110.0, 0.0, 20.0, 90.0], [130.0, 0.0, 20.0, 10.0], [110.0, 90.0, 100.0, 5.0]],
            ),
            (
                r#"<section><p style="height:30px"></p><div id=a class=g style="grid-template-rows:80px"><b id=b style="height:60px;align-self:end"></b><div id=c style="height:10px"></div></div><p id=d></p></section>"#,
                &[[110.0, 0.0, 100.0, 80.0], [110.0, 20.0, 20.0, 60.0], [130.0, 0.0, 20.0, 10.0], [110.0, 80.0, 100.0, 5.0]],
            ),
        ],
    );
}

/// A flex line that a break made higher takes the items stretched to it along, and a container of a height of its own ends as
/// high as that, whatever its lines took (Edge 159; not compared with Chromium 152).
#[test]
fn a_flex_line_made_higher_stretches_its_items() {
    check(
        "flex-stretch",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block;contain:size} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section><div id=a class=f><div id=b><div style="height:30px"></div><div style="height:50px;break-before:column"></div></div><div id=c></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 100.0], [20.0, 0.0, 130.0, 100.0], [110.0, 50.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div id=a class=x><div id=b><div style="height:30px"></div><div style="height:50px;break-before:column"></div></div><div id=c></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 160.0, 100.0], [50.0, 0.0, 160.0, 100.0], [110.0, 50.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div id=a class=f style="height:120px"><div id=b><div style="height:30px"></div><div style="height:50px;break-before:column"></div></div><div id=c></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 100.0], [20.0, 0.0, 130.0, 100.0], [110.0, 20.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div id=a class=f style="align-items:start"><div id=b><div style="height:30px"></div><div style="height:50px;break-before:column"></div></div><div id=c></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 100.0], [20.0, 0.0, 20.0, 0.0], [110.0, 50.0, 100.0, 5.0]],
            ),
        ],
    );
}

/// The absolute boxes of a block the columns broke are laid out in it as high as its fragments are, the room breaks took
/// counted: 170 for boxes 40 and 70 high in columns 100 high; then broken in their turn, in the column their place down it is
/// in, one that would be on a line too (Edge 159; not compared with Chromium 152).
#[test]
fn an_absolute_box_is_laid_out_in_its_broken_block() {
    check(
        "absolute-in-broken",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block;contain:size} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} i{position:absolute;width:20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section><div style="position:relative;"><b style="height:40px"></b><b style="height:70px"></b><i id=a style="top:0;bottom:0"></i></div></section>"#,
                &[[0.0, 0.0, 130.0, 100.0]],
            ),
            (
                r#"<section><div style="position:relative;"><b style="height:40px"></b><b style="height:70px"></b><i id=a style="top:50%;height:30px"></i></div></section>"#,
                &[[0.0, 0.0, 130.0, 100.0]],
            ),
            (
                r#"<section><div style="position:relative;"><b style="height:40px"></b><b style="height:70px"></b><i id=a style="top:0;height:50%"></i></div></section>"#,
                &[[0.0, 0.0, 20.0, 85.0]],
            ),
            (
                r#"<section><div style="position:relative;"><b style="height:40px"></b><b style="height:70px"></b><i id=a style="height:30px;bottom:-20px"></i></div></section>"#,
                &[[110.0, 60.0, 20.0, 30.0]],
            ),
            (
                r#"<section><div style="position:relative;"><b style="height:40px"></b><b style="height:70px"></b><i id=a style="top:0;bottom:0;height:30px;margin:auto"></i></div></section>"#,
                &[[0.0, 70.0, 20.0, 30.0]],
            ),
            (
                r#"<section><div style="position:relative;min-height:120px"><b style="height:40px"></b><b style="height:70px"></b><i id=a style="height:30px;bottom:0"></i></div></section>"#,
                &[[110.0, 40.0, 20.0, 30.0]],
            ),
            (
                r#"<section><div style="position:relative;height:120px"><b style="height:40px"></b><b style="height:70px"></b><i id=a style="height:30px;bottom:0"></i></div></section>"#,
                &[[0.0, 0.0, 130.0, 100.0]],
            ),
            (
                r#"<section><div style="position:relative;display:flex;flex-direction:column"><b style="height:40px"></b><b style="height:70px"></b><i id=a style="top:50%;bottom:0"></i></div></section>"#,
                &[[0.0, 0.0, 130.0, 100.0]],
            ),
            (
                r#"<section><b style="height:100px"></b><div style="position:relative"><b style="height:40px"></b><b style="height:70px"></b><i id=a style="top:-60px;height:60px"></i></div></section>"#,
                &[[0.0, 40.0, 20.0, 60.0]],
            ),
            (
                r#"<section><div style="position:relative"><b style="height:40px"></b><b style="height:70px"></b><div id=a style="position:absolute;width:20px;height:50%;top:0"></div></div></section>"#,
                &[[0.0, 0.0, 20.0, 85.0]],
            ),
        ],
    );
}

/// So is one in the rows of a grid its lines name: from where the first starts to where the last ends in the grid's fragments. A
/// row that goes on in the next column starts where it did and ends there. With no inset it is
/// after what is before it, wherever that went (Edge 159; not compared with Chromium 152).
#[test]
fn an_absolute_box_follows_the_rows_its_lines_name() {
    check(
        "absolute-in-rows",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block;contain:size} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} i{position:absolute;width:20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section><div style="display:grid;position:relative;grid-template-rows:50px 80px"><b style="grid-row:2;height:60px;break-before:column"></b><i id=a style="grid-row:2;top:5px;height:30px"></i></div></section>"#,
                &[[0.0, 55.0, 20.0, 30.0]],
            ),
            (
                r#"<section><div style="display:grid;position:relative;grid-template-rows:50px 80px;align-items:end"><b style="grid-row:2;height:60px;break-before:column"></b><i id=a style="grid-row:2;height:30px"></i></div></section>"#,
                &[[110.0, 50.0, 20.0, 30.0]],
            ),
            (
                r#"<section><div style="display:grid;position:relative;grid-template-rows:50px auto"><div style="grid-row:2"><b style="height:40px"></b><b style="height:40px"></b></div><i id=a style="grid-row:2;height:30px;bottom:0"></i></div></section>"#,
                &[[110.0, 10.0, 20.0, 30.0]],
            ),
            (
                r#"<section><div style="display:grid;position:relative;grid-template-rows:50px auto 50px"><div style="grid-row:2"><b style="height:40px"></b><b style="height:40px"></b></div><i id=a style="grid-row:3;top:0;bottom:0"></i></div></section>"#,
                &[[110.0, 40.0, 20.0, 50.0]],
            ),
            (
                r#"<section><div style="display:grid;position:relative;grid-template-rows:50px auto 50px"><div style="grid-row:2"><b style="height:40px"></b><b style="height:40px"></b><i id=a style="grid-row:3;top:0;bottom:0"></i></div></div></section>"#,
                &[[110.0, 40.0, 20.0, 50.0]],
            ),
            (
                r#"<section><div style="display:grid;position:relative;grid-template-rows:50px auto 50px"><div style="grid-row:2"><b style="height:40px"></b><b style="height:40px"></b><i id=a style="grid-row:3;height:30px"></i></div></div></section>"#,
                &[[110.0, 40.0, 20.0, 30.0]],
            ),
            (
                r#"<section><div style="display:grid;position:relative;"><div><b style="height:40px"></b><b style="height:40px"></b><b style="height:40px"></b></div><i id=a style="bottom:-20px;height:30px"></i></div></section>"#,
                &[[110.0, 30.0, 20.0, 30.0]],
            ),
            (
                r#"<section><div style="position:relative;display:flex"><div><b style="height:70px"></b><b style="height:40px"></b><i id=a style="height:30px"></i></div></div></section>"#,
                &[[110.0, 40.0, 20.0, 30.0]],
            ),
        ],
    );
}

/// A box is as high as what is not to be cut goes below any of its columns, not what overflows a box or a row of a height of
/// its own; one that ends with a piece the columns cut goes no lower than its column, its last child's margin cut there too
/// (Edge 159; not compared with Chromium 152).
#[test]
fn a_box_is_as_high_as_what_overflows_its_columns() {
    check(
        "overflowed-columns",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block;contain:size} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} i{position:absolute;width:20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section><div id=a class=g style="grid-template-columns:50px 50px;"><div id=b><b style="height:150px"></b></div><div id=c><div style="height:250px"></div></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 320.0, 150.0], [0.0, 0.0, 270.0, 150.0], [50.0, 0.0, 270.0, 100.0], [220.0, 50.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div id=a class=g style="grid-template-columns:50px 50px;"><div id=b><b style="height:150px"></b></div><div id=c><div style="height:20px"></div></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 100.0, 150.0], [0.0, 0.0, 50.0, 150.0], [50.0, 0.0, 50.0, 100.0], [110.0, 0.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div id=a class=g style="grid-template-columns:50px 50px;"><div id=b><b style="height:150px"></b><b style="height:150px"></b></div><div id=c><div style="height:20px"></div></div></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 210.0, 150.0], [0.0, 0.0, 160.0, 150.0], [50.0, 0.0, 160.0, 100.0], [220.0, 0.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div id=a class=g style="grid-template-columns:50px;grid-template-rows:20px 100px"><b id=b style="height:150px"></b><div id=c style="break-before:column"></div></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 50.0, 150.0], [110.0, 0.0, 50.0, 100.0]],
            ),
            (
                r#"<section><div id=a><div id=b style="height:25px"><b id=c style="height:150px"></b></div><div id=d style="height:200px"></div></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 100.0, 25.0], [0.0, 0.0, 100.0, 150.0], [0.0, 0.0, 320.0, 100.0]],
            ),
            (
                r#"<section><div id=a style="display:flow-root"><div id=b style="height:90px;margin-bottom:30px"></div></div><p id=c></p></section>"#,
                &[[0.0, 0.0, 100.0, 100.0], [0.0, 0.0, 100.0, 90.0], [110.0, 0.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div id=a style="overflow:clip;height:80px"><div id=b style="height:300px"></div></div></section>"#,
                &[[0.0, 0.0, 100.0, 80.0], [0.0, 0.0, 100.0, 300.0]],
            ),
        ],
    );
}

/// What is not to be cut and overflows a column takes as much of the height of the box around it, when that has one of its own:
/// one 180 high around 150 in columns 100 high ends 30 down the second, one 120 high ends in the first and what follows is at the
/// second's top. At a column's top nothing goes on to the next one for want of room, empty boxes above it or not (Edge 159; not
/// compared with Chromium 152).
#[test]
fn what_overflows_a_column_takes_of_its_boxs_height() {
    check(
        "overflow-taken",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block;contain:size} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} i{position:absolute;width:20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section><div style="height:0px"></div><div id=a style="display:block;height:120px"><b id=b style="height:150px"></b></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 100.0, 120.0], [0.0, 0.0, 100.0, 150.0], [110.0, 0.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div style="height:0px"></div><div id=a style="display:block;height:180px"><b id=b style="height:150px"></b></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 210.0, 150.0], [0.0, 0.0, 100.0, 150.0], [110.0, 30.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div style="height:0px"></div><div id=a style="display:block;height:180px"><b id=b style="height:150px"></b><b id=c style="height:40px"></b></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 210.0, 150.0], [0.0, 0.0, 100.0, 150.0], [110.0, 0.0, 100.0, 40.0], [110.0, 30.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div style="height:0px"></div><div id=a style="display:block;height:350px"><b id=b style="height:40px"></b><b id=c style="height:150px"></b></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 320.0, 150.0], [0.0, 0.0, 100.0, 40.0], [110.0, 0.0, 100.0, 150.0], [330.0, 0.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div style="height:30px"></div><div id=a style="display:block;height:250px"><b id=b style="height:40px"></b><b id=c style="height:150px"></b></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 320.0, 150.0], [0.0, 30.0, 100.0, 40.0], [110.0, 0.0, 100.0, 150.0], [220.0, 30.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div style="height:0px"></div><div id=a style="display:grid;height:180px"><b id=b style="height:150px"></b></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 210.0, 150.0], [0.0, 0.0, 100.0, 150.0], [110.0, 30.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div style="height:30px"></div><div id=a style="display:grid;height:120px"><b id=b style="height:250px"></b></div><p id=d></p></section>"#,
                &[[110.0, 0.0, 100.0, 120.0], [110.0, 0.0, 100.0, 250.0], [220.0, 0.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div style="height:0px"></div><div id=a style="display:flex;align-items:start;height:250px"><b id=b style="height:150px"></b><b id=c style="height:30px"></b></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 210.0, 150.0], [0.0, 0.0, 0.0, 150.0], [0.0, 0.0, 0.0, 30.0], [220.0, 0.0, 100.0, 5.0]],
            ),
            (
                r#"<section><div style="height:0px"></div><div id=a style="display:flex;flex-direction:column;height:250px"><b id=b style="height:250px"></b></div><p id=d></p></section>"#,
                &[[0.0, 0.0, 100.0, 250.0], [0.0, 0.0, 100.0, 250.0], [110.0, 0.0, 100.0, 5.0]],
            ),
        ],
    );
}

/// Balanced columns of a `column-height` hold no more than their container is high, or may be, and their rows are as far apart as
/// that height puts them: 100 in three columns, 20 to each, goes on in a second row 40 down. So do those before a spanner, balanced
/// whatever `column-fill` says (Edge 159; not compared with Chromium 152).
#[test]
fn balanced_columns_of_a_height_hold_no_more_than_their_container() {
    check(
        "column-height-bound",
        "body{margin:0;font:10px/10px Arial} section{width:540px;height:100px;margin:0 0 30px} b{display:block;padding:0} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} i{position:absolute;width:20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section><div id=a style="columns:3;column-gap:20px;width:170px;column-height:40px;row-gap:0;height:20px"><b id=b style="height:100px"></b></div></section>"#,
                &[[0.0, 0.0, 170.0, 20.0], [0.0, 0.0, 170.0, 53.344]],
            ),
            (
                r#"<section><div id=a style="columns:3;column-gap:20px;width:170px;column-height:40px;height:30px;row-gap:10px"><b id=b style="height:250px"></b></div></section>"#,
                &[[0.0, 0.0, 170.0, 30.0], [0.0, 0.0, 170.0, 123.344]],
            ),
            (
                r#"<section><div id=a style="columns:3;column-gap:20px;width:170px;column-height:40px;row-gap:0;max-height:10px"><b id=b style="height:60px"></b></div></section>"#,
                &[[0.0, 0.0, 170.0, 10.0], [0.0, 0.0, 170.0, 50.0]],
            ),
            (
                r#"<section><div id=a style="columns:3;column-gap:20px;width:170px;column-height:40px;row-gap:0;height:20px;column-fill:auto"><b id=b style="height:100px"></b></div></section>"#,
                &[[0.0, 0.0, 170.0, 20.0], [0.0, 0.0, 170.0, 40.0]],
            ),
            (
                r#"<section><div id=a style="columns:3;column-gap:20px;width:170px;column-height:40px;row-gap:0;height:20px"><b id=b style="height:130px"></b><b id=c style="height:10px;column-span:all"></b></div></section>"#,
                &[[0.0, 0.0, 170.0, 20.0], [0.0, 0.0, 170.0, 83.344], [0.0, 83.34400000000005, 170.0, 10.0]],
            ),
            (
                r#"<section><div id=a style="columns:3;column-gap:20px;width:170px;column-height:40px;height:10px;row-gap:10px"><b id=b style="height:60px"></b><b id=c style="height:10px;column-span:all"></b><b id=d style="height:60px"></b></div></section>"#,
                &[[0.0, 0.0, 170.0, 10.0], [0.0, 0.0, 170.0, 60.0], [0.0, 60.0, 170.0, 10.0], [0.0, 70.0, 170.0, 40.0]],
            ),
            (
                r#"<section><div id=a style="columns:3;column-gap:20px;width:170px;column-height:40px;row-gap:0;height:20px;column-fill:auto"><b id=b style="height:100px"></b><b id=c style="height:10px;column-span:all"></b><b id=d style="height:100px"></b></div></section>"#,
                &[[0.0, 0.0, 170.0, 20.0], [0.0, 0.0, 170.0, 53.344], [0.0, 53.34400000000005, 170.0, 10.0], [0.0, 63.34400000000005, 170.0, 56.656]],
            ),
        ],
    );
}

/// A grid laid out at a width, then at another, then at the first again, which its cached layout answers: the area of the absolute
/// box it contains is that layout's, not the last one's.
#[test]
fn the_area_of_an_absolute_box_is_of_the_layout_the_columns_take() {
    let html = "<!doctype html><style>body{margin:0} section{columns:3;column-gap:0;column-fill:auto;width:60vw;height:20vh} \
        .g{display:grid;position:relative;grid-template-columns:50% 50%;grid-template-rows:60px 60px 60px} b{height:60px} \
        #a{position:absolute;grid-area:2/2/4/3;inset:0;height:auto}</style>\
        <section><div class=g><b></b><b></b><b></b><b></b><b></b><b></b><div id=a></div></div></section>";
    let dir = std::env::temp_dir().join(format!("lf-area-of-a-layout-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), html).unwrap();
    let open = || -> View { lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 600.0, 500.0, None).unwrap().view };
    let area = |view: &mut View, (width, height): (f64, f64)| {
        view.resize_viewport(width, height);
        view.reflow();
        view.box_shown(view.page.nodes.iter().position(|node| node.name.as_deref() == Some("a")).unwrap()).unwrap()
    };
    let mut view = open();
    for size in [(600.0, 500.0), (900.0, 500.0), (600.0, 450.0), (900.0, 450.0), (600.0, 400.0)] {
        assert_eq!(area(&mut view, size), area(&mut open(), size), "{size:?}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// An absolute box with neither `top` nor `bottom` in a flex container the columns broke is as far down it as before, whatever is
/// beside it: from its start, or its middle as laid out, and from its end as the breaks left it when it is aligned there. So it
/// is when the container is its containing block and when an ancestor is (Edge 159; not compared with Chromium 152).
#[test]
fn an_absolute_box_is_as_far_down_a_broken_flex_container_as_before() {
    check(
        "absolute-in-flex",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block;contain:size} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} i{position:absolute;width:20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex;align-items:start"><div><b id=b style="height:40px"></b><b id=c style="height:100px"></b></div><i id=d style="height:30px"></i></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 0.0, 40.0], [110.0, 0.0, 0.0, 100.0], [0.0, 0.0, 20.0, 30.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex;align-items:center"><i id=d style="height:30px"></i><div><b id=b style="height:40px"></b><b id=c style="height:100px"></b></div></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 55.0, 20.0, 30.0], [0.0, 0.0, 0.0, 40.0], [110.0, 0.0, 0.0, 100.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex;align-items:end"><i id=d style="height:30px"></i><div><b id=b style="height:40px"></b><b id=c style="height:100px"></b></div></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [110.0, 70.0, 20.0, 30.0], [0.0, 0.0, 0.0, 40.0], [110.0, 0.0, 0.0, 100.0]],
            ),
            (
                r#"<section><p style="height:40px"></p><div id=a style="display:flex;align-items:center;height:250px"><div><b id=b style="height:40px"></b><b id=c style="height:100px"></b></div><i id=d style="height:30px"></i></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [110.0, 0.0, 0.0, 40.0], [220.0, 0.0, 0.0, 100.0], [110.0, 50.0, 20.0, 30.0]],
            ),
            (
                r#"<section><p style="height:40px"></p><div id=a style="display:flex;flex-direction:column;justify-content:end"><i id=d style="height:30px"></i><div style="height:150px"></div></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [110.0, 60.0, 20.0, 30.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex;position:relative;align-items:start"><div><b id=b style="height:40px"></b><b id=c style="height:100px"></b></div><i id=d style="height:30px"></i></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 0.0, 40.0], [110.0, 0.0, 0.0, 100.0], [0.0, 0.0, 20.0, 30.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex;position:relative;align-items:center"><i id=d style="height:30px"></i><div><b id=b style="height:40px"></b><b id=c style="height:100px"></b></div></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 55.0, 20.0, 30.0], [0.0, 0.0, 0.0, 40.0], [110.0, 0.0, 0.0, 100.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex;position:relative;align-items:end"><i id=d style="height:30px"></i><div><b id=b style="height:40px"></b><b id=c style="height:100px"></b></div></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [110.0, 70.0, 20.0, 30.0], [0.0, 0.0, 0.0, 40.0], [110.0, 0.0, 0.0, 100.0]],
            ),
            (
                r#"<section><p style="height:40px"></p><div id=a style="display:flex;position:relative;align-items:center;height:250px"><div><b id=b style="height:40px"></b><b id=c style="height:100px"></b></div><i id=d style="height:30px"></i></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [110.0, 0.0, 0.0, 40.0], [220.0, 0.0, 0.0, 100.0], [110.0, 50.0, 20.0, 30.0]],
            ),
            (
                r#"<section><p style="height:40px"></p><div id=a style="display:flex;position:relative;flex-direction:column;justify-content:end"><i id=d style="height:30px"></i><div style="height:150px"></div></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [110.0, 60.0, 20.0, 30.0]],
            ),
        ],
    );
}

/// A multi-column container in an item of a flex container or a grid that outer columns break goes on in them in rows, as one in a
/// block does. An item stretched, or in a column, is as high as unbroken all the same; one that is not is as high as its rows
/// (Edge 159; not compared with Chromium 152).
#[test]
fn nested_columns_go_on_in_rows_through_flex_and_grid_items() {
    check(
        "nested-in-items",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} i{position:absolute;width:20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex"><b id=b style="columns:2;column-gap:4px;column-fill:auto;width:84px;height:auto;"><b id=c style="height:150px"></b></b></div><p id=e></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 194.0, 100.0], [0.0, 0.0, 84.0, 100.0], [110.0, 50.0, 100.0, 5.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex"><b id=b style="columns:2;column-gap:4px;column-fill:auto;width:84px;height:auto;"><b id=c style="height:250px"></b></b></div><p id=e></p></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 304.0, 100.0], [0.0, 0.0, 150.0, 100.0], [220.0, 50.0, 100.0, 5.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex;align-items:start"><b id=b style="columns:2;column-gap:4px;column-fill:auto;width:84px;height:auto;"><b id=c style="height:250px"></b></b></div><p id=e></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 194.0, 100.0], [0.0, 0.0, 150.0, 100.0], [110.0, 50.0, 100.0, 5.0]],
            ),
            (
                r#"<section><p style="height:40px"></p><div id=a style="display:flex"><b id=b style="columns:2;column-gap:4px;column-fill:auto;width:84px;height:auto;"><b id=c style="height:150px"></b></b></div><p id=e></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 194.0, 100.0], [0.0, 0.0, 150.0, 100.0], [110.0, 90.0, 100.0, 5.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex;flex-direction:column"><b id=b style="columns:2;column-gap:4px;column-fill:auto;width:84px;height:auto;"><b id=c style="height:250px"></b></b></div><p id=e></p></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 304.0, 100.0], [0.0, 0.0, 150.0, 100.0], [220.0, 50.0, 100.0, 5.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:grid"><b id=b style="columns:2;column-gap:4px;column-fill:auto;width:84px;height:auto;"><b id=c style="height:150px"></b></b></div><p id=e></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 194.0, 100.0], [0.0, 0.0, 84.0, 100.0], [110.0, 50.0, 100.0, 5.0]],
            ),
            (
                r#"<section><p style="height:40px"></p><div id=a style="display:grid"><b id=b style="columns:2;column-gap:4px;column-fill:auto;width:84px;height:auto;"><b id=c style="height:250px"></b></b></div><p id=e></p></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 304.0, 100.0], [0.0, 0.0, 194.0, 100.0], [220.0, 90.0, 100.0, 5.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex"><div><b id=b style="columns:2;column-gap:4px;column-fill:auto;width:84px;height:auto;"><b id=c style="height:150px"></b></b></div></div><p id=e></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 84.0, 100.0], [0.0, 0.0, 84.0, 100.0], [110.0, 50.0, 100.0, 5.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex;flex-wrap:wrap;width:100px"><b id=d style="width:90px;height:20px"></b><b id=b style="columns:2;column-gap:4px;column-fill:auto;width:84px;height:auto;"><b id=c style="height:150px"></b></b></div><p id=e></p></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 90.0, 20.0], [0.0, 0.0, 194.0, 100.0], [0.0, 20.0, 84.0, 80.0], [110.0, 70.0, 100.0, 5.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a style="display:flex;align-items:start"><b id=b style="columns:2;column-gap:4px;column-fill:auto;width:84px;height:auto;"><div id=c style="height:150px"></div></b><b id=d style="height:80px;width:9px"></b></div><p id=e></p></section>"#,
                &[[0.0, 0.0, 100.0, 100.0], [0.0, 0.0, 84.0, 100.0], [0.0, 0.0, 84.0, 100.0], [84.0, 0.0, 9.0, 80.0], [110.0, 0.0, 100.0, 5.0]],
            ),
        ],
    );
}

/// Balanced columns are made taller until no break is where one is to be avoided, before a block or a flex line, by what the blocks
/// cut or pushed on lack; not for a grid's row that starts where a column ends (Edge 159; not compared with Chromium 152).
#[test]
fn balanced_columns_are_as_high_as_breaks_to_avoid_need() {
    check(
        "balanced-avoiding",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block;width:50px} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} i{position:absolute;width:20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section style="columns:2;column-fill:balance;height:auto;width:210px;"><div id=a style=""><b id=b style="height:25px;"></b><b id=c style="height:50px;"></b><b id=d style="height:25px;break-before:avoid"></b><b id=e style="height:50px;"></b></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 50.0, 25.0], [0.0, 25.0, 50.0, 50.0], [0.0, 75.0, 50.0, 25.0], [110.0, 0.0, 50.0, 50.0]],
            ),
            (
                r#"<section style="columns:2;column-fill:balance;height:auto;width:210px;"><div id=a style=""><b id=b style="height:25px;"></b><b id=c style="height:50px;break-before:avoid"></b><b id=d style="height:25px;break-before:avoid"></b><b id=e style="height:50px;break-before:avoid"></b></div></section>"#,
                &[[0.0, 0.0, 100.0, 150.0], [0.0, 0.0, 50.0, 25.0], [0.0, 25.0, 50.0, 50.0], [0.0, 75.0, 50.0, 25.0], [0.0, 100.0, 50.0, 50.0]],
            ),
            (
                r#"<section style="columns:2;column-fill:balance;height:auto;width:210px;"><div id=a style=""><b id=b style="height:60px;"></b><b id=c style="height:20px;"></b><b id=d style="height:20px;break-before:avoid"></b><b id=e style="height:60px;break-before:avoid"></b></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 50.0, 60.0], [110.0, 0.0, 50.0, 20.0], [110.0, 20.0, 50.0, 20.0], [110.0, 40.0, 50.0, 60.0]],
            ),
            (
                r#"<section style="columns:2;column-fill:balance;height:auto;width:210px;columns:3"><div id=a style=""><b id=b style="height:25px;"></b><b id=c style="height:50px;"></b><b id=d style="height:25px;break-before:avoid"></b><b id=e style="height:50px;break-before:avoid"></b></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 50.0, 25.0], [73.328, 0.0, 50.0, 50.0], [73.328, 50.0, 50.0, 25.0], [73.328, 0.0, 123.344, 100.0]],
            ),
            (
                r#"<section style="columns:2;column-fill:balance;height:auto;width:210px;"><div id=a style="display:flex;flex-wrap:wrap;width:50px"><b id=b style="height:25px;"></b><b id=c style="height:50px;"></b><b id=d style="height:25px;break-before:avoid"></b><b id=e style="height:50px;"></b></div></section>"#,
                &[[0.0, 0.0, 160.0, 100.0], [0.0, 0.0, 50.0, 25.0], [0.0, 25.0, 50.0, 50.0], [0.0, 75.0, 50.0, 25.0], [110.0, 0.0, 50.0, 50.0]],
            ),
            (
                r#"<section style="columns:2;column-fill:balance;height:auto;width:210px;"><div id=a style="display:flex;flex-wrap:wrap;width:50px"><b id=b style="height:40px;"></b><b id=c style="height:40px;break-before:avoid"></b><b id=d style="height:40px;break-before:avoid"></b><b id=e style="height:40px;"></b></div></section>"#,
                &[[0.0, 0.0, 160.0, 120.0], [0.0, 0.0, 50.0, 40.0], [0.0, 40.0, 50.0, 40.0], [0.0, 80.0, 50.0, 40.0], [110.0, 0.0, 50.0, 40.0]],
            ),
            (
                r#"<section style="columns:2;column-fill:balance;height:auto;width:210px;"><div id=a style="display:grid"><b id=b style="height:25px;"></b><b id=c style="height:50px;"></b><b id=d style="height:25px;break-before:avoid"></b><b id=e style="height:50px;"></b></div></section>"#,
                &[[0.0, 0.0, 210.0, 75.0], [0.0, 0.0, 50.0, 25.0], [0.0, 25.0, 50.0, 50.0], [110.0, 0.0, 50.0, 25.0], [110.0, 25.0, 50.0, 50.0]],
            ),
        ],
    );
}

/// A row that a break moves to the next column's top, out of the gap above it, starts higher by that gap; when an item goes on across
/// the gap, the row ends where it did all the same, its stretched items as much higher, and the rows below stay where they were
/// (Edge 159; not compared with Chromium 152).
#[test]
fn a_row_an_item_spans_the_gap_above_ends_where_it_did() {
    check(
        "spanned-gap",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block;width:20px} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} i{position:absolute;width:20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section><p style="height:0px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:40px 40px 40px 40px"><b id=b style="grid-column:1;grid-row:1/-1;"></b><b id=c style="grid-column:2;grid-row:2;"></b><b id=d style="grid-column:2;grid-row:3;"></b><b id=e style="grid-column:2;grid-row:4;"></b></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 240.0, 100.0], [20.0, 60.0, 20.0, 40.0], [130.0, 0.0, 20.0, 60.0], [130.0, 0.0, 130.0, 100.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:40px 40px 40px 40px"><b id=b style="grid-column:1;grid-row:2/4;"></b><b id=d style="grid-column:2;grid-row:3;"></b><b id=e style="grid-column:2;grid-row:4;"></b></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 130.0, 100.0], [130.0, 0.0, 20.0, 60.0], [130.0, 0.0, 130.0, 100.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:40px 40px 40px 40px"><b id=b style="grid-column:1;grid-row:1/3;"></b><b id=d style="grid-column:2;grid-row:3;"></b><b id=e style="grid-column:2;grid-row:4;"></b></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 20.0, 100.0], [130.0, 0.0, 20.0, 40.0], [130.0, 60.0, 20.0, 40.0]],
            ),
            (
                r#"<section><p style="height:15px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:80px 40px 50px"><b id=b style="grid-column:1;grid-row:1/-1;"></b><b id=d style="grid-column:2;grid-row:2;"></b><b id=e style="grid-column:2;grid-row:3;"></b></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 240.0, 100.0], [130.0, 0.0, 20.0, 55.0], [130.0, 0.0, 130.0, 100.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:40px 40px 40px 40px;align-items:start"><b id=b style="grid-column:1;grid-row:1/-1;"></b><b id=d style="grid-column:2;grid-row:3;height:20px"></b><b id=e style="grid-column:2;grid-row:4;height:20px"></b></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 20.0, 0.0], [130.0, 0.0, 20.0, 20.0], [130.0, 80.0, 20.0, 20.0]],
            ),
        ],
    );
}

/// The rows with no item above a grid's first one are pieces each, as those between two items are: a break takes the gap it is in
/// (Edge 159; not compared with Chromium 152).
#[test]
fn the_gaps_of_empty_rows_above_a_grid_s_first_item_are_cut() {
    check(
        "empty-rows-above",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block;width:20px} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} i{position:absolute;width:20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section><p style="height:0px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:40px 40px 40px 40px"><b id=b style="grid-column:2;grid-row:4;"></b></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [130.0, 60.0, 20.0, 40.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:40px 40px 40px 40px"><b id=b style="grid-column:2;grid-row:3;"></b></div></section>"#,
                &[[0.0, 0.0, 210.0, 100.0], [130.0, 0.0, 20.0, 40.0]],
            ),
            (
                r#"<section><p style="height:15px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:20px 20px 20px 20px 20px 20px"><b id=b style="grid-column:2;grid-row:4;"></b><b id=c style="grid-column:2;grid-row:6;"></b></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [130.0, 35.0, 20.0, 20.0], [240.0, 0.0, 20.0, 20.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:40px 40px 40px 40px;padding-top:5px"><b id=b style="grid-column:2;grid-row:3;"></b></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [130.0, 25.0, 20.0, 40.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:90px 90px 90px"><b id=b style="grid-column:2;grid-row:3;"></b></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [240.0, 0.0, 20.0, 90.0]],
            ),
        ],
    );
}

/// A subgrid in the rows of a grid that breaks take gaps from ends with the last of its rows, not as high as it was laid out
/// (Edge 159; not compared with Chromium 152).
#[test]
fn a_subgrid_ends_with_the_last_of_its_rows() {
    check(
        "subgrid-end",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block;width:20px} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} i{position:absolute;width:20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section><p style="height:0px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:90px 90px 90px"><div id=b class=g style="grid-column:1/-1;grid-row:1/-1;grid-template-columns:subgrid;grid-template-rows:subgrid;"><b id=c style="grid-column:2;grid-row:1;"></b><b id=d style="grid-column:2;grid-row:2;"></b><b id=e style="grid-column:2;grid-row:3;"></b></div></div></section>"#,
                &[[0.0, 0.0, 430.0, 100.0], [0.0, 0.0, 260.0, 100.0], [20.0, 0.0, 20.0, 90.0], [130.0, 0.0, 20.0, 90.0], [240.0, 0.0, 20.0, 90.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:40px 40px 40px 40px"><div id=b class=g style="grid-column:1/-1;grid-row:1/-1;grid-template-columns:subgrid;grid-template-rows:subgrid;"><b id=c style="grid-column:2;grid-row:2;"></b></div></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 150.0, 100.0], [20.0, 60.0, 20.0, 40.0]],
            ),
            (
                r#"<section><p style="height:0px"></p><div id=a class=g style="row-gap:20px;grid-template-rows:40px 40px 40px 40px"><div id=b class=g style="grid-column:1/-1;grid-row:1/-1;grid-template-columns:subgrid;grid-template-rows:subgrid;padding-top:5px"><b id=c style="grid-column:2;grid-row:3;"></b></div></div></section>"#,
                &[[0.0, 0.0, 320.0, 100.0], [0.0, 0.0, 150.0, 100.0], [130.0, 0.0, 20.0, 40.0]],
            ),
        ],
    );
}

/// A flex line at the very end of a balanced column lacks what its highest item does, not its first one: 5 beside 25 to be kept with
/// the line above it make the columns 25 taller (Edge 159; not compared with Chromium 152).
#[test]
fn a_flex_line_at_a_column_s_end_lacks_its_highest_item() {
    check(
        "line-at-the-end",
        "body{margin:0;font:10px/10px Arial} section{columns:5;column-gap:10px;column-fill:auto;width:540px;height:100px;margin:0 0 30px} b{display:block;width:40px} p{margin:0;height:5px} .g{display:grid;grid-template-columns:20px 20px} i{position:absolute;width:20px} .f{display:flex} .f>*{width:20px} .x{display:flex;flex-wrap:wrap} .x>*{width:50px}",
        &[
            (
                r#"<section style="columns:2;column-fill:balance;height:auto;width:210px"><div id=a style="display:flex;flex-wrap:wrap;width:85px"><b style="height:5px"></b><b id=k style="height:25px;"></b><b style="height:5px"></b><b id=l style="height:50px;"></b><b style="height:5px"></b><b id=m style="height:25px;break-before:avoid"></b><b style="height:5px"></b><b id=n style="height:50px;"></b></div></section>"#,
                &[[0.0, 0.0, 195.0, 100.0], [40.0, 0.0, 40.0, 25.0], [40.0, 25.0, 40.0, 50.0], [40.0, 75.0, 40.0, 25.0], [150.0, 0.0, 40.0, 50.0]],
            ),
            (
                r#"<section style="columns:2;column-fill:balance;height:auto;width:210px"><div id=a style="display:flex;flex-wrap:wrap;width:85px"><b style="height:5px"></b><b id=k style="height:25px;"></b><b style="height:5px"></b><b id=l style="height:50px;break-before:avoid"></b><b style="height:5px"></b><b id=m style="height:25px;break-before:avoid"></b><b style="height:5px"></b><b id=n style="height:50px;break-before:avoid"></b></div></section>"#,
                &[[0.0, 0.0, 85.0, 150.0], [40.0, 0.0, 40.0, 25.0], [40.0, 25.0, 40.0, 50.0], [40.0, 75.0, 40.0, 25.0], [40.0, 100.0, 40.0, 50.0]],
            ),
            (
                r#"<section style="columns:2;column-fill:balance;height:auto;width:210px"><div id=a style="display:flex;flex-wrap:wrap;width:85px"><b style="height:5px"></b><b id=k style="height:40px;"></b><b style="height:5px"></b><b id=l style="height:40px;"></b><b style="height:5px"></b><b id=m style="height:40px;break-before:avoid"></b><b style="height:5px"></b><b id=n style="height:40px;"></b></div></section>"#,
                &[[0.0, 0.0, 195.0, 120.0], [40.0, 0.0, 40.0, 40.0], [40.0, 40.0, 40.0, 40.0], [40.0, 80.0, 40.0, 40.0], [150.0, 0.0, 40.0, 40.0]],
            ),
            (
                r#"<section style="columns:2;column-fill:balance;height:auto;width:210px"><div id=a style="display:flex;flex-wrap:wrap;width:85px"><b style="height:5px"></b><b id=k style="height:60px;"></b><b style="height:5px"></b><b id=l style="height:20px;"></b><b style="height:5px"></b><b id=m style="height:20px;break-before:avoid"></b><b style="height:5px"></b><b id=n style="height:60px;"></b></div></section>"#,
                &[[0.0, 0.0, 195.0, 100.0], [40.0, 0.0, 40.0, 60.0], [40.0, 60.0, 40.0, 20.0], [40.0, 80.0, 40.0, 20.0], [150.0, 0.0, 40.0, 60.0]],
            ),
        ],
    );
}
