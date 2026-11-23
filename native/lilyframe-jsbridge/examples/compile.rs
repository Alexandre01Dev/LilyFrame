//! Compiles scripts to LilyFrame's QuickJS bytecode envelopes ahead of time, as a page's build does (no .NET):
//!   cargo run --release --example compile -- <script.js>... [--out <folder>] [--module] [--keep-debug]
//! Each envelope is written as <folder>/<source hash, 16 hex digits>.lfjsbc (the name a host looks it up by), next to
//! its script when no folder is given. Stripped by default: no source text, no debug information.

use lilyframe_jsbridge::*;
use std::ffi::{CString, c_char, c_void};

unsafe extern "C" fn no_host(_: *mut c_void, _: *mut Lfjs, _: *const c_char, _: usize, _: *const c_char, _: usize) -> i32 {
    0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut flags = LFJS_BYTECODE_STRIP;
    let mut out: Option<String> = None;
    let mut scripts = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--module" => flags |= LFJS_BYTECODE_MODULE,
            "--keep-debug" => flags &= !LFJS_BYTECODE_STRIP,
            "--out" => {
                i += 1;
                out = args.get(i).cloned();
            }
            path => scripts.push(path.to_string()),
        }
        i += 1;
    }
    if scripts.is_empty() {
        eprintln!("usage: compile <script.js>... [--out <folder>] [--module] [--keep-debug]");
        std::process::exit(2);
    }
    let js = unsafe { lfjs_new(Some(no_host), std::ptr::null_mut(), 0, 0, 0) };
    let mut failed = 0;
    for script in &scripts {
        let source = std::fs::read_to_string(script).unwrap_or_else(|e| panic!("{script}: {e}"));
        let name = CString::new(script.as_str()).unwrap();
        let status = unsafe { lfjs_compile_to_bytecode(js, source.as_ptr().cast(), source.len(), name.as_ptr(), flags) };
        if status != LFJS_OK {
            let mut length = 0;
            let error = unsafe { std::slice::from_raw_parts(lfjs_error(js, &mut length) as *const u8, length) };
            eprintln!("{script}: {}", String::from_utf8_lossy(error));
            failed += 1;
            continue;
        }
        let mut length = 0;
        let envelope = unsafe { std::slice::from_raw_parts(lfjs_text(js, &mut length) as *const u8, length) };
        let hash = unsafe { lfjs_source_hash(source.as_ptr().cast(), source.len()) };
        let folder = match &out {
            Some(folder) => std::path::PathBuf::from(folder),
            None => std::path::Path::new(script).parent().map(|p| p.to_path_buf()).unwrap_or_default(),
        };
        let folder = if folder.as_os_str().is_empty() { std::path::PathBuf::from(".") } else { folder };
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("{hash:016x}.lfjsbc"));
        std::fs::write(&path, envelope).unwrap();
        println!("{script}: {} bytes of source, {} of bytecode -> {}", source.len(), envelope.len(), path.display());
    }
    unsafe { lfjs_free(js) };
    std::process::exit(if failed > 0 { 1 } else { 0 });
}
