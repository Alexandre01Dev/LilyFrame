//! Compiles scripts to LilyFrame's QuickJS bytecode envelopes ahead of time, as a page's build does (no .NET):
//!   cargo run --release --example compile -- <script.js>... [--out <folder>] [--module] [--keep-debug]
//!   cargo run --release --example compile -- --site <folder> [--keep-debug]
//! Each envelope is written as <folder>/<source hash, 16 hex digits>.lfjsbc (the name a host looks it up by), next to
//! its script when no folder is given. Stripped by default: no source text, no debug information.
//! --site compiles a whole site into <folder>/.lily/bytecode, as FrogEngine's LilyScriptBytecode does: every .js and
//! .mjs file (a classic script, else a module named by its path in the site, /lib/x.js, the name the DOM gives it at
//! run time) and the pages' inline scripts.

use lilyframe_jsbridge::dom::{Dom, treebuilder::parse_document};
use lilyframe_jsbridge::*;
use std::ffi::{CString, c_char, c_void};
use std::path::{Path, PathBuf};

unsafe extern "C" fn no_host(_: *mut c_void, _: *mut Lfjs, _: *const c_char, _: usize, _: *const c_char, _: usize) -> i32 {
    0
}

/// Compiles one source; its envelope, or the error.
fn compile(js: *mut Lfjs, source: &str, name: &str, flags: u32) -> Result<Vec<u8>, String> {
    let name = CString::new(name).unwrap();
    let status = unsafe { lfjs_compile_to_bytecode(js, source.as_ptr().cast(), source.len(), name.as_ptr(), flags) };
    let mut length = 0;
    if status != LFJS_OK {
        let error = unsafe { std::slice::from_raw_parts(lfjs_error(js, &mut length) as *const u8, length) };
        return Err(String::from_utf8_lossy(error).into_owned());
    }
    let envelope = unsafe { std::slice::from_raw_parts(lfjs_text(js, &mut length) as *const u8, length) };
    Ok(envelope.to_vec())
}

fn write(folder: &Path, source: &str, envelope: &[u8]) -> PathBuf {
    let hash = unsafe { lfjs_source_hash(source.as_ptr().cast(), source.len()) };
    std::fs::create_dir_all(folder).unwrap();
    let path = folder.join(format!("{hash:016x}.lfjsbc"));
    std::fs::write(&path, envelope).unwrap();
    path
}

fn files(root: &Path, at: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(at) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == ".lily") && path.parent() == Some(root) {
                continue;
            }
            files(root, &path, out);
        } else {
            out.push(path);
        }
    }
}

/// The inline scripts of a page: (source, module).
fn inline_scripts(html: &str) -> Vec<(String, bool)> {
    let mut dom = Dom::new();
    let main = dom.main;
    parse_document(&mut dom, main, html, true);
    let mut out = Vec::new();
    let all: Vec<u32> = dom.descendants(main).collect();
    for id in all {
        if !dom.is_html(id, "script") || dom.get_attr(id, "src").is_some() {
            continue;
        }
        let kind = dom.get_attr(id, "type").unwrap_or("").trim().to_ascii_lowercase();
        if matches!(kind.as_str(), "" | "text/javascript" | "application/javascript" | "module") {
            out.push((dom.text_content(id), kind == "module"));
        }
    }
    out
}

fn site(root: &Path, flags: u32) -> i32 {
    let js = unsafe { lfjs_new(Some(no_host), std::ptr::null_mut(), 0, 0, 0) };
    let folder = root.join(".lily").join("bytecode");
    let mut all = Vec::new();
    files(root, root, &mut all);
    all.sort();
    let (mut written, mut failed) = (0, 0);
    for file in all {
        let relative = file.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        let extension = file.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let mut sources: Vec<(String, String, bool)> = Vec::new();
        match extension.as_str() {
            "js" | "mjs" => {
                let Ok(source) = std::fs::read_to_string(&file) else { continue };
                let name = format!("/{relative}");
                // A classic script, unless it is a module (an .mjs, or a .js with import or export).
                let classic = extension == "js" && compile(js, &source, &name, flags).is_ok();
                sources.push((source, name, !classic));
            }
            "html" | "htm" => {
                let Ok(html) = std::fs::read_to_string(&file) else { continue };
                for (source, module) in inline_scripts(&html) {
                    sources.push((source, format!("{relative} (inline)"), module));
                }
            }
            _ => continue,
        }
        for (source, name, module) in sources {
            if source.trim().is_empty() {
                continue;
            }
            match compile(js, &source, &name, if module { flags | LFJS_BYTECODE_MODULE } else { flags }) {
                Ok(envelope) => {
                    write(&folder, &source, &envelope);
                    written += 1;
                }
                Err(error) => {
                    eprintln!("{name}: {}", error.lines().next().unwrap_or(""));
                    failed += 1;
                }
            }
        }
    }
    unsafe { lfjs_free(js) };
    println!("{written} envelopes in {}, {failed} scripts did not compile", folder.display());
    0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut flags = LFJS_BYTECODE_STRIP;
    let mut out: Option<String> = None;
    let mut site_root: Option<String> = None;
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
            "--site" => {
                i += 1;
                site_root = args.get(i).cloned();
            }
            path => scripts.push(path.to_string()),
        }
        i += 1;
    }
    if let Some(root) = site_root {
        std::process::exit(site(Path::new(&root), flags & !LFJS_BYTECODE_MODULE));
    }
    if scripts.is_empty() {
        eprintln!("usage: compile <script.js>... [--out <folder>] [--module] [--keep-debug] | compile --site <folder> [--keep-debug]");
        std::process::exit(2);
    }
    let js = unsafe { lfjs_new(Some(no_host), std::ptr::null_mut(), 0, 0, 0) };
    let mut failed = 0;
    for script in &scripts {
        let source = std::fs::read_to_string(script).unwrap_or_else(|e| panic!("{script}: {e}"));
        let envelope = match compile(js, &source, script, flags) {
            Ok(envelope) => envelope,
            Err(error) => {
                eprintln!("{script}: {error}");
                failed += 1;
                continue;
            }
        };
        let folder = match &out {
            Some(folder) => PathBuf::from(folder),
            None => Path::new(script).parent().map(|p| p.to_path_buf()).unwrap_or_default(),
        };
        let folder = if folder.as_os_str().is_empty() { PathBuf::from(".") } else { folder };
        let path = write(&folder, &source, &envelope);
        println!("{script}: {} bytes of source, {} of bytecode -> {}", source.len(), envelope.len(), path.display());
    }
    unsafe { lfjs_free(js) };
    std::process::exit(if failed > 0 { 1 } else { 0 });
}
