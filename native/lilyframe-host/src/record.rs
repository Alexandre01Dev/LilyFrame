//! The DOM's change records (`__lily_mutations`), typed: what a script's world changed in its DOM, as the live page
//! applies it (`LiveSite::apply`). A JS world gives them as JSON (`from_json`); the Froglet world, in the same process,
//! makes them as they are (`JsWorld::take_records`): a page building 60,000 rows again wrote 3.6 MB of JSON for the
//! host to read back, at each hover.

use crate::json::{self, Json};

/// A node an `insert` record carries: its id in the script's world and what it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: i32,
    pub kind: NodeKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NodeKind {
    Text(String),
    Element {
        tag: String,
        /// In their order (a JSON record's in its keys' order).
        attrs: Vec<(String, String)>,
        /// A `script`'s or a `style`'s own text, sent in place of its children.
        raw: Option<String>,
        children: Vec<Node>,
        /// The shadow tree it is in, by its host's id; 0 for the document's own.
        tree: i32,
        /// The style sheets its shadow root adopted (`Record::Sheet`'s numbers), when it hosts one.
        shadow: Option<Vec<i32>>,
    },
}

/// A property a `prop` record sets: a field's value, a checkbox's checkedness.
#[derive(Debug, Clone, PartialEq)]
pub enum PropValue {
    Text(String),
    On(bool),
    None,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    /// An attribute set, or taken off (`v` None).
    Attr { i: i32, n: String, v: Option<String> },
    Prop { i: i32, n: String, v: PropValue },
    /// An element's text set (its children replaced by one text node, `t` its id).
    Text { i: i32, x: String, t: Option<i32> },
    /// A text node's data.
    Data { i: i32, x: String },
    /// A `script`'s or a `style`'s own text.
    Raw { i: i32, x: String },
    /// A node put in `p` before `b` (at its end without one).
    Insert { p: i32, b: Option<i32>, n: Node },
    Remove { p: i32, i: i32 },
    /// An element given a shadow root.
    Shadow { i: i32 },
    /// The text of the constructed style sheet of this number.
    Sheet { i: i32, x: String },
    /// The constructed style sheets the shadow root of `i` adopted, in order; the document without one.
    Adopt { i: Option<i32>, l: Vec<i32> },
    /// An image's source changed.
    Img { i: i32 },
    /// A text control's selection.
    Sel { i: i32, s: i32, e: i32 },
    /// An animation (Web Animations), and any record the live page does not apply: as it was sent.
    Other(Json),
}

impl Record {
    /// Its kind, as the JSON names it (`o`).
    pub fn kind(&self) -> &str {
        match self {
            Record::Attr { .. } => "attr",
            Record::Prop { .. } => "prop",
            Record::Text { .. } => "text",
            Record::Data { .. } => "data",
            Record::Raw { .. } => "raw",
            Record::Insert { .. } => "insert",
            Record::Remove { .. } => "remove",
            Record::Shadow { .. } => "shadow",
            Record::Sheet { .. } => "sheet",
            Record::Adopt { .. } => "adopt",
            Record::Img { .. } => "img",
            Record::Sel { .. } => "sel",
            Record::Other(m) => m.get("o").and_then(Json::str).unwrap_or("?"),
        }
    }

    /// A record from its JSON; one missing what its kind needs is kept as it was sent (`Other`), applied as nothing.
    pub fn from_json(m: &Json) -> Record {
        Record::typed(m).unwrap_or_else(|| Record::Other(m.clone()))
    }

    fn typed(m: &Json) -> Option<Record> {
        let id = |k: &str| m.get(k).and_then(Json::int).map(|v| v as i32);
        let text = |k: &str| m.get(k).and_then(Json::str).map(str::to_string);
        Some(match m.get("o").and_then(Json::str)? {
            "attr" => Record::Attr { i: id("i")?, n: text("n")?, v: text("v") },
            "prop" => Record::Prop {
                i: id("i")?,
                n: text("n")?,
                v: match m.get("v") {
                    Some(Json::String(s)) => PropValue::Text(s.clone()),
                    Some(Json::Bool(b)) => PropValue::On(*b),
                    _ => PropValue::None,
                },
            },
            "text" => Record::Text { i: id("i")?, x: text("x")?, t: id("t") },
            "data" => Record::Data { i: id("i")?, x: text("x")? },
            "raw" => Record::Raw { i: id("i")?, x: text("x")? },
            "insert" => Record::Insert { p: id("p")?, b: id("b"), n: Node::from_json(m.get("n")?) },
            "remove" => Record::Remove { p: id("p")?, i: id("i")? },
            "shadow" => Record::Shadow { i: id("i")? },
            "sheet" => Record::Sheet { i: id("i")?, x: text("x")? },
            "adopt" => Record::Adopt { i: id("i"), l: numbers(m.get("l")?) },
            "img" => Record::Img { i: id("i")? },
            "sel" => Record::Sel { i: id("i")?, s: id("s")?, e: id("e")? },
            _ => return None,
        })
    }

    /// About the size of its JSON: its texts and a few bytes for the rest.
    pub fn size(&self) -> usize {
        match self {
            Record::Attr { n, v, .. } => 32 + n.len() + v.as_ref().map_or(4, String::len),
            Record::Prop { n, v, .. } => 32 + n.len() + if let PropValue::Text(t) = v { t.len() } else { 5 },
            Record::Text { x, .. } | Record::Data { x, .. } | Record::Raw { x, .. } | Record::Sheet { x, .. } => 32 + x.len(),
            Record::Adopt { l, .. } => 32 + 4 * l.len(),
            Record::Insert { n, .. } => 32 + n.size(),
            Record::Remove { .. } | Record::Shadow { .. } | Record::Img { .. } | Record::Sel { .. } => 32,
            Record::Other(m) => json::stringify(m).len(),
        }
    }

    /// The record as JSON (`__lily_mutations` of a world asked for its text).
    pub fn write_json(&self, out: &mut String) {
        let q = json::quote;
        match self {
            Record::Attr { i, n, v } => {
                let v = v.as_deref().map(q).unwrap_or_else(|| "null".into());
                out.push_str(&format!("{{\"o\":\"attr\",\"i\":{i},\"n\":{},\"v\":{v}}}", q(n)));
            }
            Record::Prop { i, n, v } => {
                let v = match v {
                    PropValue::Text(s) => q(s),
                    PropValue::On(b) => b.to_string(),
                    PropValue::None => "null".into(),
                };
                out.push_str(&format!("{{\"o\":\"prop\",\"i\":{i},\"n\":{},\"v\":{v}}}", q(n)));
            }
            Record::Text { i, x, t } => {
                let t = t.map(|t| format!(",\"t\":{t}")).unwrap_or_default();
                out.push_str(&format!("{{\"o\":\"text\",\"i\":{i},\"x\":{}{t}}}", q(x)));
            }
            Record::Data { i, x } => out.push_str(&format!("{{\"o\":\"data\",\"i\":{i},\"x\":{}}}", q(x))),
            Record::Raw { i, x } => out.push_str(&format!("{{\"o\":\"raw\",\"i\":{i},\"x\":{}}}", q(x))),
            Record::Insert { p, b, n } => {
                let b = b.map(|b| format!(",\"b\":{b}")).unwrap_or_default();
                out.push_str(&format!("{{\"o\":\"insert\",\"p\":{p}{b},\"n\":"));
                n.write_json(out);
                out.push('}');
            }
            Record::Remove { p, i } => out.push_str(&format!("{{\"o\":\"remove\",\"p\":{p},\"i\":{i}}}")),
            Record::Shadow { i } => out.push_str(&format!("{{\"o\":\"shadow\",\"i\":{i}}}")),
            Record::Sheet { i, x } => out.push_str(&format!("{{\"o\":\"sheet\",\"i\":{i},\"x\":{}}}", q(x))),
            Record::Adopt { i, l } => {
                let i = i.map(|i| format!("\"i\":{i},")).unwrap_or_default();
                out.push_str(&format!("{{\"o\":\"adopt\",{i}\"l\":{}}}", list(l)));
            }
            Record::Img { i } => out.push_str(&format!("{{\"o\":\"img\",\"i\":{i}}}")),
            Record::Sel { i, s, e } => out.push_str(&format!("{{\"o\":\"sel\",\"i\":{i},\"s\":{s},\"e\":{e}}}")),
            Record::Other(m) => out.push_str(&json::stringify(m)),
        }
    }
}

/// The whole numbers of a JSON array.
fn numbers(l: &Json) -> Vec<i32> {
    l.array().iter().filter_map(Json::int).map(|v| v as i32).collect()
}

fn list(l: &[i32]) -> String {
    format!("[{}]", l.iter().map(i32::to_string).collect::<Vec<_>>().join(","))
}

impl Node {
    /// A node from its JSON (`{"i":…,"x":…}` a text, `{"i":…,"t":…,"a":{…},"c":[…]}` an element, `"r"` a raw text, `"s"`
    /// the shadow tree it is in, `"h"` the sheets adopted by the one it hosts).
    pub fn from_json(n: &Json) -> Node {
        let id = n.get("i").and_then(Json::int).unwrap_or(-1) as i32;
        let Some(tag) = n.get("t").and_then(Json::str) else {
            return Node { id, kind: NodeKind::Text(n.get("x").and_then(Json::str).unwrap_or("").to_string()) };
        };
        let attrs = match n.get("a") {
            Some(Json::Object(a)) => a.iter().map(|(k, v)| (k.clone(), v.str().unwrap_or("").to_string())).collect(),
            _ => Vec::new(),
        };
        let children = n.get("c").map(Json::array).unwrap_or(&[]).iter().map(Node::from_json).collect();
        let raw = n.get("r").and_then(Json::str).map(str::to_string);
        let tree = n.get("s").and_then(Json::int).unwrap_or(0) as i32;
        Node { id, kind: NodeKind::Element { tag: tag.to_string(), attrs, raw, children, tree, shadow: n.get("h").map(numbers) } }
    }

    /// About the size of its JSON.
    pub fn size(&self) -> usize {
        match &self.kind {
            NodeKind::Text(x) => 16 + x.len(),
            NodeKind::Element { tag, attrs, raw, children, .. } => {
                24 + tag.len()
                    + attrs.iter().map(|(k, v)| 6 + k.len() + v.len()).sum::<usize>()
                    + raw.as_ref().map_or(0, String::len)
                    + children.iter().map(Node::size).sum::<usize>()
            }
        }
    }

    pub fn tag(&self) -> Option<&str> {
        match &self.kind {
            NodeKind::Element { tag, .. } => Some(tag),
            NodeKind::Text(_) => None,
        }
    }

    pub fn children(&self) -> &[Node] {
        match &self.kind {
            NodeKind::Element { children, .. } => children,
            NodeKind::Text(_) => &[],
        }
    }

    pub fn write_json(&self, out: &mut String) {
        let q = json::quote;
        match &self.kind {
            NodeKind::Text(x) => out.push_str(&format!("{{\"i\":{},\"x\":{}}}", self.id, q(x))),
            NodeKind::Element { tag, attrs, raw, children, tree, shadow } => {
                out.push_str(&format!("{{\"i\":{},\"t\":{},\"a\":{{", self.id, q(tag)));
                for (k, (name, value)) in attrs.iter().enumerate() {
                    if k > 0 {
                        out.push(',');
                    }
                    out.push_str(&format!("{}:{}", q(name), q(value)));
                }
                out.push('}');
                if *tree != 0 {
                    out.push_str(&format!(",\"s\":{tree}"));
                }
                if let Some(adopted) = shadow {
                    out.push_str(&format!(",\"h\":{}", list(adopted)));
                }
                if let Some(raw) = raw {
                    out.push_str(&format!(",\"r\":{}}}", q(raw)));
                    return;
                }
                out.push_str(",\"c\":[");
                for (k, c) in children.iter().enumerate() {
                    if k > 0 {
                        out.push(',');
                    }
                    c.write_json(out);
                }
                out.push_str("]}");
            }
        }
    }
}

/// A batch's records from their JSON array; None when it is not one (nested past `json::MAX_DEPTH`, or not JSON).
pub fn from_json_list(text: &str) -> Option<Vec<Record>> {
    let mut items = json::array_items(text);
    let mut out = Vec::new();
    for m in items.by_ref() {
        out.push(Record::from_json(&m));
    }
    items.complete.then_some(out)
}

/// The records as a JSON array.
pub fn to_json_list(records: &[Record]) -> String {
    let mut out = String::from("[");
    for (k, r) in records.iter().enumerate() {
        if k > 0 {
            out.push(',');
        }
        r.write_json(&mut out);
    }
    out.push(']');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_read_from_their_json_are_written_back_the_same() {
        let text = r#"[{"o":"attr","i":3,"n":"class","v":"a"},{"o":"attr","i":3,"n":"title","v":null},{"o":"prop","i":4,"n":"checked","v":true},{"o":"prop","i":4,"n":"value","v":"x\"y"},{"o":"text","i":5,"x":"t","t":9},{"o":"text","i":5,"x":""},{"o":"data","i":9,"x":"d"},{"o":"raw","i":6,"x":"p{}"},{"o":"insert","p":1,"b":2,"n":{"i":7,"t":"li","a":{"class":"r","id":"q"},"c":[{"i":8,"x":"row"},{"i":10,"t":"style","a":{},"r":"b{}"}]}},{"o":"insert","p":1,"n":{"i":11,"x":"t"}},{"o":"remove","p":1,"i":7},{"o":"img","i":12},{"o":"sel","i":4,"s":1,"e":2}]"#;
        let records = from_json_list(text).expect("records");
        assert_eq!(records.len(), 13);
        assert!(records.iter().all(|r| !matches!(r, Record::Other(_))), "{records:?}");
        assert_eq!(to_json_list(&records), text);
        assert_eq!(from_json_list(&to_json_list(&records)), Some(records));
        // Not JSON, nested too deep: none of it.
        assert_eq!(from_json_list("[{\"o\":\"img\",\"i\":1},"), None);
        // A record short of what its kind needs, and one the page does not apply: kept as sent.
        let odd = from_json_list(r#"[{"o":"attr","i":3},{"o":"anim","u":"x"}]"#).unwrap();
        assert!(matches!(&odd[0], Record::Other(_)) && odd[1].kind() == "anim");
    }
}
