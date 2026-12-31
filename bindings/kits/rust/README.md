# LilyFrame for Rust

An HTML and CSS page inside your program, as pixels in memory or in a texture of your engine. For a Mac with Apple silicon, macOS 13
or later, Rust 1.88 or later; no other crate and no network. In this folder:

    cargo run

`src/main.rs` opens `counter.html`, answers its button and keeps its picture in `counter.bmp`. In your own project:
`lilyframe-embed = { path = "…/lilyframe-embed" }`; its libraries are in `lib`, for debug builds. Ship both beside your program.

The guide: https://github.com/Alexandre01Dev/LilyFrame/tree/main/bindings/rust. Licences: `LICENSE` (LilyFrame) and
`THIRD-PARTY-NOTICES.txt` (what the libraries hold of others).
