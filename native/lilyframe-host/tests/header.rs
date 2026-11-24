//! The C header (`include/lilyframe_host.h`) compiled by the system's C compiler, warnings as errors, with the sizes
//! and offsets of ABI 2's structs checked against those the Rust side asserts (`src/ffi.rs`). Skipped when no `cc`.

#[test]
fn the_header_compiles_and_lays_out_as_the_rust_side() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = std::env::temp_dir().join(format!("lfh-abi-layout-{}", std::process::id()));
    let compiler = std::env::var("CC").unwrap_or_else(|_| "cc".into());
    let Ok(status) = std::process::Command::new(&compiler)
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-I"])
        .arg(root.join("include"))
        .arg(root.join("tests/c/abi_layout.c"))
        .arg("-o")
        .arg(&out)
        .status()
    else {
        eprintln!("no C compiler ({compiler}): skipped");
        return;
    };
    assert!(status.success(), "lilyframe_host.h did not compile, or a size or offset differs from the Rust side");
    let run = std::process::Command::new(&out).status().expect("the check runs");
    assert!(run.success(), "LFH_ABI_VERSION is not the Rust side's HOST_ABI_VERSION");
    assert_eq!(lilyframe_host::ffi::HOST_ABI_VERSION, 2);
    std::fs::remove_file(out).ok();
}
