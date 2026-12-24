//! An XHTML page read as XML, ported from the C# `Html/XhtmlReader.cs` (lf-lily-unified a7577b4c), as Edge's XML parser
//! reads a page served as `application/xhtml+xml` (an `.xht` or `.xhtml` file): its tree as written, with none of HTML's
//! implied elements (no `html`, `head`, `body`, `tbody` or `tr` added, no `p` closed by a block), every element closed
//! by its end tag or by `/>` (a `<div/>` or a `<script/>` is empty), and no raw text: a `style`'s or `script`'s text is
//! its character data, its entities decoded (`&gt;` is `>`), its CDATA sections as written, its comments out of it.
//! Elements take their namespace from `xmlns` and prefixes: one outside XHTML, SVG and MathML is foreign
//! (`Element::namespace`): its local name for selectors, nothing of HTML's (neither the browser's stylesheet nor its
//! tag's meaning nor a style attribute).

use crate::casing::InvariantCase;
use crate::html::{decode, parse_tag, Dom, Element, ElementId, DOCUMENT, VOID};
use std::collections::HashMap;
use std::rc::Rc;

pub const XHTML_NAMESPACE: &str = "http://www.w3.org/1999/xhtml";
pub const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";
pub const MATHML_NAMESPACE: &str = "http://www.w3.org/1998/Math/MathML";

/// An open element: its place, its qualified name as written (what its end tag names), the prefixes in scope.
struct Open {
    element: ElementId,
    name: String,
    prefixes: Rc<HashMap<String, String>>,
}

/// The character data since the last markup given to the open element: a `style`'s or `script`'s text, a text node
/// elsewhere, nothing outside the document element. `raw` is decoded first (CDATA sections come in `decoded`).
fn flush(dom: &mut Dom, open: &[Open], decoded: &mut String, raw: &mut String) {
    decode_raw(decoded, raw);
    if decoded.is_empty() {
        return;
    }
    let parent = open.last().unwrap().element;
    if matches!(dom[parent].tag.as_str(), "style" | "script") {
        dom[parent].text.get_or_insert_with(String::new).push_str(decoded);
    } else if parent != DOCUMENT {
        let text = dom.create(Element { tag: "#text".into(), text: Some(std::mem::take(decoded)), ..Default::default() });
        dom.add(parent, text);
    }
    decoded.clear();
}

/// The character data read since the last markup (`raw`), its entities decoded, moved to `decoded`.
fn decode_raw(decoded: &mut String, raw: &mut String) {
    if !raw.is_empty() {
        decoded.push_str(&decode(raw));
        raw.clear();
    }
}

/// Reads an XHTML page as XML.
pub fn parse(page: &str) -> Dom {
    // XML's end-of-line handling: a CR LF pair or a lone CR is a line feed.
    let xml: String = if page.contains('\r') { page.replace("\r\n", "\n").replace('\r', "\n") } else { page.to_string() };
    let b = xml.as_bytes();
    let n = b.len();
    let mut dom = Dom::default();
    let mut prefixes = HashMap::new();
    prefixes.insert("xml".to_string(), "http://www.w3.org/XML/1998/namespace".to_string());
    let mut templates = Vec::new();
    let mut open = vec![Open { element: DOCUMENT, name: String::new(), prefixes: Rc::new(prefixes) }];
    let (mut decoded, mut raw) = (String::new(), String::new());
    let mut i = 0usize;
    while i < n {
        let Some(lt) = xml[i..].find('<').map(|p| p + i) else {
            raw.push_str(&xml[i..]);
            break;
        };
        raw.push_str(&xml[i..lt]);
        i = lt;
        if b[i..].starts_with(b"<![CDATA[") {
            // Its text as written, entities and markup included.
            decode_raw(&mut decoded, &mut raw);
            let end = find(&xml, "]]>", i + 9);
            decoded.push_str(&xml[i + 9..end.unwrap_or(n)]);
            i = end.map_or(n, |e| e + 3);
            continue;
        }
        if b[i..].starts_with(b"<!--") {
            flush(&mut dom, &open, &mut decoded, &mut raw);
            i = find(&xml, "-->", i + 4).map_or(n, |e| e + 3);
            continue;
        }
        if b[i..].starts_with(b"<?") {
            flush(&mut dom, &open, &mut decoded, &mut raw);
            i = find(&xml, "?>", i + 2).map_or(n, |e| e + 2);
            continue;
        }
        if b[i..].starts_with(b"<!") {
            flush(&mut dom, &open, &mut decoded, &mut raw);
            let end = declaration_end(b, i);
            if let Some(doctype) = doctype_of(&xml[i + 2..end]) {
                dom[DOCUMENT].try_add_attr("#doctype", doctype.trim().to_string());
            }
            i = n.min(end + 1);
            continue;
        }
        if b[i..].starts_with(b"</") {
            flush(&mut dom, &open, &mut decoded, &mut raw);
            let end = xml[i..].find('>').map(|p| p + i);
            let name = match end {
                Some(e) => xml[i + 2..e].trim(),
                None => xml[i + 2..].trim(),
            }
            .to_string();
            i = end.map_or(n, |e| e + 1);
            close_element(&mut open, &name);
            continue;
        }
        if !xml[i + 1..].chars().next().is_some_and(|c| c.is_alphabetic() || c == '_' || c == ':') {
            // Not markup (not well-formed): kept as text.
            raw.push('<');
            i += 1;
            continue;
        }
        flush(&mut dom, &open, &mut decoded, &mut raw);
        let close = tag_end(&xml, i);
        let mut tag = &xml[i + 1..close];
        i = n.min(close + 1);
        let self_closing = tag.ends_with('/');
        if self_closing {
            tag = &tag[..tag.len() - 1];
        }
        if let Some(template) = start_element(&mut dom, &mut open, tag, self_closing) {
            templates.push(template);
        }
    }
    flush(&mut dom, &open, &mut decoded, &mut raw);
    dom.part(templates);
    dom
}

/// A start tag's element (`tag` without its `<`, `>` and `/>`), in the namespace its prefix or `xmlns` gives, added to
/// the open element and left open unless `self_closing` or an HTML void element. The element, when it is an HTML template.
fn start_element(dom: &mut Dom, open: &mut Vec<Open>, tag: &str, self_closing: bool) -> Option<ElementId> {
    let qualified = &tag[..tag.find(char::is_whitespace).unwrap_or(tag.len())];
    let (parsed, _) = parse_tag(tag);
    let parent = open.last().unwrap();
    let mut scope = parent.prefixes.clone();
    for (key, value) in &parsed.attributes {
        if key == "xmlns" || key.starts_with("xmlns:") {
            let prefix = if key == "xmlns" { String::new() } else { key[6..].to_string() };
            Rc::make_mut(&mut scope).insert(prefix, value.clone());
        }
    }
    let parent = parent.element;
    let colon = qualified.find(':').filter(|&c| c > 0);
    let local = colon.map_or(qualified, |c| &qualified[c + 1..]).lower_invariant();
    let prefix = colon.map_or(String::new(), |c| qualified[..c].lower_invariant());
    let space = scope.get(&prefix).cloned().unwrap_or_else(|| if colon.is_some() { prefix.clone() } else { String::new() });
    let mut element = if space == XHTML_NAMESPACE || space == SVG_NAMESPACE || space == MATHML_NAMESPACE {
        Element::new(&local)
    } else {
        let mut element = Element::new(&format!("{{{space}}}{local}"));
        (element.local, element.namespace) = (Some(local.clone()), Some(space.clone()));
        element
    };
    element.attributes = parsed.attributes;
    if matches!(element.tag.as_str(), "style" | "script") {
        element.text = Some(String::new());
    }
    let id = dom.create(element);
    dom.add(crate::html::parent_for(dom, parent), id);
    // An HTML void element left open (<br>, not <br/>) closes itself, as the HTML reader closes it.
    if !self_closing && !(space == XHTML_NAMESPACE && VOID.contains(&local.as_str())) {
        open.push(Open { element: id, name: qualified.to_string(), prefixes: scope });
    }
    (space == XHTML_NAMESPACE && local == "template").then_some(id)
}

/// An end tag: the open elements closed up to the one it names, if one is open.
fn close_element(open: &mut Vec<Open>, name: &str) {
    if open.iter().any(|o| o.name == name) {
        while open.len() > 1 && open.last().unwrap().name != name {
            open.pop();
        }
        if open.len() > 1 {
            open.pop();
        }
    }
}

/// A declaration's (between `<!` and `>`) doctype, its internal subset left out; None for another declaration.
fn doctype_of(declaration: &str) -> Option<&str> {
    if declaration.len() < 7 || !declaration.as_bytes()[..7].eq_ignore_ascii_case(b"doctype") {
        return None;
    }
    Some(match declaration.find('[') {
        Some(subset) if subset >= 7 => &declaration[7..subset],
        _ => &declaration[7..],
    })
}

fn find(text: &str, what: &str, from: usize) -> Option<usize> {
    text.get(from..)?.find(what).map(|p| p + from)
}

/// The end of a start tag: its `>`, skipping one inside a quoted value (`a = "x>y"`).
fn tag_end(xml: &str, start: usize) -> usize {
    let mut quote = '\0';
    let mut after_equals = false;
    for (k, c) in xml[start + 1..].char_indices() {
        if quote != '\0' {
            if c == quote {
                quote = '\0';
            }
        } else if (c == '"' || c == '\'') && after_equals {
            quote = c;
        } else if c == '>' {
            return start + 1 + k;
        }
        if !c.is_whitespace() {
            after_equals = c == '=';
        }
    }
    xml.len()
}

/// The `>` ending a declaration (a doctype), past its internal subset in brackets.
fn declaration_end(b: &[u8], start: usize) -> usize {
    let mut depth = 0i32;
    let mut quote = 0u8;
    for (i, &c) in b.iter().enumerate().skip(start + 2) {
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == b'"' || c == b'\'' {
            quote = c;
        } else if c == b'[' {
            depth += 1;
        } else if c == b']' {
            depth -= 1;
        } else if c == b'>' && depth <= 0 {
            return i;
        }
    }
    b.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(dom: &Dom, e: ElementId) -> Vec<String> {
        dom.descendants_and_self(e).into_iter().map(|e| dom[e].tag.clone()).collect()
    }

    #[test]
    fn the_tree_is_as_written() {
        let dom = parse("<?xml version='1.0'?><!DOCTYPE html [<!ENTITY x 'y'>]><html xmlns='http://www.w3.org/1999/xhtml'><body><table><td>a</td></table><p>x<div/>y</p><br></br><script/></body></html>");
        assert_eq!(dom[DOCUMENT].attr("#doctype"), Some("html"));
        // No tbody or tr implied, the paragraph not closed by the div, an empty div and script.
        assert_eq!(tags(&dom, DOCUMENT), ["#document", "html", "body", "table", "td", "p", "div", "br", "script"]);
        let script = dom.find(DOCUMENT, "script").unwrap();
        assert_eq!(dom[script].text.as_deref(), Some(""));
    }

    #[test]
    fn style_text_is_decoded_cdata_kept_and_comments_out() {
        let dom = parse("<html xmlns='http://www.w3.org/1999/xhtml'><head><style>body &gt; p { color: red }<!-- x --><![CDATA[ a > b & c ]]></style></head></html>");
        let style = dom.find(DOCUMENT, "style").unwrap();
        assert_eq!(dom[style].text.as_deref(), Some("body > p { color: red } a > b & c "));
    }

    #[test]
    fn namespaces_make_foreign_elements() {
        let dom = parse("<html xmlns='http://www.w3.org/1999/xhtml' xmlns:x='urn:x'><body><x:Item a='1\t2'/><svg xmlns='http://www.w3.org/2000/svg'><rect/></svg><y xmlns=''/></body></html>");
        let foreign = dom.find(DOCUMENT, "{urn:x}item").unwrap();
        assert_eq!(dom[foreign].local_name(), "item");
        assert_eq!(dom[foreign].namespace.as_deref(), Some("urn:x"));
        assert_eq!(dom[foreign].attr("a"), Some("1 2"));
        assert!(!dom[dom.find(DOCUMENT, "rect").unwrap()].is_foreign());
        assert!(dom[dom.find(DOCUMENT, "{}y").unwrap()].is_foreign());
    }
}
