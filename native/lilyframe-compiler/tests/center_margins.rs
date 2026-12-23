//! The blocks of a `<center>` are centred as if their margins on the line were auto, those with margins of their own
//! apart (Hacker News' vote arrows, `margin: 3px 2px 6px`, lost their 2 px and every title was 4 px left).
use lilyframe_compiler::compiler::{CompileOptions, DomChanges, compile, compile_dom};
use lilyframe_compiler::html;
use lilyframe_compiler::ui::UiLength;

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{id, options, records};

#[test]
fn a_centres_blocks_take_auto_margins_unless_they_have_their_own() {
    let html = "<!DOCTYPE html><html><head><style>div { width: 10px; height: 10px } #own { margin: 3px 2px 6px }</style></head><body><center><div id=plain></div><div id=own></div></center></body></html>";
    let p = compile(html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    let margin = |id: &str| {
        let m = &p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).expect(id).style.margin;
        (m.left, m.right)
    };
    assert_eq!(margin("plain"), (UiLength::Auto, UiLength::Auto));
    assert_eq!(margin("own"), (UiLength::Points(2.0), UiLength::Points(2.0)));
}

#[test]
fn a_justified_block_is_not_moved_by_text_align() {
    // Chromium 152 (WPT css-align `blocks/justify-self-text-align` and `-2`): `justify-self`, or the container's
    // `justify-items`, wins over `text-align: -webkit-right`.
    let html = "<!DOCTYPE html><style>.right { text-align: -webkit-right } #middle { justify-items: center } #l { justify-self: left } #n, #m { justify-self: normal }</style>\
        <div class=right><p id=a>a</p><p id=l>l</p><p id=n>n</p></div><div class=right id=middle><p id=b>b</p><p id=m>m</p></div>";
    let p = compile(html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    let left = |id: &str| p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).expect(id).style.margin.left;
    let zero = left("l");
    assert!(zero != UiLength::Auto);
    assert_eq!([left("a"), left("n"), left("b"), left("m")], [UiLength::Auto, UiLength::Auto, zero, UiLength::Auto]);
}

/// The container's `justify-items` changed in place: its blocks, whose own style did not change, are placed again.
#[test]
fn a_centers_blocks_follow_its_justify_items() {
    let html = "<!DOCTYPE html><style>.middle { justify-items: center } p { width: 10px }</style><center id=c class=middle><p>a</p></center><center id=d><p>b</p></center>";
    let options = || CompileOptions { keep_compilation: true, ..options() };
    for (element, class) in [("c", ""), ("d", "middle")] {
        let dom = html::parse(html, false);
        let mut page = compile_dom(dom.clone(), options());
        let e = id(&dom, element);
        let was = page.dom[e].attr("class").map(str::to_string);
        page.dom.nodes[e].set_attr("class", class.into());
        let mut changes = DomChanges::default();
        changes.attributes.insert(e);
        changes.note_previous(e, "class", was.as_deref());
        page.restructure(&changes).unwrap_or_else(|why| panic!("{element}: {why}"));
        let mut after = dom.clone();
        after.nodes[e].set_attr("class", class.into());
        assert!(records(&page) == records(&compile_dom(after, options())), "{element}");
    }
}
