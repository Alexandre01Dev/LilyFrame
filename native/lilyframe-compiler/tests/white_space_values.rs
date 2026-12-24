//! white-space's values: what a browser drops leaves the declaration before it, and CSS Text 4's two-part values are
//! read (python.org's `white-space: -moz-pre-wrap !important` put its code on one wrapped line).

use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::ui::UiWhiteSpace;

fn white_space(style: &str) -> UiWhiteSpace {
    let options = CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() };
    let page = compile(&format!("<!doctype html><style>pre {{ {style} }}</style><pre><code>a\n  b</code></pre>"), options);
    let leaf = page.tree.nodes.iter().find(|n| n.text.as_deref().is_some_and(|t| t.contains('b'))).expect("the text");
    leaf.style.white_space
}

#[test]
fn a_value_no_browser_reads_leaves_the_one_before_it() {
    assert_eq!(white_space(""), UiWhiteSpace::Pre);
    // python.org's rule, whole.
    assert_eq!(
        white_space("white-space: pre-wrap; white-space: -moz-pre-wrap !important; white-space: -pre-wrap; white-space: -o-pre-wrap; word-wrap: break-word"),
        UiWhiteSpace::PreWrap
    );
    for bad in ["-moz-pre-wrap", "bogus", "pre wrap", "nowrap nowrap", "pre-wrap normal"] {
        assert_eq!(white_space(&format!("white-space: {bad}")), UiWhiteSpace::Pre, "{bad}");
    }
}

#[test]
fn the_two_parts_of_css_text_4_in_any_order() {
    for (value, read) in [
        ("preserve nowrap", UiWhiteSpace::Pre),
        ("nowrap preserve", UiWhiteSpace::Pre),
        ("collapse nowrap", UiWhiteSpace::NoWrap),
        ("nowrap", UiWhiteSpace::NoWrap),
        ("preserve", UiWhiteSpace::PreWrap),
        ("preserve wrap", UiWhiteSpace::PreWrap),
        ("preserve-breaks", UiWhiteSpace::PreLine),
        ("break-spaces wrap", UiWhiteSpace::BreakSpaces),
        ("collapse", UiWhiteSpace::Normal),
        ("wrap", UiWhiteSpace::Normal),
    ] {
        assert_eq!(white_space(&format!("white-space: {value}")), read, "{value}");
    }
}

/// The texts of a page's leaves, in order.
fn texts(body: &str) -> Vec<String> {
    let options = CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() };
    let page = compile(&format!("<!doctype html><html lang=en><body>{body}</body></html>"), options);
    page.tree.descendants_and_self(page.root.unwrap()).into_iter().filter_map(|n| page.tree[n].text.clone()).collect()
}

/// White space alone in an inline box is a space of its line (`a<span> </span>b` is "a b" in Chromium), alone in a
/// block none.
#[test]
fn white_space_alone_in_an_inline_box_is_kept() {
    assert_eq!(texts("<p>a<span> </span><b>b</b></p>").concat(), "a b");
    assert_eq!(texts("<p>a<i><span>\n</span></i><b>b</b></p>").concat(), "a b");
    assert_eq!(texts("<p>a</p><div> </div><p>b</p>").concat(), "ab");
}

/// `hyphens`: manual keeps the soft hyphens, none drops them, and auto writes them where macOS hyphenates the words of
/// the text's language (five letters at least, and in English none that starts with a capital).
#[test]
fn hyphens_writes_or_drops_the_soft_hyphens() {
    let text = |style: &str, text: &str| texts(&format!("<p style=\"{style}\">{text}</p>")).concat();
    assert_eq!(text("", "con&shy;sider"), "con\u{AD}sider");
    assert_eq!(text("hyphens: none", "con&shy;sider"), "consider");
    assert_eq!(text("", "highway"), "highway");
    if cfg!(target_os = "macos") {
        assert_eq!(text("hyphens: auto", "a highway"), "a high\u{AD}way");
        assert_eq!(text("hyphens: auto", "Highway"), "Highway");
        assert_eq!(text("hyphens: auto", "h&shy;ighway"), "h\u{AD}ighway");
        // Within `hyphenate-limit-chars`: of the word, before and after a hyphen (WPT css-text
        // `hyphens/hyphenate-limit-chars-001`).
        for (limits, hyphenated) in [
            ("auto", "ex\u{AD}am\u{AD}ple"),
            ("8", "example"),
            ("auto 2 2", "ex\u{AD}am\u{AD}ple"),
            ("auto 3 2", "exam\u{AD}ple"),
            ("auto 4 2", "exam\u{AD}ple"),
            ("auto 5 2", "example"),
            ("auto 2 3", "ex\u{AD}am\u{AD}ple"),
            ("auto 2 4", "ex\u{AD}ample"),
            ("auto 3", "exam\u{AD}ple"),
            ("auto 3 4", "example"),
            ("0", "ex\u{AD}am\u{AD}ple"),
            ("auto auto auto auto", "ex\u{AD}am\u{AD}ple"),
        ] {
            assert_eq!(text(&format!("hyphens: auto; hyphenate-limit-chars: {limits}"), "example"), hyphenated, "{limits}");
        }
    }
}

/// What a text's lines broken at a soft hyphen end with (`hyphenate-character`): inherited, a string with its escapes read, and
/// `auto` for what is none (Chromium 152).
#[test]
fn hyphenate_character_is_the_texts_string() {
    let page = compile(
        r#"<!doctype html><style>
        #string { hyphenate-character: "/-/" } #empty { hyphenate-character: '' } #alias { -webkit-hyphenate-character: "=" }
        #escaped { hyphenate-character: "\2014 \"" } #capital { hyphenate-character: "Aé" } #variable { --h: "~"; hyphenate-character: var(--h) }
        #initial, #invalid, #twice, #none { hyphenate-character: "x" }
        #string > i { hyphenate-character: initial } #string > b { hyphenate-character: inherit }
        #auto { hyphenate-character: "x"; hyphenate-character: AUTO }
        #invalid { hyphenate-character: x } #twice { hyphenate-character: "a" "b" } #none { hyphenate-character: none }
        </style><p id=string>a<i>b</i><b>c</b></p><p id=empty>a</p><p id=alias>a</p><p id=escaped>a</p><p id=capital>a</p>
        <p id=variable>a</p><p id=auto>a</p><p id=invalid>a</p><p id=twice>a</p><p id=none>a</p>"#,
        CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() },
    );
    let strings = |id: &str| -> Vec<Option<String>> {
        let at = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect("the paragraph");
        let leaves = page.tree.descendants_and_self(at).into_iter().filter(|&n| page.tree[n].text.is_some());
        leaves.map(|n| page.tree[n].text_style.hyphen.as_deref().map(str::to_owned)).collect()
    };
    let one = |text: &str| Some(text.to_string());
    assert_eq!(strings("string"), [one("/-/"), None, one("/-/")]);
    for (id, string) in [("empty", ""), ("alias", "="), ("escaped", "\u{2014}\""), ("capital", "Aé"), ("variable", "~"), ("invalid", "x"), ("twice", "x"), ("none", "x")] {
        assert_eq!(strings(id), [one(string)], "{id}");
    }
    assert_eq!(strings("auto"), [None]);
}

#[test]
fn hyphenate_character_is_told_to_scripts_as_written() {
    use lilyframe_compiler::html::{self, DOCUMENT};
    let mut page = lilyframe_compiler::compiler::compile_dom(
        html::parse_with(r#"<!doctype html><p style='hyphenate-character: "/-/"'><b></b></p><p style="-webkit-hyphenate-character: ''"></p><p style='hyphenate-character: "\A x"'></p><p></p>"#, false, true),
        CompileOptions { best_effort: true, keep_compilation: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() },
    );
    let all: Vec<_> = page.dom.descendants_and_self(DOCUMENT).into_iter().filter(|&e| matches!(page.dom[e].tag.as_str(), "p" | "b")).collect();
    let told: Vec<String> = all.into_iter().map(|e| page.resolved_style(e, None, None, Some("hyphenate-character")).unwrap().pop().unwrap().1).collect();
    assert_eq!(told, ["\"/-/\"", "\"/-/\"", "\"\"", "\"\\a x\"", "auto"]);
}

/// A generated box's text keeps its white space as its `white-space` says, line breaks included, and collapses it
/// otherwise (Chromium 152, WPT CSS2 `content-white-space-001`: `content: "a\A b"` with `white-space: pre-line` is two
/// lines).
#[test]
fn generated_text_keeps_its_line_breaks_as_its_white_space_says() {
    let options = CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() };
    let page = compile(
        r#"<!doctype html><style>
        #pre::before { content: "one\A  two"; white-space: pre }
        #line::before { content: "one\A  two "; white-space: pre-line }
        #normal::before { content: "one\A  two" }
        #blank::before { content: "   "; white-space: pre-line }
        </style><p id=pre></p><p id=line></p><p id=normal></p><p id=blank></p>"#,
        options,
    );
    let text = |id: &str| -> Vec<String> {
        let at = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect("the paragraph");
        page.tree.descendants_and_self(at).into_iter().filter_map(|n| page.tree[n].text.clone()).collect()
    };
    // (The space right after `\A` ends the escape: one space is left.)
    assert_eq!(text("pre"), ["one\n two"]);
    // (The space at its end is the line's to drop: what follows may be on the same line.)
    assert_eq!(text("line"), ["one\ntwo "]);
    assert_eq!(text("normal"), ["one two"]);
    assert!(text("blank").is_empty());
}
