//! H1 of the security audit of 2026-11-25: no panic crosses the C ABI. A panic unwinding out of an `extern "C"`
//! function aborts the process ("panic in a function that cannot unwind", 0xC0000409): `lfh_view_animating`, outside
//! any `catch_unwind`, took the host down with all its views on a page's `setTimeout(f, 1e300)`. Every export of
//! `src/ffi.rs` (and of `src/ffi_inspect.rs`, Part 4) runs its work in `guard` (LFH_PANIC for a status, the empty value
//! otherwise), and the header declares exactly these: an export added without it, or merged from another branch
//! without it, fails here.

/// The exports of `src/ffi.rs` (`extern "C" fn lfh_…`), each with its body.
fn exports(source: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (at, mark) in source.match_indices("extern \"C\" fn lfh_") {
        let after = &source[at + mark.len() - 4..];
        let name: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        let open = at + source[at..].find('{').expect("a body");
        let mut depth = 0usize;
        let mut end = open;
        for (i, c) in source[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = open + i;
                        break;
                    }
                }
                _ => {}
            }
        }
        out.push((name, source[open..=end].to_string()));
    }
    out
}

/// The functions the header declares (`lfh_…(` at a declaration), not its types nor its callbacks' fields.
fn declared(header: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in header.lines() {
        let t = line.trim_start();
        if t.starts_with("/*") || t.starts_with('*') || t.starts_with('#') || t.starts_with("typedef") || line.starts_with(' ') {
            continue;
        }
        for (at, _) in t.match_indices("lfh_") {
            let name: String = t[at..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if t[at + name.len()..].starts_with('(') {
                out.push(name);
            }
        }
    }
    out
}

#[test]
fn every_export_of_the_c_abi_runs_its_work_where_a_panic_is_caught() {
    // The C ABI's exports, Part 4's (the inspector of a document the host draws) in a file of its own.
    let source = include_str!("../src/ffi.rs");
    let mut exported = exports(source);
    exported.extend(exports(include_str!("../src/ffi_inspect.rs")));
    assert!(exported.len() >= 17,"the exports were not found: {:?}", exported.iter().map(|e| &e.0).collect::<Vec<_>>());
    for (name, body) in &exported {
        assert!(body.contains("guard("), "{name} runs outside `guard`: a panic in it would abort the host's process");
    }
    // `guard` itself catches the unwind.
    assert!(source.contains("fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {\n    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)")
        || source.contains("fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {\r\n    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)"));
    let mut names: Vec<String> = exported.into_iter().map(|e| e.0).collect();
    let mut header = declared(include_str!("../include/lilyframe_host.h"));
    names.sort();
    header.sort();
    assert_eq!(names, header, "src/ffi.rs exports what the header declares, no more, no fewer");
}
