//! The blocks of a `<center>` are centred as if their margins on the line were auto, those with margins of their own
//! apart (Hacker News' vote arrows, `margin: 3px 2px 6px`, lost their 2 px and every title was 4 px left).
use lilyframe_compiler::compiler::{CompileOptions, compile};
use lilyframe_compiler::ui::UiLength;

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

/// A block justified otherwise than `normal` goes where its alignment puts it, not where `text-align: -webkit-right`
/// would (Chromium 152, probed; WPT css-align `blocks/justify-self-text-align-2`): `normal` and an `auto` in a parent
/// whose `justify-items` is `normal` take the auto margin; `left`, `stretch` and an `auto` in a parent whose
/// `justify-items` is `center` keep their margins.
#[test]
fn a_justified_block_takes_no_margin_from_webkit_text_align() {
    let html = "<!DOCTYPE html><html><head><style>div div { width: 100px; height: 10px } .c { width: 200px; text-align: -webkit-right }</style></head><body><div class=c><div id=normal style='justify-self: normal'></div><div id=auto></div><div id=left style='justify-self: left'></div><div id=stretch style='justify-self: stretch'></div></div><div class=c style='justify-items: center'><div id=centered></div></div></body></html>";
    let p = compile(html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    let left = |id: &str| p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).expect(id).style.margin.left;
    assert_eq!(left("normal"), UiLength::Auto);
    assert_eq!(left("auto"), UiLength::Auto);
    for id in ["left", "stretch", "centered"] {
        assert_ne!(left(id), UiLength::Auto, "{id}");
    }
}
