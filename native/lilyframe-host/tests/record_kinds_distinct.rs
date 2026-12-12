//! Every kind of a bundle record has a number of its own, the same in the compiler that writes it (record.rs, `prop`)
//! and in the host that reads it (page.rs, which re-exports the compiler's `prop`). Two branches that each add a kind take the next free number, and a
//! merge of them keeps both without a conflict: lily/unbound-app-starts had ANIMATION_TRANSFORMS at 53 and
//! lily/scalpel-menu SCROLLBAR at 53. Rust compiles a `match` on two constants of one value with a warning only, so the
//! host read a box's bars as an animation's transformations, and every one of those after it went unread.

use std::collections::BTreeMap;

const COMPILER: &str = include_str!("../../lilyframe-compiler/src/record.rs");
const HOST: &str = include_str!("../src/page.rs");

/// The `pub const NAME: u16 = N;` lines of the file's `pub mod prop { … }` (to its closing brace at the line's start).
fn kinds(source: &str, file: &str) -> Vec<(String, u16)> {
    let start = source.find("pub mod prop {").unwrap_or_else(|| panic!("{file}: no `pub mod prop`"));
    let body = &source[start..];
    let end = body.find("\n}").unwrap_or_else(|| panic!("{file}: `pub mod prop` does not close"));
    body[..end]
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("pub const ")?;
            let (name, value) = rest.split_once(": u16 = ")?;
            Some((name.to_owned(), value.trim_end_matches(';').trim().parse().ok()?))
        })
        .collect()
}

fn no_number_twice(file: &str, kinds: &[(String, u16)]) {
    let mut by_number: BTreeMap<u16, Vec<&str>> = BTreeMap::new();
    for (name, number) in kinds {
        by_number.entry(*number).or_default().push(name);
    }
    let shared: Vec<_> = by_number.iter().filter(|(_, names)| names.len() > 1).collect();
    assert!(shared.is_empty(), "{file}: record kinds sharing a number: {shared:?}");
}

#[test]
fn the_compilers_record_kinds_have_numbers_of_their_own() {
    let compiler = kinds(COMPILER, "record.rs");
    assert!(compiler.len() > 40, "record.rs: only {} kinds read", compiler.len());
    no_number_twice("record.rs", &compiler);
}

/// The host reads the bundle by the compiler's own `record::prop` (page.rs re-exports it since e25a74ff): one list of
/// numbers, so the host cannot read a kind by another number than the one it was written with. A `mod prop` of the
/// host's own again would bring back the two lists this file used to compare.
#[test]
fn the_host_reads_the_kinds_by_the_compilers_own_list() {
    assert!(HOST.contains("pub use lilyframe_compiler::record::prop;"), "page.rs: no longer reads `lilyframe_compiler::record::prop`");
    assert!(!HOST.contains("mod prop {"), "page.rs: a `mod prop` of its own next to the compiler's");
}
