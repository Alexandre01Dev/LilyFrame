//! The native DOM's functions for the C glue (`dombind.c`): ids in and out, UTF-8 slices in, strings and id lists out
//! through the world's scratch buffers (valid until the next call). No logic of their own.

use super::treebuilder::{parse_document, parse_fragment, stream_no_shadow_hosts, stream_open, stream_write, StreamParser};
use super::*;
use std::ffi::{c_char, c_int};

macro_rules! world {
    ($w:ident) => {
        unsafe { &mut *$w }
    };
}

/// Functions a script's call runs: a panic in one is caught (src/panics.rs), the world as between two calls, and the script
/// gets an error. (Those out of these blocks read a node or a map, and V8's optimised code calls them straight.)
macro_rules! entries {
    ($($(#[$m:meta])* pub unsafe extern "C" fn $name:ident($w:ident: *mut DomWorld $(, $a:ident: $t:ty)*) $(-> $r:ty)? $body:block)*) => {$(
        $(#[$m])*
        pub unsafe extern "C" fn $name($w: *mut DomWorld $(, $a: $t)*) $(-> $r)? {
            crate::panics::kept(stringify!($name), move || $body, move || world!($w).dom.settle())
        }
    )*};
}

/// A world's DOM and its scratch buffers.
pub struct DomWorld {
    pub dom: Dom,
    text: String,
    ids: Vec<u32>,
    /// The streaming parses going on (the streaming HTML methods), by handle.
    streams: std::collections::HashMap<u32, StreamParser>,
    next_stream: u32,
    /// The nodes the script side keeps by raw id for now, kept by the next `lfdom_reclaim` (`lfdom_keep`).
    keep: Vec<u32>,
    /// The world's IndexedDB side (src/idb): its storage capability, its origin; its connections close with it.
    pub idb: crate::idb::IdbWorld,
    /// The world's WebGL contexts (src/webgl.rs), made on the first call and freed with it.
    pub webgl: crate::webgl::Slot,
}

impl DomWorld {
    /// The world at rest (`lfjs_trim`).
    pub fn trim(&mut self) {
        self.dom.trim();
        // (The last answer to the script side, valid until its next call: none is being made.)
        if self.text.capacity() > 1 << 16 {
            self.text = String::new();
        }
        shrink(&mut self.ids);
        shrink(&mut self.keep);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn lfdom_new() -> *mut DomWorld {
    Box::into_raw(Box::new(DomWorld {
        dom: Dom::new(),
        text: String::new(),
        ids: Vec::new(),
        streams: Default::default(),
        next_stream: 1,
        keep: Vec::new(),
        idb: Default::default(),
        webgl: Default::default(),
    }))
}

entries! {
/// IndexedDB's one entry (`__dom.idb(op, ArrayBuffer)`): the response's bytes, valid until the next call.
///
/// # Safety
/// `w` is a live world; `data` has `n` bytes (or is null when `n` is 0); `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_idb(w: *mut DomWorld, realm: c_int, op: u32, data: *const u8, n: usize, length: *mut usize) -> *const u8 {
    let w = unsafe { &mut *w };
    let request = if data.is_null() || n == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(data, n) } };
    let out = w.idb.call_out(realm, op, request);
    unsafe { *length = out.len() };
    out.as_ptr()
}
}

/// # Safety
/// `w` came from `lfdom_new` and is not used after.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_free(w: *mut DomWorld) {
    if !w.is_null() {
        drop(unsafe { Box::from_raw(w) });
    }
}

/// A string given by the C glue: UTF-8 as it is, else made so (a JS string's lone surrogate as U+FFFD: `wtf8`, the
/// audit's M4), never taken unchecked.
unsafe fn s<'a>(p: *const c_char, n: usize) -> std::borrow::Cow<'a, str> {
    if p.is_null() || n == 0 {
        return std::borrow::Cow::Borrowed("");
    }
    super::wtf8::to_utf8(unsafe { std::slice::from_raw_parts(p as *const u8, n) })
}

fn out_text(w: &mut DomWorld, text: &str, length: *mut usize) -> *const c_char {
    w.text.clear();
    w.text.push_str(text);
    unsafe { *length = w.text.len() };
    w.text.as_ptr() as *const c_char
}

fn out_ids(w: &mut DomWorld, ids: Vec<u32>, length: *mut usize) -> *const u32 {
    w.ids = ids;
    unsafe { *length = w.ids.len() };
    w.ids.as_ptr()
}

fn valid(w: &DomWorld, id: u32) -> bool {
    id != NONE && (id as usize) < w.dom.nodes.len() && w.dom.nodes[id as usize].flags & FREE == 0
}

#[cfg(test)]
thread_local! {
    /// The steps this test's scripts made in its trees, from a node to another.
    pub static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

macro_rules! link {
    ($($name:ident => $field:ident),*) => {$(
        /// # Safety
        /// `w` came from `lfdom_new`.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(w: *mut DomWorld, id: u32) -> u32 {
            let w = world!(w);
            #[cfg(test)]
            STEPS.with(|s| s.set(s.get() + 1));
            if valid(w, id) { w.dom.nodes[id as usize].$field } else { NONE }
        }
    )*};
}

link!(lfdom_parent => parent, lfdom_first => first, lfdom_last => last, lfdom_prev => prev, lfdom_next => next, lfdom_owner => owner);

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_kind(w: *mut DomWorld, id: u32) -> u32 {
    let w = world!(w);
    if valid(w, id) { w.dom.nodes[id as usize].kind as u32 } else { 0 }
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_ns(w: *mut DomWorld, id: u32) -> u32 {
    let w = world!(w);
    if valid(w, id) { w.dom.nodes[id as usize].ns as u32 } else { 0 }
}

/// An element's name as a number, whose strings the scripts keep (02-element.js): 0 when it is no element, 1 when it has a
/// prefix, else its local name's atom * 4 + 2 for an HTML element of an HTML document (its `tagName` in capitals) + 1 for
/// an HTML element.
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_name_key(w: *mut DomWorld, id: u32) -> u32 {
    let w = world!(w);
    if !valid(w, id) {
        return 0;
    }
    let n = &w.dom.nodes[id as usize];
    if n.kind != super::ELEMENT {
        return 0;
    }
    if !w.dom.prefix(id).is_empty() || n.name == 0 {
        return 1;
    }
    n.name << 2 | (w.dom.html_in_html(id) as u32) << 1 | (n.ns == super::NS_HTML) as u32
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_main(w: *mut DomWorld) -> u32 {
    world!(w).dom.main
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_root(w: *mut DomWorld, id: u32) -> u32 {
    world!(w).dom.root_of(id)
}

entries! {
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_contains(w: *mut DomWorld, a: u32, b: u32) -> u32 {
    world!(w).dom.contains(a, b) as u32
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_index(w: *mut DomWorld, id: u32) -> u32 {
    world!(w).dom.index_of(id)
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_child_count(w: *mut DomWorld, id: u32) -> u32 {
    world!(w).dom.child_count(id)
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_child_at(w: *mut DomWorld, id: u32, index: u32) -> u32 {
    world!(w).dom.child_at(id, index)
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_compare(w: *mut DomWorld, a: u32, b: u32) -> u32 {
    world!(w).dom.compare_position(a, b)
}

/// Which string of a node: 0 local name, 1 prefix, 2 namespace URI, 3 data, 4 textContent, 5 innerHTML, 6 outerHTML,
/// 7 a doctype's public id, 8 its system id, 9 an element's qualified name as `tagName` gives it (in capitals for an HTML
/// one in an HTML document).
///
/// # Safety
/// `w` came from `lfdom_new`; `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_string(w: *mut DomWorld, id: u32, which: u32, length: *mut usize) -> *const c_char {
    let w = world!(w);
    if !valid(w, id) {
        return out_text(w, "", length);
    }
    let text: String = match which {
        0 => w.dom.local_name(id).to_string(),
        1 => w.dom.prefix(id).to_string(),
        2 => w.dom.namespace_uri(id).to_string(),
        3 => w.dom.data(id).to_string(),
        4 => w.dom.text_content(id),
        5 => w.dom.serialize_children(id),
        6 => w.dom.serialize_outer(id),
        7 => w.dom.doctype_ids.get(&id).map(|p| p.0.clone()).unwrap_or_default(),
        8 => w.dom.doctype_ids.get(&id).map(|p| p.1.clone()).unwrap_or_default(),
        9 => {
            let (prefix, local) = (w.dom.prefix(id), w.dom.local_name(id));
            let mut name = if prefix.is_empty() { local.to_string() } else { format!("{prefix}:{local}") };
            if w.dom.html_in_html(id) {
                name.make_ascii_uppercase();
            }
            name
        }
        _ => String::new(),
    };
    out_text(w, &text, length)
}

/// # Safety
/// `w` came from `lfdom_new`; `text` has `n` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_set_data(w: *mut DomWorld, id: u32, text: *const c_char, n: usize) {
    let w = world!(w);
    if valid(w, id) {
        w.dom.set_data(id, &unsafe { s(text, n) });
    }
}

/// `textContent = text`; the text node made (0 for none).
///
/// # Safety
/// `w` came from `lfdom_new`; `text` has `n` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_set_text_content(w: *mut DomWorld, id: u32, text: *const c_char, n: usize) -> u32 {
    let w = world!(w);
    if valid(w, id) { w.dom.set_text_content(id, &unsafe { s(text, n) }) } else { NONE }
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_attr_count(w: *mut DomWorld, id: u32) -> u32 {
    let w = world!(w);
    if valid(w, id) { w.dom.attrs(id).len() as u32 } else { 0 }
}

/// An attribute's part: 0 namespace URI, 1 prefix, 2 local name, 3 value, 4 qualified name.
///
/// # Safety
/// `w` came from `lfdom_new`; `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_attr_at(w: *mut DomWorld, id: u32, index: u32, which: u32, length: *mut usize) -> *const c_char {
    let w = world!(w);
    let text = match w.dom.attrs(id).get(index as usize) {
        Some(a) => match which {
            0 => w.dom.attr_namespace(a).to_string(),
            1 => w.dom.atoms.get(a.prefix).to_string(),
            2 => w.dom.atoms.get(a.local).to_string(),
            3 => a.value.to_string(),
            _ => w.dom.qualified(a).into_owned(),
        },
        None => String::new(),
    };
    out_text(w, &text, length)
}

/// The value of the attribute of this qualified name; whether there is one.
///
/// # Safety
/// `w` came from `lfdom_new`; `name` has `n` bytes; `found` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_get_attr(w: *mut DomWorld, id: u32, name: *const c_char, n: usize, found: *mut u32, length: *mut usize) -> *const c_char {
    let w = world!(w);
    let value = if valid(w, id) { w.dom.get_attr(id, &unsafe { s(name, n) }).map(str::to_string) } else { None };
    unsafe { *found = value.is_some() as u32 };
    out_text(w, value.as_deref().unwrap_or(""), length)
}
}

fn ns_code(uri: &str) -> u8 {
    NAMESPACES.iter().position(|n| *n == uri).map_or(NS_OTHER, |i| i as u8)
}

/// A namespace for an attribute: its code, and its URI's atom for another namespace (None: no attribute can have it).
fn attr_ns(w: &mut DomWorld, uri: &str, intern: bool) -> Option<(u8, u32)> {
    match ns_code(uri) {
        NS_OTHER if intern => Some((NS_OTHER, w.dom.atoms.intern(uri))),
        NS_OTHER => w.dom.atoms.find(uri).map(|a| (NS_OTHER, a)),
        code => Some((code, 0)),
    }
}

entries! {
/// # Safety
/// `w` came from `lfdom_new`; the strings have their byte lengths; `found` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_get_attr_ns(w: *mut DomWorld, id: u32, ns: *const c_char, nn: usize, local: *const c_char, ln: usize, found: *mut u32, length: *mut usize) -> *const c_char {
    let w = world!(w);
    let value = attr_ns(w, &unsafe { s(ns, nn) }, false).and_then(|(code, uri)| w.dom.get_attr_uri(id, code, uri, &unsafe { s(local, ln) })).map(str::to_string);
    unsafe { *found = value.is_some() as u32 };
    out_text(w, value.as_deref().unwrap_or(""), length)
}

/// # Safety
/// `w` came from `lfdom_new`; the strings have their byte lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_set_attr(w: *mut DomWorld, id: u32, name: *const c_char, n: usize, value: *const c_char, vn: usize) {
    let w = world!(w);
    if valid(w, id) {
        w.dom.set_attr(id, &unsafe { s(name, n) }, &unsafe { s(value, vn) });
    }
}

/// # Safety
/// `w` came from `lfdom_new`; the strings have their byte lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_set_attr_ns(w: *mut DomWorld, id: u32, ns: *const c_char, nn: usize, qualified: *const c_char, qn: usize, value: *const c_char, vn: usize) {
    let w = world!(w);
    if !valid(w, id) {
        return;
    }
    let qualified: &str = &unsafe { s(qualified, qn) };
    let (prefix, local) = qualified.split_once(':').unwrap_or(("", qualified));
    let (code, uri) = attr_ns(w, &unsafe { s(ns, nn) }, true).unwrap_or((NS_NONE, 0));
    w.dom.set_attr_uri(id, code, uri, prefix, local, &unsafe { s(value, vn) });
}

/// # Safety
/// `w` came from `lfdom_new`; `name` has `n` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_remove_attr(w: *mut DomWorld, id: u32, name: *const c_char, n: usize) -> u32 {
    let w = world!(w);
    (valid(w, id) && w.dom.remove_attr(id, &unsafe { s(name, n) })) as u32
}

/// # Safety
/// `w` came from `lfdom_new`; the strings have their byte lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_remove_attr_ns(w: *mut DomWorld, id: u32, ns: *const c_char, nn: usize, local: *const c_char, ln: usize) -> u32 {
    let w = world!(w);
    if !valid(w, id) {
        return 0;
    }
    attr_ns(w, &unsafe { s(ns, nn) }, false).is_some_and(|(code, uri)| w.dom.remove_attr_uri(id, code, uri, &unsafe { s(local, ln) })) as u32
}

/// An element in `doc`: its namespace URI and qualified name (its prefix and local name split there).
///
/// # Safety
/// `w` came from `lfdom_new`; the strings have their byte lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_create_element(w: *mut DomWorld, doc: u32, ns: *const c_char, nn: usize, qualified: *const c_char, qn: usize) -> u32 {
    let w = world!(w);
    let (uri, qualified) = unsafe { (s(ns, nn), s(qualified, qn)) };
    let (uri, qualified): (&str, &str) = (&uri, &qualified);
    let (prefix, local) = qualified.split_once(':').unwrap_or(("", qualified));
    let code = ns_code(uri);
    let id = w.dom.create_element(doc, code, prefix, local);
    if code == NS_OTHER {
        w.dom.set_ns_uri(id, uri);
    }
    id
}

/// An element whose name is its local name as it is, colons included, with no prefix (`document.createElement`).
///
/// # Safety
/// `w` came from `lfdom_new`; the strings have their byte lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_create_element_local(w: *mut DomWorld, doc: u32, ns: *const c_char, nn: usize, local: *const c_char, ln: usize) -> u32 {
    let w = world!(w);
    let (uri, local) = unsafe { (s(ns, nn), s(local, ln)) };
    let (uri, local): (&str, &str) = (&uri, &local);
    let code = ns_code(uri);
    let id = w.dom.create_element(doc, code, "", local);
    if code == NS_OTHER {
        w.dom.set_ns_uri(id, uri);
    }
    id
}

/// A text-like node: kind 3 text, 4 CDATA, 8 comment, 7 processing instruction (with its target).
///
/// # Safety
/// `w` came from `lfdom_new`; the strings have their byte lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_create_text(w: *mut DomWorld, doc: u32, kind: u32, text: *const c_char, n: usize, target: *const c_char, tn: usize) -> u32 {
    let w = world!(w);
    let text: &str = &unsafe { s(text, n) };
    if kind as u8 == PROCESSING_INSTRUCTION {
        return w.dom.create_processing_instruction(doc, &unsafe { s(target, tn) }, text);
    }
    w.dom.create_text_like(doc, kind as u8, text)
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_create_fragment(w: *mut DomWorld, doc: u32) -> u32 {
    world!(w).dom.create_fragment(doc)
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_create_document(w: *mut DomWorld) -> u32 {
    world!(w).dom.create_document()
}

/// # Safety
/// `w` came from `lfdom_new`; the strings have their byte lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_create_doctype(w: *mut DomWorld, doc: u32, name: *const c_char, n: usize, public: *const c_char, pn: usize, system: *const c_char, sn: usize) -> u32 {
    let w = world!(w);
    w.dom.create_doctype(doc, &unsafe { s(name, n) }, &unsafe { s(public, pn) }, &unsafe { s(system, sn) })
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_insert(w: *mut DomWorld, parent: u32, node: u32, before: u32) {
    let w = world!(w);
    if valid(w, parent) && valid(w, node) {
        w.dom.insert(parent, node, before);
    }
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_remove(w: *mut DomWorld, node: u32) {
    let w = world!(w);
    if valid(w, node) {
        w.dom.remove(node);
    }
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_clone(w: *mut DomWorld, id: u32, deep: u32, owner: u32) -> u32 {
    let w = world!(w);
    if valid(w, id) { w.dom.clone_node(id, deep != 0, owner) } else { NONE }
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_adopt(w: *mut DomWorld, id: u32, doc: u32) -> u32 {
    let w = world!(w);
    if valid(w, id) { w.dom.adopt(id, doc) } else { 0 }
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_template_content(w: *mut DomWorld, id: u32) -> u32 {
    world!(w).dom.templates.get(&id).copied().unwrap_or(NONE)
}

/// `html` parsed in the context of `context`: a fragment owned by `owner`.
///
/// # Safety
/// `w` came from `lfdom_new`; `html` has `n` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_parse_fragment(w: *mut DomWorld, context: u32, owner: u32, html: *const c_char, n: usize, no_scripting: u32) -> u32 {
    let w = world!(w);
    parse_fragment(&mut w.dom, context, owner, &unsafe { s(html, n) }, no_scripting == 0)
}

/// The template element whose contents `fragment` is (0: none).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_template_host(w: *mut DomWorld, fragment: u32) -> u32 {
    let w = world!(w);
    w.dom.outer.get(&fragment).copied().filter(|template| w.dom.templates.get(template) == Some(&fragment)).unwrap_or(NONE)
}

/// A streaming parse into `parent` before `reference` (0: at the end) in the context of `context`: its handle (0: none).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_stream_open(w: *mut DomWorld, context: u32, parent: u32, reference: u32, no_scripting: u32, run_scripts: u32, shadow_roots: u32) -> u32 {
    let w = world!(w);
    if !valid(w, context) || !valid(w, parent) || (reference != NONE && !valid(w, reference)) {
        return 0;
    }
    let parser = stream_open(&mut w.dom, context, parent, reference, no_scripting == 0, run_scripts != 0, shadow_roots != 0);
    let handle = w.next_stream;
    w.next_stream += 1;
    w.streams.insert(handle, parser);
    handle
}

/// A chunk for a streaming parse (`last`: the end of its input): the log of what changed, then its status and script
/// (see `stream_write`).
///
/// # Safety
/// `w` came from `lfdom_new`; `chunk` has `n` bytes; `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_stream_write(w: *mut DomWorld, handle: u32, chunk: *const c_char, n: usize, last: u32, length: *mut usize) -> *const u32 {
    let w = world!(w);
    let chunk: &str = &unsafe { s(chunk, n) };
    let out = match w.streams.get_mut(&handle) {
        Some(p) => stream_write(&mut w.dom, p, chunk, last != 0),
        None => vec![3, NONE],
    };
    out_ids(w, out, length)
}

/// The elements a streaming parse gives no declarative shadow root (space-separated local names).
///
/// # Safety
/// `w` came from `lfdom_new`; `names` has `n` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_stream_no_shadow_hosts(w: *mut DomWorld, handle: u32, names: *const c_char, n: usize) {
    let w = world!(w);
    let names: &str = &unsafe { s(names, n) };
    if let Some(p) = w.streams.get_mut(&handle) {
        stream_no_shadow_hosts(p, names);
    }
}

/// The end of a streaming parse (its state freed).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_stream_free(w: *mut DomWorld, handle: u32) {
    let w = world!(w);
    w.streams.remove(&handle);
}

/// A whole document parsed into `doc` (empty); its quirks mode (0 no quirks, 1 quirks, 2 limited).
///
/// # Safety
/// `w` came from `lfdom_new`; `html` has `n` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_parse_document(w: *mut DomWorld, doc: u32, html: *const c_char, n: usize, no_scripting: u32) -> u32 {
    let w = world!(w);
    parse_document(&mut w.dom, doc, &unsafe { s(html, n) }, no_scripting == 0) as u32
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_quirks(w: *mut DomWorld, doc: u32) -> u32 {
    world!(w).dom.quirks.get(&doc).copied().unwrap_or(0) as u32
}

/// The document that the contents of `doc`'s templates belong to (0: it has no template yet, or is one itself).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_inert(w: *mut DomWorld, doc: u32) -> u32 {
    world!(w).dom.inert.get(&doc).copied().unwrap_or(NONE)
}

/// The document whose templates' contents belong to `doc` (0: none, `doc` is an ordinary one).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_inert_of(w: *mut DomWorld, doc: u32) -> u32 {
    world!(w).dom.inert_of.get(&doc).copied().unwrap_or(NONE)
}

/// What `id`'s subtree has for script to see to when it comes from another document (`Dom::brings`).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_brings(w: *mut DomWorld, id: u32) -> u32 {
    let w = world!(w);
    if valid(w, id) { w.dom.brings(id) } else { 0 }
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_set_quirks(w: *mut DomWorld, doc: u32, mode: u32) {
    world!(w).dom.quirks.insert(doc, mode as u8);
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_set_host_id(w: *mut DomWorld, page: u32, id: u32, host: f64) {
    world!(w).dom.set_host_id(page, id, host as i64);
}
}

/// The host's id of a node in the page of document `page` (0: the world's own), NaN when that host never saw it.
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_host_id(w: *mut DomWorld, page: u32, id: u32) -> f64 {
    world!(w).dom.host_id_of(page, id).map_or(f64::NAN, |h| h as f64)
}

entries! {
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_by_host_id(w: *mut DomWorld, page: u32, host: f64) -> u32 {
    world!(w).dom.node_of_host_id(page, host as i64)
}

/// Whether the page of document `page` (0: the world's own) has records its host has not taken.
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_waiting(w: *mut DomWorld, page: u32) -> u32 {
    world!(w).dom.records_wait(page) as u32
}

/// Document `doc` is shown by a host page of its own from now on (`Dom::add_page`), or no more (`on` 0).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_page(w: *mut DomWorld, doc: u32, on: u32) {
    let w = world!(w);
    if on == 0 {
        w.dom.drop_page(doc);
    } else if valid(w, doc) {
        w.dom.add_page(doc);
    }
}

/// Whether changes to the host's document are recorded (off while the page's own nodes are put in).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_set_recording(w: *mut DomWorld, on: u32) {
    world!(w).dom.set_recording(on != 0);
}

/// # Safety
/// `w` came from `lfdom_new`; `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_take_records(w: *mut DomWorld, page: u32, length: *mut usize) -> *const c_char {
    let w = world!(w);
    let records = w.dom.take_records(page);
    out_text(w, &records, length)
}
}

/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_version(w: *mut DomWorld) -> f64 {
    world!(w).dom.version as f64
}

/// How many times an element (`elements` not 0), or any node, was put in or taken out of a tree: what a live collection
/// that lists only those is as old as. 2: also how many times a form's fields may have changed, or their names (`Dom::note_field`).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_moved(w: *mut DomWorld, elements: u32) -> f64 {
    let dom = &world!(w).dom;
    (match elements {
        0 => dom.nodes_moved,
        2 => dom.elements_moved + dom.fields_changed,
        _ => dom.elements_moved,
    }) as f64
}

entries! {
/// What is wrong with a field (`fields::judge`), in a text of the world's own.
///
/// # Safety
/// `w` came from `lfdom_new`; `field` points to `n` bytes; `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_judge(w: *mut DomWorld, field: *const c_char, n: usize, length: *mut usize) -> *const c_char {
    let told = crate::fields::judge(&unsafe { s(field, n) });
    out_text(world!(w), &told, length)
}
}

/// Whether some form's field may have this name (`Dom::field_name`).
///
/// # Safety
/// `w` came from `lfdom_new`; `name` has `n` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_field_name(w: *mut DomWorld, name: *const c_char, n: usize) -> u32 {
    world!(w).dom.field_name(&unsafe { s(name, n) }) as u32
}

/// The user's own user agent for this process's pages: `LILYFRAME_USER_AGENT` (FrogLight's `--user-agent` sets it), as
/// Chromium's `--user-agent` switch (content_switches.cc, kUserAgent). Trimmed; unset or blank gives null and no text, and
/// the pages say the bridge's own. No value is ever supplied: it is the user's setting.
pub fn user_agent_setting() -> Option<String> {
    let agent = std::env::var("LILYFRAME_USER_AGENT").ok()?;
    let agent = agent.trim();
    (!agent.is_empty()).then(|| agent.to_owned())
}

entries! {
/// [`user_agent_setting`] for the engines' glue: its text, or null when there is none.
///
/// # Safety
/// `w` came from `lfdom_new`; `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_user_agent(w: *mut DomWorld, length: *mut usize) -> *const c_char {
    let w = world!(w);
    match user_agent_setting() {
        Some(agent) => out_text(w, &agent, length),
        None => {
            unsafe { *length = 0 };
            std::ptr::null()
        }
    }
}

/// Script reached `id` (a wrapper was made for it): its subtree is kept whole while the wrapper lives (`Dom::hold`).
/// The root of its WEAK subtree when it is in one (the wrapper is to be held weakly with the others), 0 otherwise.
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_hold(w: *mut DomWorld, id: u32) -> u32 {
    let w = world!(w);
    if valid(w, id) { w.dom.hold(id) } else { NONE }
}

/// `id`'s wrapper was collected: nothing holds the node any more (`Dom::unhold`).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_unhold(w: *mut DomWorld, id: u32) {
    let w = world!(w);
    if valid(w, id) {
        w.dom.unhold(id);
    }
}

/// `id`'s subtree made strong again when it is WEAK (`Dom::promote`): its root, 0 when it was not WEAK. The roots made
/// strong are also in the next `lfdom_promoted`.
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_promote(w: *mut DomWorld, id: u32) -> u32 {
    let w = world!(w);
    if valid(w, id) { w.dom.promote(id) } else { NONE }
}

/// The roots of the WEAK subtrees made strong again since the last call (a change of their tree, `lfdom_promote`):
/// their wrappers are to be held strongly.
///
/// # Safety
/// `w` came from `lfdom_new`; `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_promoted(w: *mut DomWorld, length: *mut usize) -> *const u32 {
    let w = world!(w);
    let roots = w.dom.take_promoted();
    out_ids(w, roots, length)
}

/// What the last `lfdom_reclaim` found of the subtrees kept by their held nodes (`Dom::held_report`), taken.
///
/// # Safety
/// `w` came from `lfdom_new`; `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_held(w: *mut DomWorld, length: *mut usize) -> *const u32 {
    let w = world!(w);
    let report = std::mem::take(&mut w.dom.held_report);
    out_ids(w, report, length)
}

/// The script side holds the wrappers of subtrees out of every document weakly from now on (`Dom::weak_wrappers`).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_weak_wrappers(w: *mut DomWorld, on: u32) {
    world!(w).dom.weak_wrappers = on != 0;
}

/// 1 when the script side should ask its engine for a collection now (`Dom::take_collect_advice`), 0 otherwise.
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_collect_advised(w: *mut DomWorld) -> u32 {
    world!(w).dom.take_collect_advice() as u32
}

/// A node the script side keeps by raw id for now (a range's boundary, the hovered element): the next `lfdom_reclaim`
/// keeps its subtree, that time only.
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_keep(w: *mut DomWorld, id: u32) {
    let w = world!(w);
    if valid(w, id) {
        w.keep.push(id);
    }
}

/// The nodes nothing reaches any more, freed (`Dom::reclaim`, with the nodes `lfdom_keep` named since the last one
/// kept): their ids, for the script side to forget what it keeps by them. Nothing while a streaming parse is open (its parser keeps nodes by id), nor with LILYFRAME_KEEP_NODES set
/// (to tell a fault of the freeing from another one); LILYFRAME_TRACE_RECLAIM writes each pass that freed nodes.
///
/// # Safety
/// `w` came from `lfdom_new`; `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_reclaim(w: *mut DomWorld, length: *mut usize) -> *const u32 {
    let w = world!(w);
    let keep = std::mem::take(&mut w.keep);
    let freed = if env_flag("LILYFRAME_KEEP_NODES", &KEEP_NODES) || !w.streams.is_empty() {
        Vec::new()
    } else {
        w.dom.reclaim(std::time::Instant::now(), &keep)
    };
    if !freed.is_empty() && env_flag("LILYFRAME_TRACE_RECLAIM", &TRACE_RECLAIM) {
        eprintln!("lilyframe: {} nodes freed, {} in use of {}", freed.len(), w.dom.live_nodes(), w.dom.nodes.len() - 1);
    }
    out_ids(w, freed, length)
}
}

static KEEP_NODES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
static TRACE_RECLAIM: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// An environment variable set to anything but "" or "0", read once.
fn env_flag(name: &str, cell: &std::sync::OnceLock<bool>) -> bool {
    *cell.get_or_init(|| std::env::var_os(name).is_some_and(|v| !v.is_empty() && v != "0"))
}

entries! {
/// Elements under `root` (in tree order): 0 every element, 1 of this qualified name (HTML ones lower-cased first),
/// 2 having all these classes, 3 with this id (the first only), 4 the document `root`'s
/// `<base>` (Dom::base_with_href; no `arg`).
///
/// # Safety
/// `w` came from `lfdom_new`; `arg` has `n` bytes; `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_elements(w: *mut DomWorld, root: u32, how: u32, arg: *const c_char, n: usize, length: *mut usize) -> *const u32 {
    let w = world!(w);
    if how == 4 {
        let base = if valid(w, root) { w.dom.base_with_href(root) } else { NONE };
        return out_ids(w, if base == NONE { Vec::new() } else { vec![base] }, length);
    }
    let arg: &str = &unsafe { s(arg, n) };
    let dom = &w.dom;
    let lower = arg.to_ascii_lowercase();
    let classes: Vec<&str> = arg.split_ascii_whitespace().collect();
    let mut ids = Vec::new();
    // By id under a document's tree: its index, not a walk (getElementById).
    if how == 3
        && valid(w, root)
        && let Some(found) = dom.indexed_by_id(root, arg, true)
    {
        return out_ids(w, found, length);
    }
    // A name without a colon is an element's local name, and that one has no prefix: names are compared by their atoms,
    // and nothing has one never met.
    let named = how == 1 && arg != "*" && !arg.contains(':');
    let (plain, lower_atom) = if named { (dom.atoms.find(arg), dom.atoms.find(&lower)) } else { (None, None) };
    if valid(w, root) && !(named && plain.is_none() && lower_atom.is_none()) {
        let mut steps = 0;
        for id in dom.descendants(root) {
            if super::out_of_budget(&mut steps) {
                break;
            }
            if dom.kind(id) != ELEMENT {
                continue;
            }
            let keep = match how {
                0 => true,
                1 if named => {
                    let node = dom.node(id);
                    let wanted = if plain != lower_atom && dom.html_in_html(id) { lower_atom } else { plain };
                    Some(node.name) == wanted && dom.prefix(id).is_empty()
                }
                1 => {
                    let wanted = if dom.html_in_html(id) { lower.as_str() } else { arg };
                    let (prefix, local) = (dom.prefix(id), dom.local_name(id));
                    arg == "*"
                        || if prefix.is_empty() {
                            local == wanted
                        } else {
                            wanted.strip_prefix(&*prefix).and_then(|rest| rest.strip_prefix(':')) == Some(&*local)
                        }
                }
                2 => {
                    let have = dom.get_attr_ns(id, NS_NONE, "class").unwrap_or("");
                    let quirks = dom.quirks.get(&dom.node(id).owner).copied() == Some(super::treebuilder::QUIRKS);
                    !classes.is_empty()
                        && classes.iter().all(|c| {
                            have.split_ascii_whitespace().any(|h| if quirks { h.eq_ignore_ascii_case(c) } else { h == *c })
                        })
                }
                _ => dom.get_attr_ns(id, NS_NONE, "id") == Some(arg),
            };
            if keep {
                ids.push(id);
                if how >= 3 {
                    break;
                }
            }
        }
        #[cfg(test)]
        STEPS.with(|s| s.set(s.get() + steps as u64));
    }
    out_ids(w, ids, length)
}
}

/// The scripts' budget left at an entry point, in milliseconds (0: none), for the native operations to stop on (lilyjs.c,
/// enter and leave).
#[unsafe(no_mangle)]
pub extern "C" fn lfdom_set_native_budget(ms: u64) {
    super::set_native_budget(ms);
}

/// The clock the scripts' budgets are told on, in milliseconds (lilyjs.c, scripts_ms).
#[unsafe(no_mangle)]
pub extern "C" fn lfdom_scripts_ms() -> u64 {
    super::scripts_now().as_millis() as u64
}

/// 1 when the script being run on this thread is past its budget, as the native operations see it.
#[unsafe(no_mangle)]
pub extern "C" fn lfdom_past_budget() -> u32 {
    super::past_budget() as u32
}

entries! {
/// The elements under `root` matching `selector` (all, or the first); `error` set for an invalid selector.
///
/// # Safety
/// `w` came from `lfdom_new`; `selector` has `n` bytes; `error` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_query(w: *mut DomWorld, root: u32, selector: *const c_char, n: usize, all: u32, error: *mut u32, length: *mut usize) -> *const u32 {
    let w = world!(w);
    let found = w.dom.query(root, &unsafe { s(selector, n) }, all != 0);
    unsafe { *error = found.is_none() as u32 };
    out_ids(w, found.unwrap_or_default(), length)
}

/// 1 when `id` matches, 0 when not, 2 for an invalid selector.
///
/// # Safety
/// `w` came from `lfdom_new`; `selector` has `n` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_matches(w: *mut DomWorld, id: u32, selector: *const c_char, n: usize) -> u32 {
    let w = world!(w);
    match w.dom.matches_selector(id, &unsafe { s(selector, n) }) {
        Some(m) => m as u32,
        None => 2,
    }
}

/// The closest inclusive ancestor matching; `error` set for an invalid selector.
///
/// # Safety
/// `w` came from `lfdom_new`; `selector` has `n` bytes; `error` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_closest(w: *mut DomWorld, id: u32, selector: *const c_char, n: usize, error: *mut u32) -> u32 {
    let w = world!(w);
    let found = w.dom.closest(id, &unsafe { s(selector, n) });
    unsafe { *error = found.is_none() as u32 };
    found.unwrap_or(NONE)
}

/// Element states for the state pseudo-classes (selectors::CHECKED, FOCUS...).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_set_state(w: *mut DomWorld, id: u32, bits: u32, on: u32) {
    let w = world!(w);
    if valid(w, id) {
        w.dom.set_state(id, bits as u16, on != 0);
    }
}

/// Marks a document as an HTML document (names folded to lower case, HTML's rules) or an XML one.
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_set_html_document(w: *mut DomWorld, doc: u32, html: u32) {
    let w = world!(w);
    if html != 0 {
        w.dom.html_documents.insert(doc);
    } else {
        w.dom.html_documents.remove(&doc);
    }
}

/// `host`'s shadow root is `root` (a fragment): the core knows shadow trees (for `:host`, and the host's view later).
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_set_shadow(w: *mut DomWorld, host: u32, root: u32) {
    let w = world!(w);
    w.dom.attach_shadow(host, root);
}

/// An element sent to the host again, whole, as it is now.
///
/// # Safety
/// `w` came from `lfdom_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_resend(w: *mut DomWorld, id: u32) {
    let w = world!(w);
    if valid(w, id) {
        w.dom.resend(id);
    }
}

/// The constructed style sheets a shadow root or the main document adopted (`adoptedStyleSheets`), in order: `n`
/// numbers.
///
/// # Safety
/// `w` came from `lfdom_new`; `sheets` has `n` numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_adopt_sheets(w: *mut DomWorld, root: u32, sheets: *const u32, n: usize) {
    let w = world!(w);
    if valid(w, root) {
        w.dom.adopt_sheets(root, if n == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(sheets, n) }.to_vec() });
    }
}

/// The text of the constructed style sheet numbered `sheet`.
///
/// # Safety
/// `w` came from `lfdom_new`; `text` has `n` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfdom_set_sheet_text(w: *mut DomWorld, sheet: u32, text: *const c_char, n: usize) {
    let w = world!(w);
    w.dom.set_sheet_text(sheet, &unsafe { s(text, n) });
}
}
