//! `froglight --test-serve [addr]`: a FrogLight kept on for tests. The engine, the hidden window, the renderer and the
//! fonts are made once; each test file a client sends opens its site's page in that window (a fresh page for each of
//! its tests, pwtest.rs's Reload) and streams its lines back, the same `PWTEST {json}` lines as `--test-reporter jsonl`.
//! The server ends itself after `RECYCLE_FILES` files or past `RECYCLE_BYTES` of private memory (as Playwright's
//! workers are recycled): the next client then starts one again.
//!
//! `froglight --site <folder> --test <file> --test-server [addr]`: the client, the CLI's and the Studio's; with no
//! server listening there, it says so and the file runs in its own FrogLight as without the option.
//!
//! The channel: a TCP socket on 127.0.0.1 (std only, no crate), one request line per connection:
//! `RUN\t<site>\t<page>\t<test file>\t<grep>\t<isolation test|file>`, paths absolute.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

pub const DEFAULT_ADDR: &str = "127.0.0.1:7979";
pub const RECYCLE_FILES: usize = 200;
pub const RECYCLE_BYTES: usize = 1 << 30;

pub struct Request {
    pub site: String,
    pub page: String,
    pub file: String,
    pub grep: Option<String>,
    pub isolate: bool,
}

pub struct Server {
    listener: TcpListener,
    pub served: usize,
}

impl Server {
    pub fn bind(addr: &str) -> Result<Server, String> {
        let listener = TcpListener::bind(addr).map_err(|e| format!("--test-serve {addr}: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        println!("froglight test server: listening on {addr}");
        Ok(Server { listener, served: 0 })
    }

    /// A client's request, if one came (never waits).
    pub fn poll(&mut self) -> Option<(Request, TcpStream)> {
        let (stream, _) = self.listener.accept().ok()?;
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
        let mut line = String::new();
        BufReader::new(stream.try_clone().ok()?).read_line(&mut line).ok()?;
        let f: Vec<&str> = line.trim_end_matches(['\r', '\n']).split('\t').collect();
        let mut out = stream;
        if f.len() < 6 || f[0] != "RUN" {
            let _ = writeln!(out, "froglight test server: a request is RUN\\tsite\\tpage\\tfile\\tgrep\\tisolation");
            return None;
        }
        let request = Request {
            site: f[1].to_owned(),
            page: f[2].to_owned(),
            file: f[3].to_owned(),
            grep: Some(f[4].to_owned()).filter(|g| !g.is_empty()),
            isolate: f[5] != "file",
        };
        Some((request, out))
    }
}

/// The client: the request sent, the server's lines printed as they come; the exit code from its `end` line (None: no
/// server there).
pub fn client(addr: &str, site: &str, page: &str, file: &str, grep: Option<&str>, isolate: bool) -> Option<i32> {
    let out = std::sync::Mutex::new(());
    client_to(addr, site, page, file, grep, isolate, &out)
}

fn absolute(p: &str) -> String {
    std::path::absolute(p).map(|a| a.to_string_lossy().into_owned()).unwrap_or_else(|_| p.to_owned())
}

/// The test files `--test` names: the file itself, or a folder's `*.test.flet`, `*.spec.flet`, `*.test.ts`, `*.spec.ts`
/// (and its subfolders'), sorted.
pub fn test_files(path: &str) -> Vec<String> {
    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if p.is_dir() {
                if !name.starts_with('.') && name != "node_modules" && name != "target" {
                    walk(&p, out);
                }
            } else if [".test.flet", ".spec.flet", ".test.ts", ".spec.ts"].iter().any(|s| name.ends_with(s)) {
                out.push(p.to_string_lossy().into_owned());
            }
        }
    }
    let p = std::path::Path::new(path);
    if !p.is_dir() {
        return vec![path.to_owned()];
    }
    let mut out = Vec::new();
    walk(p, &mut out);
    out.sort();
    out
}

/// The address of the `i`th worker: the base port plus `i`.
fn worker_addr(base: &str, i: usize) -> String {
    match base.rsplit_once(':') {
        Some((host, port)) => format!("{host}:{}", port.parse::<usize>().unwrap_or(7979) + i),
        None => base.to_owned(),
    }
}

/// A server listening at `addr`, started (detached, kept on after this client) when none is; false if none came up.
fn ensure_server(addr: &str) -> bool {
    if TcpStream::connect(addr).is_ok() {
        return true;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    // The server outlives this client: it must not inherit this process's output (a pipe its caller reads to the end,
    // which would then never end), so those handles are made not inheritable first.
    #[cfg(windows)]
    unsafe {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetStdHandle(which: u32) -> *mut std::ffi::c_void;
            fn SetHandleInformation(handle: *mut std::ffi::c_void, mask: u32, flags: u32) -> i32;
        }
        const HANDLE_FLAG_INHERIT: u32 = 1;
        for which in [-10i32 as u32, -11i32 as u32, -12i32 as u32] {
            let h = GetStdHandle(which);
            if !h.is_null() {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
    let started = std::process::Command::new(exe)
        .args(["--test-serve", "--test-addr", addr])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    if started.is_err() {
        return false;
    }
    let until = std::time::Instant::now() + std::time::Duration::from_secs(90);
    while std::time::Instant::now() < until {
        if TcpStream::connect(addr).is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

pub struct Plan {
    pub addr: String,
    pub workers: usize,
    pub site: String,
    pub page: String,
    pub files: Vec<String>,
    pub grep: Option<String>,
    pub isolate: bool,
}

/// The files run on `workers` servers at once (each started if it is not on, started again when it recycled itself);
/// the exit code: 0 when every file passed.
pub fn run_plan(plan: &Plan) -> i32 {
    let started = std::time::Instant::now();
    let queue = std::sync::Mutex::new(plan.files.iter().cloned().rev().collect::<Vec<_>>());
    let out = std::sync::Mutex::new(());
    let worst = std::sync::atomic::AtomicI32::new(0);
    let workers = plan.workers.clamp(1, plan.files.len().max(1));
    std::thread::scope(|scope| {
        for i in 0..workers {
            let (queue, out, worst) = (&queue, &out, &worst);
            scope.spawn(move || {
                let addr = worker_addr(&plan.addr, i);
                loop {
                    let Some(file) = queue.lock().unwrap().pop() else { break };
                    let mut code = None;
                    // A server that recycled itself (or died) is started again, once per file.
                    for _ in 0..2 {
                        if !ensure_server(&addr) {
                            break;
                        }
                        code = client_to(&addr, &plan.site, &plan.page, &file, plan.grep.as_deref(), plan.isolate, out);
                        if code.is_some() {
                            break;
                        }
                    }
                    let code = code.unwrap_or_else(|| {
                        let _g = out.lock().unwrap();
                        println!("froglight test: {file}: no test server on {addr}");
                        2
                    });
                    worst.fetch_max(code, std::sync::atomic::Ordering::Relaxed);
                }
            });
        }
    });
    let code = worst.load(std::sync::atomic::Ordering::Relaxed);
    println!(
        "froglight test: {} files on {workers} servers, {} in {:.0} ms",
        plan.files.len(),
        if code == 0 { "all passed" } else { "failures" },
        started.elapsed().as_secs_f64() * 1000.0
    );
    code
}

/// The newest modification time among the site's files and the test files (what --test-watch looks at).
fn newest(paths: &[String]) -> std::time::SystemTime {
    fn walk(p: &std::path::Path, best: &mut std::time::SystemTime, depth: u32) {
        let Ok(meta) = std::fs::metadata(p) else { return };
        if let Ok(m) = meta.modified() {
            *best = (*best).max(m);
        }
        if meta.is_dir() && depth < 6 {
            for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().to_lowercase();
                // Captures the tests write do not trigger a run.
                if name.starts_with('.') || name.ends_with(".bmp") || name == "node_modules" || name == "target" {
                    continue;
                }
                walk(&e.path(), best, depth + 1);
            }
        }
    }
    let mut best = std::time::SystemTime::UNIX_EPOCH;
    for p in paths {
        walk(std::path::Path::new(p), &mut best, 0);
    }
    best
}

/// `--test-watch`: the plan run, then again each time the site or a test file changes (on the servers kept on, each
/// run reads the page and the tests from disk again). Ends with the process (Ctrl+C).
pub fn watch(plan: &Plan, test_path: &str) -> ! {
    let watched = vec![plan.site.clone(), test_path.to_owned()];
    let mut seen = newest(&watched);
    run_plan(plan);
    println!("froglight test: watching {} and {test_path}", plan.site);
    loop {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let now = newest(&watched);
        if now > seen {
            // Editors write in several steps: the run waits for the files to settle.
            std::thread::sleep(std::time::Duration::from_millis(150));
            seen = newest(&watched);
            let mut p = Plan { files: test_files(test_path), ..plan.clone_plan() };
            p.files.retain(|f| std::path::Path::new(f).exists());
            println!("froglight test: changed, run again");
            run_plan(&p);
        }
    }
}

impl Plan {
    fn clone_plan(&self) -> Plan {
        Plan {
            addr: self.addr.clone(),
            workers: self.workers,
            site: self.site.clone(),
            page: self.page.clone(),
            files: self.files.clone(),
            grep: self.grep.clone(),
            isolate: self.isolate,
        }
    }
}

fn client_to(
    addr: &str,
    site: &str,
    page: &str,
    file: &str,
    grep: Option<&str>,
    isolate: bool,
    out: &std::sync::Mutex<()>,
) -> Option<i32> {
    let mut stream = TcpStream::connect(addr).ok()?;
    let request = format!(
        "RUN\t{}\t{page}\t{}\t{}\t{}\n",
        absolute(site),
        absolute(file),
        grep.unwrap_or(""),
        if isolate { "test" } else { "file" }
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut code = None;
    // A file's lines printed together once it ends (files running at once do not mix their lines), PWTEST lines as
    // they come (each says its file).
    let mut block = Vec::new();
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { break };
        if line.starts_with("PWTEST ") {
            let _g = out.lock().unwrap();
            println!("{line}");
        } else {
            block.push(line.clone());
        }
        if line.starts_with("PWTEST {\"event\":\"end\"") {
            code = Some(if line.contains("\"failed\":0,") { 0 } else { 1 });
        }
    }
    let _g = out.lock().unwrap();
    println!("{}", absolute(file));
    for l in block {
        println!("{l}");
    }
    // A server that went away before the end of the file: no code, the caller starts one again.
    code
}
