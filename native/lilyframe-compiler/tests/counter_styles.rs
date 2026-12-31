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
    let cases: [(&str, i32, usize, &str); 31] = [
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
        // Chromium 152 has these of the older drafts too.
        ("urdu", 12, 1, "۱۲. "),
        ("hangul", 14, 2, "하. |가가. "),
        ("hangul-consonant", 210, 2, "ㅎㅎ. |ㄱㄱㄱ. "),
        ("ethiopic-halehame", 26, 2, "ፐ፦|ሀሀ፦"),
        ("ethiopic-halehame-am", 33, 2, "ፐ፦|ሀሀ፦"),
        ("ethiopic-halehame-ti-er", 31, 2, "ፐ፦|ሀሀ፦"),
        ("ethiopic-halehame-ti-et", 34, 2, "ፐ፦|ሀሀ፦"),
        // 15 and 16 are tet-vav and tet-zayin.
        ("hebrew", 14, 3, "יד. |טו. |טז. "),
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

/// Past the values the specification asks for, as Chromium 152 writes them (each text beside its counter, in a font where
/// no two characters are as wide).
#[test]
fn a_predefined_style_goes_on_past_its_range() {
    let cases: &[(&str, &[(i32, &str)])] = &[
        ("simp-chinese-informal", &[(10_010, "一万零十"), (110_000, "十一万"), (100_001_000, "一亿零一千"), (123_456_789, "一亿二千三百四十五万六千七百八十九"), (-10_000, "负一万")]),
        ("trad-chinese-formal", &[(9_999, "玖仟玖佰玖拾玖"), (10_010, "壹萬零壹拾"), (100_020_010, "壹億零貳萬零壹拾"), (1_000_000_000, "壹拾億")]),
        ("korean-hangul-formal", &[(12_345, "일만 이천삼백사십오"), (100_001_000, "일억 일천"), (-10_000, "마이너스 일만")]),
        ("korean-hanja-informal", &[(10_000, "萬"), (10_010, "萬 十"), (110_000, "十一萬"), (100_010_000, "一億 萬")]),
        ("japanese-informal", &[(9_999, "九千九百九十九"), (10_010, "一〇〇一〇"), (-10_000, "-10000")]),
        ("hebrew", &[(115, "קטו"), (999, "תתקצט"), (1_015, "א׳טו"), (11_000, "יא׳"), (999_999, "תתקצט׳תתקצט"), (1_000_000, "1000000"), (0, "0")]),
        ("armenian", &[(9_999, "ՔՋՂԹ"), (12_345, "Ա\u{302}ՍՅԽԵ"), (100_000_000, "100000000"), (0, "0")]),
        ("lower-armenian", &[(10_001, "ա\u{302}ա")]),
    ];
    for (style, values) in cases {
        let spans: String = values.iter().map(|(n, _)| format!("<p style=\"counter-reset: n {n}\"></p>")).collect();
        let page = page(&format!("<style>p::before {{ content: counter(n, {style}) }}</style>{spans}"), options());
        let written: Vec<String> = page
            .tree
            .descendants_and_self(page.root.unwrap())
            .into_iter()
            .filter(|&n| page.tree[n].name.as_deref() == Some("::before"))
            .map(|n| text_under(&page, n))
            .collect();
        assert_eq!(written, values.iter().map(|(_, text)| text.to_string()).collect::<Vec<_>>(), "{style}");
    }
}

/// A value the range of an extending style lets in is written by the extended style's algorithm, with the negative sign
/// where its system has one; one too large for a counter is the nearest there is.
#[test]
fn a_range_of_its_own_reaches_the_extended_style() {
    let page = page(
        "<style>@counter-style geez { system: extends ethiopic-numeric; range: -5 5; } @counter-style roman { system: extends lower-roman; range: -5 5; }\n\
         @counter-style moins { system: extends lettres; range: infinite infinite; negative: \"(\" \")\"; } @counter-style lent { system: extends lettres; range: auto; }\n\
         p { counter-reset: n -2 } #big { counter-reset: n -99999999999999999999 m 4294967296 } #big::before { content: counter(n) ' ' counter(m) }\n\
         #a::before { content: counter(n, geez) } #b::before { content: counter(n, roman) } #c::before { content: counter(n, moins) } #d::before { content: counter(n, lent) }</style>\n\
         <p id=a></p><p id=b></p><p id=c></p><p id=d></p><p id=big></p>",
        options(),
    );
    let before = |id: &str| -> String {
        let n = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
        page.tree[n].children.iter().filter(|&&c| page.tree[c].name.as_deref() == Some("::before")).map(|&c| text_under(&page, c)).collect()
    };
    assert_eq!(["a", "b", "c", "d"].map(before), ["-፪", "-ii", "(b)", "-2"].map(String::from));
    assert_eq!(before("big"), "-2147483648 2147483647");
}

/// The symbols of `disclosure-open` and `disclosure-closed`, and of a page's style that extends one, are drawn: 0.66em wide in
/// a counter() as before a list item, with no prefix or suffix there, towards the line's end or the next lines (Chromium
/// 152, WPT css-counter-styles `disclosure-closed-extends-direction-001`). A page does not redefine them.
#[test]
fn a_disclosures_symbol_is_drawn() {
    let page = page(
        "<style>@counter-style shut { system: extends disclosure-closed; prefix: '(('; suffix: '))' } @counter-style twice { system: extends shut }\n\
         @counter-style disclosure-open { system: cyclic; symbols: 'W' } @counter-style square { system: cyclic; symbols: 'S' }\n\
         p { font-size: 100px } #a::before { content: 'a' counter(n, twice) 'b' } #b::before { content: counter(n, disclosure-open) }\n\
         #c::before { content: counter(n, square) } #d { writing-mode: vertical-rl } #d::before { content: counter(n, shut) }\n\
         #e { writing-mode: vertical-rl } #e::before { content: counter(n, disclosure-open) } ul { list-style: inside twice; font-size: 100px }</style>\n\
         <p id=a></p><p id=b></p><p id=c></p><p id=d></p><p id=e></p><ul><li id=f>x</li></ul>",
        options(),
    );
    // The boxes of what an element's first child holds: their text, or a picture's sides and first point.
    let parts = |id: &str| -> Vec<String> {
        let n = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
        let first = page.tree[n].children[0];
        page.tree
            .descendants_and_self(first)
            .into_iter()
            .filter_map(|n| {
                let node = &page.tree[n];
                let picture = node.background.as_ref().map(|image| {
                    let drawn = image.address.replace("%20", " ");
                    let path = drawn.split_once("path d").map_or("", |(_, path)| path).trim_start_matches(|c| c != 'M');
                    format!("{} {}", node.style.width.value, path.split('Z').next().unwrap_or_default())
                });
                node.text.clone().or(picture)
            })
            .collect()
    };
    let side = |path: &str| format!("66 {path}");
    assert_eq!(parts("a"), ["a".to_string(), side("M0 0 86 50 0 100"), "b".into()]);
    assert_eq!(parts("b"), [side("M0 7 50 93 100 7")]);
    assert_eq!(parts("c"), ["■".to_string()]);
    assert_eq!(parts("d"), [side("M0 7 50 93 100 7")]);
    assert_eq!(parts("e"), [side("M100 0 14 50 100 100")]);
    assert_eq!(parts("f"), [side("M0 0 86 50 0 100")]);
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

/// A representation longer than Blink writes (120 UTF-16 units) is the fallback's: a page that asks for two thousand
/// million characters is not given them, nor the machine's memory.
#[test]
fn a_representation_without_end_is_left_to_the_fallback() {
    let of = |rule: &str, start: i32| {
        let page = compile(
            &format!("<!DOCTYPE html><style>@counter-style s {{ {rule} }} ol {{ list-style: s }}</style><ol start={start}><li>x</ol>"),
            options(),
        );
        markers(&page).join("|")
    };
    let stars = |n: usize| "*".repeat(n) + ". ";
    assert_eq!(of("system: symbolic; symbols: '*'", 120), stars(120));
    assert_eq!(of("system: symbolic; symbols: '*'", 121), "121. ");
    assert_eq!(of("system: symbolic; symbols: '*' '+'", 2_000_000_000), "2000000000. ");
    assert_eq!(of("system: additive; additive-symbols: 1 '*'", 120), stars(120));
    assert_eq!(of("system: additive; additive-symbols: 1 '*'", 121), "121. ");
    assert_eq!(of("system: additive; additive-symbols: 100 'aaaaaaaaaa', 1 '*'", 1150), "1150. ");
    assert_eq!(of("system: extends decimal; pad: 120 '*'", 7), "*".repeat(119) + "7. ");
    for symbol in ["*", "ab", "漢字"] {
        assert_eq!(of(&format!("system: extends decimal; pad: 2000000000 '{symbol}'"), 7), "7. ");
        assert_eq!(of(&format!("system: numeric; symbols: '0' '1'; pad: 2147483647 '{symbol}'"), -2), "-2. ");
    }
}
