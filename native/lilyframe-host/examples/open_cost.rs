//! What opening a site's page costs, part by part, from its text and from its prepared parts (`prepared::Store`):
//!
//! `cargo run --release --example open_cost -- <site folder> [page] [WxH] [rounds]`

use lilyframe_host::live::LiveSite;
use lilyframe_host::prepared::{Cache, Part, Store, during_open};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Everything kept in memory, by its whole text.
#[derive(Default)]
struct Kept {
    parts: Mutex<HashMap<(String, Vec<u8>), Vec<u8>>>,
    /// Which parts are given back and kept.
    only: Vec<&'static str>,
    hits: Mutex<HashMap<&'static str, (usize, usize)>>,
}

fn name(part: Part) -> &'static str {
    match part {
        Part::Html { .. } => "html",
        Part::Styling => "styling",
        Part::Selectors => "selectors",
        Part::Inline => "inline",
        Part::Page => "page",
        Part::Linked => "linked",
        Part::Metrics => "metrics",
        Part::Render => "render",
    }
}

impl Store for Kept {
    fn enabled(&self, part: Part) -> bool {
        self.only.contains(&name(part))
    }
    fn load(&self, part: Part, input: &[u8]) -> Option<Vec<u8>> {
        let data = self.parts.lock().unwrap().get(&(name(part).into(), input.to_vec())).cloned()?;
        self.hits.lock().unwrap().entry(name(part)).or_default().0 += 1;
        Some(data)
    }
    fn save(&self, part: Part, input: &[u8], data: &[u8]) {
        self.hits.lock().unwrap().entry(name(part)).or_default().1 += 1;
        self.parts.lock().unwrap().insert((name(part).into(), input.to_vec()), data.to_vec());
    }
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn open(site: &str, page: &str, (w, h): (f64, f64), store: Option<Cache>, label: &str) -> usize {
    let whole = Instant::now();
    let (bundle, read, compiled) = during_open(store, || {
        let mut live = LiveSite::open(site, page, w, h).unwrap();
        let read = ms(whole);
        let mut compiled = 0.0;
        let bundle = live.compile_inspected(|_| compiled = ms(whole) - read).unwrap();
        (bundle, read, compiled)
    });
    let all = ms(whole);
    println!("{label:32} {all:7.1} ms: document {read:6.1}, compiled {compiled:6.1}, bundle {:6.1} ({} nodes)", all - read - compiled, bundle.nodes.len());
    bundle.nodes.len()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let site = args[0].as_str();
    let page = args.get(1).map_or("index.html", String::as_str);
    let size = args.get(2).and_then(|s| s.split_once('x')).map_or((1280.0, 780.0), |(w, h)| (w.parse().unwrap(), h.parse().unwrap()));
    let rounds: usize = args.get(3).map_or(3, |n| n.parse().unwrap());
    for i in 0..rounds {
        open(site, page, size, None, if i == 0 { "from its text, a new process" } else { "from its text" });
    }
    for only in [vec!["html"], vec!["styling"], vec!["selectors"], vec!["inline"], vec!["html", "styling", "selectors", "inline"]] {
        let label = only.join("+");
        let kept = Arc::new(Kept { only, ..Default::default() });
        open(site, page, size, Some(kept.clone()), &format!("{label}: kept"));
        for _ in 1..rounds {
            open(site, page, size, Some(kept.clone()), &format!("{label}: taken up"));
        }
        let parts = kept.parts.lock().unwrap().clone();
        let texts: Vec<&Vec<u8>> = parts.keys().map(|k| &k.1).collect();
        let (text, data) = parts.iter().fold((0, 0), |(a, b), (k, v)| (a + k.1.len(), b + v.len()));
        println!("{:32} {} parts, {} KB of text, {} KB prepared; hits and misses {:?}", "", parts.len(), text >> 10, data >> 10, kept.hits.lock().unwrap());
        if label == "html" {
            let ((_, text), data) = parts.iter().next().unwrap();
            let text = std::str::from_utf8(text).unwrap();
            let t = Instant::now();
            let dom = lilyframe_compiler::html::parse_with(text, false, true);
            let parsed = ms(t);
            let _ = data;
            let t = Instant::now();
            let again = during_open(Some(kept.clone()), || lilyframe_host::prepared::document(text, false, true));
            println!("{:32} parsed {parsed:.1} ms, decoded {:.1} ms", "", ms(t)); drop((dom, again));
        }
        if label == "styling" {
            let t = Instant::now();
            let rules: usize = texts.iter().map(|text| lilyframe_compiler::css_parser::parse_stylesheet(std::str::from_utf8(text).unwrap()).rules.len()).sum();
            let parsed = ms(t);
            let t = Instant::now();
            let again: usize = during_open(Some(kept.clone()), || {
                texts.iter().map(|text| lilyframe_compiler::css_parser::parse_stylesheet(std::str::from_utf8(text).unwrap()).rules.len()).sum()
            });
            println!("{:32} parsed {parsed:.1} ms, decoded {:.1} ms ({rules} rules, {again})", "", ms(t));
        }
    }
}
