//! A page script (std.dom) run natively against its web build: the same logic.flet, page and steps as the C# repository's
//! Tests/Froglet.Js.Tests/Web/dom/<case>/ (copied under tests/froglet_dom/), whose expected.txt is what the web build
//! printed on its small DOM for Node (dom-run.mjs); the native host must print the same, line for line: the console's
//! lines, the messages sent, and the page's tree at each dump (mini-dom.mjs's canonical form, `FrogletWorld::dom_dump`).
//!
//! The library: `LFH_FROGLET_DOM_LIB` (a logic.dll/.dylib/.so built from tests/froglet_dom/todo/logic.flet with
//! `frog build --lib`), else built with `FROG_CLI` (and `FROG_CC`, the C compiler). Skipped, and says so, without.

use lilyframe_host::froglet::FrogletWorld;
use lilyframe_host::froglet::dom::DETACHED_KEEP;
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
    let _ = ext;
    Some(shared_library(&out, "logic"))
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
        apply(world, step, &mut now, &mut out, &mut take);
        take(world, &mut out);
    }
    out
}

/// One step of a case: an event fired at its target, a message from the main process, the clock advanced (the timers
/// due run), or the page's tree dumped (into `out`, after what `take` adds of the transcript).
fn apply(world: &mut FrogletWorld, step: &Json, now: &mut f64, out: &mut Vec<String>, take: &mut dyn FnMut(&FrogletWorld, &mut Vec<String>)) {
    {
        if let Some(kind) = step.get("event").and_then(Json::str) {
            let target = step.get("target").and_then(Json::str).unwrap_or("");
            let id = match target {
                "window" | "document" => None,
                selector => match world.dom_select(selector) {
                    Some(id) => Some(id),
                    None => {
                        out.push(format!("missing: {selector}"));
                        return;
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
            let end = *now + ms;
            let mut dues = std::collections::VecDeque::new();
            for turn in 0.. {
                assert!(turn < 100_000, "the pumps never reach {end}: a timer stays due (the last pumps at {dues:?}; {}; {:?}; the last lines {:?})", world.debug_timers(), world.dom_counts(), world.transcript().iter().rev().take(6).collect::<Vec<_>>());
                let next: Option<f64> = world.call("__lily_next", "").unwrap().parse().ok();
                dues.push_back(next);
                if dues.len() > 4 {
                    dues.pop_front();
                }
                match next {
                    Some(due) if due <= end => {
                        world.call("__lily_pump", &format!("{due}")).unwrap();
                    }
                    _ => break,
                }
            }
            world.call("__lily_pump", &format!("{end}")).unwrap();
            *now = end;
        } else if step.get("back").is_some() {
            // The browser's Back: popstate is fired at the next pump, which comes at once.
            world.call("__lily_event", "{\"class\":\"history\",\"type\":\"back\"}").unwrap();
            world.call("__lily_pump", &format!("{now}")).unwrap();
        } else if step.get("dump").is_some() {
            take(world, out);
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
    }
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

/// The lines of a dump without the templates a .fletx build puts in the page (`<template id="fx-…">` and what they
/// hold) and without its script and link tags: the clone patterns and how the page is served, not what it shows. A native build's page holds its native entry's (scalpel.native.fletx)
/// and the web build's its own; what is shown from them is compared.
fn without_fletx_templates<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut kept = Vec::new();
    let mut skipping: Option<usize> = None;
    for line in lines {
        let indent = line.len() - line.trim_start().len();
        if let Some(depth) = skipping {
            if indent > depth {
                continue;
            }
            skipping = None;
        }
        if line.trim_start().starts_with("<template id=\"fx-") {
            skipping = Some(indent);
            continue;
        }
        // (How each page is served, the web's froglet-page.js or the native host: not what it shows.)
        if line.trim_start().starts_with("<script ") || line.trim_start().starts_with("<link ") {
            continue;
        }
        kept.push(line);
    }
    kept
}

/// Runs a page script natively and compares what it printed with the web build's expected.txt, line for line.
fn same_as_the_web(lib: &Path, prefix: &str, page: &str, steps: &str, expected: &str) {
    let expected = expected.replace("\r\n", "\n");
    let mut world = FrogletWorld::open(lib, prefix).expect("the library loads");
    assert!(world.is_page_script(), "the library exports no page script");
    let out = run(&mut world, page, steps);
    let got = without_fletx_templates(out.iter().map(|l| l.as_str())).iter().map(|l| attributes_in_name_order(l)).collect::<Vec<_>>().join("\n") + "\n";
    let expected = without_fletx_templates(expected.lines()).iter().map(|l| attributes_in_name_order(l)).collect::<Vec<_>>().join("\n") + "\n";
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

/// std.dom's session history: pushState, replaceState, location, and Back's popstate with the step's state, natively
/// as on the web build (the C# repository's Web/dom/history).
#[test]
fn the_history_page_script_moves_the_same_natively_as_on_the_web() {
    if std::env::var_os("LFH_FROGLET_DOM_LIB").is_some() {
        eprintln!("LFH_FROGLET_DOM_LIB names the todo library: skipped (FROG_CLI builds this case's own)");
        return;
    }
    let Some(lib) = library("history") else {
        eprintln!("FROG_CLI not set: skipped");
        return;
    };
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = case("history");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    same_as_the_web(&lib, "logic", &read("page.html"), &read("steps.json"), &read("expected.txt"));
}

/// dom.bind and dom.list (records, Json values, String items; adds, moves, re-renders, removals, a duplicate key),
/// dataset, text nodes, fragments and strings appended: natively as on the web build, dump for dump.
#[test]
fn the_bind_page_script_leaves_the_same_tree_natively_as_on_the_web() {
    if std::env::var_os("LFH_FROGLET_DOM_LIB").is_some() {
        eprintln!("LFH_FROGLET_DOM_LIB names the todo library: skipped (FROG_CLI builds this case's own)");
        return;
    }
    let Some(lib) = library("bind") else {
        eprintln!("FROG_CLI not set: skipped");
        return;
    };
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = case("bind");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    same_as_the_web(&lib, "logic", &read("page.html"), &read("steps.json"), &read("expected.txt"));
}

/// std.ui's Style (MOSS's functions, a record of style functions as lily.app's host is given, addStyle, removeStyle,
/// className): natively as on the web build. The C backend refused it before (FLETC1501, no representation for 'Style').
#[test]
fn the_styles_page_script_leaves_the_same_classes_natively_as_on_the_web() {
    if std::env::var_os("LFH_FROGLET_DOM_LIB").is_some() {
        eprintln!("LFH_FROGLET_DOM_LIB names the todo library: skipped (FROG_CLI builds this case's own)");
        return;
    }
    let Some(lib) = library("styles") else {
        eprintln!("FROG_CLI not set: skipped");
        return;
    };
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = case("styles");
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
    let site = std::env::temp_dir().join(format!("lfh-froglet-dom-{}-scalpel-v3", std::process::id()));
    let cc = PathBuf::from(std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into()));
    let (lib, page) = build_scalpel_v3(&frog, &site, &cc);
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = case("scalpel-v3");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    same_as_the_web(&lib, "scalpel", &page, &read("steps.json"), &read("expected.txt"));
}

/// A C compiler that is `cc` with -DFROGLET_TRACK_ALLOCATIONS: a library it builds counts its Froglet cells
/// (`<prefix>_debug_live_cells`).
fn counting_compiler(dir: &Path, cc: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    if cfg!(windows) {
        let path = dir.join("cc-counting.cmd");
        std::fs::write(&path, format!("@\"{cc}\" -DFROGLET_TRACK_ALLOCATIONS %*\r\n")).unwrap();
        path
    } else {
        let path = dir.join("cc-counting.sh");
        std::fs::write(&path, format!("#!/bin/sh\nexec '{cc}' -DFROGLET_TRACK_ALLOCATIONS \"$@\"\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }
}

/// Scalpel v3's panes moved many times (drags.json, made by mkdrags.cjs beside it from two recorded views: two panes,
/// then a cycle of pane 1 carried by its grip onto pane 2 and back, the divider dragged and shared evenly again, each
/// answered by the main process's tree, the views refreshed): neither the page script's runtime nor what its host keeps
/// for it grows with the moves. Counted after every cycle, the Froglet cells alive in the library (built with
/// -DFROGLET_TRACK_ALLOCATIONS: every setTimeout's closure stayed there until the host let it go with `_dom_forget`, 16
/// cells a cycle), the nodes in the page, listeners, the functions the host names, timers, events and change records:
/// their peak over the last 150 of 200 cycles is no more than over the 40 before. The nodes out of the page (about 18 a
/// cycle, the drop previews and the panes' old contents) do grow: the host keeps them for the logic up to
/// `DETACHED_KEEP` and then lets the oldest go (dom.rs's `bounds_hold`), so only that bound is checked
/// for them. Needs FROG_CLI (and FROG_CC).
#[test]
fn scalpel_v3_keeps_no_more_after_many_moves() {
    let Some(frog) = std::env::var_os("FROG_CLI") else {
        eprintln!("FROG_CLI not set: skipped");
        return;
    };
    let out = std::env::temp_dir().join(format!("lfh-froglet-dom-{}-scalpel-v3-moves", std::process::id()));
    let cc = counting_compiler(&out, &std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into()));
    let (lib, page) = build_scalpel_v3(&frog, &out.join("site"), &cc);
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let drags = json::parse(&std::fs::read_to_string(case("scalpel-v3").join("drags.json")).unwrap()).expect("drags.json");
    let mut world = FrogletWorld::open(&lib, "scalpel").expect("the library loads");
    assert!(world.debug_live_cells().is_some(), "the library counts its cells (-DFROGLET_TRACK_ALLOCATIONS)");
    world.call("__lily_load", &load_of(&page)).unwrap();
    world.call("__lily_run", "").unwrap();
    let views = drags.get("views").expect("views");
    let (mut now, mut seq) = (0.0f64, 0);
    let mut lines = Vec::new();
    let mut skip = |_: &FrogletWorld, _: &mut Vec<String>| {};
    let mut play = |world: &mut FrogletWorld, steps: &Json| {
        for step in steps.array() {
            // (A view refreshed: numbered on, as the main process does, or the page would take it for an old one.)
            if let Some(v) = step.get("view") {
                seq += 1;
                let (pane, name) = (v.array()[0].num().unwrap_or(1.0), v.array()[1].str().unwrap_or("trees"));
                let payload = format!("{{\"pane\":{pane},\"seq\":{seq},\"view\":{}}}", json::stringify(views.get(name).expect("view")));
                let message = json::parse(&format!("{{\"message\":[\"view\",{}]}}", json::quote(&payload))).unwrap();
                apply(world, &message, &mut now, &mut lines, &mut skip);
            } else {
                apply(world, step, &mut now, &mut lines, &mut skip);
            }
            // (The host takes the change records every frame.)
            world.call("__lily_mutations", "").unwrap();
            assert!(lines.iter().all(|l| !l.starts_with("missing:")), "a step's target is not on the page: {lines:?}");
            lines.clear();
        }
    };
    play(&mut world, drags.get("setup").expect("setup"));
    let counts = |world: &FrogletWorld| {
        let mut c = world.dom_counts();
        c.push(("froglet cells", world.debug_live_cells().unwrap_or(0) as usize));
        c
    };
    let mut seen: Vec<Vec<(&'static str, usize)>> = vec![counts(&world)];
    for _ in 0..200 {
        play(&mut world, drags.get("cycle").expect("cycle"));
        seen.push(counts(&world));
    }
    let sent = world.transcript().iter().filter(|l| l.contains("\"op\":\"place\"")).count();
    assert!(sent >= 64, "the moves reach the main process ({sent} places in the last lines)");
    let peak = |from: usize, to: usize, i: usize| seen[from..=to].iter().map(|c| c[i].1).max().unwrap();
    let mut grows = Vec::new();
    let page_nodes = seen[200].iter().find(|c| c.0 == "in the page").unwrap().1;
    for (i, &(name, _)) in seen[0].iter().enumerate() {
        let (at0, at10, at50, at200) = (seen[0][i].1, seen[10][i].1, seen[50][i].1, seen[200][i].1);
        let (before, after) = (peak(10, 50, i), peak(51, 200, i));
        eprintln!("{name:>18}: after 0 moves {at0}, 10: {at10}, 50: {at50}, 200: {at200}; peak 10-50 {before}, 51-200 {after}");
        if matches!(name, "nodes" | "detached") {
            assert!(after <= page_nodes + DETACHED_KEEP, "{name}: {after} past the page and DETACHED_KEEP");
        } else if after > before + before / 50 + 8 {
            grows.push(format!("{name}: peak {before} over cycles 10-50, {after} over 51-200"));
        }
    }
    assert!(grows.is_empty(), "still growing with the moves: {grows:?}");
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

/// What `frog build --lib <entry> --shared` wrote for the module `name` under `out`: `name.dll`, or `libname.so` /
/// `libname.dylib` as the C compilers of those systems name a library.
fn shared_library(out: &Path, name: &str) -> PathBuf {
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let plain = out.join(format!("{name}.{ext}"));
    if plain.exists() { plain } else { out.join(format!("lib{name}.{ext}")) }
}

/// The folder of Scalpel v4's project (`project.pad`, `src/`, `styles/`, `public/`, `tests/`).
fn scalpel_v4_project() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../unbound-electron/tools/scalpel-window/v4")
}

/// Copies the files of `from` that `keep` accepts (by their path relative to `from`) into `to`, sub-folders kept.
fn copy_tree(from: &Path, to: &Path, keep: &dyn Fn(&Path) -> bool) {
    fn walk(root: &Path, folder: &Path, to: &Path, keep: &dyn Fn(&Path) -> bool) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let relative = path.strip_prefix(root).unwrap().to_path_buf();
            if path.is_dir() {
                walk(root, &path, to, keep);
            } else if keep(&relative) {
                let target = to.join(&relative);
                std::fs::create_dir_all(target.parent().unwrap()).unwrap();
                std::fs::copy(&path, target).unwrap();
            }
        }
    }
    walk(from, from, to, keep);
}

/// Scalpel's window's manifest (its name, icons, and the Window Controls Overlay that makes FrogLight's app window
/// draw the page's own title bar) and its icons: v4's public files, copied into a site as v4's build copies them.
fn copy_scalpel_manifest(site: &Path) {
    copy_tree(&scalpel_v4_project().join("public"), site, &|_| true);
}

/// Scalpel v3's page (native/unbound-electron/tools/scalpel-window/v3: scalpel.html, scalpel.css and its script
/// scalpel.flet, written by hand) with the model and the main process it shares with v4 (v4's src/model,
/// src/platform…, imported as `platform.driver`, `model.view`; and v4's project.pad, which requests `system`, without
/// its folders, so that dotted paths resolve from the site) copied to `site` and built there, the library under
/// `site/.lily/froglet`. Answers the library and the page.
fn build_scalpel_v3(frog: &std::ffi::OsStr, site: &Path, cc: &Path) -> (PathBuf, String) {
    let window = Path::new(env!("CARGO_MANIFEST_DIR")).join("../unbound-electron/tools/scalpel-window");
    let v4 = scalpel_v4_project();
    std::fs::create_dir_all(site).unwrap();
    copy_tree(&v4.join("src"), site, &|path| path.components().count() > 1 && path.extension().is_some_and(|e| e == "flet"));
    let pad = std::fs::read_to_string(v4.join("project.pad")).unwrap();
    let pad: String = pad
        .lines()
        .filter(|line| !["sources", "site", "public"].iter().any(|key| line.trim_start().starts_with(&format!("{key} "))))
        .map(|line| format!("{line}\n"))
        .collect();
    std::fs::write(site.join("project.pad"), pad).unwrap();
    copy_tree(&window.join("v3"), site, &|path| {
        path.components().count() == 1 && path.extension().is_some_and(|e| e == "flet" || e == "html" || e == "css")
    });
    copy_scalpel_manifest(site);
    let out = site.join(".lily/froglet");
    let status = Command::new(frog)
        .args(["build", "--lib", &site.join("scalpel.flet").to_string_lossy(), "--shared", "--name", "scalpel", "-o", &out.to_string_lossy(), "--cc"])
        .arg(cc)
        .status()
        .expect("frog runs");
    assert!(status.success(), "frog build --lib failed for v3");
    (shared_library(&out, "scalpel"), std::fs::read_to_string(site.join("scalpel.html")).unwrap())
}

/// Scalpel v4's project (native/unbound-electron/tools/scalpel-window/v4: components in src/**.fletx, the look in
/// styles/scalpel.moss, no HTML and no CSS file; its project.pad, which requests `system` and names the folders)
/// copied to `folder` and built there with the one command its project.pad gives, which writes the whole site in
/// `folder/dist`: the page, its style sheet, the library under dist/.lily/froglet, the manifest and the icons.
/// Answers the library and the page.
fn build_scalpel_v4(frog: &std::ffi::OsStr, folder: &Path, cc: &Path) -> (PathBuf, String) {
    std::fs::create_dir_all(folder).unwrap();
    // (Only the sources: a site a previous build left in dist/ is not one.)
    copy_tree(&scalpel_v4_project(), folder, &|path| !path.starts_with("dist"));
    let status = Command::new(frog)
        .current_dir(folder)
        .args(["build", "--lib", "src/scalpel.fletx", "--shared", "--cc"])
        .arg(cc)
        .status()
        .expect("frog runs");
    assert!(status.success(), "frog build --lib failed");
    let site = folder.join("dist");
    let page = std::fs::read_to_string(site.join("scalpel.html")).expect("the build wrote the page in dist/");
    assert!(page.contains("<template id=\"fx-"), "the page holds the components' templates");
    assert!(site.join("scalpel.css").exists(), "the build wrote the style sheet of scalpel.moss");
    assert!(page.contains("href=\"scalpel.css\""), "the page links the style sheet");
    assert!(page.contains("<link rel=\"manifest\" href=\"manifest.json\">"), "the page links the app's manifest (its own title bar)");
    assert!(site.join("manifest.json").exists() && site.join("icons/scalpel-256.png").exists(), "the build copied public/");
    assert!(
        page.contains("<meta name=\"theme-color\" content=\"#1c1f26\" media=\"(prefers-color-scheme: dark)\">"),
        "the page carries the dark theme colour"
    );
    (shared_library(&site.join(".lily/froglet"), "scalpel"), page)
}

/// Scalpel v4 (components, state and MOSS styles compiled by frog; no hand-written HTML or CSS) given the messages
/// scalpel v3's test gives its page (the theme, the words, the panes, the running trees, a tree, French; steps.json is
/// made from v3's by mksteps.cjs beside it), natively and on the web build: the same tree at each dump. expected.txt
/// is what the web build printed on dom-run.mjs. Needs FROG_CLI built with LilyFrame's MOSS compiler (and FROG_CC).
#[test]
fn scalpel_v4_leaves_the_same_tree_natively_as_on_the_web() {
    let Some(frog) = std::env::var_os("FROG_CLI") else {
        eprintln!("FROG_CLI not set: skipped");
        return;
    };
    let site = std::env::temp_dir().join(format!("lfh-froglet-dom-{}-scalpel-v4", std::process::id()));
    let cc = PathBuf::from(std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into()));
    let (lib, page) = build_scalpel_v4(&frog, &site, &cc);
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = case("scalpel-v4");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    same_as_the_web(&lib, "scalpel", &page, &read("steps.json"), &read("expected.txt"));
}

/// Scalpel v4 alone, as FrogLight runs it with `--app --grant froglet-native --grant system`: no main process, no Node.
/// The page runs Scalpel's model itself (model.flet) and reads this machine through std.system: the running trees are
/// listed (this test's own process among them, Scalpel's own tree), the first opens on Enter and is sampled, the clock
/// ticks. Its settings go to a scratch folder. Prints how long each step took. Needs FROG_CLI (and FROG_CC).
#[test]
fn scalpel_v4_runs_alone_on_std_system() {
    let Some(frog) = std::env::var_os("FROG_CLI") else {
        eprintln!("FROG_CLI not set: skipped");
        return;
    };
    let site = std::env::temp_dir().join(format!("lfh-froglet-dom-{}-scalpel-v4-alone", std::process::id()));
    let cc = PathBuf::from(std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into()));
    let (lib, page) = build_scalpel_v4(&frog, &site, &cc);
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut world = FrogletWorld::open(&lib, "scalpel").expect("the library loads");
    let settings = site.join("settings");
    world.grant_system_with(lilyframe_host::froglet::process::SystemAccess::with(Some(settings.clone()), PathBuf::from("/proc")));
    let started = std::time::Instant::now();
    let steps = r#"[{"advance": 1500}, {"dump": true}]"#;
    let listed = run(&mut world, &page, steps);
    let first = started.elapsed();
    let failed = |l: &&String| l.starts_with("error") || l.contains("console.error") || l.contains("FLET");
    assert!(!listed.iter().any(|l| failed(&l)), "the page failed: {}", listed.iter().filter(failed).take(5).cloned().collect::<Vec<_>>().join("\n"));
    assert!(!listed.iter().any(|l| l.contains("message ready")), "the page waited for a main process: it was not given std.system");
    let items = listed.iter().filter(|l| l.contains("data-pick=")).count();
    assert!(items > 0, "no running tree is listed:\n{}", listed.iter().rev().take(40).cloned().collect::<Vec<_>>().join("\n"));
    // (Enter opens the selected tree; its sample is read on the next turn, the clock then ticks.)
    let mut now = 1500.0;
    let mut out = Vec::new();
    let mut seen = world.transcript().len();
    let mut take = |world: &FrogletWorld, out: &mut Vec<String>| {
        let lines = world.transcript();
        out.extend(lines[seen..].iter().cloned());
        seen = lines.len();
    };
    let opened = std::time::Instant::now();
    for step in json::parse(r#"[{"event": "keydown", "target": "body", "init": {"key": "Enter"}}, {"advance": 2500}, {"dump": true}]"#).unwrap().array() {
        apply(&mut world, step, &mut now, &mut out, &mut take);
    }
    let sampled = opened.elapsed();
    assert!(!out.iter().any(|l| failed(&l)), "the tree failed: {}", out.iter().filter(failed).take(5).cloned().collect::<Vec<_>>().join("\n"));
    let rows = out.iter().filter(|l| l.contains("data-id=")).count();
    assert!(rows > 0, "no tree is shown:\n{}", out.iter().rev().take(60).cloned().collect::<Vec<_>>().join("\n"));
    eprintln!("scalpel v4 alone: {items} running trees listed in {first:?} (build excluded), a tree of {rows} rows opened and sampled in {sampled:?}; {:?}", world.dom_counts());
    let _ = std::fs::remove_dir_all(&site);
}

/// Scalpel v4's panes moved as v3 moves them, alone on std.system: two panes side by side, pane 1 taken by its grip
/// and carried over the middle of pane 2 follows the pointer, shrunk, pane 2 already in pane 1's place and the drop
/// saying the two are swapped; let go, pane 1 is set down where it was carried, then given its place, which it grows
/// back into; the divider dragged moves the panes at once and keeps its share once let go. Needs FROG_CLI (and
/// FROG_CC).
#[test]
fn scalpel_v4_carries_a_pane_and_lands_it() {
    let Some(frog) = std::env::var_os("FROG_CLI") else {
        eprintln!("FROG_CLI not set: skipped");
        return;
    };
    let site = std::env::temp_dir().join(format!("lfh-froglet-dom-{}-scalpel-v4-moves", std::process::id()));
    let cc = PathBuf::from(std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into()));
    let (lib, page) = build_scalpel_v4(&frog, &site, &cc);
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut world = FrogletWorld::open(&lib, "scalpel").expect("the library loads");
    world.grant_system_with(lilyframe_host::froglet::process::SystemAccess::with(Some(site.join("settings")), PathBuf::from("/proc")));
    let mut all = run(&mut world, &page, r#"[{"advance": 1500}, {"event": "click", "target": "[data-split=\"row\"]", "init": {}}, {"advance": 400}]"#);
    let mut now = 1900.0;
    let mut seen = world.transcript().len();
    // (Each phase's steps, then the page dumped: the lines of that dump.)
    let mut phase = |world: &mut FrogletWorld, steps: &str, all: &mut Vec<String>| -> Vec<String> {
        let mut out = Vec::new();
        let mut take = |world: &FrogletWorld, out: &mut Vec<String>| {
            let lines = world.transcript();
            out.extend(lines[seen..].iter().cloned());
            seen = lines.len();
        };
        for step in json::parse(steps).unwrap().array() {
            apply(world, step, &mut now, &mut out, &mut take);
        }
        apply(world, &json::parse(r#"{"dump": true}"#).unwrap(), &mut now, &mut out, &mut take);
        all.extend(out.iter().cloned());
        let at = out.iter().rposition(|l| l == "dump:").unwrap_or(0);
        out.split_off(at)
    };
    let style = |dump: &[String], id: &str| -> String {
        let line = dump.iter().find(|l| l.contains(&format!("id=\"{id}\""))).unwrap_or_else(|| panic!("no {id}:\n{}", dump.join("\n")));
        line.split(" style=\"").nth(1).map_or(String::new(), |s| s.split('"').next().unwrap_or("").to_string())
    };
    let two = phase(&mut world, "[]", &mut all);
    assert!(style(&two, "z2").starts_with("left:calc(12px + 50%"), "two panes side by side: {}", style(&two, "z2"));
    let left = style(&two, "z1");

    // Taken by its grip, carried over the middle of pane 2.
    let carried = phase(
        &mut world,
        r#"[{"event": "pointerdown", "target": "[data-zgrip=\"1\"]", "init": {"clientX": 20, "clientY": 20, "button": 0}},
            {"event": "pointermove", "target": "body", "init": {"clientX": 26, "clientY": 24}},
            {"event": "pointermove", "target": "body", "init": {"clientX": 500, "clientY": 300}},
            {"event": "pointermove", "target": "body", "init": {"clientX": 960, "clientY": 400}}]"#,
        &mut all,
    );
    let held = style(&carried, "z1");
    assert!(held.contains("transform:translate(") && held.contains(") scale(0."), "pane 1 follows the pointer, shrunk: {held}");
    assert_eq!(style(&carried, "z2"), left, "pane 2 laid out where the swap puts it, in pane 1's place");
    assert!(style(&carried, "drop").starts_with("left:"), "the drop is where pane 1 would land");
    assert!(carried.iter().any(|l| l.contains("Swap the two panes")), "the drop says the two are swapped");

    // Let go: set down where it was carried, then growing into its place.
    let down = phase(&mut world, r#"[{"event": "pointerup", "target": "body", "init": {"clientX": 960, "clientY": 400, "button": 0}}]"#, &mut all);
    let set_down = style(&down, "z1");
    assert!(set_down.contains("transform-origin:0 0;transform:scale(0."), "set down where it was carried: {set_down}");
    let landed = phase(&mut world, r#"[{"advance": 100}]"#, &mut all);
    let placed = style(&landed, "z1");
    assert!(placed.starts_with("left:calc(12px + 50%") && !placed.contains("transform"), "pane 1 in pane 2's place: {placed}");
    assert_eq!(style(&landed, "z2"), left);
    assert!(!landed.iter().any(|l| l.contains("Swap the two panes")), "the drop gone");
    let after = phase(&mut world, r#"[{"advance": 400}]"#, &mut all);
    assert_eq!(style(&after, "z1"), placed, "and kept there");

    // The divider dragged: the panes follow at once; let go, they keep its share.
    let dragged = phase(
        &mut world,
        r#"[{"event": "pointerdown", "target": "[data-path=\"\"]", "init": {"clientX": 640, "clientY": 300, "button": 0}},
            {"event": "pointermove", "target": "body", "init": {"clientX": 900, "clientY": 300}}]"#,
        &mut all,
    );
    assert!(style(&dragged, "z2").contains("width:calc(70.6%"), "the left pane follows the divider: {}", style(&dragged, "z2"));
    let released = phase(&mut world, r#"[{"event": "pointerup", "target": "body", "init": {"clientX": 900, "clientY": 300, "button": 0}}, {"advance": 400}]"#, &mut all);
    assert!(style(&released, "z2").contains("width:calc(70.6%"), "its share kept: {}", style(&released, "z2"));

    let failed = |l: &&String| l.starts_with("error") || l.starts_with("missing:") || l.contains("console.error") || l.contains("FLET");
    assert!(!all.iter().any(|l| failed(&l)), "the page failed: {}", all.iter().filter(failed).take(5).cloned().collect::<Vec<_>>().join("\n"));
    let _ = std::fs::remove_dir_all(&site);
}

/// Scalpel v3 with no main process: granted std.system (FrogLight's `--app --grant system`), its page runs the
/// driver it shares with v4 (driver.flet: the model, the panes, the effects), which hands it each view as JSON as
/// main.cjs did. It lists this machine's running trees (its own among them), opens one on Enter and samples it, with
/// no Node and no `ready` message to a main process. Needs FROG_CLI (and FROG_CC).
#[test]
fn scalpel_v3_runs_alone_on_std_system() {
    let Some(frog) = std::env::var_os("FROG_CLI") else {
        eprintln!("FROG_CLI not set: skipped");
        return;
    };
    let site = std::env::temp_dir().join(format!("lfh-froglet-dom-{}-scalpel-v3-alone", std::process::id()));
    let cc = PathBuf::from(std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into()));
    let (lib, page) = build_scalpel_v3(&frog, &site, &cc);
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut world = FrogletWorld::open(&lib, "scalpel").expect("the library loads");
    let settings = site.join("settings");
    world.grant_system_with(lilyframe_host::froglet::process::SystemAccess::with(Some(settings.clone()), PathBuf::from("/proc")));
    let started = std::time::Instant::now();
    let listed = run(&mut world, &page, r#"[{"advance": 1500}, {"dump": true}]"#);
    let first = started.elapsed();
    let failed = |l: &&String| l.starts_with("error") || l.contains("console.error") || l.contains("FLET");
    assert!(!listed.iter().any(|l| failed(&l)), "the page failed: {}", listed.iter().filter(failed).take(5).cloned().collect::<Vec<_>>().join("\n"));
    assert!(!listed.iter().any(|l| l.contains("message ready")), "the page waited for a main process: it was not given std.system");
    let items = listed.iter().filter(|l| l.contains("data-pick=")).count();
    assert!(items > 0, "no running tree is listed:\n{}", listed.iter().rev().take(40).cloned().collect::<Vec<_>>().join("\n"));
    let mut now = 1500.0;
    let mut out = Vec::new();
    let mut seen = world.transcript().len();
    let mut take = |world: &FrogletWorld, out: &mut Vec<String>| {
        let lines = world.transcript();
        out.extend(lines[seen..].iter().cloned());
        seen = lines.len();
    };
    let opened = std::time::Instant::now();
    for step in json::parse(r#"[{"event": "keydown", "target": "body", "init": {"key": "Enter"}}, {"advance": 2500}, {"dump": true}]"#).unwrap().array() {
        apply(&mut world, step, &mut now, &mut out, &mut take);
    }
    let sampled = opened.elapsed();
    assert!(!out.iter().any(|l| failed(&l)), "the tree failed: {}", out.iter().filter(failed).take(5).cloned().collect::<Vec<_>>().join("\n"));
    let rows = out.iter().filter(|l| l.contains("data-id=")).count();
    assert!(rows > 0, "no tree is shown:\n{}", out.iter().rev().take(60).cloned().collect::<Vec<_>>().join("\n"));
    eprintln!("scalpel v3 alone: {items} running-tree lines listed in {first:?} (build excluded), a tree of {rows} rows opened and sampled in {sampled:?}; {:?}", world.dom_counts());
    let _ = std::fs::remove_dir_all(&site);
}

/// What scalpel v3 (a page, a style sheet and a script written by hand) and scalpel v4 (components) cost in this
/// host, on the same recorded messages: the library's size, the time from the library's load to the first view shown,
/// the time of the whole run, and what each keeps at the end and after 200 more samples of the same tree (nodes,
/// listeners, timers, Froglet cells). Printed, for the handover; the only assertions are that v4 does not grow with
/// the samples. No window is opened here: frames, pixels and the process's memory are FrogLight's to measure.
/// Needs FROG_CLI built with LilyFrame's MOSS compiler (and FROG_CC).
#[test]
fn scalpel_v4_against_v3_what_each_costs() {
    let Some(frog) = std::env::var_os("FROG_CLI") else {
        eprintln!("FROG_CLI not set: skipped");
        return;
    };
    let base = std::env::temp_dir().join(format!("lfh-froglet-dom-{}-scalpel-costs", std::process::id()));
    let cc = counting_compiler(&base, &std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into()));
    let (lib3, page3) = build_scalpel_v3(&frog, &base.join("v3"), &cc);
    let (lib4, page4) = build_scalpel_v4(&frog, &base.join("v4"), &cc);
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());

    let steps3 = std::fs::read_to_string(case("scalpel-v3").join("steps.json")).unwrap();
    let steps4 = std::fs::read_to_string(case("scalpel-v4").join("steps.json")).unwrap();
    // The last view of a tree in the recorded messages: sent again 200 times with its number going up, as a tree
    // sampled every second is.
    let recorded = json::parse(&steps4).expect("steps.json");
    let sample = recorded
        .array()
        .iter()
        .filter_map(|s| s.get("message"))
        .filter(|m| m.array()[0].str() == Some("view") && m.array()[1].str().is_some_and(|p| p.contains("\"screen\":\"tree\"")))
        .last()
        .map(|m| m.array()[1].str().unwrap().to_string())
        .expect("a tree's view among the steps");

    let mut report = Vec::new();
    for (name, lib, page, steps) in [("v3", lib3, page3, steps3), ("v4", lib4, page4, steps4)] {
        let size = std::fs::metadata(&lib).map(|m| m.len()).unwrap_or(0);
        let start = std::time::Instant::now();
        let mut world = FrogletWorld::open(&lib, "scalpel").expect("the library loads");
        world.call("__lily_load", &load_of(&page)).unwrap();
        world.call("__lily_run", "").unwrap();
        let (mut now, mut lines) = (0.0f64, Vec::new());
        let mut skip = |_: &FrogletWorld, _: &mut Vec<String>| {};
        let all = json::parse(&steps).expect("steps.json");
        let mut first_view = None;
        for step in all.array() {
            apply(&mut world, step, &mut now, &mut lines, &mut skip);
            world.call("__lily_mutations", "").unwrap();
            let is_view = step.get("message").is_some_and(|m| m.array()[0].str() == Some("view"));
            if is_view && first_view.is_none() {
                // (v4 applies its state at the next flush: the turn of the clock that follows counts in it.)
                apply(&mut world, &json::parse("{\"advance\":0}").unwrap(), &mut now, &mut lines, &mut skip);
                first_view = Some(start.elapsed());
            }
        }
        let whole = start.elapsed();
        let counts = |world: &FrogletWorld| {
            let mut c = world.dom_counts();
            c.push(("froglet cells", world.debug_live_cells().unwrap_or(0) as usize));
            c
        };
        let at_end = counts(&world);
        let again = std::time::Instant::now();
        let mut peaks: Vec<usize> = vec![0; at_end.len()];
        for seq in 0..200 {
            // (Numbered on, as the main process does, or the page would take the view for an old one.)
            let payload = sample.replacen("\"seq\":", &format!("\"seq\":{},\"was\":", 1000 + seq), 1);
            let message = json::parse(&format!("{{\"message\":[\"view\",{}]}}", json::quote(&payload))).unwrap();
            apply(&mut world, &message, &mut now, &mut lines, &mut skip);
            apply(&mut world, &json::parse("{\"advance\":0}").unwrap(), &mut now, &mut lines, &mut skip);
            world.call("__lily_mutations", "").unwrap();
            if seq >= 100 {
                for (i, c) in counts(&world).iter().enumerate() {
                    peaks[i] = peaks[i].max(c.1);
                }
            }
            lines.clear();
        }
        let samples = again.elapsed();
        let after = counts(&world);
        eprintln!(
            "scalpel {name}: library {size} bytes; first view after {:.2} ms; the recorded run {:.2} ms; 200 samples {:.2} ms ({:.1} us each)",
            first_view.unwrap_or(whole).as_secs_f64() * 1000.0,
            whole.as_secs_f64() * 1000.0,
            samples.as_secs_f64() * 1000.0,
            samples.as_secs_f64() * 1_000_000.0 / 200.0
        );
        for (i, &(what, at)) in at_end.iter().enumerate() {
            eprintln!("  {what:>18}: {at} after the recorded run, {} after 200 samples (peak of the last 100: {})", after[i].1, peaks[i]);
        }
        report.push((name, at_end, after));
    }
    // v4 keeps no more after 200 samples of the same tree than after the first hundred of them: what a sample makes
    // (effects, closures, nodes) is let go when the next one replaces it.
    let (_, at_end, after) = &report[1];
    for (i, &(what, end)) in at_end.iter().enumerate() {
        if matches!(what, "nodes" | "detached") {
            continue;
        }
        let now = after[i].1;
        assert!(now <= end + end / 10 + 64, "scalpel v4 grows with the samples: {what} was {end}, is {now} after 200 samples");
    }
}
