//! text-shadow (the C# host's TextShadowTests, bc2aa088), text-transform: capitalize (TextTransformTests, 59e1c552) and
//! ::first-letter (FirstLetterTests, c3519fa1).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::filter::{FilterOp, NodeFilter};
use lilyframe_compiler::node::{Node, NodeId};
use lilyframe_compiler::ui::{UiDisplay, UiFloat};

fn page(html: &str) -> CompiledPage {
    compile(html, CompileOptions { best_effort: true, ..CompileOptions::default() })
}

fn id(page: &CompiledPage, name: &str) -> NodeId {
    page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no #{name}"))
}

/// The first text leaf among an element's children.
fn leaf<'a>(page: &'a CompiledPage, name: &str) -> &'a Node {
    page.tree[id(page, name)].children.iter().map(|&c| &page.tree[c]).find(|c| c.text.is_some()).expect("a text leaf")
}

fn shadows(ops: &[(f32, f32, f32, u32)]) -> Option<NodeFilter> {
    Some(NodeFilter::new(ops.iter().map(|&(x, y, s, rgba)| FilterOp::text_shadow(x, y, s, rgba))))
}

#[test]
fn shadows_reach_the_text_inside_in_each_texts_own_colour_when_they_have_none() {
    let p = page(
        "<!DOCTYPE html><html><head><style>\
         #glow { text-shadow: 0 2px 8px rgb(0 0 0 / .5), #f0f 1px 1px; }\
         #outer { color: rgb(255, 0, 0); text-shadow: 2px 2px 0; } #inner { color: rgb(0, 128, 0); }\
         #off { text-shadow: 1px 1px red; } #off span { text-shadow: none; }\
         #em { font-size: 20px; text-shadow: 0.1em -0.05em 0.5em blue; }\
         #clear { text-shadow: 0 0 0 transparent; }\
         #half { opacity: 0.5; text-shadow: 1px 1px 0 rgb(0, 0, 255); }\
         </style></head><body>\
         <p id=\"glow\">glow</p><p id=\"outer\">x <span id=\"inner\">inside</span></p>\
         <p id=\"off\">on <span id=\"none\">off</span></p><p id=\"em\">em</p><p id=\"clear\">clear</p>\
         <div id=\"half\"><p id=\"halfp\">half</p></div>\
         </body></html>",
    );
    // The first on top, listed first; the standard deviation half the blur radius; the colour before or after.
    assert_eq!(leaf(&p, "glow").text_style.shadow, shadows(&[(0.0, 2.0, 4.0, 0x00000080), (1.0, 1.0, 0.0, 0xFF00FFFF)]));
    // Inherited, a shadow without a colour in each text's own colour.
    assert_eq!(leaf(&p, "outer").text_style.shadow, shadows(&[(2.0, 2.0, 0.0, 0xFF0000FF)]));
    assert_eq!(leaf(&p, "inner").text_style.shadow, shadows(&[(2.0, 2.0, 0.0, 0x008000FF)]));
    assert_eq!(leaf(&p, "none").text_style.shadow, None);
    // Lengths in the element's units.
    assert_eq!(leaf(&p, "em").text_style.shadow, shadows(&[(2.0, -1.0, 5.0, 0x0000FFFF)]));
    // A transparent shadow draws nothing; inside a faded box the shadows are compiled unfaded, the layer fading both.
    assert_eq!(leaf(&p, "clear").text_style.shadow, None);
    assert_eq!(leaf(&p, "halfp").text_style.shadow.as_ref().unwrap().ops[0].rgba, 0x0000FFFF);
    assert!(!p.elements.iter().any(|e| e.not_drawn.iter().any(|n| n == "text-shadow")));
}

#[test]
fn an_invalid_text_shadow_keeps_the_inherited_one() {
    for value in ["1px", "1px 2px 3px 4px", "1px red 2px", "1px 2px -3px", "red blue 1px 2px", "inset 1px 2px"] {
        let p = page(&format!(
            "<!DOCTYPE html><html><head><style>body {{ text-shadow: 3px 3px 0 black; }} #p {{ text-shadow: {value}; }}</style></head>\
             <body><p id=\"p\">text</p></body></html>"
        ));
        assert_eq!(leaf(&p, "p").text_style.shadow, shadows(&[(3.0, 3.0, 0.0, 0x000000FF)]), "{value}");
    }
}

#[test]
fn capitalize_uppers_each_words_first_letter() {
    let p = page(
        "<!DOCTYPE html><html><head><style>p { text-transform: capitalize; }</style></head><body>\
         <p id=\"p\">hello world-wide \"quoted\" don't 2nd élan</p></body></html>",
    );
    assert_eq!(leaf(&p, "p").text.as_deref().unwrap().trim(), "Hello World-Wide \"Quoted\" Don't 2nd Élan");
    assert!(!p.unsupported.iter().any(|r| r.starts_with("text-transform")));
}

#[test]
fn the_first_letter_is_a_box_of_its_own_a_float_in_its_block() {
    let p = page(
        "<!DOCTYPE html><html><head><style>\
         .drop::first-letter { float: left; font-size: 60px; color: #7a2e1d; }\
         .red::first-letter { color: red; }\
         </style></head><body>\
         <p id=\"a\" class=\"drop\">  Once upon a time</p>\
         <p id=\"b\" class=\"red\">“Quoted”</p>\
         <p id=\"c\" class=\"drop\"><b id=\"bold\">Bold</b> text</p>\
         <p id=\"d\" class=\"red\"><img src=\"x.png\" width=\"10\" height=\"10\">Image first</p>\
         </body></html>",
    );
    let letter_of = |name: &str| -> Option<NodeId> {
        page_children(&p, name).into_iter().find(|&c| p.tree[c].name.as_deref() == Some("::first-letter"))
    };
    let drop = letter_of("a").expect("a drop cap");
    assert_eq!(p.tree[drop].style.float, UiFloat::Left);
    assert_eq!(p.tree[p.tree[drop].children[0]].text.as_deref(), Some("O"));
    assert_eq!(leaf(&p, "a").text.as_deref(), Some("nce upon a time"));
    // The punctuation before the letter goes with it; not floated, the box is inline.
    let quoted = letter_of("b").unwrap();
    assert_eq!(p.tree[p.tree[quoted].children[0]].text.as_deref(), Some("“Q"));
    assert_eq!(p.tree[quoted].style.display, UiDisplay::Inline);
    assert_eq!(p.tree[p.tree[quoted].children[0]].text_style.rgba, 0xFF0000FF);
    // A floated letter inside an inline box goes in the block, before that box.
    let c = id(&p, "c");
    assert_eq!(p.tree[p.tree[c].children[0]].name.as_deref(), Some("::first-letter"));
    assert_eq!(leaf(&p, "bold").text.as_deref(), Some("old"));
    // A line that starts with an image has no first letter here.
    assert!(!p.tree.descendants_and_self(id(&p, "d")).iter().any(|&n| p.tree[n].name.as_deref() == Some("::first-letter")));
    assert!(!p.elements.iter().any(|e| e.unsupported.iter().any(|r| r.starts_with("::first-letter"))));
}

fn page_children(p: &CompiledPage, name: &str) -> Vec<NodeId> {
    p.tree[id(p, name)].children.clone()
}

/// Punctuation past the BMP goes with the first letter as any other does (Chromium 152, WPT CSS2
/// `first-letter-punctuation-334`: an Aegean word separator, U+10100, before a T and after it).
#[test]
fn punctuation_past_the_bmp_goes_with_the_first_letter() {
    let p = page(
        "<!DOCTYPE html><html><head><style>p::first-letter { font-size: 36px; }</style></head><body>\
         <p id=\"aegean\">\u{10100}T\u{10100}est</p><p id=\"kharoshthi\">\u{10A50}\u{10A58}Test</p></body></html>",
    );
    for (name, letter) in [("aegean", "\u{10100}T\u{10100}"), ("kharoshthi", "\u{10A50}\u{10A58}T")] {
        let first = page_children(&p, name).into_iter().find(|&c| p.tree[c].name.as_deref() == Some("::first-letter"));
        let first = first.unwrap_or_else(|| panic!("#{name} has a first letter"));
        assert_eq!(p.tree[p.tree[first].children[0]].text.as_deref(), Some(letter), "#{name}");
    }
}

/// What the first letter takes, as Blink's `FirstLetterPseudoElement::FirstLetterLength`: any character with its marks,
/// punctuation but the dashes and the connectors, the spaces before it that do not collapse.
#[test]
fn the_first_letter_is_the_first_character_with_its_punctuation() {
    let letter = |css: &str, body: &str| -> Option<String> {
        let p = page(&format!("<!DOCTYPE html><html><head><style>#a::first-letter {{ color: red }} #a {{ {css} }}</style></head><body>{body}</body></html>"));
        let first = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("::first-letter"))?;
        p.tree[first.children[0]].text.clone()
    };
    let of = |css: &str, text: &str| letter(css, &format!("<div id=\"a\">{text}</div>"));
    assert_eq!(of("", "e\u{301}te\u{301}").as_deref(), Some("e\u{301}"));
    assert_eq!(of("", "1st").as_deref(), Some("1"));
    assert_eq!(of("", "-a").as_deref(), Some("-"));
    assert_eq!(of("", "(a)b").as_deref(), Some("(a)"));
    assert_eq!(of("", "\u{1F1EB}\u{1F1F7}!x").as_deref(), Some("\u{1F1EB}\u{1F1F7}!"));
    assert_eq!(of("", "\u{1F469}\u{200D}\u{1F680}x").as_deref(), Some("\u{1F469}\u{200D}\u{1F680}"));
    assert_eq!(of("white-space: pre", "  ab").as_deref(), Some("  a"));
    assert_eq!(of("", "\u{A0}ab").as_deref(), Some("\u{A0}a"));
    // In the first box with a text in it, whatever is before it; only a block container's.
    assert_eq!(letter("", "<div id=\"a\"><p></p><span> </span><p>text</p></div>").as_deref(), Some("t"));
    assert_eq!(letter("", "<div id=\"a\"><b style=\"display: contents\">text</b></div>").as_deref(), Some("t"));
    assert_eq!(of("display: flex", "text"), None);
    assert_eq!(of("display: contents", "text"), None);
}
