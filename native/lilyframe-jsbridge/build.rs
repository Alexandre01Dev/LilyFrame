// The bridge's engine, chosen by a feature:
// - none (the default): quickjs-ng 0.18.0 (vendor/quickjs-ng, its release amalgamation, MIT), with LilyFrame's lazy
//   function bodies, and lilyjs.c (the C side of the bridge), compiled into a static library linked into the crate;
// - `bellard`: Fabrice Bellard's QuickJS (vendor/quickjs-bellard, its 2026-06-04 release, MIT) with the same lilyjs.c.
//   It needs GCC or clang (computed gotos, GNU extensions): on Windows, the x86_64-pc-windows-gnu target;
// - `v8`: V8, the `v8` crate's prebuilt library; the bridge's side is Rust (src/v8world.rs), nothing compiled here.
// No quickjs-libc in either QuickJS: scripts get no file, network or process access.
fn main() {
    source_stamp();
    println!("cargo:rerun-if-changed=src/lilyjs.c");
    println!("cargo:rerun-if-changed=src/lilyjs.h");
    println!("cargo:rerun-if-changed=src/dombind.c");
    println!("cargo:rerun-if-changed=vendor/quickjs-ng/quickjs-amalgam.c");
    println!("cargo:rerun-if-changed=vendor/quickjs-ng/quickjs.h");
    println!("cargo:rerun-if-changed=vendor/quickjs-bellard/quickjs.c");
    println!("cargo:rerun-if-changed=vendor/quickjs-bellard/quickjs.h");
    let bellard = std::env::var_os("CARGO_FEATURE_BELLARD").is_some();
    let v8 = std::env::var_os("CARGO_FEATURE_V8").is_some();
    let jsc = std::env::var_os("CARGO_FEATURE_JSC").is_some();
    let hermes = std::env::var_os("CARGO_FEATURE_HERMES").is_some();
    if [bellard, v8, jsc, hermes].iter().filter(|&&f| f).count() > 1 {
        panic!("the features bellard, v8, jsc and hermes each choose the engine: take one");
    }
    // lfjs_quickjs: lilyjs.c is the engine's side (quickjs-ng or Bellard's), its bytecode and code cache with it.
    if !(v8 || jsc || hermes) {
        println!("cargo:rustc-cfg=lfjs_quickjs");
    }
    write_dom();
    let mut build = cc::Build::new();
    fingerprint(&build, bellard, v8 || jsc || hermes);
    if jsc {
        link_jsc();
        return;
    }
    if hermes {
        link_hermes();
        return;
    }
    if v8 {
        // The node runtime's native addons bind their `napi_*` to the process's images (src/node/napi.rs): the
        // examples' executables export them (and keep them, which -dead_strip would not).
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
            println!("cargo:rustc-link-arg-examples=-Wl,-export_dynamic");
        } else if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
            println!("cargo:rustc-link-arg-examples=-rdynamic");
        }
        return;
    }
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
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
        .warnings(false);
    // cc maps Cargo's size levels to /O1, -Os or -Oz for the target compiler.
    // Keep the existing QuickJS optimisation for debug and speed-oriented builds.
    if !matches!(std::env::var("OPT_LEVEL").as_deref(), Ok("s" | "z")) {
        build.opt_level(2);
    }
    if build.get_compiler().is_like_msvc() {
        // C11 atomics, as quickjs-ng needs them from MSVC; the source as UTF-8.
        build.flag("/std:c11").flag("/experimental:c11atomics").flag("/utf-8").define("_CRT_SECURE_NO_WARNINGS", None);
    } else {
        build.flag("-std=gnu11").define("_GNU_SOURCE", None);
    }
    build.compile("lilyjs");
    if target != "windows" {
        println!("cargo:rustc-link-lib=m");
        // Bionic keeps pthreads in libc: Android has no libpthread.
        if target != "macos" && target != "android" {
            println!("cargo:rustc-link-lib=pthread");
        }
    } else if bellard {
        // Bellard's QuickJS takes its threads (Atomics.wait) from winpthreads.
        println!("cargo:rustc-link-lib=pthread");
    }
}

/// JavaScriptCore as WebKit's Windows port (WinCairo) builds it: JavaScriptCore.dll, whose exports have its C API
/// (JavaScript.h) and VM::drainMicrotasks, with ICU's DLLs beside it. LFJS_JSC_DIR/lib holds an import library made
/// from its exports (lib /def). The DLL is delay-loaded: jscworld.rs loads it first from beside the bridge (or from
/// LFJS_JSC_BIN), so that it and ICU are found wherever the host runs from.
fn link_jsc() {
    println!("cargo:rerun-if-env-changed=LFJS_JSC_DIR");
    let dir = std::env::var("LFJS_JSC_DIR").expect("the feature jsc needs LFJS_JSC_DIR: lib/JavaScriptCore.lib, an import library of WebKit's JavaScriptCore.dll");
    println!("cargo:rustc-link-search=native={dir}/lib");
    println!("cargo:rustc-link-lib=dylib=JavaScriptCore");
    println!("cargo:rustc-link-lib=dylib=delayimp");
    println!("cargo:rustc-cdylib-link-arg=/DELAYLOAD:JavaScriptCore.dll");
}

/// Static Hermes's C ABI (API/hermes_abi) and its VM, from a CMake build of the static_h branch (LFJS_HERMES_BUILD).
fn link_hermes() {
    println!("cargo:rerun-if-env-changed=LFJS_HERMES_BUILD");
    let dir = std::env::var("LFJS_HERMES_BUILD").expect("the feature hermes needs LFJS_HERMES_BUILD, a CMake build of Hermes's static_h");
    for sub in ["API/hermes_abi", "lib", "jsi", "external/boost/boost_1_86_0/libs/context"] {
        println!("cargo:rustc-link-search=native={dir}/{sub}");
    }
    for lib in ["hermesabi", "hermesvm_a", "hermescompiler", "boost_context"] {
        println!("cargo:rustc-link-lib=static={lib}");
    }
    for lib in ["advapi32", "user32", "dbghelp", "psapi", "shlwapi", "winmm"] {
        println!("cargo:rustc-link-lib=dylib={lib}");
    }
}

/// LFJS_SOURCE_STAMP, the build stamp every engine's library carries (src/stamp.rs). It is the last commit that touched
/// this crate's folder or its HTML parser's (native/lilyframe-html), with `-dirty` after it when the folder had changes not committed. It is `unknown` without git
/// (a tarball, a package's build), outside a repository that tracks the folder, or on any error of git's: the build
/// never fails for it. unbound-electron warns when the bridge it runs on lacks commits of the checkout it runs from
/// (lib/bridge-check.cjs).
///
/// This runs again when HEAD moves (a commit, a checkout, a reset, a merge), so that a build after a commit is stamped
/// with it. It watches HEAD and its log in the git directory of this checkout, which for a worktree is
/// .git/worktrees/<name>/ (.git is a file there). A change of a source alone does not run it again: that would compile
/// QuickJS's C again at every edit. Whether the folder is dirty is read whenever it runs.
fn source_stamp() {
    let git = |args: &[&str]| -> Option<String> {
        // (--no-optional-locks: `status` refreshes no index, so a build never contends with a commit in progress.)
        let out = std::process::Command::new("git").arg("--no-optional-locks").args(args).output().ok()?;
        if !out.status.success() {
            return None;
        }
        String::from_utf8(out.stdout).ok().map(|s| s.trim().to_string())
    };
    let commit = git(&["log", "-1", "--format=%H", "--", ".", "../lilyframe-html"]).filter(|c| c.len() == 40 && c.bytes().all(|b| b.is_ascii_hexdigit()));
    let stamp = match commit {
        Some(c) => match git(&["status", "--porcelain", "--", ".", "../lilyframe-html"]) {
            Some(changes) if changes.is_empty() => c,
            Some(_) => format!("{c}-dirty"),
            None => "unknown".to_string(),
        },
        None => "unknown".to_string(),
    };
    println!("cargo:rustc-env=LFJS_SOURCE_STAMP={stamp}");
    // (Only paths that exist: cargo runs a build script whose watched path is missing at every build.)
    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        for file in ["HEAD", "logs/HEAD"] {
            let path = std::path::Path::new(&dir).join(file);
            if path.is_file() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
}

/// LFJS_BUILD_FINGERPRINT, which the code cache seals its files for (src/code_cache.rs): FNV-1a over the engine's
/// sources as compiled here (QuickJS's and lilyjs.c, dombind.c: what decides the bytecode's layout) and how they are
/// compiled (the target, the profile, the features, the C compiler and its version, CFLAGS, rustc's version). Another
/// build that may read bytecode otherwise does not read this one's cache files.
fn fingerprint(build: &cc::Build, bellard: bool, v8: bool) {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes.iter().chain(b"\0") {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    // (build.rs itself: its defines and flags make the bytecode as much as the sources do.)
    let mut files = vec!["build.rs", "src/lilyjs.c", "src/lilyjs.h", "src/dombind.c"];
    if bellard {
        files.extend(["vendor/quickjs-bellard/quickjs.c", "vendor/quickjs-bellard/quickjs.h", "vendor/quickjs-bellard/VERSION"]);
    } else if !v8 {
        files.extend(["vendor/quickjs-ng/quickjs-amalgam.c", "vendor/quickjs-ng/quickjs.h"]);
    }
    if !v8 {
        for f in files {
            feed(f.as_bytes());
            feed(&std::fs::read(f).unwrap_or_default());
        }
    }
    // What cc reads besides CFLAGS and CC: their forms for this target (CFLAGS_<target>, with dashes or underscores)
    // and for target or host builds.
    let target = std::env::var("TARGET").unwrap_or_default();
    let mut variables: Vec<String> = ["TARGET", "PROFILE", "OPT_LEVEL", "CFLAGS", "CC", "TARGET_CFLAGS", "TARGET_CC", "CARGO_CFG_TARGET_FEATURE"]
        .iter()
        .map(|v| v.to_string())
        .collect();
    for base in ["CFLAGS", "CC"] {
        variables.push(format!("{base}_{target}"));
        variables.push(format!("{base}_{}", target.replace('-', "_")));
    }
    for v in &variables {
        println!("cargo:rerun-if-env-changed={v}");
        feed(v.as_bytes());
        feed(std::env::var(v).unwrap_or_default().as_bytes());
    }
    let mut features: Vec<String> = std::env::vars().map(|(k, _)| k).filter(|k| k.starts_with("CARGO_FEATURE_")).collect();
    features.sort();
    feed(features.join(",").as_bytes());
    let version = |program: &std::ffi::OsStr, arg: Option<&str>, env: &[(std::ffi::OsString, std::ffi::OsString)]| {
        let mut c = std::process::Command::new(program);
        c.envs(env.iter().map(|(k, v)| (k, v)));
        if let Some(a) = arg {
            c.arg(a);
        }
        c.output().map(|o| [o.stdout, o.stderr].concat()).unwrap_or_default().split(|&b| b == b'\n').next().map(<[u8]>::to_vec).unwrap_or_default()
    };
    if !v8 {
        let compiler = build.get_compiler();
        feed(compiler.path().as_os_str().to_string_lossy().as_bytes());
        // (cl prints its version when given nothing; gcc and clang with --version.)
        feed(&version(compiler.path().as_os_str(), if compiler.is_like_msvc() { None } else { Some("--version") }, compiler.env()));
    }
    feed(&version(&std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()), Some("-V"), &[]));
    println!("cargo:rustc-env=LFJS_BUILD_FINGERPRINT={h:016x}");
}


mod lighter {
    include!("src/lighter.rs");
}
include!("src/dom_source.rs");

/// The DOM's script as the library carries it: lighter, and packed for `compact-dom`.
fn write_dom() {
    println!("cargo:rerun-if-changed=src/dom_source.rs");
    println!("cargo:rerun-if-changed=src/lighter.rs");
    println!("cargo:rerun-if-changed=src/dom/js");
    println!("cargo:rerun-if-changed=../lilyframe-compiler/src/old_names.txt");
    let source = if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        dom_source!(true, "")
    } else {
        dom_source!(false, "")
    };
    // (Those of WebGL and of the media elements too: webgl.rs, media.rs.)
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    for file in ["webgl.js", "media.js"] {
        println!("cargo:rerun-if-changed=src/{file}");
        std::fs::write(out.join(file), lighter::lighter(&std::fs::read_to_string(format!("src/{file}")).expect(file))).expect(file);
    }
    let source = lighter::lighter(source);
    // (Its zero at the end: the engines in C read up to it.)
    assert!(source.ends_with('\0'));
    std::fs::write(out.join("dom.js"), &source).expect("write the DOM's script");
    #[cfg(feature = "compact-dom")]
    pack_dom(&source, &out);
}

#[cfg(feature = "compact-dom")]
fn pack_dom(source: &str, out: &std::path::Path) {
    let packed = miniz_oxide::deflate::compress_to_vec(source.as_bytes(), 10);
    std::fs::write(out.join("dom.len"), source.len().to_string()).expect("write DOM length");
    // unbound-electron/lib/bridge-check.cjs reads the actual script without loading the library.
    assert!(packed.len() <= 8 << 20 && source.len() <= 8 << 20, "DOM exceeds the bridge check's limit");
    let mut block = b"LFJS_DOM_v1\0".to_vec();
    block.extend_from_slice(&(packed.len() as u32).to_le_bytes());
    block.extend_from_slice(&(source.len() as u32).to_le_bytes());
    block.extend_from_slice(&packed);
    std::fs::write(out.join("dom.deflate"), block).expect("write compressed DOM");
}
