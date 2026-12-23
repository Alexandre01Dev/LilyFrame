//! A table's anonymous objects as Edge 158 makes them (CSS 2.1 §17.2.1, Blink's LayoutTable): a text of white space alone
//! directly in a table, a row group or a row makes no box unless it follows a text; in a table or a row group, what is
//! no part of a table goes into the anonymous row open before it (a figure's image beside its `table-caption`). Each
//! case was measured in Edge (the C# host's TableAnonymousObjectsTests).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::*;

fn compiled(html: &str, width: f64) -> CompiledPage {
    compile(html, CompileOptions { viewport_width: width, viewport_height: 800.0, states: true, best_effort: true, ..CompileOptions::default() })
}

fn page(body: &str) -> CompiledPage {
    compiled(
        &format!(
            "<!DOCTYPE html><html><head><style>body {{ font: 32px Arial }} .r {{ display: table-row }} .p {{ white-space: pre }} \
             .c {{ display: table-cell }} .t {{ display: table }} .g {{ display: table-row-group }} .cap {{ display: table-caption }}\
             </style></head><body>{body}</body></html>"
        ),
        1000.0,
    )
}

fn named(p: &CompiledPage, id: &str) -> NodeId {
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

/// A node's children, each as its text in quotes, or its name (an anonymous row with its own children in brackets).
fn kids(p: &CompiledPage, n: NodeId) -> String {
    p.tree[n]
        .children
        .iter()
        .map(|&c| {
            let node = &p.tree[c];
            match (&node.text, node.name.as_deref()) {
                (Some(t), _) => format!("{t:?}"),
                (None, Some("#anonymous-row")) => format!("row[{}]", kids(p, c)),
                (None, Some(name)) => name.to_string(),
                (None, None) => "?".to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn white_space_alone_in_a_row_goes_unless_a_text_is_before_it() {
    // CSS2 table-anonymous-objects-201: the first space follows a cell, the second "bc"; white-space: pre keeps neither
    // of them for that (Edge: 78.3 wide, "a", "bc ", "d").
    let p = page(r#"<span id="t" class="r p"><span id="a" class="c">a</span> <!-- -->bc<!-- --> <span id="d" class="c">d</span></span>"#);
    assert_eq!(kids(&p, named(&p, "t")), r#"a "bc" " " d"#);
    // Hidden elements in between change nothing (Edge: the same as with comments, scripts or display: none spans).
    let p = page(r#"<span id="t" class="r p"><span id="a" class="c">a</span> <script>x</script>bc<script>y</script> <span id="d" class="c">d</span></span>"#);
    assert_eq!(kids(&p, named(&p, "t")), r#"a script "bc" script " " d"#);
    // At a row's start, after an element of the line, after a block: gone; after a line break kept where breaks are.
    let p = page(r#"<span id="t" class="r p"> <!-- -->bc<!-- --> </span>"#);
    assert_eq!(kids(&p, named(&p, "t")), r#""bc ""#);
    let p = page(r#"<span id="t" class="r p"><span id="a" class="c">a</span><b id="b">x</b> <span id="d" class="c">d</span></span>"#);
    assert_eq!(kids(&p, named(&p, "t")), "a b d");
    let p = page(r#"<span id="t" class="r p">x<br id="br"> <span id="d" class="c">d</span></span>"#);
    assert_eq!(kids(&p, named(&p, "t")), r#""x" br " " d"#);
    let p = page(r#"<span id="t" class="r">x<br id="br"> <span id="d" class="c">d</span></span>"#);
    assert_eq!(kids(&p, named(&p, "t")), r#""x" br d"#);
    // Floats, absolutes and hidden boxes are passed over; display: contents gives its last box.
    let p = page(r#"<span id="t" class="r p">x<span id="f" style="float: left">f</span> <span id="d" class="c">d</span></span>"#);
    assert_eq!(kids(&p, named(&p, "t")), r#""x" f " " d"#);
    let p = page(r#"<span id="t" class="r p">x<span id="k" style="display: contents">y</span> <span id="d" class="c">d</span></span>"#);
    assert_eq!(kids(&p, named(&p, "t")), r#""x" k " " d"#);
    // A tab is white space, a no-break space is not.
    let p = page("<span id=\"t\" class=\"r p\"><span id=\"a\" class=\"c\">a</span>\t<span id=\"d\" class=\"c\">d</span></span>");
    assert_eq!(kids(&p, named(&p, "t")), "a d");
    let p = page("<span id=\"t\" class=\"r p\"><span id=\"a\" class=\"c\">a</span>\u{a0}<span id=\"d\" class=\"c\">d</span></span>");
    assert_eq!(kids(&p, named(&p, "t")), r#"a "\u{a0}" d"#);
}

#[test]
fn what_is_no_part_of_a_table_goes_into_the_anonymous_row_open_before_it() {
    // A figure's image beside its caption (Wikipedia's thumbnails): one anonymous row around the link, the caption apart.
    let p = page(r#"<figure id="f" class="t"><a id="l" href="x" style="display: block">i</a><figcaption id="cap" class="cap">c</figcaption></figure>"#);
    assert_eq!(kids(&p, named(&p, "f")), "row[l] cap");
    // Cells and what is between them share the open row; a row ends it, a caption too (Edge: e alone, then "y" and f).
    let p = page(r#"<span id="t" class="t"><span id="a" class="c">a</span>x<span id="d" class="c">d</span><span id="e" class="r"><span class="c">e</span></span>y<span id="f" class="c">f</span></span>"#);
    assert_eq!(kids(&p, named(&p, "t")), r#"row[a "x" d] e row["y" f]"#);
    let p = page(r#"<span id="t" class="t p"><span id="a" class="c">a</span> <span id="cap" class="cap">cap</span> <span id="d" class="c">d</span></span>"#);
    assert_eq!(kids(&p, named(&p, "t")), "row[a] cap row[d]");
    // In a row group the same way.
    let p = page(r#"<span id="g" class="g"><span id="a" class="c">a</span>x<span id="d" class="c">d</span><span id="e" class="r"><span class="c">e</span></span>y</span>"#);
    assert_eq!(kids(&p, named(&p, "g")), r#"row[a "x" d] e row["y"]"#);
    // Floats and blocks are content; a block after a row opens a new row.
    let p = page(r#"<span id="t" class="t"><span id="a" class="c">a</span><span id="fl" style="float: left">f</span><span id="d" class="c">d</span></span>"#);
    assert_eq!(kids(&p, named(&p, "t")), "row[a fl d]");
    let p = page(r#"<span id="t" class="t"><span id="e" class="r"><span class="c">a</span></span><span id="b" style="display: block">blk</span></span>"#);
    assert_eq!(kids(&p, named(&p, "t")), "e row[b]");
}

#[test]
fn hidden_boxes_open_no_row_and_a_table_of_content_alone_keeps_it() {
    let p = page(r#"<span id="t" class="t" style="position: relative"><span id="ab" style="position: absolute">f</span><span id="a" class="c">a</span><span id="h" class="c" style="display: none">h</span><span id="d" class="c">d</span><span id="z" style="display: none"></span></span>"#);
    assert_eq!(kids(&p, named(&p, "t")), "row[ab a h d] z");
    // No part of a table at all: the core gives the content one anonymous cell.
    let p = page(r#"<div id="t" class="t"><p id="x">x</p>y</div>"#);
    assert_eq!(kids(&p, named(&p, "t")), r#"x "y""#);
}

/// An absolute box is content of the anonymous row it is in, whatever part of a table it asks to be: alone, it opens one
/// (CSS 2.1 §17.2.1 and §9.7; Edge 159, probed; WPT css-contain `contain-paint-ignored-cases-internal-table-001a`).
#[test]
fn an_absolute_box_in_a_table_is_in_an_anonymous_row() {
    const PAGE: &str = r##"<!DOCTYPE html><html><head><style>
      @media (max-width: 599px) { #c { position: absolute } }
    </style></head><body><table id="t"><caption id="c">c</caption><tbody id="b"><tr><td>x</td></tr></tbody></table></body></html>"##;
    assert_eq!(kids(&compiled(PAGE, 1000.0), named(&compiled(PAGE, 1000.0), "t")), "c b");
    assert_eq!(kids(&compiled(PAGE, 500.0), named(&compiled(PAGE, 500.0), "t")), "row[c] b");
    // Restructuring, the tree is the one compiled at each width.
    let mut p = compiled(PAGE, 1000.0);
    p.set_restructures(true);
    for width in [500.0, 1000.0, 500.0] {
        p.resize(width, 800.0);
        assert_eq!(kids(&p, named(&p, "t")), kids(&compiled(PAGE, width), named(&compiled(PAGE, width), "t")), "at {width}");
    }
    // In a row group the same way; between two rows, in a row of its own.
    let p = page(r#"<i id="g" class="g"><i id="r" class="r"></i><b id="a" style="position: fixed">x</b><i id="s" class="r"></i></i>"#);
    assert_eq!(kids(&p, named(&p, "g")), "r row[a] s");
}

#[test]
fn a_width_that_makes_a_cell_of_content_beside_a_caption_restyles_as_compiled_there() {
    // Under 600 px the link turns into a cell: restructuring, the tree is the one compiled at each width.
    const PAGE: &str = r##"<!DOCTYPE html><html><head><style>
      body { margin: 0; font: 16px sans-serif } figure { display: table } figcaption { display: table-caption; caption-side: bottom }
      @media (max-width: 599px) { figure > a { display: table-cell } }
    </style></head><body><figure id="f"><a id="l" href="x">image</a> <span id="s">side</span><figcaption>cap</figcaption></figure></body></html>"##;
    let mut p = compiled(PAGE, 1000.0);
    p.set_restructures(true);
    for width in [500.0, 1000.0, 500.0] {
        p.resize(width, 800.0);
        assert_eq!(kids(&p, named(&p, "f")), kids(&compiled(PAGE, width), named(&compiled(PAGE, width), "f")), "at {width}");
    }
}

/// A generated table part's content gets the anonymous boxes an element's does: a row group's text is in an anonymous
/// row; a column and a column group show none (Chromium 152, WPT CSS2 `after-content-display-008` and `-012`).
#[test]
fn a_generated_table_parts_text_is_in_its_anonymous_boxes() {
    let p = page(
        r#"<style>#g::after { content: "g"; display: table-row-group } #h::before { content: "h"; display: table-header-group }
           #col::after { content: "c"; display: table-column } #cols::after { content: "s" url(x.png); display: table-column-group }
           #r::after { content: "r"; display: table-row }</style>
           <div id="g">a</div><div id="h">b</div><div id="col">c</div><div id="cols">d</div><div id="r">e</div>"#,
    );
    let generated = |id: &str, which: &str| -> String {
        let at = p.tree.descendants_and_self(named(&p, id)).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(which));
        kids(&p, at.unwrap_or_else(|| panic!("#{id}{which}")))
    };
    assert_eq!(generated("g", "::after"), r#"row["g"]"#);
    assert_eq!(generated("h", "::before"), r#"row["h"]"#);
    assert_eq!(generated("col", "::after"), "");
    assert_eq!(generated("cols", "::after"), "");
    // A row's text is the core's to put in an anonymous cell.
    assert_eq!(generated("r", "::after"), r#""r""#);
}

/// In an inline box, white space alone after a block-level box (a table cell here, in its anonymous table) makes no box,
/// whatever follows it; after a float it stays (Chromium 152, WPT CSS2 `table-anonymous-objects-167` and `-181`: "a",
/// a space, "bc", then "d" with no space before it, and none after "bc" at the span's end).
#[test]
fn white_space_after_a_block_level_box_in_an_inline_box_makes_no_box() {
    let p = page(
        concat!(
            r#"<span id="t"><span id="a">a</span> <span class="c">b</span> <span class="c">c</span> <span id="d">d</span> </span>"#,
            r#"<span id="e">e <span class="c">f</span><span class="c">g</span> </span>"#,
            r#"<span id="f"><span id="fl" style="float: left">f</span> <span id="g">g</span></span>"#,
        ),
    );
    assert_eq!(kids(&p, named(&p, "t")), r#"a " " #anonymous-table d " ""#);
    assert_eq!(kids(&p, named(&p, "e")), r#""e " #anonymous-table"#);
    assert_eq!(kids(&p, named(&p, "f")), r#"fl " " g"#);
}

/// Every proper table child outside a table (a row, a row group, a caption, a column or a column group) goes into the
/// anonymous table of those beside it, with the white space between them; a column in a column group stays there. In an
/// inline box the anonymous table is an inline table (Chromium 152 measured with `getBoundingClientRect`: a column
/// group 50 wide before a row in a block, the row 50 wide under it; a caption above its row; in a span, "a", the cell's
/// "b" and "c" on one line; WPT CSS2 `table-layout-applies-to-001` and `-002`).
#[test]
fn columns_and_captions_outside_a_table_share_the_anonymous_table_of_its_rows() {
    let p = page(
        r#"<style>.cg { display: table-column-group } .col { display: table-column }</style>
           <div id="b"><span id="g" class="cg"><span id="k" class="col"></span></span> <span id="r" class="r"><span class="c">b</span></span></div>
           <div id="cap"><span id="cp" class="cap">c</span> <span id="r2" class="r"><span class="c">b</span></span> <span id="k2" class="col"></span></div>
           <div id="alone"><span id="g3" class="cg"></span><span id="g4" class="cg"></span></div>
           <span id="s">a<span id="c" class="c">b</span>c</span>
           <span id="s2"><span id="g5" class="cg"></span> <span id="r5" class="r"><span class="c">b</span></span></span>"#,
    );
    let table = |id: &str| {
        let parent = named(&p, id);
        let tables: Vec<NodeId> = p.tree[parent].children.iter().copied().filter(|&c| p.tree[c].name.as_deref() == Some("#anonymous-table")).collect();
        assert_eq!(tables.len(), 1, "#{id}: {}", kids(&p, parent));
        (p.tree[tables[0]].style.display, kids(&p, tables[0]))
    };
    assert_eq!(table("b"), (UiDisplay::Table, "g r".to_string()));
    assert_eq!(kids(&p, named(&p, "g")), "k");
    assert_eq!(table("cap"), (UiDisplay::Table, "cp r2 k2".to_string()));
    assert_eq!(table("alone"), (UiDisplay::Table, "g3 g4".to_string()));
    assert_eq!(kids(&p, named(&p, "s")), r#""a" #anonymous-table "c""#);
    assert_eq!(table("s").0, UiDisplay::InlineTable);
    assert_eq!(table("s2"), (UiDisplay::InlineTable, "g5 r5".to_string()));
}

/// A node's children, every anonymous box with its own in brackets.
fn nested(p: &CompiledPage, n: NodeId) -> String {
    let one = |&c: &NodeId| match (&p.tree[c].text, p.tree[c].name.as_deref()) {
        (Some(t), _) => format!("{t:?}"),
        (None, Some(name)) if name.starts_with('#') => format!("{}[{}]", &name[1..], nested(p, c)),
        (None, name) => name.unwrap_or("?").to_string(),
    };
    p.tree[n].children.iter().map(one).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_part_out_of_place_in_a_row_group_is_a_table_of_its_own_in_a_row() {
    // CSS2 table-anonymous-objects-105 to -114 (Chromium 152): a caption, a column or a row group in a row group.
    let p = page(
        r#"<div class="t"><div id="g" class="g"><i id="c" class="cap">x</i><i id="r" class="r"></i><i id="h" class="g"></i></div></div>"#,
    );
    assert_eq!(nested(&p, named(&p, "g")), "anonymous-row[anonymous-table[c]] r anonymous-row[anonymous-table[h]]");
    // Beside a text or a cell, in the same row.
    let p = page(r#"<div class="t"><div id="g" class="g"><i id="a" class="c">a</i><i id="h" class="g"></i>x</div></div>"#);
    assert_eq!(nested(&p, named(&p, "g")), r#"anonymous-row[a anonymous-table[h] "x"]"#);
}

#[test]
fn nothing_in_a_column_has_a_box() {
    // Chromium 152 (`LayoutTableCol::IsChildAllowed`): a text there made the core refuse the page.
    let p = page(
        r#"<div class="t"><i id="g" style="display:table-column-group">x<b id="c" style="display:table-column">y<u id="u">z</u></b><b id="b">w</b></i></div>"#,
    );
    let display = |id: &str| p.tree[named(&p, id)].style.display;
    assert_eq!((nested(&p, named(&p, "g")), nested(&p, named(&p, "c"))), ("c b".to_string(), "u".to_string()));
    assert_eq!((display("c"), display("u"), display("b")), (UiDisplay::TableColumn, UiDisplay::None, UiDisplay::None));
}

#[test]
fn a_space_between_hidden_elements_stays_on_its_line() {
    // CSS2 table-anonymous-objects-205: what makes no box is not beside the space.
    let p = page(r#"<div id="d">a<script>x</script> <script>y</script>b</div>"#);
    assert_eq!(nested(&p, named(&p, "d")), r#""a" script " " script "b""#);
}

/// The parts of a table in `display: contents` boxes: the anonymous boxes go around those of several such boxes together,
/// as the boxes have none themselves (Chromium 152, WPT css-display `display-contents-tr-001`: the cells of two such
/// rows are in one anonymous row).
#[test]
fn table_parts_in_boxes_that_are_not_there_are_their_parents() {
    let p = page(
        r#"<div id="t" class="t"><div id="u" style="display: contents"><span id="a" class="c">a</span></div><div id="v" style="display: contents"><div style="display: contents"><span id="b" class="c">b</span></div></div></div>"#,
    );
    assert_eq!(kids(&p, named(&p, "t")), "u row[a v div b]");
    for id in ["a", "b"] {
        let cell = named(&p, id);
        let row = p.tree[cell].parent.unwrap();
        assert_eq!(p.tree[row].name.as_deref(), Some("#anonymous-row"));
        assert!(p.tree[row].children.contains(&cell));
    }
    // Without a part of a table in it, such a box keeps its children.
    let p = page(r#"<div id="t"><div id="u" style="display: contents"><b id="a">a</b></div></div>"#);
    assert_eq!((kids(&p, named(&p, "t")).as_str(), kids(&p, named(&p, "u")).as_str()), ("u", "a"));
}

/// What tables inherit reaches the anonymous ones: a cell in a `<table>` made a block keeps the 2 px of the browser's sheet
/// around it, and one in a right-to-left vertical box lies that way.
#[test]
fn an_anonymous_part_inherits_what_tables_do() {
    let p = page("<table id=\"t\" style=\"display: block; border-collapse: collapse; caption-side: bottom\"><tr><td></td></tr></table>");
    let table = p.tree[named(&p, "t")].children[0];
    let style = &p.tree[table].style;
    assert_eq!((style.display, style.border_spacing_x, style.border_spacing_y), (UiDisplay::Table, 2.0, 2.0));
    assert_eq!((style.border_collapse, style.caption_side), (UiBorderCollapse::Collapse, UiCaptionSide::Bottom));
    let p = page("<div id=\"t\" style=\"direction: rtl; writing-mode: vertical-rl; text-align: center\"><b class=\"c\">a</b></div>");
    let table = p.tree[named(&p, "t")].children[0];
    for n in [table, p.tree[table].children[0]] {
        let node = &p.tree[n];
        assert_eq!((node.style.writing_mode, node.style.text_direction, node.style.text_align), (UiWritingMode::VerticalRl, UiTextDirection::Rtl, UiTextAlign::Center));
        assert!(node.strut.is_some());
    }
}
