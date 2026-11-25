//! How deep a page can nest before a compile overflows a stack, and how long it takes: `depth_probe <elements> <stack KiB>
//! [kind]`, kind one of div (default), span, table, list, math, svg (groups in an inline svg), is (a selector of :is(
//! nested), media (@media rules nested), siblings and siblings-empty (that many divs side by side), custom (OPEN and CLOSE
//! from the environment). Compiles on a thread of
//! that stack, restyles to 400 px (restructuring), writes the records, and prints the times; an overflow aborts the
//! process. PARSE_ONLY=1 prints the parsed tree's depth instead; NO_STATES=1 compiles without states (the audit of
//! 2026-11-25, E5 and E7).
use lilyframe_compiler::compiler::{compile, CompileOptions};

fn page(n: usize, kind: &str) -> String {
    let (open, close) = match kind {
        "span" => ("<span>", "</span>"),
        "table" => ("<table><tr><td>", "</td></tr></table>"),
        "list" => ("<ul><li>", "</li></ul>"),
        "svg" => ("<g>", "</g>"),
        "math" => ("<mrow>", "</mrow>"),
        // OPEN and CLOSE from the environment (a page to bisect a cost with).
        "custom" => (std::env::var("OPEN").unwrap().leak() as &str, std::env::var("CLOSE").unwrap().leak() as &str),
        _ => ("<div>", "</div>"),
    };
    match kind {
        "svg" => format!("<!DOCTYPE html><body><svg width=\"10\" height=\"10\">{}<rect width=\"5\" height=\"5\"/>{}</svg>", open.repeat(n), close.repeat(n)),
        "math" => format!("<!DOCTYPE html><body><math>{}<mi>x</mi>{}</math>", open.repeat(n), close.repeat(n)),
        "siblings" => format!("<!DOCTYPE html><body>{}", "<div>x</div>".repeat(n)),
        "siblings-empty" => format!("<!DOCTYPE html><body>{}", "<div></div>".repeat(n)),
        "is" => format!("<!DOCTYPE html><style>{}a{} {{ color: red }}</style><body><a>x</a>", ":is(".repeat(n), ")".repeat(n)),
        "media" => format!("<!DOCTYPE html><style>{}a {{ color: red }}{}</style><body><a>x</a>", "@media all {".repeat(n), "}".repeat(n)),
        _ => format!("<!DOCTYPE html><style>@media (max-width: 500px) {{ div, span, td, li {{ padding-left: 1px; display: block }} }}</style><body>{}x{}", open.repeat(n), close.repeat(n)),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: usize = args[1].parse().unwrap();
    let stack_kib: usize = args[2].parse().unwrap();
    let kind = args.get(3).cloned().unwrap_or_else(|| "div".into());
    eprintln!(
        "sizes: Computed {} UiStyle {} Node {}",
        std::mem::size_of::<lilyframe_compiler::computed::Computed>(),
        std::mem::size_of::<lilyframe_compiler::ui::UiStyle>(),
        std::mem::size_of::<lilyframe_compiler::node::Node>()
    );
    let html = page(n, &kind);
    if std::env::var("PARSE_ONLY").is_ok() {
        println!("parsed depth {}", parsed_depth(&html));
        return;
    }
    let run = move || {
        let t = std::time::Instant::now();
        let mut p = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, states: std::env::var("NO_STATES").is_err(), ..CompileOptions::default() });
        let compiled = t.elapsed();
        // A restyle (a resize, its media queries and viewport units), restructuring as the live window does, then the
        // records a bundle carries.
        p.set_restructures(true);
        p.resize(400.0, 600.0);
        eprintln!("resized");
        let bytes = p.root.map_or(0, |root| lilyframe_compiler::record::node_section(&p.tree, root).len());
        println!("{kind} x{n} on {stack_kib} KiB: {} nodes in {compiled:?}, resized and written ({bytes} bytes) in {:?}, peak {} MB", p.tree.nodes.len(), t.elapsed(), peak_mb());
    };
    std::thread::Builder::new().stack_size(stack_kib << 10).spawn(run).unwrap().join().unwrap();
}

/// The process's peak working set so far, in MB (0 where it is not known).
#[cfg(windows)]
fn peak_mb() -> usize {
    #[repr(C)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        rest: [usize; 7],
    }
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, page_faults: 0, peak_working_set: 0, rest: [0; 7] };
    // SAFETY: c is a PROCESS_MEMORY_COUNTERS of the size it says.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    c.peak_working_set >> 20
}

#[cfg(not(windows))]
fn peak_mb() -> usize {
    0
}

/// The deepest element of a page as the parser builds it (html at 1).
#[allow(dead_code)]
fn parsed_depth(html: &str) -> usize {
    let dom = lilyframe_compiler::html::parse(html, false);
    let mut deepest = 0;
    let mut stack = vec![(lilyframe_compiler::html::DOCUMENT, 0usize)];
    while let Some((e, d)) = stack.pop() {
        deepest = deepest.max(d);
        for &c in &dom[e].children {
            stack.push((c, d + 1));
        }
    }
    deepest
}
