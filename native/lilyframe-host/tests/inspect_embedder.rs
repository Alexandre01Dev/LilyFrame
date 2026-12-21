//! End to end, an embedder in C (`tests/c/inspect_embedder.c`) inspected through `lfh_inspect_*`: it loads this
//! library's cdylib with `dlopen`, makes a document, starts the inspector and runs frames; this test connects to its
//! endpoint as an agent (as `inspector-mcp.py` does), reads the tree, describes and highlights a node (the C side
//! prints the overlay's items it was handed), turns pick mode on (the C side moves the pointer over the button and
//! presses it) and leaves, which ends the embedder.
//!
//! Twice: the document made by the `lf_ui_*` exports this library carries (no reader), and made by a
//! `liblilyframe_ui` loaded beside it, read through an `lfh_document_reader` of that library's functions (the C#
//! host's case). Unix only (`dlopen`); skipped without a C compiler.

#![cfg(all(unix, feature = "inspector"))]

use lilyframe_host::inspect_agent::AgentClient;
use lilyframe_host::json::{self, Json};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const DYLIB: &str = if cfg!(target_os = "macos") { "dylib" } else { "so" };

/// This crate's cdylib and the core's, as cargo left them beside the test binary: the newest copy, since a test
/// build leaves its cdylib in `deps` and an earlier `cargo build` may have left an older one in the folder above.
fn libraries() -> (PathBuf, Option<PathBuf>) {
    let exe = std::env::current_exe().unwrap();
    let deps = exe.parent().unwrap().to_path_buf();
    let debug = deps.parent().unwrap().to_path_buf();
    let newest = |name: &str| {
        let file = format!("lib{name}.{DYLIB}");
        [deps.join(&file), debug.join(&file)]
            .into_iter()
            .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
            .max_by_key(|(at, _)| *at)
            .map(|(_, p)| p)
    };
    let host = newest("lilyframe_host").expect("cargo builds the cdylib for the integration tests");
    (host, newest("lilyframe_ui"))
}

/// A C source of this crate compiled, warnings as errors, with `extra` (libraries); None without a C compiler.
fn compile(source: &str, out: &Path, extra: &[String]) -> Option<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let compiler = std::env::var("CC").unwrap_or_else(|_| "cc".into());
    let mut command = Command::new(&compiler);
    command
        .args(["-std=c11", "-D_POSIX_C_SOURCE=200809L", "-Wall", "-Wextra", "-Werror", "-I"])
        .arg(root.join("include"))
        .arg("-I")
        .arg(root.join("../lilyframe-ui/include"))
        .arg(root.join(source))
        .arg("-o")
        .arg(out)
        .args(extra);
    let Ok(status) = command.status() else {
        eprintln!("no C compiler ({compiler}): skipped");
        return None;
    };
    assert!(status.success(), "{source} did not compile against the headers");
    Some(())
}

/// The embedder running, its lines as they come.
struct Embedder {
    child: std::process::Child,
    lines: Receiver<String>,
    seen: Vec<String>,
}

impl Embedder {
    fn line(&mut self, wanted: impl Fn(&str) -> bool, what: &str) -> String {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(l) = self.seen.iter().find(|l| wanted(l)) {
                return l.clone();
            }
            let left = until.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(l) => self.seen.push(l),
                Err(_) => panic!("the embedder never printed {what}: {:?}", self.seen),
            }
        }
    }
}

/// An agent: what it receives, and its requests answered.
struct Agent {
    client: AgentClient,
    got: Receiver<Option<String>>,
    seen: Vec<String>,
}

impl Agent {
    fn wait(&mut self, wanted: &str) -> String {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(m) = self.seen.iter().find(|m| m.contains(wanted)) {
                return m.clone();
            }
            let left = until.saturating_duration_since(Instant::now());
            match self.got.recv_timeout(left) {
                Ok(Some(m)) => self.seen.push(m),
                Ok(None) | Err(_) => panic!("no message with {wanted}: {:?}", self.seen),
            }
        }
    }

    fn ask(&mut self, id: u32, request: &str) -> Json {
        let text = request.replacen('{', &format!("{{\"id\":{id},"), 1);
        self.client.send(&format!("[{text}]")).unwrap();
        let answer = self.wait(&format!("\"id\":{id},"));
        let all = json::parse(&answer).unwrap();
        let mine = all.array().iter().find(|a| a.get("id").and_then(Json::num) == Some(f64::from(id))).cloned().unwrap();
        assert!(mine.get("result").is_some(), "{request}: {}", json::stringify(&mine));
        mine
    }
}

fn run(exe: &Path, host: &Path, core: Option<&Path>, tag: &str) {
    let info = std::env::temp_dir().join(format!("lfh-embedder-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&info);
    let mut command = Command::new(exe);
    command.arg(host).arg(&info);
    if let Some(core) = core {
        command.arg(core);
    }
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, lines) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = tx.send(line);
        }
    });
    let mut embedder = Embedder { child, lines, seen: Vec::new() };
    let url = embedder.line(|l| l.starts_with("url "), "its url")[4..].to_string();
    assert!(url.starts_with("ws://127.0.0.1:"), "{url}");
    let written = std::fs::read_to_string(info.join("agent.json")).unwrap();
    assert!(written.contains(&url), "agent.json names the endpoint: {written}");

    let (tx, got) = channel();
    let client = AgentClient::connect(&format!("{url}&name=embedder-test"), move |m| {
        let _ = tx.send(m);
    })
    .expect("connected");
    let mut agent = Agent { client, got, seen: Vec::new() };
    let hello = agent.ask(1, r#"{"op":"hello"}"#);
    let hello = hello.get("result").unwrap();
    assert_eq!(hello.get("document").and_then(Json::boolean), Some(true), "{}", json::stringify(hello));
    assert_eq!(hello.get("host").and_then(Json::str), Some("C embedder"));
    // The tree: the document's row, its window, the button and the panel by their labels.
    let root = agent.ask(2, r#"{"op":"tree.root"}"#);
    let root_text = json::stringify(&root);
    assert!(root_text.contains("Window"), "{root_text}");
    let window = first_child(&root).expect("the window");
    let kids = agent.ask(3, &format!(r#"{{"op":"tree.children","node":"{window}"}}"#));
    let kids_text = json::stringify(&kids);
    assert!(kids_text.contains("Apply") && kids_text.contains("Panel"), "{kids_text}");
    let button = first_child(&kids).expect("the button");
    // Its boxes, in the embedder's coordinates: (100 + 2 * 10, 50 + 2 * 10), 2 * (80, 24).
    let described = agent.ask(4, &format!(r#"{{"op":"node.describe","node":"{button}"}}"#));
    let described_text = json::stringify(&described);
    assert!(described_text.contains("button") && described_text.contains("Apply"), "{described_text}");
    // What the embedder draws there.
    let painted = agent.ask(5, r#"{"op":"paint.at","x":200,"y":94}"#);
    assert!(json::stringify(&painted).contains(&button), "{}", json::stringify(&painted));
    // Highlighted: the embedder is handed the overlay's items, the button's border box among them.
    agent.ask(6, &format!(r#"{{"op":"overlay.highlight","node":"{button}"}}"#));
    embedder.line(|l| l == "item 120 70 160 48", "the button's box in the overlay");
    // Pick mode: the embedder moves its pointer over the button and presses it; the agent is told what was picked.
    agent.ask(7, r#"{"op":"overlay.pick","on":true}"#);
    embedder.line(|l| l == "taken 1", "a pointer the inspector took");
    let picked = agent.wait("\"event\":\"picked\"");
    assert!(picked.contains(&button), "{picked}");
    // The agent leaves: the embedder ends.
    agent.client.close();
    drop(agent);
    let done = embedder.line(|l| l.starts_with("done ") || l == "timeout", "its end");
    assert!(done.starts_with("done "), "{done}");
    let answered: u32 = done[5..].parse().unwrap();
    assert!(answered >= 7, "{answered} requests answered");
    let status = embedder.child.wait().unwrap();
    assert!(status.success(), "the embedder exited with {status}");
    assert!(!info.join("agent.json").exists(), "agent.json goes with the endpoint");
    let _ = std::fs::remove_dir_all(&info);
}

/// The name of the first child a `tree.root` (`{"node", "children"}`) or `tree.children` (a list) answer lists.
fn first_child(answer: &Json) -> Option<String> {
    let result = answer.get("result")?;
    let list = result.get("children").map_or(result.array(), Json::array);
    list.first()?.get("node").and_then(Json::str).map(str::to_string)
}

#[test]
fn a_c_embedder_is_inspected_end_to_end() {
    let exe = std::env::temp_dir().join(format!("lfh-inspect-embedder-{}", std::process::id()));
    let dl = if cfg!(target_os = "linux") { vec!["-ldl".to_string()] } else { Vec::new() };
    if compile("tests/c/inspect_embedder.c", &exe, &dl).is_none() {
        return;
    }
    let (host, core) = libraries();
    run(&exe, &host, None, "own");
    match core {
        Some(core) => run(&exe, &host, Some(&core), "reader"),
        None => eprintln!("no liblilyframe_ui beside the tests: the reader table's run skipped"),
    }
    std::fs::remove_file(exe).ok();
}

/// `examples/inspect_embed.c`, the embedder the docs show, linked against the library as they say: it starts, prints
/// its addresses, runs a few frames and stops (its agent.json in a folder of the test's, not the user's).
#[test]
fn the_example_embedder_builds_links_and_runs() {
    let exe = std::env::temp_dir().join(format!("lfh-inspect-example-{}", std::process::id()));
    let (host, _) = libraries();
    let dir = host.parent().unwrap().to_string_lossy().into_owned();
    let link = ["-L".to_string(), dir.clone(), "-llilyframe_host".to_string(), format!("-Wl,-rpath,{dir}")];
    if compile("examples/inspect_embed.c", &exe, &link).is_none() {
        return;
    }
    let cache = std::env::temp_dir().join(format!("lfh-inspect-example-cache-{}", std::process::id()));
    let out = Command::new(&exe).args(["--frames", "5"]).env("LILYFRAME_CACHE", &cache).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}{}", String::from_utf8_lossy(&out.stderr));
    assert!(text.lines().any(|l| l.starts_with("url ws://127.0.0.1:")), "{text}");
    assert!(text.lines().any(|l| l.starts_with("window ws://") && l.ends_with("&name=window")), "{text}");
    let info = cache.join("inspector").join("agent.json");
    assert!(text.contains(&format!("agent.json {}", info.display())), "{text}");
    assert!(!info.exists(), "agent.json goes with the endpoint");
    let _ = std::fs::remove_dir_all(&cache);
    std::fs::remove_file(exe).ok();
}
