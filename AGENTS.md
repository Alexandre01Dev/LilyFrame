# Working on LilyFrame

An HTML, CSS and JavaScript page engine written in Rust (`native/`), reached through C ABIs. `src/` is the C# side:
the interface model, the MOSS style language and the static HTML emitter. `studio/` and `packages/` are written in Froglet.

- **Find your way**: [the map of the repository](docs/repository.md), [the architecture](docs/ARCHITECTURE.md),
  [the style](docs/STYLE.md) and [every document by subject](docs/README.md).
- **Rust**: each crate builds on its own, with its own `Cargo.lock`. Run `cargo test --release` in the crate you touch.
- **C#**: `bash scripts/check.sh`, or `VG_DEEP=1 bash scripts/check.sh` for the test projects too.
- **Documents**: every relative link resolves. `python3 scripts/check_doc_links.py` checks them.
- **Rules**: no new dependency without a reason written down, and no reference to a FrogEngine project.
- **Contributions**: the code takes no outside changes for now. [How to help](CONTRIBUTING.md) says what is welcome.
