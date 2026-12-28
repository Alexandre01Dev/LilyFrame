//! text-indent, word-spacing, font-kerning and font-size 0 (document ABIs 38 to 40), compiled as the C# host's
//! 5c5d5bcb compiles them.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiFontKerning, UiLength, UiTextFlags};

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><html><head><style>{css}</style></head><body>{body}</body></html>");
    compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, ..CompileOptions::default() })
}

fn tagged<'a>(page: &'a CompiledPage, tag: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.tag.as_deref() == Some(tag)).unwrap_or_else(|| panic!("no <{tag}>"))
}

fn text<'a>(page: &'a CompiledPage, text: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.text.as_deref() == Some(text)).unwrap_or_else(|| panic!("no text {text:?}"))
}

#[test]
fn text_indent_goes_on_boxes_inherited_as_its_computed_length() {
    let p = page("p { text-indent: 40px }", "<p>Indented</p>");
    assert_eq!(tagged(&p, "p").style.text_indent, UiLength::Points(40.0));
    // A text leaf carries none; the body none either (the initial 0 is not recorded).
    assert_eq!(text(&p, "Indented").style.text_indent, UiLength::Auto);
    assert_eq!(tagged(&p, "body").style.text_indent, UiLength::Auto);
    // 2em at the div's 20px: the paragraph inside, at 10px, gets 40px too.
    let p = page("div { font-size: 20px; text-indent: 2em } p { font-size: 10px }", "<div><p>Inherited</p></div>");
    assert_eq!(tagged(&p, "p").style.text_indent, UiLength::Points(40.0));
    let p = page("p { text-indent: -10% }", "<p>Back</p>");
    assert_eq!(tagged(&p, "p").style.text_indent, UiLength::Percent(-10.0));
    // A calc() of both is resolved in the core, as any other length.
    let p = page("p { text-indent: calc(10px + 5%) }", "<p>Both</p>");
    assert_eq!(tagged(&p, "p").style.text_indent, UiLength::Calc(10.0, 5.0));
    assert!(p.unsupported.is_empty(), "{:?}", p.unsupported);
}

/// `text-fit` (CSS Text 5; WPT css-text `text-fit`): which way the lines are scaled, which of them together, and how far in
/// thousandths; inherited, on the block and on its text.
#[test]
fn text_fit_says_how_the_lines_are_scaled() {
    let of = |value: &str| {
        let p = page(&format!("div {{ text-fit: {value} }}"), "<div><p>Fit</p></div>");
        let read = |n: &Node| (n.style.text_flags.0 >> 9 & 0xF, n.style.text_align.0 >> 16);
        assert_eq!(read(tagged(&p, "div")), read(tagged(&p, "p")), "{value}");
        read(tagged(&p, "p"))
    };
    let (grow, shrink) = (UiTextFlags::FitGrow.0 >> 9, UiTextFlags::FitShrink.0 >> 9);
    let (line, all) = (UiTextFlags::FitPerLine.0 >> 9, UiTextFlags::FitPerLineAll.0 >> 9);
    assert_eq!(of("none"), (0, 0));
    assert_eq!((of("grow"), of("shrink"), of("grow consistent")), ((grow, 0), (shrink, 0), (grow, 0)));
    assert_eq!((of("grow per-line 150%"), of("shrink per-line-all 0%")), ((grow | line, 1500), (shrink | all, 1)));
    assert_eq!(of("shrink calc(20% + 12.5%)"), (shrink, 325));
    // Not a value: the lines keep their size.
    for no in ["per-line", "150%", "grow 10px", "grow -5%", "none 50%", "grow shrink", "grow 150% per-line per-line-all"] {
        assert_eq!(of(no), (0, 0), "{no}");
    }
}

#[test]
fn word_spacing_and_kerning_go_on_text_leaves() {
    let p = page("p { word-spacing: 0.5em } span { font-kerning: none } em { font: italic 16px Arial }", "<p>Two words <span>AV <em>WA</em></span></p>");
    assert_eq!(text(&p, "Two words ").style.word_spacing, 8.0);
    assert_eq!(text(&p, "Two words ").style.font_kerning, UiFontKerning::Auto);
    assert_eq!(text(&p, "AV ").style.font_kerning, UiFontKerning::None);
    // The font shorthand resets font-kerning to auto.
    assert_eq!(text(&p, "WA").style.font_kerning, UiFontKerning::Auto);
    // font-kerning: none is valid CSS, not dropped.
    assert!(!p.warnings.iter().any(|w| w.contains("font-kerning")));
}

/// WPT css-text `word-spacing-percent-001`: inherited as a percentage, of each element's own font size; the lengths beside
/// it are those of the element that declares it.
#[test]
fn a_spacing_in_percent_is_of_the_font_size() {
    let body = "<p>Two words <small>two more</small></p>";
    for (value, own, inherited) in [("50%", 10.0, 5.0), ("calc(0.5em + 50%)", 20.0, 15.0), ("-10%", -2.0, -1.0), ("0%", 0.0, 0.0), ("0.5em", 10.0, 10.0)] {
        let p = page(&format!("p {{ font-size: 20px; word-spacing: {value} }} small {{ font-size: 10px }}"), body);
        assert_eq!(text(&p, "Two words ").style.word_spacing, own, "{value}");
        assert_eq!(text(&p, "two more").style.word_spacing, inherited, "{value}");
        assert!(p.unsupported.is_empty(), "{value}: {:?}", p.unsupported);
    }
}

/// `tab-size` (CSS Text 3 §4.2): a whole number of spaces in the text's flags, 8 not said; a fraction, a length or more than
/// they can say in all of their bits and the text's own `text-indent`, which says nothing else. The block has the word
/// spacing its lines' stops are counted with.
#[test]
fn a_tab_size_is_sent_as_it_is_said() {
    let of = |value: &str| {
        let p = page(&format!("pre {{ tab-size: {value}; text-indent: 7px; word-spacing: 3px }}"), "<pre>a\tb</pre>");
        let (leaf, block) = (text(&p, "a\tb"), tagged(&p, "pre"));
        assert_eq!((block.style.text_indent, block.style.word_spacing), (UiLength::Points(7.0), 3.0), "{value}");
        assert!(p.unsupported.is_empty(), "{value}: {:?}", p.unsupported);
        (leaf.style.text_flags.0 >> 24, leaf.style.text_indent)
    };
    for (value, flags) in [("8", 0), ("4", 5), ("0", 1), ("126", 127), ("0px", 1)] {
        assert_eq!(of(value), (flags, UiLength::Auto), "{value}");
    }
    for (value, size) in [
        ("2.5", UiLength::Percent(250.0)),
        ("200", UiLength::Percent(20000.0)),
        ("40px", UiLength::Points(40.0)),
        ("33.5px", UiLength::Points(33.5)),
        ("400px", UiLength::Points(400.0)),
    ] {
        assert_eq!(of(value), (0xFF, size), "{value}");
    }
}

/// CSS Text Decoration 4 §2.4 and §2.6: a line's thickness is a share of the decorating box's font size, an underline's
/// offset of the font size of what it is declared on or inherited by.
#[test]
fn an_underline_in_percent_is_of_the_font_size() {
    let p = page(
        "u { font-size: 20px; text-decoration-thickness: 10%; text-underline-offset: calc(1px + 25%) } small { font-size: 10px }",
        "<p><u>under <small>lined</small></u></p>",
    );
    let (u, small) = (&text(&p, "under ").text_style, &text(&p, "lined").text_style);
    assert_eq!((u.decoration_thickness, u.underline_offset), (Some(2.0), Some(6.0)));
    assert_eq!(small.decoration_thickness, Some(2.0));
    assert!(p.unsupported.is_empty(), "{:?}", p.unsupported);
}

/// `from-font`: as thick as the font says its underline is, a tenth of its size where that is not known.
#[test]
fn a_line_as_thick_as_its_font_says() {
    let p = page("p { font: 20px Arial } u { text-decoration-thickness: from-font }", "<p><u>lined</u></p>");
    let share = lilyframe_compiler::site::underline_thickness("arial");
    assert_eq!(text(&p, "lined").text_style.decoration_thickness, share.map(|share| share * 20.0));
    assert!(cfg!(not(windows)) || share.is_some_and(|share| (share - 150.0 / 2048.0).abs() < 1e-9), "{share:?}");
    assert!(p.unsupported.is_empty(), "{:?}", p.unsupported);
}

#[test]
fn a_font_size_of_zero_is_sent_as_it_is() {
    let p = page("div { font-size: 0 } span { font-size: 14px }", "<div>gone <span>kept</span></div>");
    assert_eq!(text(&p, "gone ").text_style.font_size, 0.0);
    assert_eq!(text(&p, "kept").text_style.font_size, 14.0);
    assert_eq!(tagged(&p, "div").strut.as_ref().map(|s| s.font_size), Some(0.0));
}

/// A text of size 0 keeps the line height it was given as a length (Chromium 152: the line is 30 high), stored as it is;
/// a number of it is nothing.
#[test]
fn a_length_is_the_line_height_of_a_text_of_size_zero_too() {
    for (css, expected) in [("line-height: 30px", 30.0), ("line-height: 2", 2.0)] {
        let p = page(&format!("p {{ font-size: 0; {css} }}"), "<p>small</p>");
        assert_eq!(text(&p, "small").text_style.line_height, expected, "{css}");
    }
}

/// The outermost element edited is a line high when it is empty: not the ones in it, nor one that says it is not.
#[test]
fn an_editing_host_is_marked_and_what_is_in_it_is_not() {
    use lilyframe_compiler::ui::UiMarginTrim;
    let p = page("", "<p contenteditable></p><ul contenteditable=true><li contenteditable></li></ul><h1 contenteditable=false></h1><h2 contenteditable=PlainText-Only></h2><h3 contenteditable=x></h3>");
    let marked = |tag: &str| tagged(&p, tag).style.margin_trim.has(UiMarginTrim::LineIfEmpty);
    assert_eq!(["p", "ul", "li", "h1", "h2", "h3"].map(marked), [true, true, false, false, true, false]);
}
