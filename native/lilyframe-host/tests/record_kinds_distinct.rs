//! Every kind of a bundle record has a number of its own, the same in the compiler that writes it (record.rs, `prop`)
//! and in the host that reads it (page.rs, `prop`). Two branches that each add a kind take the next free number, and a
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

#[test]
fn the_hosts_record_kinds_have_numbers_of_their_own() {
    let host = kinds(HOST, "page.rs");
    assert!(host.len() > 40, "page.rs: only {} kinds read", host.len());
    no_number_twice("page.rs", &host);
}

#[test]
fn the_host_reads_each_kind_by_the_compilers_number() {
    let compiler: BTreeMap<_, _> = kinds(COMPILER, "record.rs").into_iter().collect();
    let differing: Vec<_> = kinds(HOST, "page.rs")
        .into_iter()
        .filter_map(|(name, number)| match compiler.get(&name) {
            Some(&written) if written != number => Some(format!("{name}: written as {written}, read as {number}")),
            _ => None,
        })
        .collect();
    assert!(differing.is_empty(), "{differing:?}");
}
