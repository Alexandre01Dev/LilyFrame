//! What an `attr()` gives is never used where an address is read (CSS Values 5, `attr()` security): no style sheet sends
//! a field's value to its server.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile, compile_dom};
use lilyframe_compiler::html;
use lilyframe_compiler::ui::UiLength;
use std::cell::RefCell;
use std::rc::Rc;

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{id, options, records};

const ATTRIBUTES: &str = "value=\"secret.png\" data-x=\"secret.png\" data-u=\"url(secret.png)\" data-n=\"2\" data-t=\"image/png\" \
    data-g=\"linear-gradient(red, blue), url(secret.png)\" data-c=\"rgb(1, 2, 3)\"";

/// The page and every address its compilation asked for.
fn page(css: &str, body: &str) -> (CompiledPage, Vec<String>) {
    let html = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{body}</body></html>");
    let asked = Rc::new(RefCell::new(Vec::new()));
    let (sizes, addresses) = (Rc::clone(&asked), Rc::clone(&asked));
    let page = compile(
        &html,
        CompileOptions {
            best_effort: true,
            viewport_width: 400.0,
            viewport_height: 300.0,
            image_size: Some(Rc::new(move |source: &str| {
                sizes.borrow_mut().push(source.to_string());
                Some((9.0, 9.0))
            })),
            resolve_image: Some(Rc::new(move |source: &str| {
                addresses.borrow_mut().push(source.to_string());
                Some(source.to_string())
            })),
            ..CompileOptions::default()
        },
    );
    let asked = asked.borrow().clone();
    (page, asked)
}

/// Whether the attribute's value is in an address asked for, or in what the window is told (but in a text).
fn leaks(css: &str, body: &str) -> bool {
    let (mut page, asked) = page(css, body);
    for node in &mut page.tree.nodes {
        node.text = None;
    }
    asked.iter().any(|a| a.contains("secret")) || records(&page).iter().any(|r| r.windows(6).any(|w| w == b"secret"))
}

fn leaks_from(declarations: &str) -> bool {
    leaks(&format!("#a {{ {declarations} }}"), &format!("<p id=\"a\" {ATTRIBUTES}>x</p>"))
}

/// Each property that shows a picture, `$` its image.
const PICTURES: [&str; 13] = [
    "background: $",
    "background-image: $",
    "background: none, $ no-repeat",
    "content: $",
    "cursor: $, pointer",
    "mask-image: $",
    "-webkit-mask-image: $",
    "mask: $",
    "display: list-item; list-style-image: $",
    "display: list-item; list-style: $",
    "border: 5px solid; border-image: $ 1",
    "border: 5px solid; border-image-source: $",
    "background: light-dark($, $)",
];

#[test]
fn no_picture_is_asked_for_at_an_attributes_value() {
    for property in PICTURES {
        let with = |image: &str| property.replace('$', image);
        // (What the page writes itself is.)
        for image in ["url(secret.png)", "image-set(\"secret.png\")", "image-set(\"secret.png\" 1x, \"b.png\" 2x)"] {
            assert!(leaks_from(&with(image)), "not asked for: {}", with(image));
        }
        for image in [
            "image-set(attr(data-x))",
            "IMAGE-SET(ATTR(data-x))",
            "-webkit-image-set(attr(data-x) 1x)",
            "image-set(attr(data-x) 1x, \"b.png\" 2x)",
            "image-set(\"b.png\" 2x, attr(data-x) 1x)",
            "image-set(attr(data-x raw-string))",
            "image-set(attr(data-u type(<url>)) 1x)",
            "image-set(var(--none, attr(data-x)))",
            "image-set(attr(data-none, attr(data-x)))",
            "url(attr(data-x))",
            "url( attr(data-x) )",
            "src(attr(data-x))",
            "image(attr(data-x))",
            "my-url(attr(data-x))",
            "attr(data-x)",
            "attr(data-u)",
            "attr(data-u type(<url>))",
            "attr(data-u type(<image>))",
            "attr(data-u type(<string>))",
            "attr(data-u type(*))",
            "attr(data-g type(*))",
            "var(--none, attr(data-u type(*)))",
        ] {
            assert!(!leaks_from(&with(image)), "asked for: {}", with(image));
            // Through a custom property, of the element or of one around it.
            assert!(!leaks_from(&format!("--p: {image}; {}", with("var(--p)"))), "asked for by var(): {}", with(image));
            assert!(!leaks_from(&format!("--p: {image}; --q: var(--none, var(--p)); {}", with("var(--q)"))), "asked for by two var(): {}", with(image));
            let around = format!("#o {{ --p: {image} }} #a {{ {} }}", with("var(--p)"));
            assert!(!leaks(&around, &format!("<div id=\"o\" {ATTRIBUTES}><p id=\"a\">x</p></div>")), "asked for from around: {}", with(image));
        }
        for value in ["attr(data-x)", "attr(data-x raw-string)", "var(--none, attr(data-x))"] {
            for image in ["image-set(var(--p))", "image-set(\"b.png\" 2x, var(--p) 1x)", "url(var(--p))", "src(var(--p))"] {
                let css = format!("--p: {value}; {}", with(image));
                assert!(!leaks_from(&css), "asked for: {css}");
            }
        }
    }
}

#[test]
fn an_attribute_does_not_choose_a_picture() {
    let asked = |css: &str| page(&format!("#a {{ {css} }}"), &format!("<p id=\"a\" {ATTRIBUTES}>x</p>")).1;
    assert_eq!(asked("background: image-set(\"a.png\" 1x, \"b.png\" 2x)").first().map(String::as_str), Some("a.png"));
    for set in [
        "image-set(\"a.png\" 1x, attr(data-x) 2x)",
        "image-set(\"a.png\" attr(data-n type(<resolution>)), \"b.png\" 3x)",
        "image-set(\"a.png\" attr(data-n x), \"b.png\" 3x)",
        "image-set(\"a.png\" calc(attr(data-n type(<number>)) * 1x), \"b.png\" 3x)",
        "image-set(\"a.png\" type(attr(data-t)) 1x, \"b.png\" 2x)",
        "image-set(url(a.png) 1x, url(b.png) type(attr(data-t)) 2x)",
    ] {
        assert_eq!(asked(&format!("background: {set}")), [""; 0], "{set}");
        assert_eq!(asked(&format!("--p: {set}; background: var(--p)")), [""; 0], "{set}");
    }
}

#[test]
fn a_registered_property_keeps_what_its_value_is_made_of() {
    let body = format!("<div id=\"o\" {ATTRIBUTES}><p id=\"a\">x</p></div>");
    for (syntax, initial, value) in [
        ("<string>", "\"\"", "attr(data-x)"),
        ("<string>+", "\"\"", "\"b.png\" attr(data-x)"),
        ("<url>", "url(b.png)", "attr(data-u type(<url>))"),
        ("<image>", "url(b.png)", "attr(data-u type(<image>))"),
        ("*", "none", "attr(data-x)"),
        ("*", "none", "attr(data-u type(*))"),
        ("*", "none", "image-set(attr(data-x))"),
        ("<string>", "\"\"", "var(--unregistered)"),
    ] {
        for inherits in [true, false] {
            let from = if inherits { "" } else { "--p: inherit; " };
            let rule = format!("@property --p {{ syntax: \"{syntax}\"; inherits: {inherits}; initial-value: {initial} }}");
            for image in ["image-set(var(--p))", "var(--p)", "url(var(--p))"] {
                let own = format!("{rule} #o {{ --unregistered: attr(data-x); --p: {value}; background: {image} }}");
                assert!(!leaks(&own, &body), "{own}");
                let around = format!("{rule} #o {{ --unregistered: attr(data-x); --p: {value} }} #a {{ {from}background: {image} }}");
                assert!(!leaks(&around, &body), "{around}");
            }
        }
    }
    // A <url> made of an attribute is of no type: the initial value.
    let (_, asked) = page(
        "@property --p { syntax: \"<url>\"; inherits: false; initial-value: url(b.png) } #o { --p: attr(data-u type(<url>)); background: var(--p) }",
        &body,
    );
    assert_eq!(asked.first().map(String::as_str), Some("b.png"));
}

#[test]
fn what_a_value_is_made_of_goes_through_many_layers() {
    // Past 16 layers the inherited ones are put in one (`CustomProperties::base`).
    let mut body = "<p id=\"a\">x</p>".to_string();
    for n in 0..40 {
        body = format!("<div style=\"--n{n}: {n}\">{body}</div>");
    }
    let body = format!("<div id=\"o\" {ATTRIBUTES}>{body}</div>");
    for (value, image) in [
        ("--p: attr(data-x)", "image-set(var(--p))"),
        ("--p: image-set(attr(data-x))", "var(--p)"),
        ("--v: attr(data-x); --p: var(--v)", "image-set(var(--p))"),
        ("--v: attr(data-x); --p: image-set(var(--v))", "var(--p)"),
    ] {
        assert!(!leaks(&format!("#o {{ {value} }} #a {{ background: {image} }}"), &body), "{value}");
    }
}

#[test]
fn generated_boxes_and_animations_ask_for_none_either() {
    let body = format!("<ul><li id=\"a\" {ATTRIBUTES}>x</li></ul>");
    for image in ["image-set(attr(value))", "url(attr(value))", "attr(data-u type(<image>))", "image-set(var(--p))"] {
        for css in [
            format!("#a::before {{ content: {image} }}"),
            format!("#a::after {{ content: 'x' {image} / 'y' }}"),
            format!("#a::before {{ content: ''; background: {image} }}"),
            format!("#a::marker {{ content: {image} }}"),
            format!("#a::first-letter {{ background: {image} }}"),
            format!("#a::selection {{ background: {image} }}"),
            format!("@keyframes k {{ from, to {{ background: {image} }} }} #a {{ animation: k 1s infinite }}"),
            format!("@keyframes k {{ from, to {{ --p: attr(value); background: {image} }} }} #a {{ animation: k 1s infinite }}"),
            format!("#a:hover {{ background: {image} }}"),
        ] {
            let css = format!("#a {{ --p: attr(value) }} {css}");
            assert!(!leaks(&css, &body), "{css}");
        }
    }
}

#[test]
fn an_address_is_not_put_together_from_pieces() {
    for css in [
        "--f: url; background: var(--f)(attr(data-x))",
        "--f: image-set; background: var(--f)(attr(data-x) 1x)",
        "--f: url; --p: var(--f)(attr(data-x)); background: var(--p)",
        "background: linear-gradient(red, blue), url(attr(data-x))",
    ] {
        assert!(!leaks_from(css), "{css}");
    }
    // The end of a sheet closes what is open in it.
    let body = format!("<style>#a {{ --f: url(' </style><style>#a {{ --g: ') </style><p id=\"a\" {ATTRIBUTES}>x</p>");
    for css in ["background: var(--f)attr(data-x)var(--g)", "--p: var(--f)attr(data-x)var(--g); background: var(--p)"] {
        assert!(!leaks(&format!("#a {{ {css} }}"), &body), "{css}");
    }
    // An attribute's own brackets, strings and var()s do not reach the value around it.
    let color = |value: &str| page("#a { width: 5px; width: attr(data-w type(*)) }", &format!("<p id=\"a\" data-w='{value}'>x</p>")).0;
    for (value, width) in [
        ("30px", UiLength::Points(30.0)),
        ("calc(10px + 4px)", UiLength::Points(14.0)),
        ("30px)", UiLength::Auto),
        ("30px; color: red", UiLength::Auto),
        ("30px /* ", UiLength::Auto),
        ("30px \"", UiLength::Auto),
        ("var(--w, 30px)", UiLength::Auto),
    ] {
        let page = color(value);
        let a = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some("a")).unwrap();
        assert_eq!(page.tree[a].style.width, width, "{value}");
    }
}

#[test]
fn an_attribute_beside_an_address_is_kept() {
    let of = |css: &str| page(&format!("#a {{ {css} }}"), &format!("<p id=\"a\" {ATTRIBUTES} data-i=\"linear-gradient(red, blue)\">x</p>"));
    let plain = |css: &str| records(&of(css).0);
    for (with, without) in [
        ("background: url(b.png) attr(data-c type(<color>))", "background: url(b.png) rgb(1, 2, 3)"),
        ("background: image-set(url(a.png) 1x, url(b.png) 2x) attr(data-c type(<color>))", "background: image-set(url(a.png) 1x, url(b.png) 2x) rgb(1, 2, 3)"),
        ("background: url(b.png), attr(data-i type(<image>))", "background: url(b.png), linear-gradient(red, blue)"),
        (
            "background: image-set(linear-gradient(attr(data-c type(<color>)), black) 1x, url(b.png) 2x)",
            "background: image-set(linear-gradient(rgb(1, 2, 3), black) 1x, url(b.png) 2x)",
        ),
        ("--c: attr(data-c type(<color>)); background: url(b.png) var(--c)", "background: url(b.png) rgb(1, 2, 3)"),
    ] {
        assert_eq!(plain(with), plain(without), "{with}");
        assert_eq!(of(with).1, of(without).1, "{with}");
    }
}

#[test]
fn a_string_with_an_address_in_it_is_text() {
    let text = |css: &str, attributes: &str| -> String {
        let (page, asked) = page(css, &format!("<p id=\"a\" {attributes}></p>"));
        assert_eq!(asked, [""; 0], "{css}");
        page.tree.descendants_and_self(page.root.unwrap()).iter().filter_map(|&n| page.tree[n].text.clone()).collect()
    };
    let title = "title=\"see url(b.png), image-set('c.png') and (d)\"";
    let shown = "see url(b.png), image-set('c.png') and (d)";
    assert_eq!(text("#a::before { content: attr(title) }", title), shown);
    assert_eq!(text("#a { --t: attr(title) } #a::before { content: var(--t) }", title), shown);
    // An empty attribute, as the `nonce` a page has hidden from its scripts is, gives nothing.
    assert_eq!(text("#a::before { content: attr(nonce) }", "nonce=\"\""), "");
}

#[test]
fn a_custom_property_keeps_its_value_for_a_script() {
    let source = format!(
        "<!DOCTYPE html><html><head><style>#a {{ --p: image-set(attr(data-x)); --q: var(--p); --r: attr(data-x) }}</style></head><body><p id=\"a\" {ATTRIBUTES}>x</p></body></html>"
    );
    let mut page = compile_dom(html::parse_with(&source, false, true), CompileOptions { keep_compilation: true, ..options() });
    let a = id(&page.dom, "a");
    for (name, value) in [("--p", "image-set(\"secret.png\")"), ("--q", "image-set(\"secret.png\")"), ("--r", "\"secret.png\"")] {
        assert_eq!(page.resolved_custom(a, None, name).as_deref(), Some(value), "{name}");
    }
}

#[test]
fn a_custom_property_with_an_attribute_reads_its_elements_own() {
    let (page, _) = page("#o { --w: 7px } #a { --w: 3px; --p: attr(data-none type(<length>), var(--w)); width: var(--p) }", "<div id=\"o\"><p id=\"a\">x</p></div>");
    let a = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some("a")).unwrap();
    assert_eq!(page.tree[a].style.width, UiLength::Points(3.0));
}
