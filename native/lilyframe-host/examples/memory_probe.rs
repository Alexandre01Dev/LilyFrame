//! What opening a bundle costs, step by step (private bytes): `cargo run --release --example memory_probe -- page.lfb`.
use lilyframe_host::{bundle::Bundle, document, page::Page};

#[repr(C)]
#[derive(Default)]
struct Counters {
    cb: u32,
    faults: u32,
    peak_ws: usize,
    ws: usize,
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    pagefile: usize,
    peak_pagefile: usize,
    private: usize,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut core::ffi::c_void;
    fn K32GetProcessMemoryInfo(p: *mut core::ffi::c_void, c: *mut Counters, cb: u32) -> i32;
}
fn private() -> f64 {
    let mut c = Counters { cb: size_of::<Counters>() as u32, ..Default::default() };
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    c.private as f64 / 1048576.0
}

fn main() {
    let path = std::env::args().nth(1).expect("a bundle");
    let p0 = private();
    let bundle = Bundle::read_file(std::path::Path::new(&path)).unwrap();
    let p1 = private();
    let page = Page::from_bundle(&bundle).unwrap();
    let p2 = private();
    let (deltas, entries): (usize, usize) = (bundle.deltas.len(), bundle.deltas.iter().map(|d| d.len()).sum());
    let images: usize = bundle.images.values().map(|i| i.packed.len()).sum();
    drop(bundle);
    let p3 = private();
    let fonts = document::FontFiles::new("C:/Windows/Fonts/times.ttf".into(), Default::default());
    let mut doc = document::Document::new(fonts, page.nodes.len()).unwrap();
    doc.layout(&page, 1000.0, 1000.0).unwrap();
    let p4 = private();
    doc.refresh_paint().unwrap();
    doc.refresh_scene().unwrap();
    let p5 = private();
    println!(
        "nodes {} (Node {} B), deltas {deltas} ({entries} entries), images packed {:.1} MB",
        page.nodes.len(),
        size_of::<lilyframe_host::page::Node>(),
        images as f64 / 1048576.0
    );
    println!(
        "read {:.1} MB, page {:.1} MB, bundle dropped {:.1} MB, document laid out {:.1} MB, paint+scene {:.1} MB ({} commands, {} glyphs)",
        p1 - p0,
        p2 - p1,
        p3 - p2,
        p4 - p3,
        p5 - p4,
        doc.paint.len(),
        doc.glyphs.len()
    );
}
