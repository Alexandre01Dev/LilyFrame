//! A page script (std.dom) run natively against its web build: the same logic.flet, page and steps as the C# repository's
//! Tests/Froglet.Js.Tests/Web/dom/<case>/ (copied under tests/froglet_dom/), whose expected.txt is what the web build
//! printed on its small DOM for Node (dom-run.mjs); the native host must print the same, line for line: the console's
//! lines, the messages sent, and the page's tree at each dump (mini-dom.mjs's canonical form, `FrogletWorld::dom_dump`).
//!
//! The library: `LFH_FROGLET_DOM_LIB` (a logic.dll/.dylib/.so built from tests/froglet_dom/todo/logic.flet with
//! `frog build --lib`), else built with `FROG_CLI` (and `FROG_CC`, the C compiler). Skipped, and says so, without.

use lilyframe_host::froglet::FrogletWorld;
use lilyframe_host::json::{self, Json};
use lilyframe_host::scripts::JsWorld;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

static ONE_RUNTIME: Mutex<()> = Mutex::new(());

fn case(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/froglet_dom").join(name)
}

fn library(name: &str) -> Option<PathBuf> {
    if let Some(lib) = std::env::var_os("LFH_FROGLET_DOM_LIB") {
        return Some(PathBuf::from(lib));
    }
    let frog = std::env::var_os("FROG_CLI")?;
    let out = std::env::temp_dir().join(format!("lfh-froglet-dom-{}-{name}", std::process::id()));
    let cc = std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into());
    let status = Command::new(frog)
        .args(["build", "--lib", &case(name).join("logic.flet").to_string_lossy(), "--shared", "-o", &out.to_string_lossy(), "--cc", &cc])
        .status()
        .expect("frog runs");
    assert!(status.success(), "frog build --lib failed");
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    Some(out.join(format!("logic.{ext}")))
}

/// The `__lily_load` tree of an HTML page, as the host's live site writes it (ids in the tree's order, the document 0).
pub fn load_of(html: &str) -> String {
    use lilyframe_compiler::html::{DOCUMENT, Dom, ElementId};
    let dom = lilyframe_compiler::html::parse(html, false);
    fn write(dom: &Dom, n: ElementId, next: &mut i64, out: &mut String) {
        let e = &dom[n];
        let id = *next;
        *next += 1;
        if e.is_text() {
            out.push_str(&format!("{{\"i\":{id},\"x\":{}}}", json::quote(e.text.as_deref().unwrap_or(""))));
            return;
        }
        out.push_str(&format!("{{\"i\":{id},\"t\":{},\"a\":{{", json::quote(&e.tag)));
        for (i, (k, v)) in e.attributes.iter().filter(|(k, _)| !k.starts_with('#')).enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!("{}:{}", json::quote(k), json::quote(v)));
        }
        out.push('}');
        if e.tag == "script" || e.tag == "style" {
            out.push_str(&format!(",\"r\":{}}}", json::quote(e.text.as_deref().unwrap_or(""))));
            return;
        }
        out.push_str(",\"c\":[");
        for (i, &c) in e.children.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write(dom, c, next, out);
        }
        out.push_str("]}");
    }
    let mut out = String::new();
    write(&dom, DOCUMENT, &mut 0, &mut out);
    format!("{{\"document\":{out},\"viewport\":[1280,800]}}")
}

/// The steps of a case run on the native host: what it printed, as dom-run.mjs prints it.
fn run(world: &mut FrogletWorld, page: &str, steps: &str) -> Vec<String> {
    world.call("__lily_load", &load_of(page)).unwrap();
    let mut out = Vec::new();
    let mut seen = 0;
    let mut take = |world: &FrogletWorld, out: &mut Vec<String>| {
        let lines = world.transcript();
        out.extend(lines[seen..].iter().cloned());
        seen = lines.len();
    };
    if let Err(e) = world.call("__lily_run", "") {
        out.push(format!("error: {e}"));
    }
    take(world, &mut out);
    let mut now = 0.0f64;
    let steps = json::parse(steps).expect("steps.json");
    for step in steps.array() {
        if let Some(kind) = step.get("event").and_then(Json::str) {
            let target = step.get("target").and_then(Json::str).unwrap_or("");
            let id = match target {
                "window" | "document" => None,
                selector => match world.dom_select(selector) {
                    Some(id) => Some(id),
                    None => {
                        out.push(format!("missing: {selector}"));
                        continue;
                    }
                },
            };
            let init = step.get("init").map(json::stringify).unwrap_or_else(|| "{}".into());
            let target = id.map_or_else(|| "null".to_string(), |i| i.to_string());
            world.call("__lily_event", &format!("{{\"type\":{},\"target\":{target},\"init\":{init}}}", json::quote(kind))).unwrap();
        } else if let Some(m) = step.get("message") {
            let (c, p) = (m.array()[0].str().unwrap_or(""), m.array()[1].str().unwrap_or(""));
            let plugin = format!("[[\"electron\",[{{\"t\":\"send\",\"ch\":{},\"a\":[{}]}}]]]", json::quote(c), json::quote(p));
            world.call("__lily_plugin", &plugin).unwrap();
        } else if let Some(ms) = step.get("advance").and_then(Json::num) {
            let end = now + ms;
            for turn in 0.. {
                assert!(turn < 100_000, "the pumps never reach {end}: a timer stays due");
                let next: Option<f64> = world.call("__lily_next", "").unwrap().parse().ok();
                match next {
                    Some(due) if due <= end => {
                        world.call("__lily_pump", &format!("{due}")).unwrap();
                    }
                    _ => break,
                }
            }
            world.call("__lily_pump", &format!("{end}")).unwrap();
            now = end;
        } else if step.get("dump").is_some() {
            take(world, &mut out);
            out.push("dump:".into());
            let device = lilyframe_compiler::device::get();
            for line in world.dom_dump() {
                // (The root's platform attributes are the native host's, the device's: the web runner's DOM has none.)
                let line = line
                    .replace(&format!(" data-platform=\"{}\"", device.platform), "")
                    .replace(&format!(" data-form-factor=\"{}\"", device.form_factor), "");
                out.push(line);
            }
        }
        take(world, &mut out);
    }
    out
}

/// A dump's element line with its attributes in name order. The host reads the load's attributes from a JSON object
/// whose names it keeps sorted (json::Json), the web runner in the source's order; no std.dom member shows that order
/// (there is no `attributes` list), so the comparison leaves it out. Other lines are unchanged.
fn attributes_in_name_order(line: &str) -> String {
    let body = line.trim_start();
    let indent = &line[..line.len() - body.len()];
    let Some(inner) = body.strip_prefix('<').and_then(|b| b.strip_suffix('>')) else { return line.to_string() };
    let (tag, mut rest) = inner.split_once(' ').unwrap_or((inner, ""));
    let mut attrs = Vec::new();
    while let Some((name, after)) = rest.split_once("=\"") {
        let Some((value, next)) = after.split_once('"') else { return line.to_string() };
        attrs.push(format!("{}=\"{value}\"", name.trim()));
        rest = next;
    }
    attrs.sort();
    let mut out = format!("{indent}<{tag}");
    for a in attrs {
        out.push(' ');
        out.push_str(&a);
    }
    out.push('>');
    out
}

/// Runs a page script natively and compares what it printed with the web build's expected.txt, line for line.
fn same_as_the_web(lib: &Path, prefix: &str, page: &str, steps: &str, expected: &str) {
    let expected = expected.replace("\r\n", "\n");
    let mut world = FrogletWorld::open(lib, prefix).expect("the library loads");
    assert!(world.is_page_script(), "the library exports no page script");
    let out = run(&mut world, page, steps);
    let got = out.iter().map(|l| attributes_in_name_order(l)).collect::<Vec<_>>().join("\n") + "\n";
    let expected = expected.lines().map(attributes_in_name_order).collect::<Vec<_>>().join("\n") + "\n";
    if got != expected {
        let (g, e): (Vec<&str>, Vec<&str>) = (got.lines().collect(), expected.lines().collect());
        let at = g.iter().zip(&e).position(|(a, b)| a != b).unwrap_or(g.len().min(e.len()));
        if let Some(path) = std::env::var_os("LFH_FROGLET_DOM_OUT") {
            std::fs::write(path, &got).unwrap();
        }
        panic!(
            "the native host printed something else than the web build, from line {}:\nnative: {:?}\nweb:    {:?}",
            at + 1,
            g.get(at..(at + 5).min(g.len())),
            e.get(at..(at + 5).min(e.len()))
        );
    }
    let records = world.call("__lily_mutations", "").unwrap();
    assert!(json::parse(&records).is_some(), "the change records are JSON");
    eprintln!("{} lines, the same natively as on the web; {} bytes of change records", out.len(), records.len());
}

#[test]
fn the_todo_page_script_leaves_the_same_tree_natively_as_on_the_web() {
    let Some(lib) = library("todo") else {
        eprintln!("LFH_FROGLET_DOM_LIB and FROG_CLI not set: skipped");
        return;
    };
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = case("todo");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    same_as_the_web(&lib, "logic", &read("page.html"), &read("steps.json"), &read("expected.txt"));
}

/// Scalpel v3's window (native/unbound-electron/tools/scalpel-window/v3: scalpel.html, its logic scalpel.flet) given
/// the messages its main process sends for the running trees, a tree, a second pane and French (steps.json, made from
/// recorded views), natively and on the web build: the same tree at each dump. expected.txt is what the web build
/// printed on dom-run.mjs (the C# repository's Tests/Froglet.Js.Tests/Web/dom). Needs FROG_CLI (and FROG_CC).
#[test]
fn scalpel_v3_leaves_the_same_tree_natively_as_on_the_web() {
    let Some(frog) = std::env::var_os("FROG_CLI") else {
        eprintln!("FROG_CLI not set: skipped");
        return;
    };
    let v3 = Path::new(env!("CARGO_MANIFEST_DIR")).join("../unbound-electron/tools/scalpel-window/v3");
    let out = std::env::temp_dir().join(format!("lfh-froglet-dom-{}-scalpel-v3", std::process::id()));
    let cc = std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into());
    let status = Command::new(frog)
        .args(["build", "--lib", &v3.join("scalpel.flet").to_string_lossy(), "--shared", "-o", &out.to_string_lossy(), "--cc", &cc])
        .status()
        .expect("frog runs");
    assert!(status.success(), "frog build --lib failed");
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = case("scalpel-v3");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let page = std::fs::read_to_string(v3.join("scalpel.html")).unwrap();
    same_as_the_web(&out.join(format!("scalpel.{ext}")), "scalpel", &page, &read("steps.json"), &read("expected.txt"));
}

/// std.platform natively reads what the page's root says, and the root says the device the host was told: the build's
/// operating system and a desktop by default, android and mobile on a phone (FrogLight on Android sets the device before
/// its first page). The web build answers "web" and the browser's form instead, so this case runs natively only.
#[test]
fn std_platform_reads_the_device_the_host_marks_the_page_with() {
    use lilyframe_compiler::device::{self, Device};
    let Some(lib) = library("platform") else {
        eprintln!("LFH_FROGLET_DOM_LIB and FROG_CLI not set: skipped");
        return;
    };
    if std::env::var_os("LFH_FROGLET_DOM_LIB").is_some() {
        eprintln!("LFH_FROGLET_DOM_LIB names the todo library: skipped (FROG_CLI builds this case's own)");
        return;
    }
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let page = std::fs::read_to_string(case("platform").join("page.html")).unwrap();
    let before = device::get();
    let mut seen = Vec::new();
    for (platform, form, mobile) in [(before.platform, before.form_factor, false), ("android", "mobile", true), ("ios", "tablet", false)] {
        device::set(Device { platform, form_factor: form, touch: form != "desktop", ..before });
        let mut world = FrogletWorld::open(&lib, "logic").expect("the library loads");
        let out = run(&mut world, &page, "[]");
        seen.push(out.clone());
        assert_eq!(out, vec![format!("log: {platform} {form} {mobile}"), format!("log: {platform} {form}")], "the device {platform} {form}");
    }
    device::set(before);
    eprintln!("{seen:?}");
}
