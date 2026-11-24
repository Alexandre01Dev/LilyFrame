//! A state or a width that gives an element other boxes (a ::before it adds, an ::after it takes away): the boxes still
//! there are patched whatever came before, those gone are taken out of the layout and come back; and the counters an
//! element shows when it is built again are those of its place in the page. The C# host's ChangingBoxesTests.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::UiDisplay;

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
fn a_box_a_width_adds_leaves_the_others_patched_whatever_width_came_before() {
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
fn a_box_a_width_or_a_state_takes_away_is_taken_out_of_the_layout_and_comes_back() {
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
