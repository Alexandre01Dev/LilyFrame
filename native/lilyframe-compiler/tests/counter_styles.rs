//! Counter styles (CSS Counter Styles 3): the page's @counter-style rules and the predefined cjk-decimal, in list markers
//! (prefix, representation, suffix) and in content's counter() (the representation alone); content's url() images (the
//! C# host's CounterStyleTests, 72060ac9).
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};
use std::rc::Rc;

const STYLES: &str = r##"
    @counter-style etoiles { system: cyclic; symbols: "*" "+" "#"; suffix: "  "; }
    @counter-style chapitre { system: extends upper-roman; prefix: "Chap. "; suffix: " - "; }
    @counter-style etapes { system: fixed; symbols: "A" "B" "C"; suffix: " "; }
    @counter-style parenthese { system: extends decimal; prefix: "("; suffix: ") "; }
    @counter-style bin { system: numeric; symbols: "0" "1"; }
    @counter-style add { system: additive; additive-symbols: 10 "X", 5 "V", 1 "I"; }
    @counter-style pad3 { system: extends decimal; pad: 3 "0"; }
    @counter-style lettres { system: alphabetic; symbols: a b; }
    @counter-style sym { system: symbolic; symbols: "*"; }
    "##;

fn page(body: &str, options: CompileOptions) -> CompiledPage {
    compile(&format!("<!DOCTYPE html><html><head><style>{STYLES}</style></head><body>{body}</body></html>"), options)
}

fn options() -> CompileOptions {
    CompileOptions { best_effort: true, viewport_width: 800.0, viewport_height: 600.0, ..CompileOptions::default() }
}

fn text_under(page: &CompiledPage, n: usize) -> String {
    page.tree.descendants_and_self(n).into_iter().filter_map(|c| page.tree[c].text.clone()).collect()
}

/// The markers' texts of a page's list items, in order.
fn markers(page: &CompiledPage) -> Vec<String> {
    let root = page.root.unwrap();
    page.tree
        .descendants_and_self(root)
        .into_iter()
        .filter(|&n| page.tree[n].name.as_deref() == Some("::marker"))
        .map(|m| text_under(page, m))
        .collect()
}

#[test]
fn a_lists_markers_are_its_counter_styles_representations() {
    let cases: [(&str, i32, usize, &str); 25] = [
        ("etoiles", 1, 4, "*  |+  |#  |*  "),
        // Out of its symbols: the fallback's representation, inside this style's suffix (Edge 158: "4 d").
        ("etapes", 1, 4, "A |B |C |4 "),
        ("parenthese", 1, 2, "(1) |(2) "),
        ("bin", 5, 2, "101. |110. "),
        ("add", 14, 1, "XIIII. "),
        ("pad3", 1, 1, "001. "),
        ("lettres", 1, 4, "a. |b. |aa. |ab. "),
        ("sym", 1, 3, "*. |**. |***. "),
        ("chapitre", 3, 1, "Chap. III - "),
        ("cjk-decimal", 9, 2, "九、|一〇、"),
        // The predefined styles of CSS Counter Styles 3 §6 (the browser's sheet, `ua.rs`), as Edge 158 writes them.
        ("arabic-indic", 9, 3, "٩. |١٠. |١١. "),
        ("arabic-indic", -3, 4, "-٣. |-٢. |-١. |٠. "),
        ("persian", 10, 1, "۱۰. "),
        ("devanagari", 12, 1, "१२. "),
        ("thai", 7, 1, "๗. "),
        // 15 and 16 are tet-vav and tet-zayin; past its range, decimal.
        ("hebrew", 14, 3, "יד. |טו. |טז. "),
        ("hebrew", 11000, 1, "11000. "),
        ("georgian", 1, 2, "ა. |ბ. "),
        ("armenian", 12, 1, "ԺԲ. "),
        ("upper-armenian", 1, 1, "Ա. "),
        ("lower-armenian", 12, 1, "ժբ. "),
        ("hiragana", 1, 2, "あ、|い、"),
        ("katakana-iroha", 3, 1, "ハ、"),
        // Past its twelve symbols: its fallback, cjk-decimal, inside its own suffix.
        ("cjk-earthly-branch", 12, 2, "亥、|一三、"),
        ("cjk-heavenly-stem", 1, 1, "甲、"),
    ];
    for (style, start, count, expected) in cases {
        let items = "<li>x</li>".repeat(count);
        let page = page(&format!("<ol style=\"list-style-type: {style}\" start=\"{start}\">{items}</ol>"), options());
        assert_eq!(markers(&page).join("|"), expected, "{style}");
        assert!(!page.elements.iter().any(|e| e.unsupported.iter().any(|r| r.starts_with("list-style-type"))), "{style}");
    }
}

#[test]
fn counter_takes_the_representation_alone_and_a_string_may_touch_it() {
    let page = page(
        r#"<style>.c { counter-reset: chap; } .c h3 { counter-increment: chap; } .c h3::before { content: counter(chap, chapitre); }
        ol li::before { content:" ("counter(list-item)"\a0 "; }</style>
        <div class="c"><h3 id="one">Un</h3><h3 id="two">Deux</h3></div><ol style="list-style: none"><li id="li">x</li></ol>"#,
        options(),
    );
    let before = |id: &str| -> String {
        let n = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
        page.tree[n].children.iter().filter(|&&c| page.tree[c].name.as_deref() == Some("::before")).map(|&c| text_under(&page, c)).collect()
    };
    assert_eq!(before("one"), "I");
    assert_eq!(before("two"), "II");
    assert_eq!(before("li"), " (1\u{a0}");
    assert!(!page.elements.iter().any(|e| e.unsupported.iter().any(|r| r.starts_with("generated content"))));
}

#[test]
fn a_content_url_is_an_inline_block_of_the_images_natural_size_among_the_text() {
    let page = page(
        r#"<style>.crumb::before { content: "a " url(chevron.svg) " b"; } .clear::after { content: url(chevron.svg); display: table; }
        .missing::before { content: url(missing.png); }</style>
        <p class="crumb" id="crumb">x</p><div class="clear" id="clear"></div><p class="missing" id="missing">y</p>"#,
        CompileOptions {
            resolve_image: Some(Rc::new(|src: &str| (src == "chevron.svg").then(|| "C:/site/chevron.svg".to_string()))),
            image_size: Some(Rc::new(|src: &str| (src == "chevron.svg").then_some((8.0, 12.0)))),
            ..options()
        },
    );
    let named = |id: &str| page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
    let pseudo = |id: &str, which: &str| {
        let n = named(id);
        *page.tree[n].children.iter().find(|&&c| page.tree[c].name.as_deref() == Some(which)).expect("the pseudo-element")
    };
    let before = pseudo("crumb", "::before");
    let kids = &page.tree[before].children;
    assert_eq!(kids.len(), 3);
    assert_eq!(page.tree[kids[0]].text.as_deref(), Some("a "));
    let image = &page.tree[kids[1]];
    assert_eq!(image.name.as_deref(), Some("::before image"));
    assert_eq!((image.style.width.value, image.style.height.value), (8.0, 12.0));
    assert_eq!(image.style.rgba, 0x0000_0001);
    assert!(!image.selectable);
    let background = image.background.as_ref().unwrap();
    assert_eq!((background.address.as_str(), background.size.as_str(), background.repeat.as_str()), ("C:/site/chevron.svg", "100% 100%", "no-repeat"));
    assert!(background.is_background);
    assert_eq!(page.tree[kids[2]].text.as_deref(), Some(" b"));
    // A table with an image is not an empty clearfix.
    let after = pseudo("clear", "::after");
    assert_eq!(page.tree[page.tree[after].children[0]].name.as_deref(), Some("::after image"));
    // An image not known: reported, a box of no size (Chromium's of a file that does not load).
    let missing = pseudo("missing", "::before");
    let kids = &page.tree[missing].children;
    assert_eq!(kids.len(), 1);
    assert_eq!((page.tree[kids[0]].style.width.value, page.tree[kids[0]].style.height.value), (0.0, 0.0));
    assert!(page.elements.iter().any(|e| e.unsupported.iter().any(|r| r.starts_with("generated content: url("))));
}

/// CSS's own styles are named in any case, the page's in theirs (CSS Counter Styles 3 §3); a symbol is a name with its escapes.
#[test]
fn a_page_s_counter_style_is_named_in_its_case() {
    let list = |style: &str| {
        let sheet = "<style>@counter-style Tri { system: cyclic; symbols: \\2023; suffix: ' ' } @counter-style Lower-Greek { system: cyclic; symbols: a\\62 c } \
             i { counter-reset: n 1 } i::before { content: counter(n, STYLE) }</style>";
        let page = page(&format!("{}<ol style=\"list-style-type: {style}\"><li>x</li></ol><i id=i></i>", sheet.replace("STYLE", style)), options());
        let i = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some("i")).unwrap();
        (markers(&page).join("|"), text_under(&page, i))
    };
    let told = |marker: &str, text: &str| (marker.to_string(), text.to_string());
    assert_eq!(list("Tri"), told("‣ ", "‣"));
    assert_eq!(list("tri"), told("1. ", "1"));
    assert_eq!(list("Upper-Roman"), told("I. ", "I"));
    assert_eq!(list("HEBREW"), told("א. ", "א"));
    // One of CSS's own defined again.
    assert_eq!(list("lower-greek"), told("abc. ", "abc"));
    assert_eq!(list("LOWER-GREEK"), told("abc. ", "abc"));
}

/// A keyword of CSS's own is no symbol: its descriptor is as if it was not there (WPT css-counter-styles `broken-symbols`).
#[test]
fn a_symbol_is_no_css_wide_keyword() {
    let list = |rule: &str| markers(&page(&format!("<style>@counter-style s {{ {rule} }}</style><ol style=\"list-style-type: s\"><li>x</li></ol>"), options())).join("|");
    assert_eq!(list("system: cyclic; symbols: \u{24D0} b"), "\u{24D0}. ");
    assert_eq!(list("system: alphabetic; symbols: \u{24D0} inherit"), "1. ");
    assert_eq!(list("system: cyclic; symbols: a; symbols: b Default; suffix: ')'; suffix: unset"), "a)");
    // (In quotes, they are texts.)
    assert_eq!(list("system: cyclic; symbols: 'inherit'"), "inherit. ");
}

#[test]
fn a_counter_steps_by_a_math_function_and_a_square_is_blink_s() {
    let page = page(
        "<style>#a { counter-reset: a 1 b calc(3 + 5); counter-increment: b calc(4 * 1.6) a } #a::before { content: counter(a) ' ' counter(b) ' ' counter(b, square) }</style><p id=a></p>",
        options(),
    );
    assert_eq!(text_under(&page, page.root.unwrap()), "2 14 ■");
}

/// A counter an element makes is its later siblings' too, not its parent's (CSS Lists 3 §4.4), and an unknown style is
/// decimal where `symbols()`, which Chromium does not have, makes the declaration invalid.
#[test]
fn counters_are_scoped_to_their_parents_children() {
    let page = page(
        "<style>.r { counter-reset: n 5 } p::before { content: '[' counters(n, '.') ']' } q { quotes: none } \
         #u::before { content: counter(n, unheard-of) } #s::before { content: counter(n, symbols('*')) }</style>\
         <div><i class=r></i><p>a</p></div><p>b</p><div class=r><u id=u></u><u id=s></u></div>",
        options(),
    );
    let text = text_under(&page, page.root.unwrap());
    assert_eq!(text.split_whitespace().collect::<String>(), "[5]a[0]b5");
}
