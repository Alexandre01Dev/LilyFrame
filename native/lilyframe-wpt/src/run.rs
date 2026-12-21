//! A pass: the tried pages laid out by worker processes, as many as there are processors, each taking a page after
//! another (starting a process a page costs seconds on a busy machine, a page 20 ms). A page that panics, ends its
//! process (a stack overflow) or does not finish in time is that page's result and the worker is replaced; a page
//! starts without the fonts of the pages before it. Then each is compared with Edge's reference from the cache.

use crate::select::TestPage;
use lilyframe_host::json::{self, Json};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const TOLERANCE: f64 = 0.5;
/// Within this, a box is Edge's exactly (the cache keeps three decimals; Blink's layout unit is 1/64 px).
pub const EXACT: f64 = 0.002;

/// Edge's reference for a page.
pub struct Reference {
    pub key: String,
    pub error: Option<String>,
    pub tags: Vec<String>,
    pub boxes: Vec<Option<[f64; 4]>>,
}

/// The first element whose box differs from Edge's relative to its parent's.
#[derive(Clone, Default)]
pub struct First {
    pub index: usize,
    pub name: String,
    pub expected: Option<[f64; 4]>,
    pub got: Option<[f64; 4]>,
}

#[derive(Clone, Default)]
pub struct Outcome {
    pub page: String,
    pub domain: String,
    /// pass, fail, not-compiled, panic, timeout, crash, no-reference, skipped.
    pub status: String,
    /// Why it is not compiled, has no reference or is not tried.
    pub reason: String,
    pub worst: f64,
    pub exact: bool,
    pub elements: usize,
    /// Elements Edge shows that have no box here (not a failure by themselves, as in the C# bench: counted).
    pub missing: usize,
    /// The failure's cause as a key pages share: one cause, one fix, N pages.
    pub signature: String,
    pub first: Option<First>,
    pub unsupported: Vec<String>,
    pub ms: u64,
}

/// The key of a page's bytes, as edge-refs.mjs computes it: its length and an FNV-1a (32 bits).
pub fn page_key(bytes: &[u8]) -> String {
    let mut h: u32 = 0x811c9dc5;
    for &b in bytes {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    format!("{}-{h:08x}", bytes.len())
}

fn json_box(j: &Json) -> Option<[f64; 4]> {
    let a = j.array();
    (a.len() == 4).then(|| [a[0].num().unwrap_or(f64::NAN), a[1].num().unwrap_or(f64::NAN), a[2].num().unwrap_or(f64::NAN), a[3].num().unwrap_or(f64::NAN)])
}

fn json_strings(j: Option<&Json>) -> Vec<String> {
    j.map(|a| a.array().iter().map(|s| s.str().unwrap_or("").to_string()).collect()).unwrap_or_default()
}

/// The cache: every `<domain>.jsonl` of the folder, a page's last line winning.
pub fn read_cache(folder: &Path) -> HashMap<String, Reference> {
    let mut out = HashMap::new();
    let Ok(entries) = std::fs::read_dir(folder) else { return out };
    for e in entries.flatten() {
        if e.path().extension().is_none_or(|x| x != "jsonl") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
        for line in text.lines().filter(|l| !l.is_empty()) {
            let Some(j) = json::parse(line) else { continue };
            let Some(page) = j.get("page").and_then(Json::str) else { continue };
            out.insert(
                page.to_string(),
                Reference {
                    key: j.get("key").and_then(Json::str).unwrap_or("").to_string(),
                    error: j.get("error").and_then(Json::str).map(str::to_string),
                    tags: json_strings(j.get("tags")),
                    boxes: j.get("boxes").map(|b| b.array().iter().map(json_box).collect()).unwrap_or_default(),
                },
            );
        }
    }
    out
}

fn delta(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    (0..4).map(|k| (a[k] - b[k]).abs()).fold(0.0, f64::max)
}

/// Compares what the worker printed for a page with Edge's reference.
pub fn judge(line: &Json, reference: &Reference, outcome: &mut Outcome) {
    let tags = json_strings(line.get("tags"));
    let names = json_strings(line.get("names"));
    let displays = json_strings(line.get("displays"));
    let parents: Vec<i64> = line.get("parents").map(|p| p.array().iter().map(|v| v.int().unwrap_or(-1)).collect()).unwrap_or_default();
    let boxes: Vec<Option<[f64; 4]>> = line.get("boxes").map(|b| b.array().iter().map(json_box).collect()).unwrap_or_default();
    outcome.unsupported = json_strings(line.get("unsupported"));
    outcome.elements = tags.len();
    if tags != reference.tags {
        // The two walks part: the parsers read the page differently (or one side drops an element).
        let at = tags.iter().zip(&reference.tags).position(|(a, b)| a != b).unwrap_or(tags.len().min(reference.tags.len()));
        let (ours, edge) = (tags.get(at).map_or("the end", |s| s.as_str()), reference.tags.get(at).map_or("the end", |s| s.as_str()));
        let parent = parents.get(at).filter(|&&p| p >= 0).and_then(|&p| tags.get(p as usize)).map_or(String::new(), |t| format!(" in <{t}>"));
        outcome.status = "fail".into();
        outcome.worst = -1.0;
        outcome.signature = format!("the walks part: <{ours}> here where Edge has <{edge}>{parent}");
        outcome.reason = format!("{} elements against Edge's {}; element {at}: <{ours}> here, <{edge}> in Edge", tags.len(), reference.tags.len());
        return;
    }
    let (mut worst, mut exact) = (0.0f64, true);
    for (a, e) in boxes.iter().zip(&reference.boxes) {
        match (a, e) {
            (Some(a), Some(e)) => {
                let d = delta(a, e);
                worst = if d.is_nan() { f64::INFINITY } else { worst.max(d) };
            }
            (None, Some(_)) => outcome.missing += 1,
            _ => {}
        }
    }
    exact &= worst <= EXACT;
    outcome.worst = worst;
    outcome.exact = exact;
    if worst <= TOLERANCE {
        outcome.status = "pass".into();
        return;
    }
    outcome.status = "fail".into();
    let zero = [0.0; 4];
    // What of an element's box differs from Edge's, its position taken relative to its parent's: x, y, width, height.
    let differing = |i: usize| -> Option<[bool; 4]> {
        let (a, b) = (boxes[i]?, reference.boxes[i]?);
        let parent = parents.get(i).copied().unwrap_or(-1);
        let (pa, pb) = if parent >= 0 {
            (boxes[parent as usize].unwrap_or(zero), reference.boxes[parent as usize].unwrap_or(zero))
        } else {
            (zero, zero)
        };
        let off = |k: usize| ((a[k] - pa[k]) - (b[k] - pb[k])).abs() > TOLERANCE;
        let d = [off(0), off(1), (a[2] - b[2]).abs() > TOLERANCE, (a[3] - b[3]).abs() > TOLERANCE];
        d.iter().any(|&x| x).then_some(d)
    };
    if let Some(mut i) = (0..tags.len()).find(|&i| differing(i).is_some()) {
        // An element whose height alone differs usually has it from its content: the cause is the first child that
        // differs, and so on down (30 flexbox pages started at `<body>: height` otherwise).
        while differing(i) == Some([false, false, false, true]) {
            match (i + 1..tags.len()).find(|&c| parents[c] == i as i64 && differing(c).is_some()) {
                Some(child) => i = child,
                None => break,
            }
        }
        let (a, b) = (boxes[i].unwrap(), reference.boxes[i].unwrap());
        let differs = differing(i).unwrap();
        let parent = parents.get(i).copied().unwrap_or(-1);
        let what: Vec<&str> = ["x", "y", "width", "height"].iter().zip(differs).filter(|(_, d)| *d).map(|(n, _)| *n).collect();
        let show = |k: usize| if displays.get(k).is_some_and(|d| !d.is_empty()) { format!("<{}> ({})", tags[k], displays[k]) } else { format!("<{}>", tags[k]) };
        let context = if parent >= 0 { format!(" in {}", show(parent as usize)) } else { String::new() };
        outcome.signature = format!("{}{context}: {}", show(i), what.join(", "));
        outcome.first = Some(First { index: i, name: names.get(i).cloned().unwrap_or_default(), expected: Some(b), got: Some(a) });
        return;
    }
    outcome.signature = "no element differs relative to its parent (NaN or an offset of the whole page)".into();
}

pub struct Settings {
    pub wpt: String,
    pub bar: Option<String>,
    pub ahem: Option<String>,
    pub jobs: usize,
    pub timeout: Duration,
}

/// A worker process (`lilyframe-wpt worker`): pages go in on its stdin, a line of JSON a page comes back.
struct Worker {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
}

impl Worker {
    fn start(exe: &Path, settings: &Settings) -> Result<Worker, String> {
        let mut command = Command::new(exe);
        command.args(["worker", "--wpt", &settings.wpt]);
        if let Some(ahem) = &settings.ahem {
            command.args(["--ahem", ahem]);
        }
        if let Some(bar) = &settings.bar {
            command.env("LILYFRAME_WPT_SCROLLBAR", bar);
        }
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (send, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Worker { child, stdin, lines })
    }

    fn stop(mut self) -> Option<i32> {
        let _ = self.child.kill();
        self.child.wait().ok().and_then(|s| s.code())
    }
}

/// One page given to the worker (started when there is none): its line of JSON, or the status and reason of a page
/// that gave none. The worker is dropped, for another to be started, when the page did not finish in time, ended the
/// process (a stack overflow, an abort) or panicked.
fn run_one(exe: &Path, settings: &Settings, worker: &mut Option<Worker>, page: &str) -> Result<String, (&'static str, String)> {
    // A worker's first page waits for the process to start as well (seconds on a busy machine).
    let mut wait = settings.timeout;
    if worker.is_none() {
        *worker = Some(Worker::start(exe, settings).map_err(|e| ("crash", format!("the worker did not start: {e}")))?);
        wait += Duration::from_secs(60);
    }
    let w = worker.as_mut().unwrap();
    let sent = writeln!(w.stdin, "{page}").and_then(|_| w.stdin.flush());
    let answer = if sent.is_ok() { w.lines.recv_timeout(wait) } else { Err(RecvTimeoutError::Disconnected) };
    match answer {
        Ok(line) => {
            if line.contains("\"status\":\"panic\"") {
                worker.take().map(Worker::stop);
            }
            Ok(line)
        }
        Err(RecvTimeoutError::Timeout) => {
            worker.take().map(Worker::stop);
            Err(("timeout", format!("not finished after {} s", settings.timeout.as_secs())))
        }
        Err(RecvTimeoutError::Disconnected) => {
            let mut w = worker.take().unwrap();
            let code = w.child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
            Err(("crash", format!("the process ended without a result (exit code {code:#x})")))
        }
    }
}

/// Lays every tried page out and judges it; the pages not tried come back as `skipped`, in the list's order.
pub fn pass(pages: &[TestPage], cache: &HashMap<String, Reference>, settings: Settings) -> Vec<Outcome> {
    let exe = std::env::current_exe().expect("the bench's own path");
    let queue: Arc<Mutex<VecDeque<usize>>> = Arc::new(Mutex::new((0..pages.len()).filter(|&i| pages[i].skipped.is_none()).collect()));
    let total = queue.lock().unwrap().len();
    let lines: Arc<Mutex<Vec<Option<(Result<String, (&'static str, String)>, u64)>>>> = Arc::new(Mutex::new(vec![None; pages.len()]));
    let done = Arc::new(Mutex::new(0usize));
    let started = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..settings.jobs.max(1) {
            scope.spawn(|| {
                let mut worker = None;
                loop {
                    let Some(i) = queue.lock().unwrap().pop_front() else {
                        worker.take().map(Worker::stop);
                        break;
                    };
                    let clock = Instant::now();
                    let line = run_one(&exe, &settings, &mut worker, &pages[i].path);
                    lines.lock().unwrap()[i] = Some((line, clock.elapsed().as_millis() as u64));
                    let mut n = done.lock().unwrap();
                    *n += 1;
                    if *n % 500 == 0 || *n == total {
                        eprintln!("  {}/{total} pages in {:.0} s", *n, started.elapsed().as_secs_f64());
                    }
                }
            });
        }
    });
    let mut lines = std::mem::take(&mut *lines.lock().unwrap());
    let mut out = Vec::with_capacity(pages.len());
    for (i, page) in pages.iter().enumerate() {
        let mut o = Outcome { page: page.path.clone(), domain: page.domain.clone(), ..Default::default() };
        if let Some(why) = page.skipped {
            o.status = "skipped".into();
            o.reason = why.into();
            out.push(o);
            continue;
        }
        let (line, ms) = lines[i].take().unwrap_or((Err(("crash", "not run".into())), 0));
        o.ms = ms;
        match line {
            Err((status, reason)) => {
                o.status = status.into();
                o.reason = reason;
            }
            Ok(text) => match json::parse(&text) {
                None => {
                    o.status = "crash".into();
                    o.reason = "the worker's line is not JSON".into();
                }
                Some(j) => match j.get("status").and_then(Json::str) {
                    Some("laid") => {
                        let key = std::fs::read(Path::new(&settings.wpt).join(&page.path)).map(|b| page_key(&b)).unwrap_or_default();
                        match cache.get(&page.path) {
                            None => {
                                o.status = "no-reference".into();
                                o.reason = "Edge's reference is not in the cache (edge-refs.mjs)".into();
                                o.unsupported = json_strings(j.get("unsupported"));
                            }
                            Some(r) if r.key != key => {
                                o.status = "no-reference".into();
                                o.reason = "the page changed since Edge's reference was taken (edge-refs.mjs)".into();
                            }
                            Some(r) if r.error.is_some() || r.tags.is_empty() => {
                                o.status = "no-reference".into();
                                o.reason = format!("Edge gave no layout: {}", r.error.as_deref().unwrap_or("no body"));
                            }
                            Some(r) => judge(&j, r, &mut o),
                        }
                    }
                    Some(status) => {
                        o.status = status.to_string();
                        o.reason = j.get("reason").and_then(Json::str).unwrap_or("").to_string();
                    }
                    None => {
                        o.status = "crash".into();
                        o.reason = "the worker's line has no status".into();
                    }
                },
            },
        }
        out.push(o);
    }
    out
}
