//! The cascade's cache of matched rules (`Cascade::matched_rules`, kept as a rule's place and a declaration's index)
//! must serve what a cascade without it gives. The input is five parts split on NUL: a style sheet, a body, two style
//! attributes, a second style sheet added later (the rules grow, and the cache is cleared).
//!
//! For each element: a first cascade (it fills the cache), a second with the other style attribute (served from the
//! cache), the second sheet added, and two more. A fresh cascade, its cache empty, must give the same declarations.

#![no_main]

use libfuzzer_sys::fuzz_target;
use lilyframe_compiler::cascade::{Cascade, Cascaded, Media, Origin};
use lilyframe_compiler::html;

const MEDIA: Media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };

fn said(list: &[Cascaded]) -> Vec<(String, String, bool, String)> {
    list.iter()
        .map(|c| (c.declaration.property.clone(), c.declaration.value.clone(), c.declaration.important, c.source.to_string()))
        .collect()
}

fn inline(s: &str) -> Option<&str> {
    if s.is_empty() { None } else { Some(s) }
}

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else { return };
    let mut parts = text.split('\0');
    let css = parts.next().unwrap_or("");
    let body = parts.next().unwrap_or("");
    let first = parts.next().unwrap_or("");
    let second = parts.next().unwrap_or("");
    let more = parts.next().unwrap_or("");
    let dom = html::parse_with(&format!("<!doctype html><html><head></head><body>{body}</body></html>"), false, true);
    let elements: Vec<usize> = (0..dom.nodes.len()).filter(|&e| !dom.nodes[e].tag.starts_with('#')).take(64).collect();

    let mut cached = Cascade::new(MEDIA, None);
    cached.add(css, Origin::Author, "sheet", None, None);
    let mut served_second = Vec::new();
    for &e in &elements {
        let _ = cached.cascade(&dom, e, inline(first), &mut Vec::new());
        let mut pseudo = Vec::new();
        let got = cached.cascade(&dom, e, inline(second), &mut pseudo);
        served_second.push((said(&got), said(&pseudo.iter().map(|(_, c)| c.clone()).collect::<Vec<_>>())));
    }
    cached.add(more, Origin::Author, "more", None, None);
    let mut served_first = Vec::new();
    for &e in &elements {
        let _ = cached.cascade(&dom, e, inline(second), &mut Vec::new());
        served_first.push(said(&cached.cascade(&dom, e, inline(first), &mut Vec::new())));
    }

    let mut fresh = Cascade::new(MEDIA, None);
    fresh.add(css, Origin::Author, "sheet", None, None);
    for (k, &e) in elements.iter().enumerate() {
        let mut pseudo = Vec::new();
        let got = fresh.cascade(&dom, e, inline(second), &mut pseudo);
        let want = (said(&got), said(&pseudo.iter().map(|(_, c)| c.clone()).collect::<Vec<_>>()));
        assert_eq!(served_second[k], want, "element {e}: the cache served other declarations");
    }
    let mut fresh = Cascade::new(MEDIA, None);
    fresh.add(css, Origin::Author, "sheet", None, None);
    fresh.add(more, Origin::Author, "more", None, None);
    for (k, &e) in elements.iter().enumerate() {
        let want = said(&fresh.cascade(&dom, e, inline(first), &mut Vec::new()));
        assert_eq!(served_first[k], want, "element {e}: after the second sheet, the cache served other declarations");
    }
});
