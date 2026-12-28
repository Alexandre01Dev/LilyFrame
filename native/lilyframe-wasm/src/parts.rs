//! HTML read for whoever keeps the DOM outside (`innerHTML`): the fragment's nodes in JSON, `["tag", [name, value, …], [children]]`
//! for an element, a string for a text.

use lilyframe_host::json::quote;
use lilyframe_html::{Context, Doctype, Mode, Namespace, Sink, Tag, parse_fragment};

struct Node {
    /// None: a text.
    tag: Option<String>,
    text: String,
    attributes: Vec<(String, String)>,
    parent: Option<usize>,
    children: Vec<usize>,
}

struct Nodes(Vec<Node>);

impl Nodes {
    fn add(&mut self, tag: Option<String>, text: String, attributes: Vec<(String, String)>) -> usize {
        self.0.push(Node { tag, text, attributes, parent: None, children: Vec::new() });
        self.0.len() - 1
    }

    fn place(&self, parent: usize, before: Option<usize>) -> usize {
        let children = &self.0[parent].children;
        before.and_then(|b| children.iter().position(|&c| c == b)).unwrap_or(children.len())
    }

    fn write(&self, node: usize, out: &mut String) {
        let n = &self.0[node];
        let Some(tag) = &n.tag else {
            out.push_str(&quote(&n.text));
            return;
        };
        out.push('[');
        out.push_str(&quote(tag));
        out.push_str(",[");
        let all: Vec<String> = n.attributes.iter().map(|(name, value)| format!("{},{}", quote(name), quote(value))).collect();
        out.push_str(&all.join(","));
        out.push_str("],");
        self.write_children(node, out);
        out.push(']');
    }

    fn write_children(&self, node: usize, out: &mut String) {
        out.push('[');
        for (i, &child) in self.0[node].children.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            self.write(child, out);
        }
        out.push(']');
    }
}

impl Sink for Nodes {
    type Node = usize;
    type Saved = Vec<(String, String)>;

    fn document(&self) -> usize {
        0
    }

    fn doctype(&mut self, _: &Doctype) {}

    fn create_element(&mut self, _: Namespace, tag: &Tag) -> usize {
        self.add(Some(tag.name().to_string()), String::new(), attributes(tag))
    }

    fn create_comment(&mut self, _: &str) -> Option<usize> {
        None
    }

    fn create_instruction(&mut self, _: &str, _: &str) -> Option<usize> {
        None
    }

    fn save(&mut self, tag: &Tag) -> Self::Saved {
        attributes(tag)
    }

    fn create_again(&mut self, node: usize, saved: &Self::Saved) -> usize {
        let tag = self.0[node].tag.clone();
        self.add(tag, String::new(), saved.clone())
    }

    fn insert(&mut self, node: usize, parent: usize, before: Option<usize>) {
        self.remove(node);
        let at = self.place(parent, before);
        self.0[parent].children.insert(at, node);
        self.0[node].parent = Some(parent);
    }

    fn insert_text(&mut self, text: &str, parent: usize, before: Option<usize>) {
        let at = self.place(parent, before);
        if let Some(&last) = at.checked_sub(1).and_then(|i| self.0[parent].children.get(i))
            && self.0[last].tag.is_none()
        {
            self.0[last].text.push_str(text);
            return;
        }
        let node = self.add(None, text.to_owned(), Vec::new());
        self.0[parent].children.insert(at, node);
        self.0[node].parent = Some(parent);
    }

    fn parent(&self, node: usize) -> Option<usize> {
        self.0[node].parent
    }

    fn remove(&mut self, node: usize) {
        if let Some(parent) = self.0[node].parent.take() {
            self.0[parent].children.retain(|&c| c != node);
        }
    }

    fn move_children(&mut self, from: usize, to: usize) {
        for child in std::mem::take(&mut self.0[from].children) {
            self.0[child].parent = Some(to);
            self.0[to].children.push(child);
        }
    }

    fn add_missing_attributes(&mut self, _: usize, _: &Tag) {}
}

fn attributes(tag: &Tag) -> Vec<(String, String)> {
    tag.attributes().map(|(name, value)| (name.to_string(), value.to_string())).collect()
}

/// The nodes of `html`, read in an element of that name.
pub fn read(html: &str, within: &str) -> String {
    let mut nodes = Nodes(Vec::new());
    let root = nodes.add(Some("html".into()), String::new(), Vec::new());
    let context = nodes.add(Some(within.to_owned()), String::new(), Vec::new());
    let namespace = if within == "svg" { Namespace::Svg } else { Namespace::Html };
    let context = Context { node: context, namespace, name: within, html_encoding: false, form: None };
    let (nodes, _) = parse_fragment(nodes, root, &context, html, Mode::NoQuirks, true);
    let mut out = String::new();
    nodes.write_children(root, &mut out);
    out
}
