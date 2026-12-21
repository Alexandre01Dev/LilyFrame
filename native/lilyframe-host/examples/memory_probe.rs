//! What opening a bundle costs, step by step (private bytes): `cargo run --release --example memory_probe -- page.lfb`.
use lilyframe_host::{bundle::Bundle, document, page::Page};

/// The process's private bytes, in MB (on macOS its footprint, as Activity Monitor's; 0 elsewhere).
#[cfg(windows)]
fn private() -> f64 {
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
    let mut c = Counters { cb: size_of::<Counters>() as u32, ..Default::default() };
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    c.private as f64 / 1048576.0
}

#[cfg(target_os = "macos")]
fn private() -> f64 {
    let mut usage: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
    let r = unsafe { libc::proc_pid_rusage(std::process::id() as libc::c_int, libc::RUSAGE_INFO_V4, &mut usage as *mut _ as *mut libc::rusage_info_t) };
    if r == 0 { usage.ri_phys_footprint as f64 / 1048576.0 } else { 0.0 }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn private() -> f64 {
    0.0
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
    let bundle_faces = bundle.faces.clone();
    drop(bundle);
    let p3 = private();
    let faces: std::collections::HashMap<String, String> = bundle_faces.iter().filter(|f| !f.0.is_empty()).cloned().collect();
    let font = if cfg!(target_os = "macos") { "/System/Library/Fonts/Supplemental/Times New Roman.ttf" } else { "C:/Windows/Fonts/times.ttf" };
    let mut fonts = document::FontFiles::new(font.into(), faces.clone());
    for f in faces.keys() {
        let _ = fonts.metrics(f);
    }
    let _ = fonts.metrics("");
    let p3b = private();
    println!("font files read: {:.1} MB ({} faces)", p3b - p3, faces.len());
    let reserve = std::env::var("RESERVE").ok().and_then(|v| v.parse().ok()).unwrap_or(page.nodes.len());
    let mut doc = document::Document::new(fonts, reserve).unwrap();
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
