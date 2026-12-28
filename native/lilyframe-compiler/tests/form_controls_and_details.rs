//! Three faults seen against Edge 158 on the corpus (pico-html, bs5-list-groups), each with the page that showed it:
//! - a closed `<details>` showed all its content (Pico's dropdown list, a block inside its inline `<details>`);
//! - an inline box around a block kept its vertical margins once laid out as a block (Pico's `nav details.dropdown {
//!   display: inline; margin: -1rem 0 }` around its block `<summary>`: the "Theme" button 17 px too high); it is an
//!   inline box now, split by the block, whose vertical margins move nothing (lilyframe-ui's
//!   `an_inline_box_s_vertical_margins_do_not_move_the_block_in_it`);
//! - a checkbox or a radio button with `appearance: none` was drawn as the system's control (Pico's `role=switch`, a pill
//!   with a round thumb in `::before`; Bootstrap's `.form-check-input`, a light rounded square).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::{Control, Node};
use lilyframe_compiler::ui::{multicol_flags, UiDisplay, UiEdgeLengths, UiLength, UiMarginTrim};

fn page(css: &str, body: &str) -> CompiledPage {
    compile(
        &format!("<!doctype html><html><head><style>{css}</style></head><body>{body}</body></html>"),
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    )
}

fn node<'a>(page: &'a CompiledPage, id: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn has(page: &CompiledPage, id: &str) -> bool {
    page.tree.nodes.iter().any(|n| n.name.as_deref() == Some(id))
}

/// The text a node's subtree would draw (its leaves', display: none ones left out).
fn shown_text(page: &CompiledPage, id: &str) -> String {
    fn walk(page: &CompiledPage, n: usize, out: &mut String) {
        let node = &page.tree[n];
        if node.style.display == UiDisplay::None {
            return;
        }
        if let Some(t) = &node.text {
            out.push_str(t);
        }
        for &c in &node.children {
            walk(page, c, out);
        }
    }
    let n = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
    let mut out = String::new();
    walk(page, n, &mut out);
    out
}

#[test]
fn word_break_opportunities_are_optional_and_obey_display() {
    let p = page(
        "p { width: 110px } .omit { display: none }",
        "<p id=path>services/<wbr id=break>survival/<wbr>primary<br id=next>Ready</p>\
         <p id=omit>one<wbr class=omit>two</p>",
    );
    assert_eq!(shown_text(&p, "path"), "services/\u{200B}survival/\u{200B}primaryReady");
    assert_eq!(shown_text(&p, "omit"), "onetwo");
    assert!(!node(&p, "break").line_break);
    assert!(node(&p, "next").line_break);
}

#[test]
fn a_closed_details_shows_its_first_summary_only() {
    let p = page(
        "#d3 > * { display: block }",
        "<details id=d1><summary id=s1>One</summary><p id=p1>hidden one</p>loose text<ul id=u1><li>hidden item</li></ul></details>\
         <details id=d2 open><summary id=s2>Two</summary><p id=p2>shown two</p></details>\
         <details id=d3><summary id=s3>Three</summary><div id=v3>hidden whatever the page displays it as</div><summary id=s3b>second summary</summary></details>\
         <details id=d4><p id=p4>no summary, hidden</p></details>",
    );
    assert_eq!(shown_text(&p, "d1").trim(), "One", "a closed one: its summary, not its paragraph, its own text or its list");
    assert_eq!(node(&p, "p1").style.display, UiDisplay::None);
    assert_eq!(node(&p, "u1").style.display, UiDisplay::None);
    assert_ne!(node(&p, "s1").style.display, UiDisplay::None);
    assert_eq!(shown_text(&p, "d2").trim(), "Twoshown two", "an open one: all of it (its summary, then its paragraph)");
    assert_ne!(node(&p, "p2").style.display, UiDisplay::None);
    // The page's own display for the content does not show it (it is in a slot that is not rendered); a second summary
    // is content like the rest.
    assert_eq!(shown_text(&p, "d3").trim(), "Three");
    assert_eq!(node(&p, "v3").style.display, UiDisplay::None);
    assert_eq!(node(&p, "s3b").style.display, UiDisplay::None);
    assert_eq!(shown_text(&p, "d4").trim(), "Details", "one without a summary: one of its own, nothing of its content");
    assert!(has(&p, "p4"), "built all the same (opened by a script, it is there)");
}

#[test]
fn an_inline_box_around_a_block_stays_an_inline_box() {
    let p = page(
        "#wrap { display: inline; margin: -16px 7px } #plain { display: inline; margin: -16px 7px } #block { display: block; margin: -16px 7px }",
        "<div><span id=wrap><div id=inner>a block in an inline box</div></span></div>\
         <div><span id=plain>inline content only</span></div><div id=block>a block</div>",
    );
    // An inline box split by the block (CSS 2.1 §9.2.1.1, laid out by the core): its margins as the page gives them,
    // the vertical ones moving nothing there.
    let wrap = &node(&p, "wrap").style;
    assert_eq!(wrap.display, UiDisplay::Inline);
    assert_eq!((wrap.margin.top.value, wrap.margin.bottom.value), (-16.0, -16.0));
    assert_eq!((wrap.margin.left.value, wrap.margin.right.value), (7.0, 7.0));
    assert!(!p.unsupported.iter().any(|u| u.contains("block inside an inline box")), "{:?}", p.unsupported);
    // An inline box left inline, and a block, are as before.
    assert_eq!(node(&p, "plain").style.display, UiDisplay::Inline);
    let block = &node(&p, "block").style;
    assert_eq!((block.margin.top.value, block.margin.bottom.value), (-16.0, -16.0));
    // Pico's case: the inline <details> around its block <summary>, its list hidden.
    let pico = page(
        "nav li { display: inline-block; padding: 16px } nav details { display: inline; margin: -16px 0 }",
        "<nav><ul><li id=li><details id=d><summary id=s>Theme</summary><ul id=list><li>Auto</li></ul></details></li></ul></nav>",
    );
    let d = &node(&pico, "d").style;
    assert_eq!(d.display, UiDisplay::Inline);
    assert_eq!(node(&pico, "s").style.display, UiDisplay::Block);
}

#[test]
fn a_toggle_with_appearance_none_is_the_pages_box() {
    let p = page(
        "#switch { appearance: none; width: 36px; height: 20px; border: 3px solid #c2c7d0; border-radius: 20px; background-color: #c2c7d0 }\
         #switch::before { display: block; height: 100%; aspect-ratio: 1; border-radius: 50%; background: white; content: '' }\
         #check { -webkit-appearance: none; appearance: none; width: 16px; height: 16px; border: 1px solid #dee2e6; border-radius: 4px }\
         #radio { appearance: none; width: 16px; height: 16px; border-radius: 50% }",
        "<input type=checkbox role=switch id=switch><input type=checkbox id=check checked><input type=radio id=radio>\
         <input type=checkbox id=native><input type=radio id=nativeradio checked>",
    );
    // The page's own: still a toggle (a click checks it), its look the page's, its ::before built in it.
    let s = node(&p, "switch");
    assert_eq!(s.control, Control::Checkbox);
    assert!(s.page_look);
    assert_eq!((s.style.width.value, s.style.height.value), (36.0, 20.0), "the page's size");
    assert_eq!(s.children.len(), 1, "its ::before, a box in it");
    assert_ne!(p.tree[s.children[0]].style.display, UiDisplay::None);
    let c = node(&p, "check");
    assert!(c.page_look && c.control == Control::Checkbox && c.checked);
    let r = node(&p, "radio");
    assert!(r.page_look && r.control == Control::Radio);
    // Nothing of the system's control is left: no 13 px where the page gave no size (a replaced toggle
    // got them).
    let bare = page("#bare { appearance: none }", "<input type=checkbox id=bare>");
    let b = node(&bare, "bare");
    assert!(b.page_look);
    assert_ne!((b.style.contain_intrinsic_width.value, b.style.contain_intrinsic_height.value), (13.0, 13.0), "the system's size is not given to the page's box");
    // The system's control, as before: not the page's look, nothing built in it.
    let n = node(&p, "native");
    assert!(!n.page_look && n.control == Control::Checkbox && n.children.is_empty());
    assert_eq!((n.style.contain_intrinsic_width.value, n.style.contain_intrinsic_height.value), (13.0, 13.0), "the system's control keeps its size");
    let nr = node(&p, "nativeradio");
    assert!(!nr.page_look && nr.control == Control::Radio && nr.checked);
}

/// An svg's width and height attributes are lengths with their units (SVG 2, presentation attributes): Bootstrap's
/// icons, `<svg width="1em" height="1em">`, were 1 px wide (read as an HTML dimension, the unit dropped).
#[test]
fn an_svgs_size_attributes_keep_their_units() {
    let p = page(
        "small { font-size: 20px }",
        "<small><svg id=em width=1em height=1em viewBox='0 0 16 16'><rect width=16 height=16 /></svg></small>\
         <svg id=px width=24 height=12 viewBox='0 0 16 16'><rect width=16 height=16 /></svg>\
         <svg id=pt width=12pt height=1.5em viewBox='0 0 16 16'><rect width=16 height=16 /></svg>\
         <svg id=bad width=1furlong height=-3 viewBox='0 0 16 16'><rect width=16 height=16 /></svg>",
    );
    let size = |id: &str| (node(&p, id).style.width.value, node(&p, id).style.height.value);
    assert_eq!(size("em"), (20.0, 20.0), "1em of a 20 px font");
    assert_eq!(size("px"), (24.0, 12.0), "bare numbers are pixels");
    assert_eq!(size("pt"), (16.0, 24.0), "12pt, and 1.5em of the page's 16 px");
    // A unit that is none, a negative size: no hint, the svg sized by its view box as one with no attribute.
    let none = page("", "<svg id=none viewBox='0 0 16 16'><rect width=16 height=16 /></svg>");
    assert_eq!(node(&p, "bad").style.width, node(&none, "none").style.width);
    assert_eq!(node(&p, "bad").style.height, node(&none, "none").style.height);
    // Zero is a size.
    let zero = page("", "<svg id=z width=0 viewBox='0 0 16 16'><rect width=16 height=16 /></svg>");
    assert_eq!(node(&zero, "z").style.width, UiLength::Points(0.0));
    // Text after the unit, a number no double holds, a unit alone: no hint either.
    for value in ["1em;color:red", "1e400", "em", "1px1px"] {
        let q = page("", &format!("<svg id=q width='{value}' viewBox='0 0 16 16'><rect width=16 height=16 /></svg>"));
        assert_eq!(node(&q, "q").style.width, node(&none, "none").style.width, "{value:?}");
    }
    // Upper case, a percentage.
    let r = page("", "<div style='width: 200px'><svg id=r width=2.5REM height=50% viewBox='0 0 16 16'><rect width=16 height=16 /></svg></div>");
    assert_eq!(node(&r, "r").style.width.value, 40.0);
}

#[test]
fn placeholder_opacity_composes_with_the_colour_and_does_not_change_the_value() {
    let p = page(
        "input,textarea { color: #233344; --hint:#be1955; --fade:50% }
         input::placeholder { opacity:var(--fade); color:var(--hint) }
         textarea::placeholder { color:rgba(20,40,60,.5); opacity:.5 }",
        "<input id=name placeholder=Name><textarea id=notes placeholder=Notes></textarea>",
    );
    let name = node(&p, "name").field.as_ref().unwrap();
    assert_eq!(name.placeholder_rgba, 0xBE195580);
    assert_eq!(name.value_rgba, 0x233344FF);
    assert_eq!(node(&p, "notes").field.as_ref().unwrap().placeholder_rgba, 0x14283C40);
}

#[test]
fn author_field_frames_do_not_use_the_native_one_pixel_ring() {
    let p = page(
        "#edges { border:4px dashed #767676 }
         #split { border-left:3px solid #1855cc }
         #plain { appearance:none }",
        "<input id=edges><input id=split><textarea id=plain></textarea><input id=standard>",
    );
    for id in ["edges", "split", "plain"] {
        assert!(!node(&p, id).field.as_ref().unwrap().native_look, "{id}");
    }
    assert!(node(&p, "standard").field.as_ref().unwrap().native_look);
}

#[test]
fn checkboxes_and_radios_use_the_inherited_accent_and_respect_appearance() {
    let p = page(
        "body { --brand:#019966; accent-color:var(--brand); color-scheme:dark }
         #local { accent-color:currentColor; color:#aa2244 }
         #reset { accent-color:auto }
         #painted { appearance:none }
         #invalid { accent-color:#338899; accent-color:invalid }",
        "<input type=checkbox id=child><input type=radio id=local><input type=checkbox id=reset>
         <input type=checkbox id=painted><input type=checkbox id=invalid>",
    );
    assert_eq!(node(&p, "child").control_accent, Some(0x019966FF));
    assert!(node(&p, "child").control_dark);
    assert_eq!(node(&p, "local").control_accent, Some(0xAA2244FF));
    assert_eq!(node(&p, "reset").control_accent, None);
    assert_eq!(node(&p, "invalid").control_accent, Some(0x338899FF));
    assert!(node(&p, "painted").page_look);
    assert_eq!(node(&p, "painted").control_accent, None);
    assert!(!node(&p, "painted").control_dark);
}

#[test]
fn required_invalid_and_placeholder_selectors_follow_field_values() {
    let p = page(
        "input:required:invalid,textarea:invalid {color:#b52334}
         input:optional:valid {color:#227766}
         input:placeholder-shown {border-left:6px solid red}",
        "<input id=bad type=email required value=not-an-email>
         <input id=good type=email value=ops@example.org>
         <input id=blank required placeholder=Required><textarea id=notes required></textarea>
         <input id=fixed required readonly><input id=off disabled required>
         <input id=multi type=email required multiple value='a@b,broken'>",
    );
    let ink = |id| node(&p, id).field.as_ref().unwrap().value_rgba;
    for id in ["bad", "blank", "notes", "multi"] {
        assert_eq!(ink(id), 0xB52334FF, "{id}");
    }
    assert_eq!(ink("good"), 0x227766FF);
    assert_eq!(node(&p, "blank").style.border.left, 6.0);
    for id in ["off", "fixed"] {
        assert_ne!(ink(id), 0xB52334FF);
    }
}

/// What a control is for its scripts (lilyframe-jsbridge/src/tests_validity.rs), drawn: a list whose first option asks for a
/// choice, a box or a picture no one may answer, an address in another alphabet.
#[test]
fn invalid_is_drawn_as_the_scripts_read_it() {
    let p = page(
        ":invalid {margin-left:7px} :valid {margin-left:3px}",
        "<select id=ask required><option value=''>c<option>b</select><select id=none required size=2><option value=''>a</select>
         <select id=grouped required><optgroup><option value=''>a</optgroup></select><select id=second required><option>a<option value='' selected>b</select>
         <input id=kept type=checkbox required readonly><input id=picture type=image><input id=far type=email value='a@é.fr'>",
    );
    for (id, wanted) in [("ask", 7.0), ("none", 7.0), ("grouped", 3.0), ("second", 3.0), ("far", 3.0)] {
        assert_eq!(node(&p, id).style.margin.left, UiLength::Points(wanted), "{id}");
    }
    for id in ["kept", "picture"] {
        assert!(![3.0, 7.0].map(UiLength::Points).contains(&node(&p, id).style.margin.left), "{id}");
    }
}

#[test]
fn gauges_inherit_the_accent_and_file_buttons_take_their_own_box_style() {
    let p = page(
        "body {accent-color:#883388}
         input::file-selector-button {color:#126712;background:#edeffa;padding:8px 12px;border:0;border-radius:6px}",
        "<input type=range id=slider><progress id=bar value=0.5></progress><input type=file id=files>",
    );
    for id in ["slider", "bar"] {
        assert_eq!(node(&p, id).control_accent, Some(0x883388FF));
    }
    let button = node(&p, "::file-selector-button");
    assert_eq!(button.style.rgba, 0xEDEFFAFF);
    assert_eq!(button.style.padding.left.value, 12.0);
    assert_eq!(button.style.border.top, 0.0);
}

#[test]
fn fieldset_takes_its_first_in_flow_legend_out_of_the_content_grid() {
    let p = page(
        "fieldset { display:grid; grid-template-columns: 1fr 2fr; gap:8px; padding: 6px 12px; border: 1px solid }
         #gone {display:none} #pop {position:absolute} #later {padding: 3px}",
        "<fieldset id=group><legend id=gone>Hidden</legend><legend id=pop>Overlay</legend>
         <input id=a><legend id=title>Access</legend><input id=b><legend id=later>Note</legend></fieldset>",
    );
    let group = node(&p, "group");
    assert_eq!(group.children.len(), 2);
    let row = &p.tree[group.children[0]];
    assert_eq!(row.style.min_height, UiLength::Points(1.0));
    // (Its legend is never broken between columns: `fieldset-006`.)
    assert_eq!(row.multicol.as_deref().map(|own| own.flags), Some(multicol_flags::AVOID_BREAK_INSIDE));
    let title = &p.tree[row.children[0]];
    assert_eq!(title.name.as_deref(), Some("title"));
    assert_eq!(title.style.padding.left, UiLength::Points(2.0));
    let body = &p.tree[group.children[1]];
    assert_eq!(body.style.display, UiDisplay::Grid);
    assert!(body.grid.is_some());
    assert_eq!(body.style.row_gap, UiLength::Points(8.0));
    assert_eq!(node(&p,"later").parent, Some(group.children[1]));
    assert_eq!(node(&p,"later").style.padding.left, UiLength::Points(3.0));
    assert_eq!(node(&p,"a").parent, node(&p,"b").parent);
}

/// In vertical lines its legend's band is at the block axis's start: on the right, or on the left. And its baselines are
/// its content's (Chromium 152, WPT css-flexbox `alignment/flex-align-baseline-fieldset-002`).
#[test]
fn a_vertical_fieldset_has_its_legend_where_its_lines_start() {
    use lilyframe_compiler::ui::{UiBaselineFlags, UiContain};
    let px = UiLength::Points;
    for (mode, right) in [("vertical-rl", true), ("sideways-rl", true), ("vertical-lr", false), ("sideways-lr", false)] {
        let p = page(
            &format!("fieldset {{ writing-mode: {mode}; display: inline-block; border: 4px solid; border-top-width: 1px; padding: 6px }}"),
            "<fieldset id=group><input id=a><legend id=title>Access</legend></fieldset>",
        );
        let group = node(&p, "group");
        let sides = |start: UiLength, other: UiLength| if right { (start, other) } else { (other, start) };
        let across = |edges: &UiEdgeLengths| (edges.right, edges.left);
        let (row, body) = (&p.tree[group.children[0]], &p.tree[group.children[1]]);
        assert_eq!(row.name.as_deref(), Some("#fieldset-legend"), "{mode}");
        assert_eq!((row.style.min_width, row.style.min_height), (px(4.0), UiLength::Auto), "{mode}");
        assert_eq!(across(&row.style.margin), sides(px(-4.0), row.style.margin.top), "{mode}");
        assert!(row.style.contain.has(UiContain::Anonymous | UiContain::NoBaseline));
        assert_eq!(across(&group.style.padding), sides(UiLength::Zero, px(6.0)), "{mode}");
        assert_eq!(across(&body.style.padding), sides(px(6.0), body.style.padding.top), "{mode}");
        assert_eq!((row.style.writing_mode, body.style.writing_mode), (group.style.writing_mode, group.style.writing_mode));
        assert_eq!(group.style.baseline_flags.0 & UiBaselineFlags::SourceLast.0, UiBaselineFlags::SourceLast.0);
    }
}

#[test]
fn fieldset_without_a_rendered_legend_keeps_its_layout_in_its_content_box() {
    let p = page(
        "#one {display:flex} legend {display:none}",
        "<fieldset id=one><legend>Hidden</legend><input id=n></fieldset>",
    );
    // The page's flex container is its anonymous content box, as with a legend.
    let content = &p.tree[node(&p, "n").parent.unwrap()];
    assert_eq!((content.name.as_deref(), content.style.display), (Some("#fieldset-content"), UiDisplay::Flex));
    assert_eq!(p.tree[content.parent.unwrap()].name.as_deref(), Some("one"));
    // A block one of an auto height has no such box.
    let p = page("", "<fieldset id=one><input id=n></fieldset>");
    assert_eq!(p.tree[node(&p, "n").parent.unwrap()].name.as_deref(), Some("one"));
}

/// The HTML Standard §15.3.13; Bootstrap's reset, among others, takes it back.
#[test]
fn fieldset_is_no_narrower_than_its_content() {
    let p = page("#sideways { writing-mode: vertical-rl } #reset { min-width: 0 }", "<fieldset id=one></fieldset><fieldset id=sideways></fieldset><fieldset id=reset></fieldset>");
    let narrowest = |id: &str| (node(&p, id).style.min_width == UiLength::MinContent, node(&p, id).style.min_height == UiLength::MinContent);
    assert_eq!(narrowest("one"), (true, false));
    assert_eq!(narrowest("sideways"), (false, true));
    assert_eq!(narrowest("reset"), (false, false));
}

/// A field set's and a rule's margins and paddings are logical, as HTML's are (Chromium 152's html.css; WPT css-inline
/// `baseline-source/baseline-source-first-002`).
#[test]
fn a_vertical_fieldset_and_rule_have_their_room_along_their_lines() {
    let px = UiLength::Points;
    let edges = |left: UiLength, top: UiLength, right: UiLength, bottom: UiLength| UiEdgeLengths { left, top, right, bottom };
    let p = page(
        "body { font-size: 16px } .v { writing-mode: vertical-rl }",
        "<fieldset id=f></fieldset><fieldset id=g class=v></fieldset><hr id=h><hr id=i class=v>",
    );
    let (start, side, end) = (px(0.35 * 16.0), px(12.0), px(10.0));
    for (id, margin, padding) in [
        ("f", edges(px(2.0), UiLength::Zero, px(2.0), UiLength::Zero), edges(side, start, side, end)),
        ("g", edges(UiLength::Zero, px(2.0), UiLength::Zero, px(2.0)), edges(end, side, start, side)),
        ("h", edges(UiLength::Auto, px(8.0), UiLength::Auto, px(8.0)), edges(UiLength::Zero, UiLength::Zero, UiLength::Zero, UiLength::Zero)),
        ("i", edges(px(8.0), UiLength::Auto, px(8.0), UiLength::Auto), edges(UiLength::Zero, UiLength::Zero, UiLength::Zero, UiLength::Zero)),
    ] {
        let points = |edges: UiEdgeLengths| [edges.left, edges.top, edges.right, edges.bottom].map(|side| (side.unit, side.value));
        let style = &node(&p, id).style;
        assert_eq!((points(style.margin), points(style.padding)), (points(margin), points(padding)), "{id}");
    }
}

/// A single-line field's text has its font's own line where the field declares one no higher than its font, in whole pixels
/// (Chromium 152, HTML §15.5.4); a text area's has the one declared.
#[test]
fn a_field_s_line_is_no_lower_than_its_font() {
    let p = page(
        "input, textarea { font: 20px Arial } #a { line-height: 1 } #b { line-height: 1.04 } #c { line-height: 1.05 } #d { line-height: 12px } #e { line-height: 30px } #f { line-height: 1 }",
        "<input id=a value=x><input id=b placeholder=x><input id=c type=search><input id=d type=password value=x><input id=e><textarea id=f>x</textarea><input id=g>",
    );
    let line = |id: &str| (p.tree[node(&p, id).children[0]].text_style.line_height * 20.0).round();
    assert_eq!(["a", "b", "c", "d", "e", "f", "g"].map(line), [0.0, 0.0, 21.0, 0.0, 30.0, 20.0, 0.0]);
}

/// A button's lines are trimmed in the box around them (Chromium 152, WPT css-inline `text-box-trim-on-button`).
#[test]
fn a_button_s_lines_are_trimmed() {
    let p = page("button { text-box: trim-both cap alphabetic }", "<button id=a>A</button><div id=b style='text-box: trim-both cap alphabetic'>A</div>");
    let inner = &p.tree[node(&p, "a").children[0]];
    assert_eq!(inner.name.as_deref(), Some("#button-content"));
    assert_eq!(inner.style.margin_trim, node(&p, "b").style.margin_trim);
}

/// A text area's last line is its value's: the one line of an empty one, whatever its placeholder has (Chromium 152, WPT
/// css-inline `baseline-source/baseline-source-last-textarea-001`).
#[test]
fn an_empty_text_area_has_its_first_line_s_baseline_alone() {
    use lilyframe_compiler::ui::UiBaselineFlags;
    let p = page("textarea { baseline-source: last }", "<textarea id=a placeholder='a\nb'></textarea><textarea id=b>a\nb</textarea>");
    let of = |id: &str| node(&p, id).style.baseline_flags.0 & (UiBaselineFlags::SourceLast.0 | UiBaselineFlags::SourceFirst.0);
    assert_eq!((of("a"), of("b")), (UiBaselineFlags::SourceFirst.0, UiBaselineFlags::SourceLast.0));
}

#[test]
fn disabled_fieldset_exempts_its_first_legend_and_disables_nested_fields() {
    let p = page(
        "input:disabled {color:#991111}",
        "<fieldset disabled><legend><input id=keep type=checkbox></legend>
           <input id=deny type=checkbox checked><div><input id=name></div>
           <legend><input id=second type=checkbox></legend></fieldset>",
    );
    assert!(!node(&p,"keep").disabled);
    assert!(node(&p,"deny").disabled);
    assert!(node(&p,"second").disabled);
    let name = node(&p,"name");
    assert_eq!(name.tab_index, None);
    assert!(name.field.as_ref().unwrap().disabled);
    assert_eq!(name.field.as_ref().unwrap().value_rgba, 0x991111FF);
}

#[test]
fn closed_popovers_are_hidden_without_an_extra_attribute() {
    let p = page("", "<div id=tip popover>Hidden</div><button id=target popovertarget=tip>Open</button>");
    assert_eq!(node(&p, "tip").style.display, UiDisplay::None);
    assert!(has(&p, "target"));
}

#[test]
fn list_boxes_keep_css_padding_and_options_use_their_own_font_and_box() {
    let p = compile(
        "<!doctype html><style>
          select {padding:4px 7px; font:16px/28px Arial; scrollbar-width:none}
          #more {padding: 3px 8px; background:#acbbcc; color:#213243}
         </style><select multiple id=worlds size=3>
          <option id=start>Start</option><option id=more>More</option>
         </select>",
        CompileOptions {
            best_effort: true,
            font_metrics: Some(std::rc::Rc::new(|_, _| Some((8.0, 21.0)))),
            text_width: Some(std::rc::Rc::new(|_, _, text| Some(text.len() as f64 * 8.0))),
            ..CompileOptions::default()
        },
    );
    let list = node(&p, "worlds");
    assert_eq!(list.style.padding.right, UiLength::Points(7.0));
    assert_eq!((list.style.height, list.style.contain_intrinsic_height), (UiLength::Auto, UiLength::Points(3.0 * 27.0)));
    let start = node(&p, "start");
    assert_eq!(start.style.padding.bottom, UiLength::Points(1.0));
    assert_eq!(start.style.height, UiLength::Points(21.0));
    let option = node(&p, "more");
    assert_eq!(option.style.padding.left, UiLength::Points(8.0));
    assert_eq!(option.style.rgba, 0xACBBCCFF);
    assert_eq!(p.tree[option.children[0]].text_style.rgba, 0x213243FF);
}

#[test]
fn file_button_has_platform_defaults_and_accepts_explicit_font_and_margin() {
    for (css, family, margin) in [
        ("color:#223344", "arial", 4.0),
        ("font-family:Consolas;margin-right:11px", "consolas", 11.0),
    ] {
        let p = compile(
            &format!("<!doctype html><style>input {{font:italic 600 18px/30px Georgia}} input::file-selector-button {{{css}}}</style><input type=file>"),
            CompileOptions {
                best_effort: true,
                font_faces: Some(["arial".to_string(), "consolas".to_string()].into_iter().collect()),
                ..CompileOptions::default()
            },
        );
        let button = node(&p, "::file-selector-button");
        let label = &p.tree[button.children[0]].text_style;
        assert_eq!(label.face.as_deref(), Some(family));
        assert_eq!(label.font_size, 18.0);
        assert_eq!(button.style.box_sizing, lilyframe_compiler::ui::UiBoxSizing::BorderBox);
        assert_eq!(button.style.margin.right, UiLength::Points(margin));
        assert_eq!(button.style.padding.left, UiLength::Points(6.0));
    }
}

#[test]
fn audio_controls_keep_their_intrinsic_height_when_width_is_styled() {
    let p = page(
        "body {color-scheme:dark} #narrow {width:180px} #tall {height:68px}",
        "<audio controls id=empty></audio><audio id=narrow controls muted loop>
            <source src=sample.wav>Fallback</audio><audio controls id=tall></audio><audio id=silent></audio>",
    );
    let auto = UiLength::Auto;
    for (id, w, h) in [("empty", auto, auto), ("narrow", UiLength::Points(180.0), auto), ("tall", auto, UiLength::Points(68.0))] {
        let n = node(&p, id);
        assert_eq!((n.style.width, n.style.height), (w, h), "{id}");
        // (No ratio: each side is its own.)
        assert_eq!((n.natural.as_deref().copied(), n.style.aspect_ratio), (Some((300.0, 54.0)), 0.0), "{id}");
        assert!(n.control_dark);
        let media = n.media.as_ref().unwrap();
        assert!(media.controls);
        assert!(media.no_picture_in_picture);
        assert!(media.controls_list.iter().any(|token| token == "nofullscreen"));
        assert!(n.children.is_empty());
    }
    let track = node(&p, "narrow").media.as_ref().unwrap();
    assert!(track.muted && track.looping);
    assert_eq!(node(&p, "silent").style.display, UiDisplay::None);
}

#[test]
fn a_container_query_in_a_grid_uses_the_track_width_and_gaps() {
    for (tracks, placement, expected) in [
        ("repeat(3,minmax(0,1fr))", "auto", true),
        ("repeat(3,minmax(0,1fr))", "span 2", false),
        ("repeat(2,1fr)", "auto", false),
        ("1fr 1fr 1fr", "auto", true),
        ("120px 1fr", "1", true),
        ("120px 1fr", "2", false),
    ] {
        let p = page(
            &format!(
                "main {{display:grid; width:1110px; gap:15px; grid-template-columns:{tracks}}}
                 section {{grid-column:{placement}; padding:10px}}
                 aside {{container-type:inline-size; width:100%}}
                 @container (max-width:340px) {{#item {{background:#abcdef}}}}"
            ),
            "<main><section><aside><span id=item>Inside</span></aside></section></main>",
        );
        assert_eq!(node(&p, "item").style.rgba == 0xABCDEFFF, expected, "{tracks}, {placement}");
    }
}

/// A box with an `appearance` other than none is never an inline box or a table's part, whatever the element: an
/// inline-block, a block for a list item or a table (Blink's LayoutTheme::AdjustStyle; Chromium 152, WPT css-ui
/// `appearance-auto-001`: an `<a>` with `appearance: auto` is an inline-block 18 px high, an inline box is 17).
#[test]
fn a_box_with_an_appearance_is_never_an_inline_box() {
    let p = page(
        ".auto { appearance: auto } .button { -webkit-appearance: button } .none { appearance: none } .bad { appearance: odd }",
        "<a id=a class=auto>a</a><span id=span class=button>b</span><a id=none class=none>c</a><a id=plain>d</a>\
         <div id=cell class=auto style='display: table-cell'>e</div><ul><li id=li class=auto>f</li></ul>\
         <div id=table class=auto style='display: table'>g</div><div id=flex class=auto style='display: inline-flex'>h</div>\
         <div id=block class=auto>i</div><textarea id=field style='display: inline'></textarea><a id=bad class=bad>j</a>",
    );
    for (id, display) in [
        ("a", UiDisplay::InlineBlock),
        ("span", UiDisplay::InlineBlock),
        ("cell", UiDisplay::InlineBlock),
        ("field", UiDisplay::InlineBlock),
        ("li", UiDisplay::Block),
        ("table", UiDisplay::Block),
        // What is atomic or a block already stays as it is, and so does a box without one.
        ("flex", UiDisplay::InlineFlex),
        ("block", UiDisplay::Block),
        ("none", UiDisplay::Inline),
        ("plain", UiDisplay::Inline),
        ("bad", UiDisplay::Inline),
    ] {
        assert_eq!(node(&p, id).style.display, display, "#{id}");
    }
    // A list item made a block is no list item: no marker.
    let li = p.tree.nodes.iter().position(|n| n.name.as_deref() == Some("li")).unwrap();
    assert!(p.tree.descendants_and_self(li).into_iter().all(|n| p.tree[n].name.as_deref() != Some("::marker")));
}

/// A fieldset's own height is what its content's percentages are of while its widths are measured, but beside a legend; and
/// with a legend, whose content takes the padding before it, a content box's height counts that padding still (Edge 159,
/// probed: 130 high for `height: 100px`, 10 of padding and 5 of border).
#[test]
fn a_fieldsets_height_reaches_its_content() {
    let css = "fieldset { height: 100px; padding: 10px; border: 5px solid; margin: 0 } #edge { box-sizing: border-box }";
    let p = page(css, "<fieldset id=bare><i>a</i></fieldset><fieldset id=told><legend>L</legend></fieldset><fieldset id=edge><legend>L</legend></fieldset>");
    let passes = |id: &str| {
        let content = *node(&p, id).children.last().unwrap();
        p.tree[content].style.margin_trim.0 & UiMarginTrim::Passes.0 != 0
    };
    assert_eq!((passes("bare"), passes("told")), (true, false));
    assert_eq!(["bare", "told", "edge"].map(|id| node(&p, id).style.height), [100.0, 110.0, 100.0].map(UiLength::Points));
}
