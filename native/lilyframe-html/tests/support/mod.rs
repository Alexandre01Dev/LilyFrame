//! A tree for the tests: the plainest sink there is, and its text as html5lib's suite writes a tree. And the reader of
//! the cases, html5lib's and those whose trees are Chromium's.
#![allow(dead_code)]

use lilyframe_html::foreign::AttributeNamespace;
use lilyframe_html::{Context, Doctype, Mode, Namespace, Parsed, Sink, Stream, Streamed, Tag, foreign};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub enum Kind {
    Document,
    Doctype(String, String, String),
    Element(Namespace, String, Vec<(String, String)>),
    Text(String),
    Comment(String),
    Instruction(String, String),
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

/// The nodes, the document first. A template's content is its children.
pub struct Tree {
    pub nodes: Vec<Node>,
    /// Shadow roots, by host, and by the template that declared each.
    pub shadows: HashMap<usize, usize>,
    pub declared: HashMap<usize, usize>,
}

impl Default for Tree {
    fn default() -> Tree {
        Tree { nodes: vec![Node { kind: Kind::Document, parent: None, children: Vec::new() }], shadows: HashMap::new(), declared: HashMap::new() }
    }
}

impl Tree {
    pub fn add(&mut self, kind: Kind) -> usize {
        self.nodes.push(Node { kind, parent: None, children: Vec::new() });
        self.nodes.len() - 1
    }

    fn detach(&mut self, node: usize) {
        if let Some(parent) = self.nodes[node].parent.take() {
            // (From the end: where a foster parent's are.)
            let at = self.nodes[parent].children.iter().rposition(|&c| c == node).expect("a child is its parent's");
            self.nodes[parent].children.remove(at);
        }
    }

    fn place(&self, parent: usize, before: Option<usize>) -> usize {
        let children = &self.nodes[parent].children;
        before.map_or(children.len(), |b| children.iter().rposition(|&c| c == b).expect("before a child of the parent"))
    }

    pub fn element(&mut self, namespace: Namespace, tag: &Tag) -> usize {
        let name = if namespace == Namespace::Svg { foreign::svg_tag_name(tag.name()) } else { tag.name() };
        let attributes = tag
            .attributes()
            .map(|(name, value)| {
                let (space, _, local) = foreign::attribute(namespace, name);
                let prefix = match space {
                    AttributeNamespace::None => "",
                    AttributeNamespace::XLink => "xlink ",
                    AttributeNamespace::Xml => "xml ",
                    AttributeNamespace::Xmlns => "xmlns ",
                };
                (format!("{prefix}{local}"), value.to_string())
            })
            .collect();
        self.add(Kind::Element(namespace, name.to_string(), attributes))
    }

    /// The tree under `node`, as html5lib's suite writes one.
    pub fn dump(&self, node: usize) -> String {
        let mut out = String::new();
        let mut stack: Vec<(usize, usize)> = self.nodes[node].children.iter().rev().map(|&c| (c, 0)).collect();
        while let Some((n, depth)) = stack.pop() {
            let pad = format!("| {}", "  ".repeat(depth));
            let mut inner = depth + 1;
            match &self.nodes[n].kind {
                Kind::Document => {}
                Kind::Doctype(name, public, system) if public.is_empty() && system.is_empty() => out += &format!("{pad}<!DOCTYPE {name}>\n"),
                Kind::Doctype(name, public, system) => out += &format!("{pad}<!DOCTYPE {name} \"{public}\" \"{system}\">\n"),
                Kind::Text(text) => out += &format!("{pad}\"{text}\"\n"),
                Kind::Comment(text) => out += &format!("{pad}<!-- {text} -->\n"),
                Kind::Instruction(target, data) => out += &format!("{pad}<?{target} {data}>\n"),
                Kind::Element(namespace, name, attributes) => {
                    let space = match namespace {
                        Namespace::Html => "",
                        Namespace::Svg => "svg ",
                        Namespace::MathMl => "math ",
                    };
                    out += &format!("{pad}<{space}{name}>\n");
                    let mut attributes = attributes.clone();
                    attributes.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
                    for (name, value) in attributes {
                        out += &format!("{pad}  {name}=\"{value}\"\n");
                    }
                    if *namespace == Namespace::Html && name == "template" {
                        out += &format!("{pad}  content\n");
                        inner += 1;
                    }
                }
            }
            stack.extend(self.nodes[n].children.iter().rev().map(|&c| (c, inner)));
            if let Some(&shadow) = self.shadows.get(&n) {
                out += &format!("{pad}  shadow\n");
                stack.extend(self.nodes[shadow].children.iter().rev().map(|&c| (c, depth + 2)));
            }
        }
        out
    }

    pub fn deepest(&self) -> usize {
        let mut depth = vec![0; self.nodes.len()];
        let mut stack = vec![0];
        let mut most = 0;
        while let Some(n) = stack.pop() {
            for &c in &self.nodes[n].children {
                depth[c] = depth[n] + 1;
                most = most.max(depth[c]);
                stack.push(c);
            }
        }
        most
    }
}

impl Sink for Tree {
    type Node = usize;
    type Saved = ();

    fn document(&self) -> usize {
        0
    }
    fn doctype(&mut self, d: &Doctype) {
        let text = |s: &Option<String>| s.clone().unwrap_or_default();
        let node = self.add(Kind::Doctype(text(&d.name), text(&d.public), text(&d.system)));
        self.insert(node, 0, None);
    }
    fn create_element(&mut self, namespace: Namespace, tag: &Tag) -> usize {
        self.element(namespace, tag)
    }
    fn create_comment(&mut self, text: &str) -> Option<usize> {
        Some(self.add(Kind::Comment(text.to_string())))
    }
    fn create_instruction(&mut self, target: &str, data: &str) -> Option<usize> {
        Some(self.add(Kind::Instruction(target.to_string(), data.to_string())))
    }
    fn save(&mut self, _: &Tag) {}
    fn create_again(&mut self, node: usize, _: &()) -> usize {
        self.add(self.nodes[node].kind.clone())
    }
    fn insert(&mut self, node: usize, parent: usize, before: Option<usize>) {
        self.detach(node);
        let at = self.place(parent, before);
        self.nodes[parent].children.insert(at, node);
        self.nodes[node].parent = Some(parent);
    }
    fn insert_text(&mut self, text: &str, parent: usize, before: Option<usize>) {
        let at = self.place(parent, before);
        if let Some(&previous) = at.checked_sub(1).and_then(|i| self.nodes[parent].children.get(i))
            && let Kind::Text(t) = &mut self.nodes[previous].kind
        {
            t.push_str(text);
            return;
        }
        let node = self.add(Kind::Text(text.to_string()));
        self.nodes[parent].children.insert(at, node);
        self.nodes[node].parent = Some(parent);
    }
    fn parent(&self, node: usize) -> Option<usize> {
        self.nodes[node].parent
    }
    fn remove(&mut self, node: usize) {
        self.detach(node);
    }
    fn move_children(&mut self, from: usize, to: usize) {
        let moved = std::mem::take(&mut self.nodes[from].children);
        for &c in &moved {
            self.nodes[c].parent = Some(to);
        }
        self.nodes[to].children.extend(moved);
    }
    fn template_contents(&mut self, template: usize) -> usize {
        self.declared.get(&template).copied().unwrap_or(template)
    }
    fn declarative_shadow(&mut self, host: usize, tag: &Tag) -> Option<usize> {
        let Kind::Element(_, name, _) = &self.nodes[host].kind else { return None };
        // (Two of the elements that can host one are enough here.)
        let mode = tag.attribute("shadowrootmode")?;
        if !(mode.eq_ignore_ascii_case("open") || mode.eq_ignore_ascii_case("closed")) || !matches!(name.as_str(), "div" | "p") || self.shadows.contains_key(&host) {
            return None;
        }
        let template = self.element(Namespace::Html, tag);
        let shadow = self.add(Kind::Document);
        self.shadows.insert(host, shadow);
        self.declared.insert(template, shadow);
        Some(template)
    }
    fn add_missing_attributes(&mut self, node: usize, tag: &Tag) {
        if let Kind::Element(_, _, attributes) = &mut self.nodes[node].kind {
            // (No list walked for each: a page can have a hundred thousand.)
            let had: std::collections::HashSet<String> = attributes.iter().map(|(name, _)| name.clone()).collect();
            attributes.extend(tag.attributes().filter(|(name, _)| !had.contains(*name)).map(|(name, value)| (name.to_string(), value.to_string())));
        }
    }
}

/// One case: a source, how it is parsed, and the tree it gives.
#[derive(Clone, Debug, Default)]
pub struct Case {
    pub data: String,
    /// The context of a fragment, `svg g` for a foreign one.
    pub fragment: Option<String>,
    /// None: either (html5lib's cases that do not say).
    pub scripting: Option<bool>,
    /// The mode, where the file has it.
    pub quirks: Option<bool>,
    pub tree: String,
}

/// The cases of a file of html5lib's, or of ours (`escaped`: `\n`, `\0`, `\u{…}` in the data; the mode there too).
pub fn read(file: &str, escaped: bool) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut section = "";
    let mut case = Case::default();
    let mut lines = file.split('\n').peekable();
    let mut data: Vec<&str> = Vec::new();
    let mut started = false;
    while let Some(line) = lines.next() {
        // (A case starts with a "#data" after an empty line: a tree's own text may hold any other.)
        match line {
            "#data" if !started || section == "#document" => {
                if started {
                    cases.push(std::mem::take(&mut case));
                }
                started = true;
                section = "#data";
                data.clear();
                if escaped {
                    case.quirks = Some(false);
                }
                continue;
            }
            "#errors" | "#new-errors" | "#document" | "#document-fragment" | "#script-on" | "#script-off" | "#quirks" if section != "#document" => {
                if section == "#data" {
                    case.data = if escaped { unescape(&data.join("\n")) } else { data.join("\n") };
                }
                section = line;
                match line {
                    "#script-on" => case.scripting = Some(true),
                    "#script-off" => case.scripting = Some(false),
                    "#quirks" => case.quirks = Some(true),
                    _ => {}
                }
                continue;
            }
            _ => {}
        }
        match section {
            "#data" => data.push(line),
            "#document-fragment" => case.fragment = Some(line.to_string()),
            "#document" => {
                // The empty line between two cases is none of the tree's.
                if line.is_empty() && lines.peek().is_none_or(|next| *next == "#data") {
                    continue;
                }
                case.tree += line;
                case.tree += "\n";
            }
            _ => {}
        }
    }
    if started {
        cases.push(case);
    }
    cases
}

pub fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('f') => out.push('\x0c'),
            Some('0') => out.push('\0'),
            Some('\\') => out.push('\\'),
            Some('u') => {
                let code: String = chars.by_ref().skip(1).take_while(|&c| c != '}').collect();
                out.push(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32).expect("a character's number"));
            }
            other => panic!("an escape: {other:?} in {text}"),
        }
    }
    out
}

pub fn context(fragment: &str) -> (Namespace, &str) {
    match fragment.split_once(' ') {
        Some(("svg", name)) => (Namespace::Svg, name),
        Some(("math", name)) => (Namespace::MathMl, name),
        _ => (Namespace::Html, fragment),
    }
}

/// A tree with the element a fragment is parsed in and the root that stands for it.
fn given(fragment: &str) -> (Tree, usize, Context<'_, usize>) {
    let mut tree = Tree::default();
    let (namespace, name) = context(fragment);
    let node = tree.add(Kind::Element(namespace, name.to_string(), Vec::new()));
    let root = tree.add(Kind::Element(Namespace::Html, "html".to_string(), Vec::new()));
    (tree, root, Context { node, namespace, name, html_encoding: false, form: (fragment == "form").then_some(node) })
}

/// Parses a case's source: its tree's text, and what the parse was.
pub fn parse(data: &str, fragment: Option<&str>, scripting: bool) -> (Tree, String, Parsed) {
    let (tree, root, parsed) = match fragment {
        None => {
            let (tree, parsed) = lilyframe_html::parse_document(Tree::default(), data, scripting);
            (tree, 0, parsed)
        }
        Some(fragment) => {
            let (tree, root, at) = given(fragment);
            let (tree, parsed) = lilyframe_html::parse_fragment(tree, root, &at, data, Mode::NoQuirks, scripting);
            (tree, root, parsed)
        }
    };
    let dump = tree.dump(root);
    (tree, dump, parsed)
}

/// The same tree's text, the source given `size` characters at a time.
pub fn stream(data: &str, fragment: &str, scripting: bool, size: usize) -> String {
    let characters: Vec<char> = data.chars().collect();
    stream_chunks(characters.chunks(size).map(|chunk| chunk.iter().collect()), fragment, scripting)
}

pub fn stream_chunks(chunks: impl Iterator<Item = String>, fragment: &str, scripting: bool) -> String {
    let (mut tree, root, at) = given(fragment);
    let mut stream = Stream::open(root, &at, Mode::NoQuirks, scripting);
    for chunk in chunks {
        tree = stream.write(tree, &chunk, false).0;
    }
    let (tree, streamed) = stream.write(tree, "", true);
    assert_eq!(streamed, Streamed::Done);
    tree.dump(root)
}

/// html5lib's tree construction files, where they are on the machine (`HTML5LIB_TESTS`, or the bridge's corpus folder: its
/// tools/fetch-corpus.sh). None of `scripted`, whose trees are what their own script made of them.
pub fn html5lib() -> Vec<std::path::PathBuf> {
    let folder = std::env::var_os("HTML5LIB_TESTS").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../jsbridge-corpus/html5lib-tests"),
        std::path::PathBuf::from,
    );
    let entries = std::fs::read_dir(folder.join("tree-construction")).into_iter().flatten().flatten();
    let mut files: Vec<_> = entries.map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "dat")).collect();
    files.sort();
    files
}

/// A file of trees asked of Chromium since, named by `TREES`.
pub fn asked() -> Vec<Case> {
    std::env::var_os("TREES").map_or_else(Vec::new, |file| of_chromium(&text_of(file.as_ref())))
}

/// Cases of Chromium's.
pub fn of_chromium(file: &str) -> Vec<Case> {
    let mut cases = read(file, true);
    for case in &mut cases {
        // (A template's content is of a document that runs no scripts.)
        case.scripting = Some(case.scripting != Some(false) && case.fragment.as_deref() != Some("template"));
    }
    cases
}

/// A case's file, whatever its bytes.
pub fn text_of(file: &std::path::Path) -> String {
    String::from_utf8_lossy(&std::fs::read(file).expect("a file of cases")).into_owned()
}

/// Markup drawn at random, always the same: tags of each kind, and the characters the tokenizer asks about.
pub struct Random(pub u64);
impl Random {
    pub fn below(&mut self, n: usize) -> usize {
        // (xorshift64*.)
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n
    }
    /// `pieces` tags, end tags and texts.
    pub fn markup(&mut self, pieces: usize) -> String {
        const NAMES: &str = "a b i u font nobr p div h1 h2 ul li dl dd dt pre address table tbody thead tr td th caption colgroup col form button select \
                             option optgroup input textarea svg math g desc foreignObject title mi annotation-xml mglyph span ruby rt rp object marquee \
                             template x-y iframe noscript style script xmp noembed frameset frame html head body plaintext image isindex br hr img";
        const TEXTS: [&str; 24] = [
            "x", " ", "\n", "\0", "&amp;", "&notit;", "&#0;", "&#x110000", "&", "<", "</", "<!", "<!--", "-->", "--!>", "<!DOCTYPE html>", "<!DOCTYPE", "<![CDATA[",
            "]]>", "<?xml", "\r", "é", "😀", "=\"'",
        ];
        let names: Vec<&str> = NAMES.split_whitespace().collect();
        let mut out = String::new();
        for _ in 0..pieces {
            let name = names[self.below(names.len())];
            match self.below(8) {
                0..=2 => out += &format!("<{name}>"),
                3 => out += &format!("<{name} a=1 B='2' a=3 encoding=text/html />"),
                4 | 5 => out += &format!("</{name}>"),
                _ => out += TEXTS[self.below(TEXTS.len())],
            }
        }
        out
    }
}
