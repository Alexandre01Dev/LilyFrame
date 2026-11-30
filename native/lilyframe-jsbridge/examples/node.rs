//! Runs a Node script on an isolate of the bridge's (src/node), as `node <script> [args...]` would:
//!   cargo run --release --features v8 --example node -- <script> [args...]
//! Its environment and cwd are this process's; its exit code is this one's. LFJS_NODE_EXEC_PATH names the node its
//! children run as `process.execPath` (fork); a `node` on PATH otherwise; LFJS_NODE_TRIM (ms) is its at-rest trim.
//! docs/node-isolate.md says what it has of Node.

#[cfg(all(feature = "v8", unix))]
fn main() {
    use std::ffi::c_void;
    use std::sync::mpsc;

    unsafe extern "C" fn on_exit(user: *mut c_void, _id: u32, code: i32) {
        // SAFETY: the sender main() leaked for this call.
        let tx = unsafe { &*(user as *const mpsc::Sender<i32>) };
        let _ = tx.send(code);
    }

    let mut args = std::env::args().skip(1);
    let Some(main) = args.next() else {
        eprintln!("usage: node <script> [args...]");
        std::process::exit(9);
    };
    let rest: Vec<String> = args.collect();
    let quote = |s: &str| {
        let mut q = String::with_capacity(s.len() + 2);
        q.push('"');
        for c in s.chars() {
            match c {
                '"' => q.push_str("\\\""),
                '\\' => q.push_str("\\\\"),
                c if (c as u32) < 0x20 => q.push_str(&format!("\\u{:04x}", c as u32)),
                c => q.push(c),
            }
        }
        q.push('"');
        q
    };
    let env: Vec<String> = std::env::vars().map(|(k, v)| format!("{}:{}", quote(&k), quote(&v))).collect();
    let exec_path = std::env::var("LFJS_NODE_EXEC_PATH").ok().or_else(|| {
        std::env::var("PATH").ok()?.split(':').map(|d| std::path::Path::new(d).join("node")).find(|p| p.is_file()).map(|p| p.display().to_string())
    });
    let cwd = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_else(|_| "/".into());
    let mut options = format!(
        "{{\"main\":{},\"args\":[{}],\"env\":{{{}}},\"cwd\":{},\"stdio\":\"inherit\"",
        quote(&main),
        rest.iter().map(|a| quote(a)).collect::<Vec<_>>().join(","),
        env.join(","),
        quote(&cwd)
    );
    if let Some(p) = exec_path {
        options.push_str(&format!(",\"execPath\":{}", quote(&p)));
    }
    // LFJS_NODE_TRIM: the at-rest trim (trimAfter, ms).
    if let Some(ms) = std::env::var("LFJS_NODE_TRIM").ok().and_then(|v| v.parse::<u64>().ok()) {
        options.push_str(&format!(",\"trimAfter\":{ms}"));
    }
    options.push('}');
    let (tx, rx) = mpsc::channel::<i32>();
    let tx: &'static mpsc::Sender<i32> = Box::leak(Box::new(tx));
    // SAFETY: options' bytes, and a sender that outlives the runtime.
    let id = unsafe { lilyframe_jsbridge::lfjs_node_start(options.as_ptr().cast(), options.len(), Some(on_exit), tx as *const _ as *mut c_void) };
    if id == 0 {
        eprintln!("the node runtime did not start");
        std::process::exit(9);
    }
    let code = rx.recv().unwrap_or(9);
    std::process::exit(code);
}

#[cfg(not(all(feature = "v8", unix)))]
fn main() {
    eprintln!("the node runtime needs the v8 feature, on unix");
    std::process::exit(9);
}
