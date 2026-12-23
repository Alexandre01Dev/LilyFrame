//! The scripts' tree of a page is the HTML parser's (`lilyframe_html`), whose own tests hold it to Chromium's trees and to
//! html5lib's suite: the same cases through this DOM, and markup drawn at random. (The page compiler's tree is held to it
//! the same way, lilyframe-compiler's tests/html_trees.rs: so the two trees of a page are one.)

#![cfg(test)]

#[path = "../../../lilyframe-html/tests/support/mod.rs"]
mod support;
use super::treebuilder::{QUIRKS, parse_document, parse_fragment, stream_open, stream_write};
use super::*;
use support::{Case, Random, asked, html5lib, of_chromium, read, text_of};

/// The html5lib notation of a tree: one line per node, two spaces of indent per level.
fn dump(dom: &Dom, root: Id, depth: usize, out: &mut String) {
    for child in dom.children(root) {
        let indent = "  ".repeat(depth);
        let n = dom.node(child);
        match n.kind {
            ELEMENT => {
                let name = match n.ns {
                    NS_SVG => format!("svg {}", dom.local_name(child)),
                    NS_MATHML => format!("math {}", dom.local_name(child)),
                    _ => dom.local_name(child).to_string(),
                };
                out.push_str(&format!("| {indent}<{name}>\n"));
                let mut attrs: Vec<(String, String)> = dom
                    .attrs(child)
                    .iter()
                    .map(|a| {
                        let local = dom.atoms.get(a.local);
                        let name = match a.ns {
                            NS_XLINK => format!("xlink {local}"),
                            NS_XML => format!("xml {local}"),
                            NS_XMLNS => format!("xmlns {local}"),
                            _ => local.to_string(),
                        };
                        (name, a.value.to_string())
                    })
                    .collect();
                attrs.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
                for (k, v) in attrs {
                    out.push_str(&format!("| {indent}  {k}=\"{v}\"\n"));
                }
                if let Some(&contents) = dom.templates.get(&child) {
                    out.push_str(&format!("| {indent}  content\n"));
                    dump(dom, contents, depth + 2, out);
                }
                dump(dom, child, depth + 1, out);
            }
            TEXT => out.push_str(&format!("| {indent}\"{}\"\n", dom.data(child))),
            COMMENT => out.push_str(&format!("| {indent}<!-- {} -->\n", dom.data(child))),
            PROCESSING_INSTRUCTION => out.push_str(&format!("| {indent}<?{} {}>\n", dom.local_name(child), dom.data(child))),
            DOCTYPE => {
                let (public, system) = dom.doctype_ids.get(&child).cloned().unwrap_or_default();
                let name = dom.local_name(child);
                if public.is_empty() && system.is_empty() {
                    out.push_str(&format!("| {indent}<!DOCTYPE {name}>\n"));
                } else {
                    out.push_str(&format!("| {indent}<!DOCTYPE {name} \"{public}\" \"{system}\">\n"));
                }
            }
            _ => {}
        }
    }
}

/// The element a fragment is parsed in.
fn context(dom: &mut Dom, fragment: &str) -> (Id, Id) {
    let doc = dom.create_document();
    let (namespace, name) = support::context(fragment);
    let ns = match namespace {
        lilyframe_html::Namespace::Html => NS_HTML,
        lilyframe_html::Namespace::Svg => NS_SVG,
        lilyframe_html::Namespace::MathMl => NS_MATHML,
    };
    (doc, dom.create_element(doc, ns, "", name))
}

/// A source's tree here, held to the parser's.
fn tree(data: &str, fragment: Option<&str>, scripting: bool) -> String {
    let mut dom = Dom::new();
    let mut out = String::new();
    let (_, expected, parsed) = support::parse(data, fragment, scripting);
    match fragment {
        None => {
            let doc = dom.create_document();
            let mode = parse_document(&mut dom, doc, data, scripting);
            assert_eq!((mode, dom.quirks.get(&doc)), (parsed.mode as u8, Some(&mode)), "{data:?}");
            dump(&dom, doc, 0, &mut out);
        }
        Some(fragment) => {
            let (doc, element) = context(&mut dom, fragment);
            let made = parse_fragment(&mut dom, element, doc, data, scripting);
            dump(&dom, made, 0, &mut out);
        }
    }
    assert_eq!(out, expected, "{data:?} in {fragment:?}, scripting {scripting}");
    out
}

/// html5lib-tests' tree-construction cases (the corpus, fetched by tools/fetch-corpus.sh; skipped when it is not there),
/// and Chromium's: the score per file. The cases whose tree is another in Chromium are lilyframe-html's
/// `tests/data/html5lib-exceptions.txt`, checked there; here none may differ from the parser's own tree.
#[test]
fn html5lib_tree_construction() {
    let run = |name: &str, cases: Vec<Case>| {
        let passed = cases.iter().filter(|c| tree(&c.data, c.fragment.as_deref(), c.scripting.unwrap_or(true)).trim_end() == c.tree.trim_end()).count();
        println!("{name:40} {passed:4} / {:4}", cases.len());
        (passed, cases.len())
    };
    let mut scores = Vec::new();
    for file in html5lib() {
        scores.push(run(&file.file_name().unwrap_or_default().to_string_lossy(), read(&text_of(&file), false)));
    }
    let (passed, total) = scores.iter().fold((0, 0), |sum, score| (sum.0 + score.0, sum.1 + score.1));
    println!("html5lib tree construction: {passed} / {total}, the others as Chromium 152");
    for (name, cases) in [
        ("chromium", of_chromium(include_str!("../../../lilyframe-html/tests/data/chromium.dat"))),
        ("random, chromium", of_chromium(include_str!("../../../lilyframe-html/tests/data/random.dat"))),
        ("asked of Chromium since", asked()),
    ] {
        let (passed, total) = run(name, cases);
        assert_eq!(passed, total, "{name}");
    }
}

#[test]
fn a_random_pages_tree_is_the_parsers() {
    let mut random = Random(17);
    for n in 0..4000 {
        let markup = random.markup(5 + n % 60);
        tree(&markup, None, n % 3 != 0);
        tree(&markup, Some(["div", "table", "select", "svg svg", "math mi", "template", "body"][n % 7]), true);
    }
    assert_eq!(parse_document(&mut Dom::new(), 1, "", true), QUIRKS);
}

/// A stream into a live tree makes the fragment's tree there, before its reference node, however its source is cut; and
/// what it logs is what it did: a copy of the tree made from the log alone is the tree.
#[test]
fn a_stream_makes_the_same_tree_and_logs_all_it_does() {
    let mut random = Random(29);
    for n in 0..1500 {
        let markup = random.markup(4 + n % 40);
        let mut dom = Dom::new();
        let (doc, parent) = context(&mut dom, "div");
        dom.insert(doc, parent, NONE);
        let (before, after) = (dom.create_element(doc, NS_HTML, "", "before"), dom.create_element(doc, NS_HTML, "", "after"));
        dom.insert(parent, before, NONE);
        dom.insert(parent, after, NONE);
        let mut copy: HashMap<Id, Vec<Id>> = HashMap::from([(parent, vec![before, after])]);
        let mut stream = stream_open(&mut dom, parent, parent, after, true, false, false);
        let characters: Vec<char> = markup.chars().collect();
        let size = [1, 3, 11, 1000][n % 4];
        let mut chunks: Vec<String> = characters.chunks(size).map(|c| c.iter().collect()).collect();
        chunks.push(String::new());
        for (i, chunk) in chunks.iter().enumerate() {
            let log = stream_write(&mut dom, &mut stream, chunk, i + 1 == chunks.len());
            let mut at = 0;
            while at < log.len() - 2 {
                match log[at] {
                    1 => {
                        let (node, parent, prev, next) = (log[at + 1], log[at + 2], log[at + 3], log[at + 4]);
                        let list = copy.entry(parent).or_default();
                        let place = if next == NONE { list.len() } else { list.iter().position(|&c| c == next).expect("the next one") };
                        assert_eq!(place.checked_sub(1).map_or(NONE, |p| list[p]), prev, "{markup:?}");
                        list.insert(place, node);
                        at += 6;
                    }
                    2 => {
                        let list = copy.entry(log[at + 2]).or_default();
                        let place = list.iter().position(|&c| c == log[at + 1]).expect("the node");
                        list.remove(place);
                        at += 5;
                    }
                    3 => at += 3,
                    4 => at += 2,
                    kind => panic!("{kind} in the log"),
                }
            }
            assert_eq!(log[log.len() - 2..], [if i + 1 == chunks.len() { 3 } else { 0 }, NONE], "{markup:?}");
        }
        let mut stack = vec![parent];
        while let Some(node) = stack.pop() {
            let children: Vec<Id> = dom.children(node).collect();
            assert_eq!(copy.get(&node).cloned().unwrap_or_default(), children, "{markup:?}");
            stack.extend(children);
        }
        dom.remove(before);
        dom.remove(after);
        let mut out = String::new();
        dump(&dom, parent, 0, &mut out);
        assert_eq!(out, support::parse(&markup, Some("div"), true).1, "{markup:?} by {size}");
    }
}
