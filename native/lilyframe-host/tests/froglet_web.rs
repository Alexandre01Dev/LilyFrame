//! The web build of a page's Froglet logic (`frog build --target web`, docs/froglet-page-logic.md) against the native
//! one this host runs: the same logic.flet, built both ways, returns the same effects for the same calls; the web
//! build's page runtime (froglet-page.js) takes and refuses the same batches of effects as `parse_effects`; and the
//! root element says which platform the page runs on, natively as in a browser.
//!
//! The builds: `FROG_CLI` (`frog`, the C# repository's Tools/FrogCli, with a C compiler on PATH) builds both; else
//! `LFH_FROGLET_LIB` (a logic.dll/.dylib/.so built from examples/FrogletPageLogic) and `LFH_FROGLET_WEB` (the folder
//! `frog build --target web examples/FrogletPageLogic/site -o <folder>` wrote). Node.js runs the JavaScript (`node` on
//! PATH, or `LFH_NODE`). Each test is skipped, and says so, without what it needs.

use lilyframe_host::froglet::{self, FrogletWorld};
use lilyframe_host::scripts::JsWorld;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

/// Froglet's ABI: one runtime of a library at a time, so these tests take turns.
static ONE_RUNTIME: Mutex<()> = Mutex::new(());

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/FrogletPageLogic")
}

fn out_dir() -> PathBuf {
    std::env::temp_dir().join(format!("lfh-froglet-web-{}", std::process::id()))
}

fn frog(args: &[&str]) {
    let frog = std::env::var_os("FROG_CLI").expect("FROG_CLI");
    let status = Command::new(frog).args(args).status().expect("frog runs");
    assert!(status.success(), "frog {args:?} failed");
}

/// The native library: LFH_FROGLET_LIB, else built with FROG_CLI (once).
fn library() -> Option<PathBuf> {
    if let Some(lib) = std::env::var_os("LFH_FROGLET_LIB") {
        return Some(PathBuf::from(lib));
    }
    std::env::var_os("FROG_CLI")?;
    let out = out_dir().join("native");
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    static BUILT: Mutex<bool> = Mutex::new(false);
    let mut built = BUILT.lock().unwrap_or_else(|e| e.into_inner());
    if !*built {
        let cc = std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into());
        frog(&["build", "--lib", &example().join("site/logic.flet").to_string_lossy(), "-o", &out.to_string_lossy(), "--cc", &cc]);
        *built = true;
    }
    Some(out.join(format!("{}logic.{ext}", if cfg!(windows) { "" } else { "lib" })))
}

/// The web build of the site: LFH_FROGLET_WEB, else built with FROG_CLI (once).
fn web() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LFH_FROGLET_WEB") {
        return Some(PathBuf::from(dir));
    }
    std::env::var_os("FROG_CLI")?;
    let out = out_dir().join("web");
    static BUILT: Mutex<bool> = Mutex::new(false);
    let mut built = BUILT.lock().unwrap_or_else(|e| e.into_inner());
    if !*built {
        let _ = std::fs::remove_dir_all(&out);
        frog(&["build", "--target", "web", &example().join("site").to_string_lossy(), "-o", &out.to_string_lossy()]);
        *built = true;
    }
    Some(out)
}

fn node() -> Option<String> {
    let node = std::env::var("LFH_NODE").unwrap_or_else(|_| "node".into());
    Command::new(&node).arg("--version").output().ok().filter(|o| o.status.success()).map(|_| node)
}

/// `script` run by Node as an ES module, `input` on its standard input: its standard output.
fn run_node(node: &str, script: &str, input: &str) -> String {
    use std::io::Write;
    let mut child = Command::new(node)
        .args(["--input-type=module", "-e", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node runs");
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "node failed: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn file_url(path: &Path) -> String {
    let full = std::path::absolute(path).unwrap();
    let text = full.to_string_lossy().replace('\\', "/");
    if text.starts_with('/') { format!("file://{text}") } else { format!("file:///{text}") }
}

/// What a visitor of the counter page does, as calls into its logic.
const SCRIPT: &[(&str, &[&str])] = &[
    ("start", &[]),
    ("handle", &["click", "increment", "increment"]),
    ("handle", &["click", "increment", "increment"]),
    ("handle", &["click", "increment", "increment"]),
    ("handle", &["click", "increment", "increment"]),
    ("handle", &["click", "increment", "increment"]),
    ("handle", &["click", "increment", "increment"]),
    ("handle", &["keydown", "nothing", ""]),
    ("timer", &["1"]),
    ("timer", &["1"]),
    ("timer", &["2"]),
    ("message", &["reset", "from the host"]),
    ("handle", &["click", "increment", "increment"]),
    ("handle", &["click", "reset", "reset"]),
    ("message", &["other", "tab\there\nline \\ backslash é 😀"]),
    ("timer", &["1"]),
];

#[test]
fn the_native_and_web_builds_of_the_counter_return_the_same_effects() {
    let (Some(lib), Some(web), Some(node)) = (library(), web(), node()) else {
        eprintln!("a native build, a web build or node is missing (FROG_CLI, LFH_FROGLET_LIB, LFH_FROGLET_WEB, LFH_NODE): skipped");
        return;
    };
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut world = FrogletWorld::open(&lib, "logic").expect("the library loads");
    let native: Vec<String> = SCRIPT
        .iter()
        .map(|(f, args)| world.call_raw(f, args).unwrap_or_else(|e| format!("error {e}")))
        .collect();

    // The same calls into logic.js; a timer's id is an Int, given as a number.
    let calls: Vec<String> = SCRIPT
        .iter()
        .map(|(f, args)| {
            let args: Vec<String> =
                args.iter().map(|a| if *f == "timer" { a.to_string() } else { lilyframe_host::json::quote(a) }).collect();
            format!("[{},[{}]]", lilyframe_host::json::quote(f), args.join(","))
        })
        .collect();
    let script = format!(
        "import * as m from {};let t='';for await(const c of process.stdin)t+=c;\
         const out=JSON.parse(t).map(([f,a])=>{{try{{return String(m[f](...a))}}catch(e){{return 'error '+e.message}}}});\
         process.stdout.write(JSON.stringify(out));",
        lilyframe_host::json::quote(&file_url(&web.join("logic.js")))
    );
    let js = run_node(&node, &script, &format!("[{}]", calls.join(",")));
    let js = lilyframe_host::json::parse(&js).expect("node's JSON");
    let js: Vec<String> = js.array().iter().map(|v| v.str().unwrap_or("").to_string()).collect();
    assert_eq!(native.len(), js.len());
    for (i, (n, j)) in native.iter().zip(&js).enumerate() {
        assert_eq!(n, j, "call {i} ({:?}) returned different effects", SCRIPT[i]);
    }
    assert!(native[0].contains("text\tcount\tCount: 0\n") && native[5].contains("send\tmilestone\t5\n"), "{native:?}");
    eprintln!("{} calls, the same effects natively and in the web build ({} bytes)", native.len(), native.concat().len());
}

#[test]
fn the_root_says_which_system_and_form_the_page_runs_on() {
    let Some(lib) = library() else {
        eprintln!("LFH_FROGLET_LIB and FROG_CLI not set: skipped");
        return;
    };
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut world = FrogletWorld::open(&lib, "logic").expect("the library loads");
    let load = r#"{"document":{"i":0,"t":"root","a":{},"c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[]}]}]}}"#;
    world.call("__lily_load", load).unwrap();
    let records = world.call("__lily_mutations", "").unwrap();
    // The operating system, as std.platform's name() says it natively; "web" is the browser's.
    let system = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
    assert_eq!(froglet::PLATFORM, system);
    assert_eq!(froglet::FORM_FACTOR, "desktop");
    let platform = format!(r#"{{"o":"attr","i":1,"n":"data-platform","v":"{system}"}}"#);
    assert!(records.contains(&platform), "{records}");
    assert!(records.contains(r#"{"o":"attr","i":1,"n":"data-form-factor","v":"desktop"}"#), "{records}");
    // The device the host says (FrogLight on a tablet, docs/mobile.md) wins over the system the code was built for.
    let native = lilyframe_host::device::get();
    lilyframe_host::device::set(lilyframe_host::device::Device { platform: "android", form_factor: "tablet", ..native });
    world.call("__lily_load", load).unwrap();
    let records = world.call("__lily_mutations", "").unwrap();
    lilyframe_host::device::set(native);
    assert!(records.contains(r#"{"o":"attr","i":1,"n":"data-platform","v":"android"}"#), "{records}");
    assert!(records.contains(r#"{"o":"attr","i":1,"n":"data-form-factor","v":"tablet"}"#), "{records}");
}

/// A seeded generator (xorshift64*): the same batches at every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

const KINDS: &[&str] = &["text", "attr", "rmattr", "log", "timer", "cancel", "send", "eval", "html", "", "TEXT", "attr ", "constructor", "__proto__"];
const PIECES: &[&str] = &[
    "\t", "\\", "\\t", "\\n", "\\\\", "\\r", "\r", "\n", "\r\n", "a", "id", "0", "1", "-1", "+4", "4", "2147483648", "9223372036854775807",
    "9223372036854775808", "99999999999999999999", "on", "ON", "onclick", "href", "src", "xlink:href", "formaction", "srcdoc", "javascript:",
    "JaVa\\tScript:", " \u{1}javascript:", "vbscript:", "data:", "data:image/png", "data:image/svg+xml", "data:\u{FEFF}image/png", "x:y",
    "data-on-click", "é", "😀", "\u{0}", "\u{FEFF}", " ", ".", "-", "_", "1a",
];

fn random_batch(rng: &mut Rng) -> String {
    let mut text = String::new();
    for _ in 0..rng.below(12) {
        text.push_str(rng.pick(KINDS));
        for _ in 0..rng.below(6) {
            if rng.below(3) == 0 {
                text.push('\t');
            }
            text.push_str(rng.pick(PIECES));
        }
        text.push_str(rng.pick(&["\n", "\r\n", "", "\n\n"]));
    }
    text
}

/// froglet-page.js (`froglet.parse`) takes the batches `parse_effects` takes, with as many effects, and refuses the
/// others: 50,000 seeded batches, well formed or not, through both.
#[test]
fn the_web_page_runtime_takes_and_refuses_the_batches_the_host_does() {
    let (Some(web), Some(node)) = (web(), node()) else {
        eprintln!("a web build or node is missing (FROG_CLI, LFH_FROGLET_WEB, LFH_NODE): skipped");
        return;
    };
    let mut rng = Rng(0x5EED_F00D_2026_1201);
    let batches: Vec<String> = (0..50_000).map(|_| random_batch(&mut rng)).collect();
    let input = format!("[{}]", batches.iter().map(|b| lilyframe_host::json::quote(b)).collect::<Vec<_>>().join(","));
    // The page runtime with no page around it: a document with nothing in it, no logic to load.
    let script = format!(
        "globalThis.document={{documentElement:{{setAttribute(){{}}}},querySelector:()=>null,querySelectorAll:()=>[],addEventListener(){{}}}};\
         globalThis.matchMedia=()=>({{matches:false}});globalThis.location={{href:'data:text/javascript,'}};\
         const quiet=console.error;console.error=()=>{{}};\
         await import({});console.error=quiet;\
         let t='';for await(const c of process.stdin)t+=c;\
         process.stdout.write(JSON.stringify(JSON.parse(t).map(b=>{{try{{return froglet.parse(b).length}}catch(e){{return -1}}}})));",
        lilyframe_host::json::quote(&file_url(&web.join("froglet-page.js")))
    );
    let verdicts = run_node(&node, &script, &input);
    let verdicts = lilyframe_host::json::parse(&verdicts).expect("node's JSON");
    let verdicts = verdicts.array();
    assert_eq!(verdicts.len(), batches.len());
    let (mut taken, mut refused, mut native) = (0, 0, 0);
    for (batch, verdict) in batches.iter().zip(verdicts) {
        let js = verdict.int().unwrap();
        match froglet::parse_effects(batch) {
            // (The effects only the host applies: the web runtime has not got them yet and refuses a batch holding one,
            // unless a page registers it, docs/froglet-page-logic.md "Structure effects".)
            Ok(_) if native_only(batch) => {
                native += 1;
                assert_eq!(js, -1, "the web runtime took an effect it has not got: {batch:?}");
            }
            Ok(effects) => {
                taken += 1;
                assert_eq!(js, effects.len() as i64, "the host took {} effects, the web runtime {js}: {batch:?}", effects.len());
            }
            Err(e) => {
                refused += 1;
                assert_eq!(js, -1, "the host refused ({e}), the web runtime took {js} effects: {batch:?}");
            }
        }
    }
    // (Both sides reached: about one batch in ten is taken, the generator leaning to what the host must refuse.)
    assert!(taken > 3_000 && refused > 10_000, "taken {taken}, refused {refused}");
    assert!(native > 0, "no batch held an effect only the host has");
    eprintln!("{} batches: {taken} taken and {refused} refused by both, {native} taken by the host only (its own effects)", batches.len());
}

/// The effects `parse_effects` takes that froglet-page.js has not got (the structure effects and the others scalpel v2
/// uses, docs/froglet-page-logic.md): a page registers them through `froglet.effects` meanwhile.
const NATIVE_ONLY: &[&str] = &["html", "insert", "remove", "move", "prevent", "focus", "title", "reveal", "scroll"];

/// Whether a batch the host took holds one of them (its lines' first fields, as `parse_effects` splits them).
fn native_only(batch: &str) -> bool {
    batch.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).any(|l| NATIVE_ONLY.contains(&l.split('\t').next().unwrap_or("")))
}
