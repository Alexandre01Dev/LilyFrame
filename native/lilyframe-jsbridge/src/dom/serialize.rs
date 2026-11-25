//! The HTML fragment serialization algorithm (HTML §13.3), for `innerHTML`, `outerHTML` and `getHTML`.

use super::*;

/// Elements serialized without their children nor an end tag.
const VOID: &[&str] = &[
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input", "keygen", "link", "meta",
    "param", "source", "track", "wbr",
];

/// Elements whose text children are written as they are.
const RAW_TEXT: &[&str] = &["style", "script", "xmp", "iframe", "noembed", "noframes", "plaintext", "noscript"];

impl Dom {
    /// `innerHTML`: the node's children serialized (a template's: its contents').
    pub fn serialize_children(&self, id: Id) -> String {
        let mut out = String::new();
        let from = self.templates.get(&id).copied().unwrap_or(id);
        for child in self.children(from) {
            self.serialize_node(child, id, &mut out);
        }
        out
    }

    /// `outerHTML`: the node itself serialized.
    pub fn serialize_outer(&self, id: Id) -> String {
        let mut out = String::new();
        let parent = self.node(id).parent;
        self.serialize_node(id, parent, &mut out);
        out
    }

    /// `id` (under `parent`) and what it holds, from a stack in the recursion's order: `innerHTML` of a subtree a script
    /// nests thousands deep overflowed the stack (audit of 2026-11-25, N4).
    fn serialize_node(&self, id: Id, parent: Id, out: &mut String) {
        /// A node to write under its parent, or an element's end tag.
        enum Step {
            Node(Id, Id),
            End(String),
        }
        let mut steps = vec![Step::Node(id, parent)];
        let mut walked = 0;
        while let Some(step) = steps.pop() {
            if super::out_of_budget(&mut walked) {
                break;
            }
            match step {
                Step::End(tag) => {
                    out.push_str("</");
                    out.push_str(&tag);
                    out.push('>');
                }
                Step::Node(id, parent) => {
                    let (end, children) = self.serialize_one(id, parent, out);
                    if let Some(tag) = end {
                        steps.push(Step::End(tag));
                    }
                    steps.extend(children.into_iter().rev().map(|(child, of)| Step::Node(child, of)));
                }
            }
        }
    }

    /// One node of `serialize_node`: what it writes itself; what is left to come, its end tag and its children (each with
    /// its parent), in order.
    fn serialize_one(&self, id: Id, parent: Id, out: &mut String) -> (Option<String>, Vec<(Id, Id)>) {
        let n = self.node(id);
        match n.kind {
            ELEMENT => {
                let tag = self.tag_name_for_serialization(id);
                out.push('<');
                out.push_str(&tag);
                for a in self.attrs(id) {
                    out.push(' ');
                    out.push_str(&self.attr_name_for_serialization(a));
                    out.push_str("=\"");
                    escape(&a.value, true, out);
                    out.push('"');
                }
                out.push('>');
                if n.ns == NS_HTML && VOID.contains(&self.local_name(id)) {
                    return (None, Vec::new());
                }
                let from = self.templates.get(&id).copied().unwrap_or(id);
                return (Some(tag), self.children(from).map(|c| (c, id)).collect());
            }
            TEXT | CDATA => {
                let raw = parent != NONE
                    && self.node(parent).kind == ELEMENT
                    && self.node(parent).ns == NS_HTML
                    && RAW_TEXT.contains(&self.local_name(parent));
                if raw { out.push_str(self.data(id)) } else { escape(self.data(id), false, out) }
            }
            COMMENT => {
                out.push_str("<!--");
                out.push_str(self.data(id));
                out.push_str("-->");
            }
            PROCESSING_INSTRUCTION => {
                out.push_str("<?");
                out.push_str(self.local_name(id));
                out.push(' ');
                out.push_str(self.data(id));
                // Chromium writes ?> (its HTML parser reads processing instructions back).
                out.push_str("?>");
            }
            DOCTYPE => {
                out.push_str("<!DOCTYPE ");
                out.push_str(self.local_name(id));
                out.push('>');
            }
            DOCUMENT | FRAGMENT => return (None, self.children(id).map(|c| (c, id)).collect()),
            _ => {}
        }
        (None, Vec::new())
    }

    fn tag_name_for_serialization(&self, id: Id) -> String {
        let n = self.node(id);
        if matches!(n.ns, NS_HTML | NS_SVG | NS_MATHML) || n.prefix == 0 {
            self.local_name(id).to_string()
        } else {
            format!("{}:{}", self.prefix(id), self.local_name(id))
        }
    }

    fn attr_name_for_serialization(&self, a: &Attr) -> String {
        let local = self.atoms.get(a.local);
        match a.ns {
            NS_NONE => local.to_string(),
            NS_XML => format!("xml:{local}"),
            NS_XMLNS if local == "xmlns" => "xmlns".to_string(),
            NS_XMLNS => format!("xmlns:{local}"),
            NS_XLINK => format!("xlink:{local}"),
            _ => self.qualified(a).into_owned(),
        }
    }
}

/// Escapes a string as HTML serialization does: & and no-break spaces always, < and > (text and, as browsers now do,
/// attribute values), " in attribute values.
fn escape(text: &str, attribute: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}
