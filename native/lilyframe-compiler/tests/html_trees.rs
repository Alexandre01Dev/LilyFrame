//! The compiler's tree of a page is the HTML parser's (`lilyframe_html`), whose own tests compare it with Chromium's: the
//! same elements, attributes, texts and comments in the same places, but for what `Element` says its own way.

#[path = "../../lilyframe-html/tests/support/mod.rs"]
mod support;
use lilyframe_compiler::html::{self, Dom, ElementId};
use support::{Kind, Random, Tree, asked, html5lib, parse, read, text_of};

/// A tree's lines: a node each, its depth, and what it is; two texts side by side are one.
#[derive(Default)]
struct Lines(Vec<(usize, String)>);
impl Lines {
    fn text(&mut self, depth: usize, text: &str) {
        match self.0.last_mut() {
            Some((d, line)) if *d == depth && line.starts_with('\'') => line.push_str(text),
            _ => self.0.push((depth, format!("'{text}"))),
        }
    }
    fn element(&mut self, depth: usize, name: &str, attributes: impl Iterator<Item = (String, String)>) {
        self.0.push((depth, format!("<{name} {:?}", attributes.collect::<Vec<_>>())));
    }
}

/// The parser's tree as the compiler has it: foreign names in lower case, no doctype and no processing instruction, the
/// text of a script, a style or (scripts running) a noscript the element's own.
fn expected(tree: &Tree, scripting: bool) -> Lines {
    let mut lines = Lines::default();
    let mut stack: Vec<(usize, usize)> = tree.nodes[0].children.iter().rev().map(|&c| (c, 0)).collect();
    while let Some((n, depth)) = stack.pop() {
        let mut children = tree.nodes[n].children.clone();
        match &tree.nodes[n].kind {
            Kind::Text(text) => lines.text(depth, text),
            Kind::Comment(text) => lines.0.push((depth, format!("<!--{text}"))),
            Kind::Element(namespace, name, attributes) => {
                let name = name.to_ascii_lowercase();
                // (The names a sink is given: `xlink href` is `xlink:href` in the source.)
                let attributes = attributes.iter().map(|(name, value)| {
                    let name = if *namespace == lilyframe_html::Namespace::Html { name.clone() } else { name.trim_start_matches("xmlns xmlns").replace(' ', ":") };
                    (if name.is_empty() { "xmlns".to_string() } else { name.to_ascii_lowercase() }, value.clone())
                });
                lines.element(depth, &name, attributes);
                if matches!(name.as_str(), "script" | "style") || scripting && name == "noscript" && *namespace == lilyframe_html::Namespace::Html {
                    let mut own = String::new();
                    children.retain(|&c| match &tree.nodes[c].kind {
                        Kind::Text(text) => {
                            own.push_str(text);
                            false
                        }
                        _ => true,
                    });
                    lines.0.push((depth, format!("\"{own}")));
                }
            }
            _ => {}
        }
        stack.extend(children.iter().rev().map(|&c| (c, depth + 1)));
    }
    lines
}

fn compiled(dom: &Dom) -> Lines {
    fn add(dom: &Dom, of: ElementId, depth: usize, lines: &mut Lines) {
        let comments = |before: Option<ElementId>, lines: &mut Lines| {
            for comment in dom.comments.iter().filter(|c| c.parent == of && c.before == before) {
                lines.0.push((depth, format!("<!--{}", comment.text)));
            }
        };
        for &c in &dom[of].children {
            comments(Some(c), lines);
            let e = &dom[c];
            assert_eq!(e.parent, Some(of));
            if e.is_text() {
                lines.text(depth, e.text.as_deref().unwrap_or(""));
                continue;
            }
            lines.element(depth, &e.tag, e.attributes.iter().cloned());
            if let Some(text) = &e.text {
                lines.0.push((depth, format!("\"{text}")));
            }
            add(dom, c, depth + 1, lines);
        }
        comments(None, lines);
    }
    let mut lines = Lines::default();
    add(dom, html::DOCUMENT, 0, &mut lines);
    lines
}

fn compare(source: &str) {
    for scripting in [true, false] {
        let (tree, _, parsed) = parse(source, None, scripting);
        let dom = html::parse_with(source, false, scripting);
        let (expected, got) = (expected(&tree, scripting), compiled(&dom));
        assert_eq!(got.0, expected.0, "{source:?}, scripting {scripting}");
        assert_eq!(html::is_quirks_mode(&dom), parsed.mode == lilyframe_html::Mode::Quirks, "{source:?}");
        assert_eq!(html::has_line_quirk(&dom), parsed.mode != lilyframe_html::Mode::NoQuirks, "{source:?}");
    }
}

#[test]
fn a_pages_tree_is_the_parsers() {
    for file in [include_str!("../../lilyframe-html/tests/data/chromium.dat"), include_str!("../../lilyframe-html/tests/data/random.dat")] {
        read(file, true).iter().for_each(|case| compare(&case.data));
    }
    asked().iter().for_each(|case| compare(&case.data));
    for file in html5lib() {
        read(&text_of(&file), false).iter().for_each(|case| compare(&case.data));
    }
}

/// The same with markup drawn at random, always the same. (The scripts' tree is held to the parser's by the same test:
/// lilyframe-jsbridge's `dom/html5lib.rs`. So the two trees of a page are one.)
#[test]
fn a_random_pages_tree_is_the_parsers() {
    let mut random = Random(17);
    for pieces in (0..4000).map(|n| 5 + n % 60) {
        compare(&random.markup(pieces));
    }
}

/// No page nests deeper than the compiler, the core and the hosts walk (`html::MAX_DEPTH`), nor holds a node twice.
#[test]
fn a_hostile_pages_tree_is_bounded_and_whole() {
    for unit in ["<div>", "<b>", "<a><div>", "<b><i><div></b>", "<table><tr><td>", "<table><b>", "<svg><desc>", "<template>", "<!--x-->", "<div><!--x-->", "<p><b>x</p>", "x<!---->"] {
        let source = unit.repeat(20_000);
        let dom = html::parse(&source, false);
        let mut seen = vec![false; dom.nodes.len()];
        let mut stack = vec![(html::DOCUMENT, 0)];
        while let Some((e, depth)) = stack.pop() {
            assert!(!std::mem::replace(&mut seen[e], true), "{unit}: node {e} twice");
            assert!(depth <= html::MAX_DEPTH + 2 + usize::from(dom[e].is_text()), "{unit}: {depth} deep");
            stack.extend(dom[e].children.iter().map(|&c| (c, depth + 1)));
        }
        assert!(seen.iter().all(|&s| s), "{unit}: a node out of the tree");
    }
}
