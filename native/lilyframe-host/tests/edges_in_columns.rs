//! Where columns end around the block-start edges of boxes, and a fieldset's own breaks, as Chromium 152 has them.
use lilyframe_host::view::View;

/// The boxes of the elements whose `id` is one letter, in the content's order.
fn boxes(name: &str, style: &str, content: &str) -> Vec<[f64; 4]> {
    let dir = std::env::temp_dir().join(format!("lf-edges-in-columns-{name}-{}", std::process::id()));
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

/// No column ends between a box's block-start border, padding or first top margin and what comes first in it.
#[test]
fn a_box_moves_on_with_its_block_start_edges() {
    check(
        "edges",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px} p{margin:0;width:20px} .r{break-inside:avoid} .w{contain:size;height:90px} .e{padding-top:20px} .c{display:flex;flex-direction:column} .g{display:grid} table{border-spacing:0} td{padding:0}",
        &[
            (r#"<section><p id=a style="height:70px"></p><div id=b class=e><p id=c class=r style="height:50px"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 70.0], [110.0, 20.0, 20.0, 50.0], [110.0, 70.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="border-top:5px solid;padding-top:20px"><div id=c style="padding-top:7px"><p id=d style="height:50px"></p></div></div><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 82.0], [110.0, 25.0, 100.0, 57.0], [110.0, 32.0, 20.0, 50.0], [110.0, 82.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:85px"></p><div id=b class=e><div id=c>a<br>b</div></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 85.0], [110.0, 0.0, 100.0, 60.0], [110.0, 20.0, 100.0, 40.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:95px"></p><div id=b style="display:flow-root"><p id=c class=r style="height:50px;margin-top:15px"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 95.0], [110.0, 0.0, 100.0, 65.0], [110.0, 15.0, 20.0, 50.0], [110.0, 65.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><table id=b><tr id=c><td id=d class=e><p id=e class=r style="height:50px"></p></table><p id=f style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 20.0, 70.0], [110.0, 0.0, 20.0, 70.0], [110.0, 0.0, 20.0, 70.0], [110.0, 20.0, 20.0, 50.0], [110.0, 70.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b class=e style="display:flex"><p id=c class=r style="height:50px"></p><p id=d class=r style="height:30px"></p></div><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 70.0], [110.0, 20.0, 20.0, 50.0], [130.0, 20.0, 20.0, 30.0], [110.0, 70.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:100px"></p><div id=b class=e><p id=c class=r style="height:60px"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 100.0], [110.0, 0.0, 100.0, 80.0], [110.0, 20.0, 20.0, 60.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b class=e style="height:60px"><p id=c class=r style="height:50px"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 80.0], [110.0, 20.0, 20.0, 50.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:5px"></p><div id=b style="break-before:column;padding-top:25px"><p id=c class=r style="height:60px"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 5.0], [110.0, 0.0, 100.0, 85.0], [110.0, 25.0, 20.0, 60.0], [110.0, 85.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b class=e><p id=c style="height:30px;break-before:column"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 100.0, 50.0], [110.0, 20.0, 20.0, 30.0], [110.0, 50.0, 20.0, 10.0]]),
        ],
    );
}

/// A first child kept whole that is higher than a column with the edges above it has the next column alone, these at the top of theirs.
#[test]
fn what_is_too_high_under_its_box_s_edges_goes_on_without_them() {
    check(
        "high",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px} p{margin:0;width:20px} .r{break-inside:avoid} .w{contain:size;height:90px} .e{padding-top:20px} .c{display:flex;flex-direction:column} .g{display:grid} table{border-spacing:0} td{padding:0}",
        &[
            (r#"<section><p id=a style="height:30px"></p><div id=b class=e><p id=c class=w></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 210.0, 100.0], [220.0, 0.0, 20.0, 90.0], [220.0, 90.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:0px"></p><div id=b class=e><p id=c class=w></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 0.0], [0.0, 0.0, 210.0, 100.0], [110.0, 0.0, 20.0, 90.0], [110.0, 90.0, 20.0, 10.0]]),
            (r#"<section><div id=a class=e><p id=b class=w></p></div><p id=c style="height:10px"></p></section>"#, &[[0.0, 0.0, 210.0, 100.0], [110.0, 0.0, 20.0, 90.0], [110.0, 90.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b class=e><div id=c><p id=d class=w></p></div></div><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 210.0, 100.0], [110.0, 0.0, 210.0, 100.0], [220.0, 0.0, 20.0, 90.0], [220.0, 90.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b class=e style="display:flex"><p id=c class=r style="height:40px"></p><p id=d class=w></p></div><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 210.0, 100.0], [110.0, 20.0, 20.0, 40.0], [240.0, 0.0, 20.0, 90.0], [220.0, 90.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:0px"></p><div id=b class=e style="display:flex"><p id=c class=r style="height:40px"></p><p id=d class=w></p></div><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 0.0], [0.0, 0.0, 210.0, 100.0], [0.0, 20.0, 20.0, 40.0], [130.0, 0.0, 20.0, 90.0], [110.0, 90.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b class=e style="display:flex"><div id=c><p id=d class=w></p></div></div><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 210.0, 100.0], [110.0, 0.0, 130.0, 100.0], [220.0, 0.0, 20.0, 90.0], [220.0, 90.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><table id=b><tr id=c><td id=d class=e><p id=e class=w></p></table><p id=f style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 130.0, 100.0], [110.0, 0.0, 130.0, 100.0], [110.0, 0.0, 130.0, 100.0], [220.0, 0.0, 20.0, 90.0], [220.0, 90.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:50px"></p><div id=b class=e><div id=c><p id=d class=r style="height:90px"></p></div></div><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 50.0], [110.0, 0.0, 210.0, 100.0], [110.0, 0.0, 210.0, 100.0], [110.0, 0.0, 130.0, 100.0], [220.0, 10.0, 20.0, 10.0]]),
            (r#"<section><div id=a style="border:20px solid;box-decoration-break:clone"><p id=b class=w></p></div><p id=c style="height:10px"></p></section>"#, &[[0.0, 0.0, 100.0, 130.0], [20.0, 20.0, 20.0, 90.0], [110.0, 0.0, 20.0, 10.0]]),
        ],
    );
}

/// A column may end between the block-start edges of a grid, or of a flex container in columns, and their first item.
#[test]
fn the_edges_of_a_grid_and_of_a_flex_container_in_columns_are_left_behind() {
    check(
        "apart",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px} p{margin:0;width:20px} .r{break-inside:avoid} .w{contain:size;height:90px} .e{padding-top:20px} .c{display:flex;flex-direction:column} .g{display:grid} table{border-spacing:0} td{padding:0}",
        &[
            (r#"<section><p id=a style="height:85px"></p><div id=b class="g e"><p id=c class=r style="height:50px"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 85.0], [0.0, 0.0, 210.0, 100.0], [110.0, 5.0, 20.0, 50.0], [110.0, 55.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b class="g e"><p id=c class=r style="height:50px"></p><p id=d class=r style="height:50px"></p></div><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 210.0, 100.0], [110.0, 0.0, 20.0, 50.0], [110.0, 50.0, 20.0, 50.0], [220.0, 0.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:50px"></p><div id=b class=g style="padding-top:120px"><p id=c class=r style="height:60px"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 50.0], [0.0, 0.0, 320.0, 100.0], [220.0, 0.0, 20.0, 60.0], [220.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:100px"></p><div id=b class="g e"><p id=c class=r style="height:60px"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 100.0], [110.0, 0.0, 100.0, 80.0], [110.0, 20.0, 20.0, 60.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:50px"></p><div id=b class="g e" style="grid-template-rows:15px 60px"><p id=c class=r style="height:60px;grid-row:2"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 50.0], [0.0, 0.0, 210.0, 100.0], [110.0, 0.0, 20.0, 60.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b class="g e"><p id=c style="height:30px;break-before:column"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 210.0, 100.0], [220.0, 0.0, 20.0, 30.0], [220.0, 30.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:50px"></p><div id=b style="padding-top:30px"><div id=c class=g style="padding-top:5px"><p id=d class=r style="height:60px"></p></div></div><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 50.0], [0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 210.0, 100.0], [110.0, 0.0, 20.0, 60.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:50px"></p><div id=b class="c e"><p id=c class=r style="height:60px"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 50.0], [0.0, 0.0, 210.0, 100.0], [110.0, 0.0, 20.0, 60.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:85px"></p><div id=b class="c e"><p id=c class=r style="height:60px"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 85.0], [110.0, 0.0, 100.0, 80.0], [110.0, 20.0, 20.0, 60.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:50px"></p><div id=b class="c e" style="flex-direction:column-reverse"><p id=c class=r style="height:60px"></p><p id=d class=r style="height:50px"></p></div><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 50.0], [0.0, 0.0, 320.0, 100.0], [220.0, 0.0, 20.0, 60.0], [110.0, 0.0, 20.0, 50.0], [220.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:50px"></p><div id=b class="c" style="padding-top:120px"><p id=c class=r style="height:60px"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 50.0], [110.0, 0.0, 210.0, 120.0], [220.0, 0.0, 20.0, 60.0], [220.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b class="c e"><p id=c style="height:30px;break-before:column"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 210.0, 100.0], [220.0, 0.0, 20.0, 30.0], [220.0, 30.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:50px"></p><div id=b class="c e"><div id=c class=c style="padding-top:5px"><p id=d class=r style="height:60px"></p></div></div><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 50.0], [0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 210.0, 100.0], [110.0, 0.0, 20.0, 60.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:50px"></p><div id=b class="g e" style="break-inside:avoid"><p id=c class=r style="height:60px"></p></div><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 50.0], [110.0, 0.0, 100.0, 80.0], [110.0, 20.0, 20.0, 60.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><div id=b class=e><div id=c class=g><p id=d class=w></p></div></div><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 210.0, 100.0], [220.0, 0.0, 100.0, 90.0], [220.0, 0.0, 20.0, 90.0], [220.0, 90.0, 20.0, 10.0]]),
        ],
    );
}

/// The breaks a fieldset asks for or avoids, the columns it spans and the edges its fragments repeat are its own, not its content's.
#[test]
fn a_fieldset_breaks_as_it_asks_itself() {
    check(
        "fieldset",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px} p{margin:0;width:20px} fieldset{margin:0;padding:0;border:2px solid;min-width:0} legend{padding:0;width:30px} .r{break-inside:avoid}",
        &[
            (r#"<section><p id=a style="height:60px"></p><fieldset id=b style="break-inside:avoid"><legend id=c><p id=d style="height:10px"></p></legend><p id=e style="height:30px"></p><p id=f style="height:30px"></p></fieldset><p id=g style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 60.0], [110.0, 0.0, 100.0, 72.0], [112.0, 0.0, 30.0, 10.0], [112.0, 0.0, 20.0, 10.0], [112.0, 10.0, 20.0, 30.0], [112.0, 40.0, 20.0, 30.0], [110.0, 72.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><fieldset id=b style="break-before:column"><legend id=c><p id=d style="height:10px"></p></legend><p id=e style="height:30px"></p></fieldset><p id=f style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 100.0, 42.0], [112.0, 0.0, 30.0, 10.0], [112.0, 0.0, 20.0, 10.0], [112.0, 10.0, 20.0, 30.0], [110.0, 42.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><fieldset id=b style="break-after:column"><legend id=c><p id=d style="height:10px"></p></legend><p id=e style="height:30px"></p></fieldset><p id=f style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [0.0, 30.0, 100.0, 42.0], [2.0, 30.0, 30.0, 10.0], [2.0, 30.0, 20.0, 10.0], [2.0, 40.0, 20.0, 30.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><fieldset id=b style="break-before:column;height:40px"><p id=c style="height:30px"></p></fieldset><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 100.0, 44.0], [112.0, 2.0, 20.0, 30.0], [110.0, 44.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><fieldset id=b style="break-inside:avoid;height:90px"><p id=c style="height:30px"></p><p id=d style="height:30px"></p></fieldset><p id=e style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 30.0], [110.0, 0.0, 100.0, 94.0], [112.0, 2.0, 20.0, 30.0], [112.0, 32.0, 20.0, 30.0], [110.0, 0.0, 130.0, 100.0]]),
            (r#"<section><p id=a style="height:30px"></p><fieldset id=b style="column-span:all"><legend id=c><p id=d style="height:10px"></p></legend><p id=e style="height:30px"></p></fieldset><p id=f style="height:10px"></p></section>"#, &[[0.0, 0.0, 350.0, 7.5], [0.0, 7.5, 430.0, 42.0], [2.0, 7.5, 30.0, 10.0], [2.0, 7.5, 20.0, 10.0], [2.0, 17.5, 20.0, 30.0], [0.0, 49.5, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:30px"></p><fieldset id=b style="column-span:all;height:50px"><p id=c style="height:30px"></p></fieldset><p id=d style="height:10px"></p></section>"#, &[[0.0, 0.0, 350.0, 7.5], [0.0, 7.5, 430.0, 54.0], [2.0, 9.5, 20.0, 30.0], [0.0, 61.5, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:60px"></p><fieldset id=b style="box-decoration-break:clone"><legend id=c><p id=d style="height:10px"></p></legend><p id=e style="height:30px"></p><p id=f style="height:30px"></p></fieldset><p id=g style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 60.0], [0.0, 0.0, 210.0, 100.0], [2.0, 60.0, 30.0, 10.0], [2.0, 60.0, 20.0, 10.0], [2.0, 2.0, 130.0, 96.0], [112.0, 4.0, 20.0, 30.0], [110.0, 36.0, 20.0, 10.0]]),
        ],
    );
}

/// An empty box's block-end border and padding are never cut: with nothing between them and those at its start they are one
/// piece, unless no column holds both; below a height of its own they go on without it, and the box ends above them.
#[test]
fn an_empty_box_s_end_edges_are_whole() {
    check(
        "empty",
        "body{margin:0;font:16px/20px Arial} section{columns:4;column-gap:10px;column-fill:auto;width:430px;height:100px;margin-bottom:10px} p{margin:0;width:20px} .r{contain:size} .fx{display:flex} .gr{display:grid} .bb{box-sizing:border-box} .n{columns:2;height:auto;column-fill:balance;width:210px} table{border-spacing:0} td{padding:0}",
        &[
            (r#"<section><p id=a style="height:70px"></p><div id=b style="padding-bottom:60px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 60.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="padding:30px 0"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 60.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="padding:60px 0"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 210.0, 60.0], [220.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="border-bottom:60px solid"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 60.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="padding-bottom:60px;height:20px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 210.0, 90.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="padding-bottom:60px;min-height:20px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 210.0, 90.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="padding-top:20px;height:20px;padding-bottom:20px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 210.0, 100.0], [110.0, 30.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="padding-bottom:60px;margin-bottom:20px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 60.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b><div id=c style="padding-bottom:60px"></div></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 60.0], [110.0, 0.0, 100.0, 60.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="padding:20px 0 90px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 210.0, 90.0], [220.0, 90.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:50px"></p><div id=b style="padding:40px 0 70px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 50.0], [110.0, 0.0, 210.0, 70.0], [220.0, 70.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:0px"></p><div id=b style="padding:60px 0"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 0.0], [0.0, 0.0, 210.0, 60.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=c style="padding-top:10px;padding-bottom:10px"><div id=b style="padding:20px 0 10px"></div></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 50.0], [110.0, 10.0, 100.0, 30.0], [110.0, 50.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="height:5px;padding-bottom:40px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 210.0, 75.0], [110.0, 40.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="height:180px;padding-bottom:60px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 430.0, 100.0], [330.0, 60.0, 20.0, 10.0]]),
            (r#"<section class=n><p id=a style="height:0px"></p><div id=b style="padding-bottom:100px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 0.0], [0.0, 0.0, 100.0, 100.0], [110.0, 0.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:99px"></p><hr id=b style="margin:0"><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 99.0], [110.0, 0.0, 100.0, 2.0], [110.0, 2.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><fieldset id=b style="margin:0;border-width:30px 0;padding:0"></fieldset><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 60.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=c class=fx><div id=b style="padding-bottom:60px;width:20px"></div><p id=d style="height:80px"></p></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 130.0, 90.0], [20.0, 0.0, 130.0, 100.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=c class=fx style="align-items:start"><div id=b style="padding-bottom:60px;width:20px"></div><p id=d style="height:80px"></p></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 80.0], [110.0, 0.0, 20.0, 60.0], [130.0, 0.0, 20.0, 80.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=c style="display:flex;flex-direction:column"><div id=b style="padding-bottom:60px;width:20px"></div><p id=d style="height:80px"></p></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 210.0, 100.0], [110.0, 0.0, 20.0, 60.0], [110.0, 0.0, 130.0, 100.0], [220.0, 40.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><table id=c><tr id=d><td id=b style="padding-bottom:60px"></table><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 0.0, 60.0], [110.0, 0.0, 0.0, 60.0], [110.0, 0.0, 0.0, 60.0], [110.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="padding-bottom:60px"><div id=c style="height:20px;padding-bottom:20px"></div></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 210.0, 100.0], [0.0, 0.0, 210.0, 90.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="height:20px;padding-bottom:60px;margin-bottom:20px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 210.0, 90.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="height:20px;padding-bottom:60px;break-after:column"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 210.0, 90.0], [220.0, 0.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="height:20px;padding-bottom:60px"><p id=c class=r style="height:20px"></p></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 100.0, 80.0], [110.0, 0.0, 20.0, 20.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=d style="background:red;padding-bottom:10px"><div id=b style="height:20px;padding-bottom:60px"></div></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 210.0, 90.0], [0.0, 0.0, 210.0, 90.0], [110.0, 70.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="height:120px;padding-bottom:60px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 320.0, 100.0], [220.0, 60.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=b style="height:20px;padding-bottom:11px"></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 210.0, 90.0], [110.0, 11.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><div id=d style="display:flex;flex-direction:column"><div id=b style="height:20px;padding-bottom:60px;width:20px"></div><p id=c style="height:20px"></p></div><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [0.0, 0.0, 210.0, 90.0], [0.0, 0.0, 130.0, 90.0], [110.0, 60.0, 20.0, 20.0], [110.0, 80.0, 20.0, 10.0]]),
            (r#"<section><p id=a style="height:70px"></p><table id=d><tr><td id=b style="height:20px;padding-bottom:60px"></table><p id=z style="height:10px"></p></section>"#, &[[0.0, 0.0, 20.0, 70.0], [110.0, 0.0, 0.0, 80.0], [110.0, 0.0, 0.0, 80.0], [110.0, 80.0, 20.0, 10.0]]),
        ],
    );
}
