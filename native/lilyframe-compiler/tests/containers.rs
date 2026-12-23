//! What query containers hold, styled again for the sizes they were laid out at (CSS Conditional 5 §2): the compiler
//! gives each container the size its styles alone say, a host tells it the laid-out ones.
use lilyframe_compiler::compiler::{CONTAINER_ROUNDS, CompiledPage, compile_dom};
use lilyframe_compiler::html;
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::UiLength;

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{id, options};

fn page(css: &str, body: &str) -> CompiledPage {
    let source = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{body}</body></html>");
    let mut page = compile_dom(html::parse_with(&source, false, true), options());
    page.set_restructures(true);
    page
}

fn node(page: &CompiledPage, name: &str) -> NodeId {
    let nodes = page.tree.descendants_and_self(page.root.unwrap());
    nodes.into_iter().find(|&n| page.tree[n].name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"))
}

fn height(page: &CompiledPage, name: &str) -> UiLength {
    page.tree[node(page, name)].style.height
}

/// The container `c` laid out at this size, in the first round of a layout: what is then styled again, by its name.
fn laid_out(page: &mut CompiledPage, width: f64, height: f64) -> Vec<String> {
    let sizes = [(node(page, "c"), width, height)];
    let [first, others] = page.measure_containers(&sizes, 0);
    let mut changed = Vec::new();
    for (moved, first) in [(first, true), (others, false)] {
        if moved {
            let (_, patched) = page.restyle_contained(first);
            changed.extend(patched.iter().filter_map(|&n| page.tree[n].name.as_deref().map(str::to_string)));
        }
    }
    changed.sort_unstable();
    changed
}

const CARD: &str = "body { margin: 0 } #c { container-type: inline-size; flex: 1 } #q, #far { height: 1px } #u { height: 10cqw }
    @container (min-width: 500px) { #q, #far { height: 2px } }";
const BODY: &str = "<div style=\"display: flex\"><div id=\"c\"><div id=\"q\"></div><div><div id=\"far\"></div></div><div id=\"u\"></div><div id=\"o\"></div></div><div style=\"width: 500px\"></div></div>";

#[test]
fn what_a_container_holds_is_styled_for_the_size_it_is_laid_out_at() {
    let px = UiLength::Points;
    let mut p = page(CARD, BODY);
    assert!(p.holds_containers());
    assert_eq!(p.containers(), [node(&p, "c")]);
    // As wide as its parent by its styles alone.
    assert_eq!((height(&p, "q"), height(&p, "u")), (px(2.0), px(80.0)));
    assert_eq!(laid_out(&mut p, 300.0, 40.0), ["far", "q", "u"]);
    assert_eq!((height(&p, "q"), height(&p, "far"), height(&p, "u")), (px(1.0), px(1.0), px(30.0)));
    // Settled: the same size, less than a layout's rounding from it, or of another height (its block axis is no matter).
    for (width, height) in [(300.0, 40.0), (300.0 + 1.0 / 128.0, 40.0), (300.0, 90.0)] {
        assert_eq!(p.measure_containers(&[(node(&p, "c"), width, height)], 0), [false, false]);
    }
    // No condition answers otherwise: what is in its units alone.
    assert_eq!(laid_out(&mut p, 400.0, 40.0), ["u"]);
    assert_eq!((height(&p, "q"), height(&p, "u")), (px(1.0), px(40.0)));
    assert_eq!(laid_out(&mut p, 600.0, 40.0), ["far", "q", "u"]);
    assert_eq!((height(&p, "far"), height(&p, "u")), (px(2.0), px(60.0)));
}

/// The nearest container of a pseudo-element may be the element it is of, for its rules as for its units.
#[test]
fn a_container_s_own_pseudo_elements_ask_it() {
    let css = "#out { container-type: inline-size; width: 700px } #c { container-type: inline-size; width: 200px }
        #c::before { content: ''; display: block; width: 5px; height: 10cqw } #q { width: 10cqw }
        @container (min-width: 300px) { #c::before { width: 6px } #c { height: 9px } }";
    let mut p = page(css, "<div id=out><div id=c><div id=q></div></div></div>");
    let before = |p: &CompiledPage| {
        let style = &p.tree[p.tree[node(p, "c")].children[0]].style;
        (style.width, style.height)
    };
    let px = UiLength::Points;
    assert_eq!((before(&p), height(&p, "c"), p.tree[node(&p, "q")].style.width), ((px(5.0), px(20.0)), px(9.0), px(20.0)));
    laid_out(&mut p, 400.0, 9.0);
    assert_eq!((before(&p), height(&p, "c")), ((px(6.0), px(40.0)), px(9.0)));
    laid_out(&mut p, 250.0, 9.0);
    assert_eq!(before(&p), (px(5.0), px(25.0)));
}

/// Many conditions asked of many containers, each of another size: past a bound they are not asked, and what the
/// containers hold is styled again all the same.
#[test]
fn many_containers_and_conditions_are_answered_in_time() {
    let rules: String = (0..4_000).map(|i| format!("@container (min-width: {}.5px) {{ .x {{ height: {}px }} }}", i + 100, i + 1)).collect();
    let body: String = (0..2_000).map(|i| format!("<div class=c><i id=x{i} class=x></i></div>")).collect();
    let mut p = page(&format!(".c {{ container-type: inline-size }} i {{ display: block }} {rules}"), &body);
    let started = std::time::Instant::now();
    let containers = p.containers();
    assert_eq!(containers.len(), 2_000);
    let sizes: Vec<(NodeId, f64, f64)> = containers.iter().enumerate().map(|(i, &n)| (n, 101.0 + i as f64, 0.0)).collect();
    p.measure_containers(&sizes, 0);
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    p.restyle_contained(true);
    for (n, width, _) in sizes.iter().step_by(499) {
        let inner = p.tree[p.tree[*n].children[0]].style.height;
        assert_eq!(inner, UiLength::Points(width - 100.0));
    }
}

#[test]
fn a_right_guess_styles_nothing_again() {
    let mut p = page(&format!("{CARD} #c {{ flex: none; width: 320px }}"), BODY);
    assert_eq!(p.measure_containers(&[(node(&p, "c"), 320.0, 0.0)], 0), [false, false]);
    // Its styles still give its size: they may give another later.
    p.resize(1000.0, 600.0);
    assert_eq!(height(&p, "u"), UiLength::Points(32.0));
}

#[test]
fn a_page_whose_containers_nothing_asks_has_none_to_measure() {
    assert!(!page("#c { container-type: inline-size }", BODY).holds_containers());
    assert!(!page("@container (min-width: 1px) { #q { height: 1px } } #u { height: 10cqw }", BODY).holds_containers());
    // Size containment does not apply to an inline box, nor to a table's parts: what they hold gives their size.
    assert_eq!(page(&format!("{CARD} body > div {{ display: block !important }} #c {{ display: table-cell }}"), BODY).containers(), []);
}

#[test]
fn a_size_container_is_measured_on_both_axes() {
    let css = "#c { container-type: size } #q { height: 50cqh } @container (min-height: 100px) { #far { height: 7px } }";
    let mut p = page(css, BODY);
    assert_eq!((height(&p, "q"), height(&p, "far")), (UiLength::Points(0.0), UiLength::Auto));
    laid_out(&mut p, 800.0, 200.0);
    assert_eq!((height(&p, "q"), height(&p, "far")), (UiLength::Points(100.0), UiLength::Points(7.0)));
}

#[test]
fn a_container_that_never_settles_is_left_as_it_is_until_it_has_another_size() {
    let mut p = page(CARD, BODY);
    let c = node(&p, "c");
    let mut rounds = 0;
    for round in 0..=CONTAINER_ROUNDS {
        let width = if round % 2 == 0 { 300.0 } else { 600.0 };
        let [first, others] = p.measure_containers(&[(c, width, 0.0)], round);
        if !first && !others {
            assert_eq!(round, CONTAINER_ROUNDS);
            break;
        }
        rounds += 1;
        // (No frame had any of it.)
        assert_eq!((first, others), (true, false));
        p.restyle_contained(true);
    }
    assert_eq!(rounds, CONTAINER_ROUNDS);
    let last = height(&p, "q");
    for _ in 0..3 {
        assert_eq!(p.measure_containers(&[(c, 300.0, 0.0)], 0), [false, false]);
    }
    assert_eq!(height(&p, "q"), last);
    // Its own inputs changed: another size.
    assert_eq!(p.measure_containers(&[(c, 450.0, 0.0)], 0), [false, true]);
    p.restyle_contained(false);
    assert_eq!(height(&p, "u"), UiLength::Points(45.0));
}

#[test]
fn a_container_a_change_makes_another_styles_all_it_holds_again() {
    let css = "#c { container-type: inline-size; width: 300px } #c.named { container-name: card } #c.wide { width: 700px }
        @container card (min-width: 0) { #far { height: 5px } } @container (min-width: 500px) { #far { width: 6px } }";
    let mut p = page(css, BODY);
    let c = id(&p.dom, "c");
    assert_eq!(height(&p, "far"), UiLength::Auto);
    // (Its children inherit nothing of it, and what it holds deeper less still.)
    p.restyle_attributes(&[(c, "class".into(), Some("named".into()))]).expect("in place");
    assert_eq!(height(&p, "far"), UiLength::Points(5.0));
    p.restyle_attributes(&[(c, "class".into(), Some("wide".into()))]).expect("in place");
    assert_eq!(height(&p, "far"), UiLength::Auto);
    assert_eq!(p.tree[node(&p, "far")].style.width, UiLength::Points(6.0));
}
