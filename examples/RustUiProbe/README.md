# RustUiProbe

Opt-in console probe: a .NET 10 host loads a **trusted** local Rust library, sends five nested fixed-size nodes
in one batch, and prints their scene rectangles and packed colors. No drawing or native window is created.

From the repository root on macOS, with matching 64-bit Rust and .NET 10 toolchains:

```sh
./scripts/run-rust-ui-probe.sh
```

The launcher uses `rustc -vV` to select the exact host triple, builds with `--locked --offline --target`, and
passes the resulting absolute path under `native/lillyframe-ui/target/<host>/debug/` to .NET. It does not
use inherited `CARGO_TARGET_DIR`, `CARGO_BUILD_TARGET`, or an old `target/debug` library. It selects `.dylib`
on macOS and `.so` on Linux (not verified on Linux). Use `--offline-nuget` for cached, local-only .NET restore.
This is native code loaded into the process, **not** a sandbox.

## Opt-in microbenchmark

The launcher uses Release for both sides and supplies the build compiler's version label (not queried from
the module).

```sh
./scripts/run-rust-ui-probe.sh --benchmark 5000
```

Each size is one wide row: one root plus zero or more direct leaves, on one thread. Input and output arrays
are reused. After 2,000 warm-up calls per size, the shown command runs 5,000 measured repetitions per size and
reports total and mean (µs), not a latency distribution. Each calculation is one native layout call by design.
Time includes Rust, interop and result checks. Rust allocates one scratch `Vec` per batch and copies verified
rectangles into the caller's buffer; allocation volume on the Rust side is **not measured** by the thread GC
counter. Shared-machine measurements are not performance guarantees.

See [the spike notes](../../docs/rust-ui-spike.md) for the subset, ABI, safety contract and test entry point.
