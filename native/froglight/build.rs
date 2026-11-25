// FrogLight's application manifest, embedded by the MSVC linker (froglight.manifest: the Segment Heap).
fn main() {
    println!("cargo:rerun-if-changed=froglight.manifest");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    // The main thread's stack: 64 MB (1 MB by default on Windows, 8 MB on macOS), where the page is compiled, its
    // scripts' changes compiled again and its tree walked: a safety net for a deep page (the compiler bounds its own
    // recursion, the core refuses a tree deeper than 128 levels).
    let gnu = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    if windows && msvc {
        println!("cargo:rustc-link-arg-bins=/STACK:67108864");
    } else if windows && gnu {
        println!("cargo:rustc-link-arg-bins=-Wl,--stack,67108864");
    } else if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bins=-Wl,-stack_size,0x4000000");
    }
    if windows && msvc {
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("froglight.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", manifest.display());
    }
}
