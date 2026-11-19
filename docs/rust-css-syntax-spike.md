# LillyFrame.UI: Rust CSS syntax preservation spike

[`native/lillyframe-css-syntax`](../native/lillyframe-css-syntax/README.md) is a standalone **internal Rust crate for this
experiment**, not a second UI runtime. It is not referenced by [`native/lillyframe-ui`](rust-ui-spike.md), the existing
fixed-box layout core, or by .NET. The dependency-free UI build/test scripts and ABI v1 remain unchanged. The eventual
home is the **same** LillyFrame.UI native library. Typed MOSS and [standard CSS browser pass-through](moss.md) are unchanged.

## What the index preserves

`parse_stylesheet(&str, asset: &str, Limits) -> Stylesheet` borrows both strings exactly, even when it cannot index the
source. The host supplies the asset identity (normally the original stylesheet path); the crate does not normalize or
check it. Source must already be UTF-8. Spans are absolute, half-open byte ranges in that source, not decoded token text
or UTF-16 offsets. The source, not the index, is the lossless representation. Gaps between records can contain comments,
whitespace, a leading UTF-8 BOM, top-level CDO/CDC (`<!--`/`-->`), or empty declaration statements. No serialization or
rewriting is performed.

- Top-level items are ordered qualified-rule envelopes, raw at-rule envelopes, or unparsed fragments. Rule spans include
  their scope delimiters and internal trivia; prelude and body spans exclude the braces/statement semicolon. At-rules have
  a separate raw keyword span, including `@` and any escapes. `@charset` is retained as a raw directive (not used for
  decoding); neither `@charset` nor `@import` placement or grammar is checked. Imports, URLs and unknown/plugin directives
  are not resolved, fetched, expanded, or rebased.
- Body indexing is deliberately selective. Rule-list bodies of `@layer`, `@media`, `@supports` and `@container` outside
  style rules receive nested envelope indexes. No condition or layer grammar is checked. Other at-rule bodies (e.g.
  `@keyframes`, `@font-face`, plugin or future at-rules) remain opaque. Qualified-rule bodies are inspected as declaration
  lists only when they have no direct `{…}` block token. Mixed nesting such as `a:hover { … }`, nested block at-rules,
  and bare brace blocks in custom values leave the **whole** style body opaque instead of guessing at ambiguities. Braces
  in strings/comments, and blocks inside functions or brackets, are not direct brace blocks.
- Declaration candidates in inspected bodies retain case, duplicates, fallback order, escaped names and raw values. A
  terminal top-level `!` + `important` token pair (comments/space permitted, ASCII case-insensitive after CSS escapes)
  is reported separately from the value span. This does not say `!important` is allowed for that property or in that
  context. The full declaration span includes its semicolon, if present, and retains trivia after the pair.
- Tailwind-generated CSS is treated exactly like other CSS. The test uses the repository's existing generated fixture;
  the implementation has no Tailwind class/property knowledge and does not compile Tailwind directives/packages.

**Every** result, even empty source, reports `NativeSemantics::Unsupported` with the diagnostic **“Standard CSS native
semantics are not yet implemented.”** An indexed rule is not a supported rule. There is no selector parsing/matching,
selector validity, cascade, specificity, CSS variables evaluation, property grammar or computed values, media evaluation,
layout, composition, or rendering. Future native support should be demonstrated rule by rule against browsers with explicit
unsupported diagnostics, and feed the existing FrogEngine renderer; this spike adds neither a renderer nor a WebView.

## Recovery and resource bounds

The pinned `cssparser` tokenizer drives a bounded lexical pass before `StyleSheetParser` / `RuleBodyParser` index the
boundaries. The lexical pass follows the same tokens even inside opaque bodies. It restarts at the byte after each block
opening token rather than allowing `cssparser` to skip that block using its recovery stack before the depth check. It
records bad string/URL tokens, backslashes that were tokenized as invalid escape delimiters, unmatched closers, and missing
EOF closers for blocks/functions, strings, comments and unquoted URLs. A recovered at-rule statement with no semicolon
also gets a diagnostic. These checks are deliberately narrower than a CSS validation pass. For example, invalid selector
lists, misplaced imports, bad property names and missing internal semicolons may not be diagnosed. `Indexed` only says
that candidate spans were enumerated; no absence of diagnostics implies validity.

The high-level parser uses CSS Syntax recovery where possible (e.g. a bad declaration can end at its semicolon). Isolated
closers and rule-list semicolons at item start become separate unparsed fragments, instead of being skipped/folded into a
later prelude. To avoid `StyleSheetParser`'s initial `@charset` skip, the same raw at-rule callbacks are used through
`RuleBodyParser` for `@charset`. An unclosed block or comment can still consume everything up to EOF; later rule-looking
text inside it is **not** independently identified by guessing. There is no claim of matching a browser's CSSOM or error
recovery in every case. Diagnostic spans locate a token, recovered fragment, or budget stop in `Stylesheet.source`, with
`Stylesheet.asset` supplying provenance. These experimental diagnostic kinds are not registered LillyFrame `LF` codes.

| Hard cap (also the default) | Value | Effect |
|---|---:|---|
| Source length | 1 MiB | Return the untouched source and a stop before tokenization. |
| Simultaneously open simple blocks/functions | 32 | Fixed-size stack, including inside opaque bodies. Atomic unquoted URL tokens do not open a block. Abort lexical preflight before high-level parsing on excess depth. |
| Rules and unparsed fragments | 16,384 | Shared across indexed levels; stop before storing the next record. |
| Declaration candidates | 65,536 | Shared across indexed levels; stop before storing the next declaration. |
| Diagnostics | 128 | Keep an initial bounded list, including the mandatory native diagnostic. `diagnostics_omitted` signals truncation. |

Limits can be lowered; a zero diagnostic limit is clamped to one for the mandatory diagnostic. `stopped` reports a size,
structure, or record cutoff independently of diagnostic truncation. A record cutoff returns a prefix; enclosing indexed
bodies are marked `Partial`, and all raw source remains accessible. Counts cover only records, not guessed rules in opaque
text. The implementation borrows the source and asset, keeps no line table, and checks count limits before appending or
recursing on a new record. One candidate can be scanned to determine its kind and stop span. `cssparser` may allocate
transient decoded token storage within the byte cap; no claim of allocation-free parsing or recovery from system OOM.
Ancestor scans may reread a nested body; the nesting cap bounds the number of such passes per byte.

## Offline build and dependency audit

The commands and cache setup are in the [crate README](../native/lillyframe-css-syntax/README.md). Local `cargo metadata
--offline --locked --format-version 1` resolved the graph below from the existing `$CARGO_HOME/registry` (default
`$HOME/.cargo/registry`), without fetching. `cssparser` is exactly pinned to `=0.37.0`, default features are disabled, and
`Cargo.lock` records versions and checksums. There were no enabled dependency features or resolved build/dev dependencies.

| Crate | Resolved children | SPDX (from metadata) | License files in upstream crate archive |
|---|---|---|---|
| `lillyframe_css_syntax 0.1.0` | `cssparser` | `AGPL-3.0-only` | Repository root `LICENSE` |
| `cssparser 0.37.0` | `dtoa-short`, `itoa`, `smallvec` | `MPL-2.0` | `LICENSE` |
| `dtoa-short 0.3.5` | `dtoa` | `MPL-2.0` | `LICENSE` |
| `dtoa 1.0.11` | — | `MIT OR Apache-2.0` | `LICENSE-MIT`, `LICENSE-APACHE` |
| `itoa 1.0.18` | — | `MIT OR Apache-2.0` | `LICENSE-MIT`, `LICENSE-APACHE` |
| `smallvec 1.16.2` | — | `MIT OR Apache-2.0` | `LICENSE-MIT`, `LICENSE-APACHE` |

This records dependency notices for the experiment, not legal advice or a distribution license bundle. No upstream source
is vendored or modified, and no binary is distributed here. Before any linked distribution, capture the notices and
license text from the exact locked packages. For the two MPL crates, retain MPL source notices and plan for the recipients'
MPL-covered source availability and notification (including changes, if any). For the dual-licensed crates, record the
selected license and preserve its copyright and license/notice terms (e.g. copyright and permission notice if choosing
MIT; check Apache-2.0 redistribution terms and any applicable notices if choosing that option). Audit again if locking or
features change. Neither MPL crate is MIT-licensed by virtue of being linked with LillyFrame.

## Later integration: one bulk interface, no per-property interop

No C ABI or C# binding is shipped by this spike. Consider parsing a bounded UTF-8 input batch in the **existing** native
library, with an explicit ABI version, caller-owned or retained-context storage, and flat fixed-width records for rules,
declarations and diagnostics (asset ID, byte start/end, tags, parent index/ranges). Negotiate capacities and report exact
counts without partial buffer writes. Keep source ownership explicit: no borrowed managed pointers retained across a
call. Match returned offsets to the same asset revision. For C# strings and editor diagnostics, map the sorted byte
endpoints to UTF-16 code-unit offsets in one pass over the **identical** UTF-8 buffer, counting supplementary scalars as
two code units and preserving CRLF/BOM; reject inconsistent offsets instead of guessing. Profile allocations, batch size,
and warmed/cold costs before settling the ABI. Parsing here is not a substitute for conformance work on the native subset.
