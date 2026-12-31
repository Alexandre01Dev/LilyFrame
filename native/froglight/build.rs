// FrogLight's application manifest, embedded by the MSVC linker (froglight.manifest: the Segment Heap).
fn main() {
    println!("cargo:rerun-if-changed=froglight.manifest");
    // The commit this FrogLight is built from, for the black box's reports (resume.md): read again after each commit
    // or checkout (the git folder's HEAD log changes then).
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    };
    if let Some(commit) = git(&["rev-parse", "--short=10", "HEAD"]) {
        let dirty = git(&["status", "--porcelain", "--untracked-files=no"]).is_some();
        println!("cargo:rustc-env=LILYFRAME_COMMIT={commit}{}", if dirty { "+" } else { "" });
        if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
            println!("cargo:rerun-if-changed={dir}/HEAD");
            println!("cargo:rerun-if-changed={dir}/logs/HEAD");
        }
    }
    if std::env::var_os("CARGO_FEATURE_STATIC_ENGINE").is_some() {
        link_engine();
    }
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

/// FrogEngine's archive (the feature `static-engine`) and what it uses of the system.
fn link_engine() {
    println!("cargo:rerun-if-env-changed=FROG_ENGINE_STATIC");
    assert_eq!(std::env::var("CARGO_CFG_TARGET_OS").as_deref(), Ok("macos"), "the feature static-engine is macOS's");
    let dir = std::env::var("FROG_ENGINE_STATIC")
        .expect("the feature static-engine needs FROG_ENGINE_STATIC, the folder of libfrogengine.a (FrogEngine-CPP with FROG_UI_ONLY, target frogengine-static)");
    println!("cargo:rerun-if-changed={dir}/libfrogengine.a");
    asks_what_it_has(&std::path::Path::new(&dir).join("libfrogengine.a"));
    println!("cargo:rustc-link-search=native={dir}");
    println!("cargo:rustc-link-lib=static=frogengine");
    for library in ["c++", "z"] {
        println!("cargo:rustc-link-lib={library}");
    }
    for framework in ["Cocoa", "QuartzCore", "Metal", "IOSurface", "OpenGL", "CoreText", "CoreGraphics", "IOKit", "CoreFoundation", "Foundation"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
    println!("cargo:rustc-link-arg-bins=-Wl,-weak_framework,MetalFX");
    // An executable exports the C functions linked into it, all of them kept then, unless told not to.
    println!("cargo:rustc-link-arg-bins=-Wl,-no_exported_symbols");
}

/// Refuses an archive that lacks a function FrogLight asks for (`src/engine_linked.rs`), by its name and with what to do: the
/// linker said it of the first one alone, among a page of its own words.
fn asks_what_it_has(archive: &std::path::Path) {
    println!("cargo:rerun-if-changed=src/engine_linked.rs");
    let engine = std::fs::read(archive).unwrap_or_else(|e| panic!("{}: {e}", archive.display()));
    let list = std::fs::read_to_string("src/engine_linked.rs").unwrap();
    let names = list.split_once("\nlinked! {").and_then(|(_, rest)| rest.split_once("\n}")).expect("the list of engine_linked.rs").0;
    // (Each name as the archive's table of symbols has it: `_name`, alone between two zeros. All of them, once.)
    let has: std::collections::HashSet<&[u8]> = engine.split(|&b| b == 0).filter(|name| name.first() == Some(&b'_')).collect();
    let lacks: Vec<&str> = names.split_whitespace().filter(|name| !has.contains([b"_", name.as_bytes()].concat().as_slice())).collect();
    assert!(
        lacks.is_empty(),
        "{} is too old for this FrogLight, or its list of exports is: it lacks {}. FrogEngine-CPP 3ae1d7e or later has them (cmake/FrogLight.def, cmake/FrogLight.macos.txt).",
        archive.display(),
        lacks.join(", ")
    );
}
