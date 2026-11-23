// quickjs-ng 0.18.0 (vendor/quickjs-ng, its release amalgamation, MIT) and lilyjs.c (the C side of the bridge),
// compiled into a static library linked into the crate. No quickjs-libc: scripts get no file, network or process access.
fn main() {
    println!("cargo:rerun-if-changed=src/lilyjs.c");
    println!("cargo:rerun-if-changed=src/lilyjs.h");
    println!("cargo:rerun-if-changed=src/dombind.c");
    println!("cargo:rerun-if-changed=vendor/quickjs-ng/quickjs-amalgam.c");
    println!("cargo:rerun-if-changed=vendor/quickjs-ng/quickjs.h");
    let mut build = cc::Build::new();
    build
        .file("vendor/quickjs-ng/quickjs-amalgam.c")
        .file("src/lilyjs.c")
        .file("src/dombind.c")
        .include("vendor/quickjs-ng")
        .define("LILYJS_STATIC", None)
        .define("NDEBUG", None)
        .opt_level(2)
        .warnings(false);
    if build.get_compiler().is_like_msvc() {
        // C11 atomics, as quickjs-ng needs them from MSVC; the source as UTF-8.
        build.flag("/std:c11").flag("/experimental:c11atomics").flag("/utf-8").define("_CRT_SECURE_NO_WARNINGS", None);
    } else {
        build.flag("-std=gnu11").define("_GNU_SOURCE", None);
    }
    build.compile("lilyjs");
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target != "windows" {
        println!("cargo:rustc-link-lib=m");
        if target != "macos" {
            println!("cargo:rustc-link-lib=pthread");
        }
    }
}
