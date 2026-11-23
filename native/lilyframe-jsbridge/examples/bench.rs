//! Start time and memory of scripts from their source and from their bytecode, in fresh worlds:
//!   cargo run --release --example bench -- [<library.js>[=dom]]...
//! Each library is evaluated 15 times in a new world (with the emulated DOM when "=dom" follows it); the median time
//! and the world's QuickJS memory after it (lfjs_memory_used, less an empty world's) are printed. The emulated DOM
//! itself and countup.js are always measured.

use lilyframe_jsbridge::*;
use std::ffi::{CString, c_char, c_void};
use std::time::Instant;

unsafe extern "C" fn no_host(_: *mut c_void, _: *mut Lfjs, _: *const c_char, _: usize, _: *const c_char, _: usize) -> i32 {
    0
}

fn world(dom: bool) -> *mut Lfjs {
    let js = unsafe { lfjs_new(Some(no_host), std::ptr::null_mut(), 256 << 20, 4 << 20, if dom { LFJS_DOM } else { 0 }) };
    assert!(!js.is_null());
    js
}

fn compile(source: &str) -> Vec<u8> {
    let js = world(false);
    let status = unsafe { lfjs_compile_to_bytecode(js, source.as_ptr().cast(), source.len(), c"lib.js".as_ptr(), LFJS_BYTECODE_STRIP) };
    assert_eq!(status, LFJS_OK);
    let mut length = 0;
    let bytes = unsafe { std::slice::from_raw_parts(lfjs_text(js, &mut length) as *const u8, length).to_vec() };
    unsafe { lfjs_free(js) };
    bytes
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// The median milliseconds of `run` in a fresh world, and the world's memory after it, less an empty world's.
fn measure(dom: bool, run: impl Fn(*mut Lfjs) -> i32) -> (f64, usize) {
    let empty = {
        let js = world(dom);
        let m = unsafe { lfjs_memory_used(js) };
        unsafe { lfjs_free(js) };
        m
    };
    let mut times = Vec::new();
    let mut memory = 0;
    for _ in 0..15 {
        let js = world(dom);
        let start = Instant::now();
        let status = run(js);
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        if status != LFJS_OK {
            let mut length = 0;
            let error = unsafe { std::slice::from_raw_parts(lfjs_error(js, &mut length) as *const u8, length) };
            panic!("status {status}: {}", String::from_utf8_lossy(&error[..error.len().min(300)]));
        }
        memory = unsafe { lfjs_memory_used(js) }.saturating_sub(empty);
        unsafe { lfjs_free(js) };
    }
    (median(times), memory)
}

fn report(name: &str, source: &str, dom: bool) {
    let code = CString::new(source).unwrap();
    let bytecode = compile(source);
    let (source_ms, source_memory) = measure(dom, |js| unsafe { lfjs_eval(js, code.as_ptr(), source.len(), c"lib.js".as_ptr(), 0) });
    let (bytecode_ms, bytecode_memory) = measure(dom, |js| unsafe { lfjs_run_bytecode(js, bytecode.as_ptr(), bytecode.len()) });
    println!(
        "| {name} | {} KB | {} KB | {source_ms:.2} ms | {bytecode_ms:.2} ms | {:.1}x | {} KB | {} KB |",
        source.len() / 1024,
        bytecode.len() / 1024,
        source_ms / bytecode_ms,
        source_memory / 1024,
        bytecode_memory / 1024
    );
}

/// The emulated DOM runs on its native core (`__dom`), so it is measured as a world's start: the first world of the
/// process compiles the DOM and runs it, the next ones run its bytecode; memory is a DOM world's less a plain world's.
fn report_dom(source: &str) {
    let bytecode = compile(source);
    let start = Instant::now();
    let first = world(true);
    let first_ms = start.elapsed().as_secs_f64() * 1000.0;
    unsafe { lfjs_free(first) };
    let plain = world(false);
    let empty = unsafe { lfjs_memory_used(plain) };
    unsafe { lfjs_free(plain) };
    let mut times = Vec::new();
    let mut memory = 0;
    for _ in 0..15 {
        let start = Instant::now();
        let js = world(true);
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        memory = unsafe { lfjs_memory_used(js) }.saturating_sub(empty);
        unsafe { lfjs_free(js) };
    }
    let ms = median(times);
    println!(
        "| the emulated DOM (src/dom/js, a world's start) | {} KB | {} KB | {first_ms:.2} ms (first world: compiles) | {ms:.2} ms | {:.1}x | - | {} KB |",
        source.len() / 1024,
        bytecode.len() / 1024,
        first_ms / ms,
        memory / 1024
    );
}

fn main() {
    println!("| script | source | bytecode (stripped) | start from source | from bytecode | faster | memory after, source | bytecode |");
    println!("|---|---|---|---|---|---|---|---|");
    let mut length = 0;
    let dom = unsafe { std::slice::from_raw_parts(lfjs_dom_source(&mut length) as *const u8, length) };
    report_dom(std::str::from_utf8(dom).unwrap());
    report("countup.js 2.10.1", include_str!("../tests/npm/countup.js-2.10.1/countUp.umd.js"), true);
    for arg in std::env::args().skip(1) {
        let (path, dom) = match arg.strip_suffix("=dom") {
            Some(path) => (path.to_string(), true),
            None => (arg.clone(), false),
        };
        let source = std::fs::read_to_string(&path).unwrap();
        let name = std::path::Path::new(&path).file_name().unwrap().to_string_lossy().into_owned();
        report(&name, &source, dom);
    }
}
