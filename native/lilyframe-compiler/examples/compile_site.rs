//! Compiles a static site as LilyFrameDesktop does and compares its node records, and its states' (`STAT`, and
//! `MDIA` unpacked), with a C# bundle's.
//!
//! `cargo run --release --example compile_site -- <site folder> [--page index.html] [--size 1000x1000]
//!  [--oracle page.lfb] [--out nodes.bin] [--show N] [--resize WxH] [--restructure] [--no-states] [--like-csharp]`
//!
//! `--resize`: the page compiled at `--size`, then resized (its media queries and viewport units restyled in place, as
//! a window resized), against the page compiled at that size; with `--restructure`, the boxes the resize gives the
//! elements added and those gone taken out of the tree (`CompiledPage::set_restructures`, as the C# host's live window),
//! otherwise withdrawn and not added (as the bundle writer).
//!
//! `--like-csharp`: the output the C# writer does not have left out of the records at rest (FLAGS bit 32,
//! `no_pointer`), so that a page differs from the C# only by what the port does otherwise. Bit 64, `page_look`, is
//! written by both now (the C# LilyBundle's NodeFlags.PageLook): left out, it showed as a difference on every page
//! with an `appearance: none` checkbox (bs5-list-groups). Bit 32 still shows in the state sections, whose passes set it
//! again: the C# writes it nowhere yet.

use lilyframe_compiler::record::{node_section, prop};
use lilyframe_compiler::site::{compile_site, desktop_options, viewport_root};
use lilyframe_compiler::states::{state_sections, state_sections_offline, StateSections};
use lilyframe_compiler::ui::STYLE_FIELDS;
use std::time::Instant;

fn section<'a>(bundle: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    if bundle.len() < 16 || &bundle[..8] != b"LFBUNDLE" {
        return None;
    }
    let mut i = 16;
    while i + 16 <= bundle.len() {
        let name = &bundle[i..i + 4];
        let len = u64::from_le_bytes(bundle[i + 8..i + 16].try_into().unwrap()) as usize;
        let body = &bundle[i + 16..i + 16 + len];
        if name == tag {
            return Some(body);
        }
        if name == b"END\0" {
            break;
        }
        i += 16 + len;
    }
    None
}

/// A NODE section as its nodes: (parent, [(tag, bytes)]).
fn nodes(body: &[u8]) -> Vec<(i32, Vec<(u16, Vec<u8>)>)> {
    let count = i32::from_le_bytes(body[0..4].try_into().unwrap()) as usize;
    let mut at = 4;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let parent = i32::from_le_bytes(body[at..at + 4].try_into().unwrap());
        at += 4;
        let props = u16::from_le_bytes(body[at..at + 2].try_into().unwrap()) as usize;
        at += 2;
        let mut list = Vec::with_capacity(props);
        for _ in 0..props {
            let tag = u16::from_le_bytes(body[at..at + 2].try_into().unwrap());
            let len = i32::from_le_bytes(body[at + 2..at + 6].try_into().unwrap()) as usize;
            at += 6;
            list.push((tag, body[at..at + len].to_vec()));
            at += len;
        }
        out.push((parent, list));
    }
    out
}

fn prop_name(tag: u16) -> &'static str {
    match tag {
        prop::STYLE => "style",
        prop::TEXT => "text",
        prop::TEXT_STYLE => "text style",
        prop::STRUT => "strut",
        prop::FLAGS => "flags",
        prop::CURSOR => "cursor",
        prop::FIELD => "field",
        prop::CONTROL => "control",
        prop::TAB_INDEX => "tab index",
        prop::OUTLINE => "outline",
        prop::GRID => "grid",
        prop::GRID_PLACEMENT => "grid placement",
        prop::BORDER_SIDES => "border sides",
        prop::CORNER_RADIUS => "corner radius",
        prop::IMAGE => "image",
        prop::BACKGROUND => "background",
        prop::RADII_PERCENT => "radii %",
        prop::HOVER => "hover",
        prop::PRESSED => "pressed",
        prop::COUNTER => "counter",
        prop::NAME => "name",
        prop::TAG => "tag",
        prop::LABEL => "label",
        prop::HREF => "href",
        prop::Z_INDEX => "z-index",
        prop::SELECTION => "selection",
        prop::MEDIA => "media",
        prop::NATURAL => "natural",
        prop::GAUGE => "gauge",
        prop::CHOICE => "choice",
        prop::IFRAME => "iframe",
        prop::RADIO => "radio",
        prop::LABEL_FOR => "label for",
        prop::TRANSITIONS => "transitions",
        prop::ANIMATIONS => "animations",
        prop::ANIMATION_TRANSFORMS => "animation transforms",
        prop::TRANSFORM_SOURCE => "transform source",
        prop::VISIBILITY => "visibility",
        prop::ANIMATION_VISIBILITY => "animation visibility",
        prop::ANIMATION_SHADOWS => "animation shadows",
        prop::SCROLL_SNAP => "scroll snap",
        prop::ANIMATION_CUSTOM => "animation custom properties",
        prop::ANIMATION_GAPS => "animation gaps",
        prop::ANIMATION_ALONG => "animation timelines",
        prop::GROUP_OPACITY => "group opacity",
        prop::FILTER => "filter",
        prop::BACKGROUND_CLIP => "background clip",
        prop::DECORATION_RGBA => "decoration rgba",
        prop::FILTER_STEPS => "filter steps",
        prop::MASK => "mask",
        prop::TEXT_SHADOW => "text shadow",
        prop::DECORATION_STYLE => "decoration style",
        44 => "clip path",
        45 => "backdrop",
        46 => "blend",
        47 => "text overflow",
        48 => "date input",
        prop::MATH => "math",
        _ => "?",
    }
}

fn field_at(offset: usize) -> &'static str {
    STYLE_FIELDS.iter().rev().find(|(_, at)| *at <= offset).map_or("?", |f| f.0)
}

fn text_of(props: &[(u16, Vec<u8>)], tag: u16) -> String {
    props.iter().find(|p| p.0 == tag).map(|p| String::from_utf8_lossy(&p.1).into_owned()).unwrap_or_default()
}

/// The command line.
struct Args {
    site: String,
    page: String,
    width: f64,
    height: f64,
    oracle: Option<String>,
    out: Option<String>,
    show: usize,
    resize: Option<(f64, f64)>,
    with_states: bool,
    /// --state-budget <steps>|unlimited: more matching for the state sections than a host gives (this tool is offline).
    state_budget: Option<Option<u64>>,
    like_csharp: bool,
    restructure: bool,
}

/// `WxH` as two numbers.
fn size_of(text: &str) -> (f64, f64) {
    let (w, h) = text.split_once('x').unwrap();
    (w.parse::<f64>().unwrap(), h.parse::<f64>().unwrap())
}

fn parse_args() -> Args {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut site = None;
    let mut a = Args {
        site: String::new(),
        page: "index.html".to_string(),
        width: 1000.0,
        height: 1000.0,
        oracle: None,
        out: None,
        show: 12,
        resize: None,
        with_states: true,
        state_budget: None,
        like_csharp: false,
        restructure: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--page" => {
                a.page = args[i + 1].clone();
                i += 1;
            }
            "--size" => {
                (a.width, a.height) = size_of(&args[i + 1]);
                i += 1;
            }
            "--oracle" => {
                a.oracle = Some(args[i + 1].clone());
                i += 1;
            }
            "--out" => {
                a.out = Some(args[i + 1].clone());
                i += 1;
            }
            "--show" => {
                a.show = args[i + 1].parse().unwrap();
                i += 1;
            }
            "--no-states" => a.with_states = false,
            "--state-budget" => {
                a.state_budget = Some(match args[i + 1].as_str() {
                    "unlimited" => None,
                    steps => Some(steps.replace('_', "").parse().expect("--state-budget <steps>|unlimited")),
                });
                i += 1;
            }
            "--like-csharp" => a.like_csharp = true,
            "--restructure" => a.restructure = true,
            "--resize" => {
                a.resize = Some(size_of(&args[i + 1]));
                i += 1;
            }
            other => site = Some(other.to_string()),
        }
        i += 1;
    }
    a.site = site.expect("a site folder");
    a
}

fn main() {
    let args = parse_args();
    let (site, page, width, height) = (&args.site, &args.page, args.width, args.height);
    let options = desktop_options(width, height);
    // Without the engine, no character a face lacks is drawn from a fallback font: every text the C# splits into runs
    // (fx-media-queries' " ▾", in Cambria Math as in Edge) is one text here, and the records differ for that alone.
    if options.font_fallback.is_none() && args.oracle.is_some() {
        eprintln!("warning: no per-character font fallback (set FROG_ENGINE to an Engine.dll, LilyFrameDesktop's): texts the C# splits into runs differ");
    }
    let clock = Instant::now();
    let mut compiled = compile_site(site, page, options).expect("the page");
    let elapsed = clock.elapsed();
    if args.like_csharp {
        for node in &mut compiled.tree.nodes {
            node.no_pointer = false;
        }
    }
    let Some(root) = viewport_root(&mut compiled) else {
        eprintln!("not compiled: {:?}", compiled.unsupported);
        std::process::exit(2);
    };
    let ours = node_section(&compiled.tree, root);
    println!("{site}: {} nodes in {:.1} ms, {} unsupported, {} warnings", i32::from_le_bytes(ours[0..4].try_into().unwrap()), elapsed.as_secs_f64() * 1000.0, compiled.unsupported.len(), compiled.warnings.len());
    if let Some(path) = &args.out {
        std::fs::write(path, &ours).unwrap();
    }
    let clock = Instant::now();
    let breaks = compiled.media_breaks(height, 200.0, 3840.0);
    println!("media breaks: {} in {:.1} ms", breaks.len(), clock.elapsed().as_secs_f64() * 1000.0);
    let states = states_of(&args, &mut compiled, root);
    // The page back at rest after its states: its records as compiled.
    if node_section(&compiled.tree, root) != ours {
        println!("  the page did not come back to rest after its states");
    }
    if let Some(size) = args.resize {
        check_resize(&args, &mut compiled, root, &ours, size);
    }
    let Some(oracle) = &args.oracle else { return };
    let bundle = std::fs::read(oracle).expect("the oracle bundle");
    compare_states(&states, &bundle, args.show);
    let theirs = section(&bundle, b"NODE").expect("a NODE section");
    if theirs == ours.as_slice() {
        println!("NODE identical to the C# bundle ({} bytes)", ours.len());
        return;
    }
    compare_nodes(&ours, theirs, args.show);
    for reason in compiled.unsupported.iter().take(10) {
        println!("  unsupported: {reason}");
    }
}

/// The page's state sections (none with --no-states), timed and reported.
fn states_of(args: &Args, compiled: &mut lilyframe_compiler::compiler::CompiledPage, root: lilyframe_compiler::node::NodeId) -> StateSections {
    let (width, height) = (args.width, args.height);
    let clock = Instant::now();
    let states = match (args.with_states, args.state_budget) {
        (false, _) => StateSections::default(),
        (true, None) => state_sections(compiled, root, width, height),
        (true, Some(budget)) => {
            println!("states: --state-budget {}", budget.map_or("unlimited".to_string(), |b| b.to_string()));
            state_sections_offline(compiled, root, width, height, budget)
        }
    };
    if let Some(why) = &states.refusal {
        println!("states: refused: {why}");
    }
    let states_time = clock.elapsed();
    if let Some(why) = &states.refusal {
        println!("states refused: {why}");
    }
    println!(
        "states: {} deltas, {} media ranges in {:.1} ms ({} unapplied)",
        states.deltas.len(),
        states.media.len(),
        states_time.as_secs_f64() * 1000.0,
        compiled.unapplied()
    );
    states
}

/// --resize: the page resized in place to `(w, h)` against the page compiled at that size, then resized back.
fn check_resize(args: &Args, compiled: &mut lilyframe_compiler::compiler::CompiledPage, root: lilyframe_compiler::node::NodeId, ours: &[u8], (w, h): (f64, f64)) {
    compiled.set_restructures(args.restructure);
    let clock = Instant::now();
    let (count, _) = compiled.resize(w, h);
    let elapsed = clock.elapsed();
    let resized = node_section(&compiled.tree, root);
    let mut direct = compile_site(&args.site, &args.page, desktop_options(w, h)).expect("the page");
    let direct_root = viewport_root(&mut direct).expect("compiled");
    let fresh = node_section(&direct.tree, direct_root);
    let (a, b) = (nodes(&resized), nodes(&fresh));
    let differing: Vec<usize> = (0..a.len().min(b.len())).filter(|&k| a[k] != b[k]).collect();
    println!(
        "resized to {w}x{h}: {count} nodes restyled in {:.1} ms; against the page compiled at that size: {} nodes here, {} there, {} differ ({} boxes a resize does not add or remove)",
        elapsed.as_secs_f64() * 1000.0,
        a.len(),
        b.len(),
        differing.len(),
        compiled.unapplied()
    );
    for line in lilyframe_compiler::record::describe_differences(&resized, &fresh, args.show) {
        println!("  {line}");
    }
    compiled.resize(args.width, args.height);
    if node_section(&compiled.tree, root) != ours {
        println!("  the page did not come back as compiled after resizing back");
    }
}

/// The NODE sections compared node by node, the first `show` differences described.
fn compare_nodes(ours: &[u8], theirs: &[u8], show: usize) {
    let (a, b) = (nodes(ours), nodes(theirs));
    println!("NODE differs: {} nodes here, {} in C#", a.len(), b.len());
    let mut shown = 0;
    let mut differing = 0;
    for k in 0..a.len().max(b.len()) {
        let (Some(x), Some(y)) = (a.get(k), b.get(k)) else {
            println!("  node {k}: only on one side");
            break;
        };
        if x == y {
            continue;
        }
        differing += 1;
        if shown >= show {
            continue;
        }
        shown += 1;
        describe_node(k, x, y);
    }
    println!("{differing} nodes differ");
}

/// How node `k` differs from the C#'s: its parent, its properties' tags, each property's value (a style's fields).
fn describe_node(k: usize, x: &(i32, Vec<(u16, Vec<u8>)>), y: &(i32, Vec<(u16, Vec<u8>)>)) {
    let name = format!("{} '{}'", text_of(&y.1, prop::NAME), text_of(&y.1, prop::TEXT).chars().take(30).collect::<String>());
    if x.0 != y.0 {
        println!("  node {k} {name}: parent {} here, {} in C#", x.0, y.0);
    }
    let tags: Vec<u16> = x.1.iter().map(|p| p.0).collect();
    let their_tags: Vec<u16> = y.1.iter().map(|p| p.0).collect();
    if tags != their_tags {
        println!("  node {k} {name}: props {:?} here, {:?} in C#", tags.iter().map(|&t| prop_name(t)).collect::<Vec<_>>(), their_tags.iter().map(|&t| prop_name(t)).collect::<Vec<_>>());
    }
    for (p, q) in x.1.iter().zip(y.1.iter()) {
        if p.0 != q.0 || p.1 == q.1 {
            continue;
        }
        if p.0 == prop::STYLE && p.1.len() == q.1.len() {
            println!("  node {k} {name}: style {}", style_differences(&p.1, &q.1));
        } else {
            println!("  node {k} {name}: {} {:?} here, {:?} in C#", prop_name(p.0), String::from_utf8_lossy(&p.1), String::from_utf8_lossy(&q.1));
        }
    }
}

/// The style fields two style records of one length differ in, each with both values.
fn style_differences(p: &[u8], q: &[u8]) -> String {
    let mut fields: Vec<&str> = Vec::new();
    for j in 0..p.len() {
        if p[j] != q[j] {
            let f = field_at(j);
            if !fields.contains(&f) {
                fields.push(f);
            }
        }
    }
    let detail: Vec<String> = fields
        .iter()
        .map(|f| {
            let at = STYLE_FIELDS.iter().position(|x| x.0 == *f).unwrap();
            let start = STYLE_FIELDS[at].1;
            let end = STYLE_FIELDS.get(at + 1).map_or(p.len(), |n| n.1);
            format!("{f} {:02x?} vs {:02x?}", &p[start..end], &q[start..end])
        })
        .collect();
    detail.join("; ")
}

/// A delta's entries: each node's place and record.
fn read_delta(body: &[u8], at: &mut usize) -> Vec<(i32, Vec<u8>)> {
    let i32_at = |at: usize| i32::from_le_bytes(body[at..at + 4].try_into().unwrap());
    let count = i32_at(*at) as usize;
    *at += 4;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let node = i32_at(*at);
        *at += 4;
        let start = *at;
        let props = u16::from_le_bytes(body[*at..*at + 2].try_into().unwrap()) as usize;
        *at += 2;
        for _ in 0..props {
            let len = i32_at(*at + 2) as usize;
            *at += 6 + len;
        }
        out.push((node, body[start..*at].to_vec()));
    }
    out
}

fn describe(name: &str, ours: &[(i32, Vec<u8>)], theirs: &[(i32, Vec<u8>)]) {
    let a: Vec<i32> = ours.iter().map(|e| e.0).collect();
    let b: Vec<i32> = theirs.iter().map(|e| e.0).collect();
    if a != b {
        println!("    {name}: nodes {a:?} here, {b:?} in C#");
        return;
    }
    for ((n, x), (_, y)) in ours.iter().zip(theirs) {
        if x != y {
            println!("    {name}: node {n}'s record differs ({} bytes here, {} in C#)", x.len(), y.len());
            for line in lilyframe_compiler::record::describe_differences(&[&[1, 0, 0, 0][..], &[255, 255, 255, 255], x].concat(), &[&[1, 0, 0, 0][..], &[255, 255, 255, 255], y].concat(), 4) {
                println!("      {line}");
            }
        }
    }
}

fn compare_states(ours: &StateSections, bundle: &[u8], show: usize) {
    match section(bundle, b"STAT") {
        None => println!("no STAT section in the C# bundle"),
        Some(theirs) if theirs == ours.stat().as_slice() => println!("STAT identical to the C# bundle ({} bytes)", theirs.len()),
        Some(theirs) => compare_stat(ours, theirs, show),
    }
    let Some(theirs) = section(bundle, b"MDIA") else {
        println!("no MDIA section in the C# bundle");
        return;
    };
    compare_media(ours, theirs, show);
}

/// A STAT section's deltas and its four maps (hover, active, focus-visible, focus) from state to delta.
#[allow(clippy::type_complexity)]
fn read_stat(theirs: &[u8]) -> (Vec<Vec<(i32, Vec<u8>)>>, Vec<Vec<i32>>) {
    let mut at = 0;
    let count = i32::from_le_bytes(theirs[0..4].try_into().unwrap()) as usize;
    at += 4;
    let deltas: Vec<Vec<(i32, Vec<u8>)>> = (0..count).map(|_| read_delta(theirs, &mut at)).collect();
    let mut maps = Vec::new();
    for _ in 0..4 {
        let n = i32::from_le_bytes(theirs[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        maps.push((0..n).map(|k| i32::from_le_bytes(theirs[at + 4 * k..at + 4 * k + 4].try_into().unwrap())).collect::<Vec<i32>>());
        at += 4 * n;
    }
    (deltas, maps)
}

/// The state deltas compared with a differing STAT section's, state by state, the first `show` differences described.
fn compare_stat(ours: &StateSections, theirs: &[u8], show: usize) {
    let (deltas, maps) = read_stat(theirs);
    println!("STAT differs: {} deltas here, {} in C#", ours.deltas.len(), deltas.len());
    let mine: Vec<Vec<(i32, Vec<u8>)>> = ours.deltas.iter().map(|d| read_delta(d, &mut 0)).collect();
    let mut shown = 0;
    for (name, map, theirs_map) in [("hover", &ours.hover, &maps[0]), ("active", &ours.active, &maps[1]), ("focus-visible", &ours.focus_visible, &maps[2]), ("focus", &ours.focus_hidden, &maps[3])] {
        if map.len() != theirs_map.len() {
            println!("  {name}: {} nodes here, {} in C#", map.len(), theirs_map.len());
            continue;
        }
        for (k, (&x, &y)) in map.iter().zip(theirs_map.iter()).enumerate() {
            let a = (x >= 0).then(|| &mine[x as usize]);
            let b = (y >= 0).then(|| &deltas[y as usize]);
            if a == b {
                continue;
            }
            shown += 1;
            if shown <= show {
                describe_state(&format!("{name} {k}"), a, b);
            }
        }
    }
    println!("  {shown} states differ");
}

/// How a state's delta here (`a`) differs from the C#'s (`b`), either of them none.
fn describe_state(name: &str, a: Option<&Vec<(i32, Vec<u8>)>>, b: Option<&Vec<(i32, Vec<u8>)>>) {
    match (a, b) {
        (Some(a), Some(b)) => describe(name, a, b),
        (None, Some(b)) => println!("    {name}: none here, {} nodes in C# {:?}", b.len(), b.iter().map(|e| e.0).collect::<Vec<_>>()),
        (Some(a), None) => println!("    {name}: {} nodes here {:?}, none in C#", a.len(), a.iter().map(|e| e.0).collect::<Vec<_>>()),
        _ => {}
    }
}

/// The media ranges compared with an MDIA section's (unpacked), the first `show` described.
fn compare_media(ours: &StateSections, theirs: &[u8], show: usize) {
    let count = i32::from_le_bytes(theirs[0..4].try_into().unwrap()) as usize;
    let mut at = 4;
    let mut ranges = Vec::new();
    for _ in 0..count {
        let from = f64::from_le_bytes(theirs[at..at + 8].try_into().unwrap());
        let to = f64::from_le_bytes(theirs[at + 8..at + 16].try_into().unwrap());
        let len = i32::from_le_bytes(theirs[at + 16..at + 20].try_into().unwrap()) as usize;
        // The C# bundle this compares with is the tool's own (trusted); MDIA does not say how large a delta unpacks.
        let delta = lilyframe_compiler::zlib::zlib(&theirs[at + 20..at + 20 + len], 256 << 20).expect("a zlib stream");
        ranges.push((from, to, delta));
        at += 20 + len;
    }
    if ranges == ours.media {
        println!("MDIA identical to the C# bundle unpacked ({} ranges)", ranges.len());
        return;
    }
    println!("MDIA differs: {} ranges here, {} in C#", ours.media.len(), ranges.len());
    for k in 0..ours.media.len().max(ranges.len()).min(show) {
        match (ours.media.get(k), ranges.get(k)) {
            (Some(a), Some(b)) if a == b => {}
            (Some(a), Some(b)) => {
                println!("  range {k}: {}-{} here, {}-{} in C#", a.0, a.1, b.0, b.1);
                if a.2 != b.2 {
                    describe(&format!("range {k}"), &read_delta(&a.2, &mut 0), &read_delta(&b.2, &mut 0));
                }
            }
            (a, b) => println!("  range {k}: {:?} here, {:?} in C#", a.map(|a| (a.0, a.1)), b.map(|b| (b.0, b.1))),
        }
    }
}
