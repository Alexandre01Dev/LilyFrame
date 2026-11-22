# Taffy 0.15.0, vendored for the layout study

The `src/` of [Taffy](https://github.com/DioxusLabs/taffy) at commit 1abd8ee (version 0.15.0), unchanged, under its MIT
licence (`LICENSE`, which every copy keeps). Only `Cargo.toml` differs: it declares the features the study builds
(flexbox, block layout, content size), none of which needs another crate. Used by `native/lilyframe-ui` behind its
`taffy` feature; see `docs/taffy-layout-study.md`.
