// The bridge's engine, chosen by a feature:
// - none (the default): quickjs-ng 0.18.0 (vendor/quickjs-ng, its release amalgamation, MIT), with LilyFrame's lazy
//   function bodies, and lilyjs.c (the C side of the bridge), compiled into a static library linked into the crate;
// - `bellard`: Fabrice Bellard's QuickJS (vendor/quickjs-bellard, its 2026-06-04 release, MIT) with the same lilyjs.c.
//   It needs GCC or clang (computed gotos, GNU extensions): on Windows, the x86_64-pc-windows-gnu target;
// - `v8`: V8, the `v8` crate's prebuilt library; the bridge's side is Rust (src/v8world.rs), nothing compiled here.
// No quickjs-libc in either QuickJS: scripts get no file, network or process access.
fn main() {
    println!("cargo:rerun-if-changed=src/lilyjs.c");
    println!("cargo:rerun-if-changed=src/lilyjs.h");
    println!("cargo:rerun-if-changed=src/dombind.c");
    println!("cargo:rerun-if-changed=vendor/quickjs-ng/quickjs-amalgam.c");
    println!("cargo:rerun-if-changed=vendor/quickjs-ng/quickjs.h");
    println!("cargo:rerun-if-changed=vendor/quickjs-bellard/quickjs.c");
    println!("cargo:rerun-if-changed=vendor/quickjs-bellard/quickjs.h");
    let bellard = std::env::var_os("CARGO_FEATURE_BELLARD").is_some();
    let v8 = std::env::var_os("CARGO_FEATURE_V8").is_some();
    if bellard && v8 {
        panic!("the features bellard and v8 each choose the engine: take one");
    }
    if v8 {
        return;
    }
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let mut build = cc::Build::new();
    if bellard {
        if build.get_compiler().is_like_msvc() {
            panic!("Bellard's QuickJS needs GCC or clang: on Windows, build for x86_64-pc-windows-gnu");
        }
        let version = std::fs::read_to_string("vendor/quickjs-bellard/VERSION").expect("vendor/quickjs-bellard/VERSION");
        for file in ["quickjs.c", "libregexp.c", "libunicode.c", "cutils.c", "dtoa.c"] {
            build.file(format!("vendor/quickjs-bellard/{file}"));
        }
        build
            .include("vendor/quickjs-bellard")
            .define("CONFIG_VERSION", format!("\"{}\"", version.trim()).as_str())
            .define("LILYJS_BELLARD", None);
        if target == "windows" {
            // snprintf as the C standard has it (MinGW's otherwise is msvcrt's)
            build.define("__USE_MINGW_ANSI_STDIO", None);
        }
    } else {
        build.file("vendor/quickjs-ng/quickjs-amalgam.c").include("vendor/quickjs-ng");
    }
    build
        .file("src/lilyjs.c")
        .file("src/dombind.c")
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
    if target != "windows" {
        println!("cargo:rustc-link-lib=m");
        if target != "macos" {
            println!("cargo:rustc-link-lib=pthread");
        }
    } else if bellard {
        // Bellard's QuickJS takes its threads (Atomics.wait) from winpthreads.
        println!("cargo:rustc-link-lib=pthread");
    }
}
