//! Runs a page in the emulated DOM from its HTML file, as a tab would, and prints its console:
//!   cargo run --release --example page -- <site root> <page, relative to the root> [--ms <host time, 15000>] [--wpt]
//! Scripts and fetches are the site's files (a path from the root, or relative to the page). The host's clock moves
//! as fast as timers are due. --wpt: the page is a web-platform test; each subtest's result is printed (WPT lines).
//! [--href <the page's address>]: an absolute address of another site is then a file under the root named by its host
//! (`<root>/<host>/<path>`), as unbound-cef's spool keeps a page of the web and its files
//! (`%TEMP%\unbound-cef-<pid>\https`): its document runs again from there, without the network.
//! [--stack <MiB>]: what the scripts may use of the thread's stack (1, as FrogLight gives them); the page runs on a
//! thread of 64 MiB, as FrogLight's main thread.

use lilyframe_jsbridge::*;
use std::ffi::{CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};

struct Site {
    root: PathBuf,
    page_dir: PathBuf,
    done: bool,
}

fn file_for(site: &Site, address: &str) -> Option<PathBuf> {
    let address = address.split(['?', '#']).next().unwrap_or("");
    let address = address.strip_prefix("http://web-platform.test:8000").unwrap_or(address);
    // Another site's file, from the spool's mirror: <root>/<host>/<path>.
    if let Some(rest) = address.strip_prefix("https://").or_else(|| address.strip_prefix("http://")) {
        let path = site.root.join(rest.trim_end_matches('/'));
        return path.is_file().then_some(path);
    }
    let path = match address.strip_prefix('/') {
        Some(rooted) => site.root.join(rooted),
        None => site.page_dir.join(address),
    };
    path.is_file().then_some(path)
}

/// A query parameter of an address, percent-decoded (`+` a space), as wptserve's request.GET gives it.
fn query_param(address: &str, name: &str) -> Option<String> {
    let query = address.split('#').next().unwrap_or("").split_once('?').map(|(_, q)| q).unwrap_or("");
    let decode = |s: &str| {
        let bytes = s.replace('+', " ").into_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() + 0 && i + 2 <= bytes.len() - 1 {
                if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (decode(k) == name).then(|| decode(v))
    })
}

/// WPT's Python handlers this runner answers as wptserve would: dom/nodes/encoding.py, a page declaring its label.
fn wpt_handler(path: &std::path::Path, address: &str) -> Option<String> {
    if path.file_name()? != "encoding.py" {
        return None;
    }
    let label = query_param(address, "label").unwrap_or_default();
    let escaped = label.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;");
    Some(format!("<!doctype html><meta charset=\"{escaped}\">"))
}

/// WPT's .sub. files: {{GET[name]}} becomes the request's query parameter (percent-decoded), {{host}} the test host.
fn substitute(path: &std::path::Path, address: &str, text: String) -> String {
    if !path.to_string_lossy().contains(".sub.") {
        return text;
    }
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("{{") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let Some(close) = after.find("}}") else { out.push_str(&rest[at..]); rest = ""; break };
        let key = &after[..close];
        let value = if let Some(name) = key.strip_prefix("GET[").and_then(|k| k.strip_suffix(']')) {
            query_param(address, name).unwrap_or_default()
        } else if key == "host" {
            "web-platform.test".to_string()
        } else {
            format!("{{{{{key}}}}}")
        };
        out.push_str(&value);
        rest = &after[close + 2..];
    }
    out.push_str(rest);
    out
}

unsafe extern "C" fn host(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int {
    let site = unsafe { &mut *(user as *mut Site) };
    let op = unsafe { std::str::from_utf8(std::slice::from_raw_parts(op as *const u8, op_length)).unwrap_or("") };
    let arg = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(arg as *const u8, arg_length)).into_owned() };
    let answer = match op {
        "console" => {
            if arg.contains("WPT-DONE") {
                site.done = true;
            }
            println!("{arg}");
            None
        }
        "resource.exists" => Some(if file_for(site, &arg).is_some() { "1".to_string() } else { "0".to_string() }),
        "script.load" | "module.load" => file_for(site, &arg).and_then(|f| {
            wpt_handler(&f, &arg).or_else(|| std::fs::read_to_string(&f).ok().map(|text| substitute(&f, &arg, text)))
        }),
        "fetch" => {
            let url = arg.split("\"url\":\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("").to_string();
            file_for(site, &url).and_then(|f| std::fs::read_to_string(f).ok()).map(|body| {
                let mut quoted = String::from("\"");
                for c in body.chars() {
                    match c {
                        '"' => quoted.push_str("\\\""),
                        '\\' => quoted.push_str("\\\\"),
                        '\n' => quoted.push_str("\\n"),
                        '\r' => quoted.push_str("\\r"),
                        '\t' => quoted.push_str("\\t"),
                        c if (c as u32) < 0x20 => quoted.push_str(&format!("\\u{:04x}", c as u32)),
                        c => quoted.push(c),
                    }
                }
                quoted.push('"');
                format!("{{\"status\":200,\"statusText\":\"OK\",\"headers\":{{}},\"body\":{quoted}}}")
            })
        }
        _ => None,
    };
    if let Some(text) = answer {
        unsafe { lfjs_result(js, text.as_ptr().cast(), text.len()) };
    }
    0
}

fn call(js: *mut Lfjs, name: &str, arg: &str) -> String {
    let name = CString::new(name).unwrap();
    let status = unsafe { lfjs_call(js, name.as_ptr(), arg.as_ptr().cast(), arg.len()) };
    if status != LFJS_OK {
        let mut length = 0;
        let error = unsafe { std::slice::from_raw_parts(lfjs_error(js, &mut length) as *const u8, length) };
        println!("[{name:?} status {status}] {}", String::from_utf8_lossy(error));
    }
    let mut ran = unsafe { lfjs_run_jobs(js) };
    while ran > 0 {
        ran = unsafe { lfjs_run_jobs(js) };
    }
    if ran < 0 {
        let mut length = 0;
        let error = unsafe { std::slice::from_raw_parts(lfjs_error(js, &mut length) as *const u8, length) };
        println!("[uncaught in promise] {}", String::from_utf8_lossy(error));
    }
    let mut length = 0;
    let text = unsafe { std::slice::from_raw_parts(lfjs_text(js, &mut length) as *const u8, length) };
    String::from_utf8_lossy(text).into_owned()
}

fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// As wptrunner's testharnessreport.js: no output in the page (its log would be part of what tests observe).
const WPT_REPORT: &str = "<script>setup({ output: false }); add_completion_callback(function (tests, status) { for (var i = 0; i < tests.length; i++) \
console.log('WPT ' + ['PASS', 'FAIL', 'TIMEOUT', 'NOTRUN', 'PRECONDITION_FAILED'][tests[i].status] + ' ' + tests[i].name + (tests[i].message ? ' :: ' + tests[i].message : '')); \
console.log('WPT-DONE ' + status.status + ' ' + (status.message || '')); });</script>";

fn main() {
    std::thread::Builder::new().stack_size(64 << 20).spawn(run).expect("a thread").join().expect("the page ran");
}

fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (root, page) = (PathBuf::from(&args[0]), args[1].replace('\\', "/"));
    let mut ms: u64 = 15000;
    let wpt = args.iter().any(|a| a == "--wpt");
    if let Some(i) = args.iter().position(|a| a == "--ms") {
        ms = args[i + 1].parse().unwrap();
    }
    let option = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let stack = option("--stack").map(|m| (m.parse::<f64>().unwrap() * 1048576.0) as usize).unwrap_or(1 << 20);
    let file = root.join(&page);
    let mut html = std::fs::read_to_string(&file).expect("the page");
    if page.ends_with(".any.js") || page.ends_with(".window.js") {
        // As WPT's server wraps a test script for a window: its META scripts, then it.
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let mut tags = String::new();
        for line in html.lines() {
            if let Some(src) = line.trim_start().strip_prefix("// META: script=") {
                tags.push_str(&format!("<script src=\"{}\"></script>\n", src.trim()));
            }
        }
        html = format!(
            "<!DOCTYPE html>\n<meta charset=utf-8>\n<title>{name}</title>\n<script src=\"/resources/testharness.js\"></script>\n\
             <script src=\"/resources/testharnessreport.js\"></script>\n{tags}<div id=log></div>\n<script src=\"{name}\"></script>\n"
        );
    }
    if wpt {
        if let Some(at) = html.find("testharness.js").and_then(|at| html[at..].find("</script>").map(|end| at + end + 9)) {
            html.insert_str(at, WPT_REPORT);
        }
    }
    let mut site = Box::new(Site { root: root.clone(), page_dir: file.parent().unwrap_or(Path::new(".")).to_path_buf(), done: false });
    let js = unsafe { lfjs_new(Some(host), &mut *site as *mut Site as *mut c_void, 512 << 20, stack, LFJS_DOM) };
    assert!(!js.is_null(), "the DOM did not start");
    unsafe { lfjs_set_budget(js, 20000) };
    // The site's bytecode (examples/compile --site, or FrogEngine's build): each script whose source has an envelope
    // runs from it, mapped from its file (its functions' bodies read from there on their first call). quickjs-ng's alone.
    #[cfg(all(lfjs_quickjs, not(feature = "bellard")))]
    if let Ok(entries) = std::fs::read_dir(root.join(".lily").join("bytecode")) {
        for entry in entries.flatten() {
            if let Some(path) = entry.path().to_str().and_then(|p| std::ffi::CString::new(p).ok()) {
                unsafe { lfjs_load_bytecode_file(js, path.as_ptr()) };
            }
        }
    }
    // As wptserve serves them: a `.https.` page from the secure origin (a secure context: crypto.subtle, for one).
    let href = if let Some(href) = option("--href") {
        href
    } else if page.contains(".https.") {
        format!("https://web-platform.test:8443/{page}")
    } else {
        format!("http://web-platform.test:8000/{page}")
    };
    // A test runs its iframes' scripts here (each iframe a realm of its own).
    let load = format!("{{\"href\":{},\"viewport\":[800,600,1],\"frameScripts\":{wpt},\"html\":{}}}", json_string(&href), json_string(&html));
    call(js, "__lily_load", &load);
    let start = std::time::Instant::now();
    call(js, "__lily_run", "");
    let mut now = 0u64;
    while now < ms && !site.done {
        let next = call(js, "__lily_next", "");
        let Ok(due) = next.parse::<f64>() else { break };
        now = now.max(due.ceil() as u64).max(now + 1);
        call(js, "__lily_pump", &now.to_string());
    }
    eprintln!(
        "[{} ms of the page's time, {:.0} ms of the wall's, {} KB of memory, {} scripts from bytecode]",
        now,
        start.elapsed().as_secs_f64() * 1000.0,
        unsafe { lfjs_memory_used(js) } / 1024,
        unsafe { lfjs_bytecode_hits(js) }
    );
    unsafe { lfjs_free(js) };
}
