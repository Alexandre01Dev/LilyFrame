//! A state or a width that gives an element other boxes (a ::before it adds, an ::after it takes away, a button's content
//! box): restructuring (`set_restructures`), the boxes it adds are added and those gone taken out of the tree, the page
//! then the one compiled in that state or at that width; otherwise (the bundle writer, the host's live states) the boxes
//! still there are patched whatever came before, those gone are taken out of the layout and come back. The counters an
//! element shows when it is built again are those of its place in the page; a field's text takes the field's look. The
//! C# host's ChangingBoxesTests.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::UiDisplay;

fn compiled(html: &str, width: f64) -> CompiledPage {
    compile(html, CompileOptions { viewport_width: width, viewport_height: 800.0, states: true, best_effort: true, ..CompileOptions::default() })
}

/// A tree as compared, from its root: each node's name, text, style, text style and children.
fn shape(p: &CompiledPage) -> String {
    let mut out = String::new();
    let mut stack = vec![(p.root.unwrap(), 0usize)];
    while let Some((n, depth)) = stack.pop() {
        let node = &p.tree[n];
        let text_style = if node.text.is_some() { format!("{:?}", node.text_style) } else { String::new() };
        out += &format!("{}{:?}|{:?}|{:?}|{}\n", " ".repeat(depth), node.name, node.text, *node.style, text_style);
        for &c in node.children.iter().rev() {
            stack.push((c, depth + 1));
        }
    }
    out
}

/// A node by its name, in the tree (the arena may hold nodes a change built and did not keep).
fn named(p: &CompiledPage, id: &str) -> NodeId {
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

#[test]
fn restructuring_a_box_a_width_adds_is_added_and_the_others_kept_whatever_width_came_before() {
    let mut p = compiled(PAGE, 1000.0);
    p.set_restructures(true);
    let h2 = named(&p, "h");
    let text = *p.tree[h2].children.iter().find(|&&c| p.tree[c].text.is_some()).unwrap();
    let unapplied = p.unapplied();
    p.resize(1200.0, 800.0);
    assert!(close(p.tree[text].text_style.font_size, 32.0));
    assert_eq!(p.tree[h2].children.len(), 2);
    assert_eq!(p.tree[h2].children[1], text);
    assert_eq!(p.tree[p.tree[h2].children[0]].parent, Some(h2));
    assert_eq!(p.unapplied(), unapplied);
    assert!(p.restructured() > 0);
    assert_eq!(shape(&p), shape(&compiled(PAGE, 1200.0)));
    p.resize(1000.0, 800.0);
    assert_eq!(p.tree[h2].children, vec![text]);
    assert_eq!(shape(&p), shape(&compiled(PAGE, 1000.0)));
    p.resize(1200.0, 800.0);
    assert_eq!(shape(&p), shape(&compiled(PAGE, 1200.0)));
}

#[test]
fn restructuring_a_box_a_width_or_a_state_takes_away_is_taken_out_and_comes_back() {
    let mut p = compiled(PAGE, 1200.0);
    p.set_restructures(true);
    let side = named(&p, "side");
    assert_eq!(texts(&p, side), "Side (side)");
    p.resize(1000.0, 800.0);
    assert_eq!(texts(&p, side), "Side");
    assert_eq!(p.tree[side].children.len(), 1);
    assert_eq!(shape(&p), shape(&compiled(PAGE, 1000.0)));
    p.resize(1200.0, 800.0);
    assert_eq!(texts(&p, side), "Side (side)");
    assert_eq!(shape(&p), shape(&compiled(PAGE, 1200.0)));
    let star = named(&p, "star");
    assert_eq!(texts(&p, star), "starred *");
    p.apply_states(Some(star), None, None, false);
    assert_eq!(texts(&p, star), "starred");
    p.apply_states(None, None, None, false);
    assert_eq!(texts(&p, star), "starred *");
}

#[test]
fn restructuring_a_button_shown_by_a_width_has_its_content_box_and_list_items_their_spaces_as_compiled_there() {
    // A navbar's toggler hidden from 992 px (shown, a button lays its content out in a content box), and list items
    // inline-block under 768 px (the spaces between them kept: their list, restyled in nothing, is built again).
    const NAVBAR: &str = r##"<!DOCTYPE html><html><head><style>
      body { margin: 0; font: 16px sans-serif }
      .toggler { padding: 4px 12px; border: 1px solid #ccc; background: none }
      .icon { display: inline-block; width: 30px; height: 30px; background: #888 }
      @media (min-width: 992px) { .toggler { display: none } }
      li { display: block } @media (max-width: 767px) { li { display: inline-block } }
    </style></head><body><nav><button class="toggler" id="t"><span class="icon"></span></button><a href="#">Brand</a></nav>
      <ul><li>One</li>
        <li>Two</li>
        <li>Three</li></ul></body></html>"##;
    let mut p = compiled(NAVBAR, 1200.0);
    p.set_restructures(true);
    for width in [500.0, 1200.0, 500.0, 800.0] {
        p.resize(width, 800.0);
        assert_eq!(shape(&p), shape(&compiled(NAVBAR, width)), "at {width}");
    }
}

/// A label pushed out of its flex link under a width (`text-indent: -9999px`), by the link's own value or its list's.
#[test]
fn restructuring_a_text_that_is_an_item_has_its_lines_block_at_the_widths_that_indent_it() {
    const LINKS: &str = "<!DOCTYPE html><html><head><style>a { display: flex; overflow: hidden }
      @media (max-width: 600px) { #a { text-indent: -9999px } } @media (min-width: 900px) { ul { text-indent: 20px } }
    </style></head><body><a id=a href=#>Menu</a><ul><li><a id=b href=#>One</a></li></ul></body></html>";
    let mut p = compiled(LINKS, 1200.0);
    p.set_restructures(true);
    for width in [700.0, 500.0, 1200.0, 500.0, 700.0] {
        p.resize(width, 800.0);
        assert_eq!(shape(&p), shape(&compiled(LINKS, width)), "at {width}");
    }
}

#[test]
fn a_hidden_tables_cells_outside_a_row_get_their_anonymous_boxes() {
    // A table turned into cards on a phone (fx-media-queries): rows and cells blocks, its head hidden, the head's cells
    // still cells under a row that is a block. The core takes no cell outside a row, hidden or not: they get their
    // anonymous row and table, as shown ones do (the C# ResizeThroughCoreTests), compiled there or resized to it.
    const CARDS: &str = r##"<!DOCTYPE html><html><head><style>
      body { margin: 0; font: 16px sans-serif }
      @media (max-width: 767.98px) { .events, .events tbody, .events tr, .events td { display: block } .events thead { display: none } }
    </style></head><body><table class="events"><thead><tr><th id="h">Date</th><th>Event</th></tr></thead>
      <tbody><tr><td>Mon 3</td><td>Breakfast</td></tr></tbody></table></body></html>"##;
    let wrapped = |p: &CompiledPage| {
        let h = named(p, "h");
        let row = p.tree[h].parent.unwrap();
        (p.tree[row].name.clone(), p.tree[row].style.display)
    };
    let p = compiled(CARDS, 390.0);
    assert_eq!(wrapped(&p), (Some("#anonymous-row".into()), UiDisplay::TableRow));
    let mut walked = compiled(CARDS, 1000.0);
    walked.set_restructures(true);
    walked.resize(390.0, 800.0);
    assert_eq!(shape(&walked), shape(&p));
    walked.resize(1000.0, 800.0);
    assert_eq!(shape(&walked), shape(&compiled(CARDS, 1000.0)));
}

#[test]
fn a_box_a_width_shows_has_what_only_a_shown_box_has() {
    // A navbar's collapse hidden from 700 px, compiled there: shown under it, its link has its address and its place in
    // the tab order, its select its options and its control, as compiled at that width (restructuring or not).
    const NAVBAR: &str = r##"<!DOCTYPE html><html><head><style>
      body { margin: 0; font: 16px sans-serif } @media (min-width: 700px) { .collapse { display: none } }
    </style></head><body><div class="collapse"><a id="l" href="#x">Link</a><select id="s"><option>a</option><option>b</option></select></div></body></html>"##;
    for restructures in [false, true] {
        let mut p = compiled(NAVBAR, 1000.0);
        p.set_restructures(restructures);
        assert_eq!(p.tree[named(&p, "l")].href, None);
        p.resize(500.0, 800.0);
        let there = compiled(NAVBAR, 500.0);
        for id in ["l", "s"] {
            let (a, b) = (&p.tree[named(&p, id)], &there.tree[named(&there, id)]);
            assert_eq!((&a.href, a.tab_index, a.control, &a.options), (&b.href, b.tab_index, b.control, &b.options), "#{id}");
        }
        assert_eq!(p.tree[named(&p, "l")].href.as_deref(), Some("#x"));
    }
}

#[test]
fn a_fields_text_takes_the_look_the_width_gives_it() {
    const FORM: &str = r##"<!DOCTYPE html><html><head><style>
      body { margin: 0; font: 16px sans-serif } input { font-size: 14px; color: #000 }
      input::placeholder { color: #999 }
      @media (max-width: 600px) { input { font-size: 20px; color: #c00 } input::placeholder { color: #0a0 } }
    </style></head><body><input id="v" value="given"><input id="p" placeholder="Search"></body></html>"##;
    let mut p = compiled(FORM, 1000.0);
    p.resize(500.0, 800.0);
    assert_eq!(shape(&p), shape(&compiled(FORM, 500.0)));
    let valued = named(&p, "v");
    let field = p.tree[valued].field.as_deref().unwrap();
    assert_eq!(field.value_rgba, 0xCC0000FF);
    assert!(close(p.tree[field.leaf.unwrap()].text_style.font_size, 20.0));
    assert_eq!(p.tree[named(&p, "p")].field.as_deref().unwrap().placeholder_rgba, 0x00AA00FF);
}

const PAGE: &str = r##"<!DOCTYPE html><html><head><style>
  body { margin: 8px; font: 16px sans-serif; counter-reset: note }
  h2 { font-size: calc(1.325rem + .9vw); margin: 0 }
  @media (min-width: 1200px) {
    h2 { font-size: 2rem }
    h2::before { content: ""; display: inline-block; width: 12px; height: 12px }
  }
  .side::after { content: " (side)" }
  @media (min-width: 900px) and (max-width: 1100px) { .side::after { content: none } }
  a.star::after { content: " *" } a.star:hover::after { content: none }
  .note { counter-increment: note } .note::before { content: "[" counter(note, lower-alpha) "] " }
  .note:hover { background: #ffe } li:hover { color: #080 }
</style></head><body>
  <h2 id="h">A heading sized in vw</h2>
  <div class="side" id="side">Side</div>
  <p><a class="star" id="star" href="#s">starred</a></p>
  <p><span class="note" id="n1">one</span> <span class="note" id="n2">two</span> <span class="note" id="n3">three</span></p>
  <ol><li id="l1">One</li><li id="l2">Two</li><li id="l3">Three</li></ol>
</body></html>"##;

fn page(width: f64) -> CompiledPage {
    compile(PAGE, CompileOptions { viewport_width: width, viewport_height: 800.0, states: true, best_effort: true, ..CompileOptions::default() })
}

fn node(page: &CompiledPage, id: &str) -> NodeId {
    page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn texts(page: &CompiledPage, n: NodeId) -> String {
    page.tree.descendants_and_self(n).into_iter().filter_map(|x| page.tree[x].text.clone()).collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn for_the_bundle_writer_a_box_a_width_adds_leaves_the_others_patched_whatever_width_came_before() {
    let mut p = page(1000.0);
    let h2 = node(&p, "h");
    let text = *p.tree[h2].children.iter().find(|&&c| p.tree[c].text.is_some()).unwrap();
    // calc(1.325rem + .9vw) at 1000 px is 30.2 px; from 1200 px the heading is 2rem and gains a ::before, a box the
    // compiled page has no node for: the text still takes the width's size, from rest or from 1190 px.
    assert!(close(p.tree[text].text_style.font_size, 30.2));
    let unapplied = p.unapplied();
    p.resize(1200.0, 800.0);
    assert!(close(p.tree[text].text_style.font_size, 32.0));
    assert_eq!(p.tree[h2].children.len(), 1);
    assert!(p.unapplied() > unapplied);
    p.resize(1000.0, 800.0);
    assert!(close(p.tree[text].text_style.font_size, 30.2));
    p.resize(1190.0, 800.0);
    assert!(close(p.tree[text].text_style.font_size, 31.91));
    p.resize(1200.0, 800.0);
    assert!(close(p.tree[text].text_style.font_size, 32.0));
}

#[test]
fn for_the_bundle_writer_a_box_a_width_or_a_state_takes_away_is_taken_out_of_the_layout_and_comes_back() {
    let mut p = page(1200.0);
    let side = node(&p, "side");
    let after = *p.tree[side].children.last().unwrap();
    assert_eq!(texts(&p, after), " (side)");
    let shown = p.tree[after].style.display;
    assert_ne!(shown, UiDisplay::None);
    let withdrawn = p.withdrawn();
    // 900 to 1100 px: the ::after has no content, so no box (nor the heading's ::before, below 1200 px).
    p.resize(1000.0, 800.0);
    assert_eq!(p.tree[after].style.display, UiDisplay::None);
    assert!(p.withdrawn() > withdrawn);
    p.resize(1200.0, 800.0);
    assert_eq!(p.tree[after].style.display, shown);
    // Hovering the starred link takes its ::after away; at rest it is back.
    let star = node(&p, "star");
    let mark = *p.tree[star].children.last().unwrap();
    assert_eq!(texts(&p, mark), " *");
    p.apply_states(Some(star), None, None, false);
    assert_eq!(p.tree[mark].style.display, UiDisplay::None);
    p.apply_states(None, None, None, false);
    assert_eq!(p.tree[mark].style.display, shown);
}

#[test]
fn what_a_width_hides_is_built_hidden_and_shown_again_whatever_width_came_before() {
    // A navbar's collapse hidden under 700 px, its items restyled under 500 px: hidden, they are built as the page compiled
    // at that width builds them (no strut), and shown again they are as at rest, whatever widths came before.
    const NAVBAR: &str = r##"<!DOCTYPE html><html><head><style>
      body { margin: 0; font: 16px sans-serif } li { padding: 2px }
      @media (max-width: 700px) { .collapse { display: none } }
      @media (max-width: 500px) { li { padding: 4px } }
    </style></head><body><div class="collapse"><ul><li id="item"><a href="#h">Home</a></li></ul></div></body></html>"##;
    let compiled = |width: f64| {
        compile(NAVBAR, CompileOptions { viewport_width: width, viewport_height: 800.0, states: true, best_effort: true, ..CompileOptions::default() })
    };
    let strut = |p: &CompiledPage| p.tree[node(p, "item")].strut.clone();
    let (mut walked, mut direct) = (compiled(1000.0), compiled(1000.0));
    let at_rest = strut(&walked);
    assert!(at_rest.is_some());
    walked.resize(400.0, 800.0);
    walked.resize(600.0, 800.0);
    direct.resize(600.0, 800.0);
    assert!(strut(&direct).is_none());
    assert_eq!(strut(&direct), strut(&walked));
    walked.resize(1000.0, 800.0);
    assert_eq!(strut(&walked), at_rest);
}

#[test]
fn counters_shown_by_an_element_built_again_are_those_of_its_place() {
    let mut p = page(1000.0);
    let ids = ["n1", "n2", "n3", "l1", "l2", "l3"];
    let shown = |p: &CompiledPage| ids.iter().map(|id| texts(p, node(p, id))).collect::<Vec<_>>().join("|");
    let at_rest = shown(&p);
    assert!(at_rest.starts_with("[a] one|[b] two|[c] three|"), "{at_rest}");
    // Each hover builds the note (or the list item) again: its counter is its place's, not one more each time.
    for _ in 0..3 {
        for id in ids {
            let n = node(&p, id);
            p.apply_states(Some(n), None, None, false);
            assert_eq!(shown(&p), at_rest);
            p.apply_states(None, None, None, false);
        }
    }
    assert_eq!(shown(&p), at_rest);
}
