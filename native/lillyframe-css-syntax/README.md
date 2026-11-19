# Experimental CSS syntax index for LillyFrame.UI

This internal Rust crate borrows a UTF-8 stylesheet and its asset identifier. It indexes raw rule envelopes and some
declaration candidates with half-open byte ranges, including duplicates and terminal `!important`. Original bytes,
including trivia and anything opaque, recovered, or unindexed, stay in the borrowed source. The result always reports
`NativeSemantics::Unsupported` and **“Standard CSS native semantics are not yet implemented.”**

```rust
use lillyframe_css_syntax::{Item, Limits, NativeSemantics, parse_stylesheet};

let css = "@import './base.css';\r\n.card { color: red; color: var(--ink) !important; }";
let sheet = parse_stylesheet(css, "assets/site.css", Limits::default());
assert_eq!(sheet.source, css);
assert_eq!(sheet.asset, "assets/site.css");
assert_eq!(sheet.native_semantics, NativeSemantics::Unsupported);
assert!(matches!(sheet.items[0], Item::Rule(_)));
assert_eq!(sheet.items[0].span().text(sheet.source), Some("@import './base.css';"));
```

This is not a CSS validator, browser, asset loader, Tailwind compiler, or native renderer. Do not use the index to
rewrite a stylesheet or to decide whether it can render. See the [design and licensing notes](../../docs/rust-css-syntax-spike.md)
for recovery behavior, limits, and the proposed bulk C# binding.

## Run locally

From the repository root, with an edition-2024 Rust toolchain and the locked crates already in Cargo's cache:

```sh
manifest=native/lillyframe-css-syntax/Cargo.toml
cargo metadata --manifest-path "$manifest" --offline --locked --format-version 1
cargo test --manifest-path "$manifest" --offline --locked
cargo fmt --manifest-path "$manifest" --check
cargo clippy --manifest-path "$manifest" --offline --locked --all-targets -- -D warnings
```

Tested with Cargo/rustc 1.98.1 on macOS arm64. `rustfmt` and `clippy` are optional toolchain components for their respective
checks. A fresh `CARGO_HOME` cannot resolve this crate offline. For an explicitly authorized cache setup, run
`cargo fetch --manifest-path "$manifest" --locked` in a connected environment before going offline, or provision the locked
registry index entries and crate archives in advance. Do not substitute versions, enable extra features, or delete the lock
to work around missing packages. The existing dependency-free `native/lillyframe-ui` and its scripts do not need this cache.
