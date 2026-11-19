# RustUiProbe

Opt-in console probe: a .NET 10 host loads a **trusted** local Rust library, sends five nested fixed-size nodes
in one batch, and prints their scene rectangles and packed colors. No drawing or native window is created.

From the repository root on macOS, with matching 64-bit Rust and .NET toolchains:

```sh
cargo build --manifest-path native/lillyframe-ui/Cargo.toml --offline --locked
dotnet run --project examples/RustUiProbe/RustUiProbe.csproj -p:UseAppHost=false -- \
  native/lillyframe-ui/target/debug/liblillyframe_ui.dylib
```

On Linux the expected filename is `liblillyframe_ui.so` instead (not verified here). The CLI resolves a
relative path before passing it to the binding, which takes an absolute path only. This is native code loaded
into the current process, **not** a sandbox.

## Opt-in microbenchmark

Use Release for both sides. The Rust version label names the compiler that built the library (passed by the
caller; not queried from the loaded module).

```sh
cargo build --manifest-path native/lillyframe-ui/Cargo.toml --release --offline --locked
dotnet run -c Release --project examples/RustUiProbe/RustUiProbe.csproj -p:UseAppHost=false -- \
  native/lillyframe-ui/target/release/liblillyframe_ui.dylib --benchmark 5000 "$(rustc --version)"
```

Each size is one wide row: one root plus zero or more direct leaves, on one thread. Input and output arrays
are reused. After 2,000 warm-up calls per size, the shown command runs 5,000 measured repetitions per size and
reports total and mean (µs), not a latency distribution. Each calculation is one native layout call by design.
Time includes Rust, interop and result checks. Rust allocates one scratch `Vec` per batch and copies verified
rectangles into the caller's buffer; allocation volume on the Rust side is **not measured** by the thread GC
counter. Shared-machine measurements are not performance guarantees.

See [the spike notes](../../docs/rust-ui-spike.md) for the subset, ABI, safety contract and test entry point.
