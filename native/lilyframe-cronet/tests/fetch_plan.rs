//! `lfnet/fetch-sources.sh`, checked without the network: the plan it prints is the list the user approved (Chromium's
//! own hosts, the pins of Chrome stable's tag, the archives' sizes), docs/cronet.md names the same pins, and the script
//! refuses every place it must not write to before writing anything. Nothing here downloads: the only runs that could
//! are ones that pass every refusal, and no test makes one.

use std::path::{Path, PathBuf};
use std::process::Command;

const TAG: &str = "refs/tags/159.0.8154.34";

/// The vendored crates item 1 fetches: serde_json_lenient, cxx and their dependencies, as each crate's BUILD.gn under
/// third_party/rust names them at the tag (docs/cronet.md, "Sources").
const CRATES: [&str; 18] = [
    "cxx-v1", "cxxbridge-flags-v1", "cxxbridge-macro-v1", "equivalent-v1", "foldhash-v0_2", "hashbrown-v0_17",
    "indexmap-v2", "itoa-v1", "memchr-v2", "proc-macro2-v1", "quote-v1", "ryu-v1", "serde-v1", "serde_core-v1",
    "serde_derive-v1", "serde_json_lenient-v0_2", "syn-v3", "unicode-ident-v1",
];

/// The names DEPS's gclient_gn_args lists at the tag: gclient writes each into build/config/gclient_args.gni.
const GCLIENT_GN_ARGS: [&str; 17] = [
    "android_ndk_version", "build_with_chromium", "checkout_android", "checkout_android_prebuilts_build_tools",
    "checkout_clang_coverage_tools", "checkout_copybara", "checkout_fuchsia", "checkout_glic_e2e_tests",
    "checkout_ios_webkit", "checkout_mutter", "checkout_openxr", "checkout_src_internal", "checkout_src_internal_infra",
    "checkout_clusterfuzz_data", "cros_boards", "cros_boards_with_qemu_images", "generate_location_tags",
];

fn read(file: &str) -> String {
    std::fs::read_to_string(crate_dir().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// The `name = value` lines of a gn file, comments and blank lines left out.
fn assignments(source: &str) -> Vec<(String, String)> {
    source
        .lines()
        .map(|l| l.split('#').next().unwrap().trim())
        .filter_map(|l| l.split_once(" = "))
        .map(|(n, v)| (n.trim().to_string(), v.trim().to_string()))
        .collect()
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fetch_sources(args: &[&Path]) -> (bool, String, String) {
    let out = Command::new("/bin/bash").arg(crate_dir().join("lfnet/fetch-sources.sh")).args(args).output().unwrap();
    (out.status.success(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
}

fn is_commit(rev: &str) -> bool {
    rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[test]
fn the_plan_is_the_approved_list() {
    let root = Path::new("/nowhere/lfnet-159");
    let (ok, plan, err) = fetch_sources(&[Path::new("--plan"), root]);
    assert!(ok, "{err}");
    let steps: Vec<Vec<&str>> = plan.lines().map(|l| l.split(' ').collect()).collect();
    let git: Vec<&Vec<&str>> = steps.iter().filter(|s| s[0] == "git").collect();
    let files: Vec<&Vec<&str>> = steps.iter().filter(|s| s[0] == "file").collect();
    let sparse: Vec<&str> = steps.iter().filter(|s| s[0] == "sparse").map(|s| s[1]).collect();
    assert_eq!((git.len(), files.len()), (11, 4), "the 15 approved items:\n{plan}");
    assert_eq!(git.len() + files.len() + sparse.len(), steps.len(), "no other kind of step:\n{plan}");

    // Item 1: chromium/src at the tag, with the directories lfnet's BUILD.gn builds from.
    assert_eq!(git[0][1..], ["/nowhere/lfnet-159/src", "https://chromium.googlesource.com/chromium/src.git", TAG]);
    for dir in ["/base/", "/net/", "/url/", "/build/", "/chrome/VERSION"] {
        assert!(sparse.contains(&dir), "{dir} is fetched");
    }
    assert!(!sparse.iter().any(|p| p.contains("..") || !p.starts_with('/')), "{sparse:?}");
    let vendor = "/third_party/rust/chromium_crates_io/vendor/";
    let mut crates: Vec<&str> =
        sparse.iter().filter_map(|p| p.strip_prefix(vendor)).map(|c| c.trim_end_matches('/')).collect();
    crates.sort_unstable();
    assert_eq!(crates, CRATES, "the crates of serde_json_lenient and cxx, no more");

    // Items 2 to 11: the DEPS repositories, by full commit, from Chromium's own git hosts, inside src/.
    let hosts = ["https://chromium.googlesource.com/", "https://boringssl.googlesource.com/", "https://quiche.googlesource.com/"];
    let docs = read("../../docs/cronet.md");
    for step in &git[1..] {
        let (dir, url, rev) = (step[1], step[2], step[3]);
        assert!(dir.starts_with("/nowhere/lfnet-159/src/"), "{dir}");
        assert!(hosts.iter().any(|h| url.starts_with(h)), "{url}");
        assert!(is_commit(rev), "{url} is pinned to a commit, not {rev}");
        assert!(docs.contains(&rev[..8]), "docs/cronet.md names {url}'s pin {}", &rev[..8]);
    }

    // Items 12 to 15: Chromium's clang and Rust from its storage bucket, at their exact sizes; gn and ninja from CIPD.
    let clang = "https://commondatastorage.googleapis.com/chromium-browser-clang/Mac_arm64/";
    let cipd = "https://chrome-infra-packages.appspot.com/dl/";
    for step in &files {
        let (url, size) = (step[2], step[3]);
        assert!(url.starts_with(clang) || url.starts_with(cipd), "{url}");
        if let Some(archive) = url.strip_prefix(clang) {
            assert!(docs.contains(archive), "docs/cronet.md names {url}");
            let known = [("clang-", "45274068"), ("rust-toolchain-", "259507944")];
            let (_, expected) = known.iter().find(|(p, _)| archive.starts_with(p)).unwrap();
            assert_eq!(&size, expected, "{url}");
        } else {
            assert_eq!(size, "-", "CIPD gives no size before the download");
        }
    }

    for forbidden in ["sleeyax", "SagerNet", "naiveproxy", "github.com/"] {
        let script = std::fs::read_to_string(crate_dir().join("lfnet/fetch-sources.sh")).unwrap();
        let urls: Vec<&str> = script.split_whitespace().filter(|w| w.contains("://")).collect();
        assert!(!urls.iter().any(|u| u.contains(forbidden) && !u.contains("googlesource.com/external/github.com/")),
            "no URL of {forbidden}: {urls:?}");
    }
}

#[test]
fn it_refuses_every_place_it_must_not_write_to_before_writing() {
    let (ok, _, err) = fetch_sources(&[]);
    assert!(!ok && err.contains("usage"), "{err}");

    let (ok, _, err) = fetch_sources(&[Path::new("lfnet-159")]);
    assert!(!ok && err.contains("absolute path"), "{err}");

    // Inside a repository (this one): the tree must never be committed, nor show up as untracked work.
    let inside = crate_dir().join("lfnet-159-refused");
    let (ok, _, err) = fetch_sources(&[&inside]);
    assert!(!ok && err.contains("inside a git repository"), "{err}");
    assert!(!inside.exists());

    // A directory that already exists, outside any repository.
    let existing = std::env::temp_dir().join(format!("lfnet-fetch-plan-{}", std::process::id()));
    std::fs::create_dir_all(&existing).unwrap();
    let (ok, _, err) = fetch_sources(&[&existing]);
    std::fs::remove_dir(&existing).unwrap();
    assert!(!ok && err.contains("already exists"), "{err}");

    let (ok, _, err) = fetch_sources(&[Path::new("/no/such/parent/lfnet-159")]);
    assert!(!ok && err.contains("no such directory"), "{err}");
}

/// gn's dotfile, the args and gclient's file, as README.md's commands use them: gn starts from lfnet and defines
/// nothing else, the allocator stays inside the library, every arg is documented, and gclient_args.gni has each name
/// DEPS lists with its Mac default.
#[test]
fn the_build_files_agree() {
    let dotfile = assignments(&read("lfnet/lfnet.gn"));
    let value = |name: &str| dotfile.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
    assert_eq!(value("buildconfig"), Some("\"//build/config/BUILDCONFIG.gn\""));
    assert_eq!(value("root"), Some("\"//lilyframe/net:lfnet\""));
    assert_eq!(value("root_patterns"), Some("[ \"//lilyframe/net:lfnet\" ]"));
    assert_eq!(value("script_executable"), Some("\"python3\""));
    assert!(read("lfnet/BUILD.gn").contains("shared_library(\"lfnet\")"));

    let readme = read("lfnet/README.md");
    for step in [
        "cp lilyframe/net/gclient_args.gni build/config/gclient_args.gni",
        "gn gen out/lfnet --root=. --dotfile=lilyframe/net/lfnet.gn --args='import(\"//lilyframe/net/args.gn\")'",
        "ninja -C out/lfnet lilyframe/net:lfnet",
    ] {
        assert!(readme.contains(step), "README.md: {step}");
    }

    let args = assignments(&read("lfnet/args.gn"));
    let docs = read("../../docs/cronet.md");
    for (name, value) in &args {
        assert!(docs.contains(&format!("{name}={value}")), "docs/cronet.md gives {name}={value}");
    }
    for (name, value) in [
        ("use_partition_alloc_as_malloc", "false"),
        ("use_allocator_shim", "false"),
        ("is_component_build", "false"),
        ("disable_file_support", "true"),
    ] {
        assert!(args.contains(&(name.to_string(), value.to_string())), "args.gn: {name} = {value}");
    }

    let gclient = assignments(&read("lfnet/gclient_args.gni"));
    let names: Vec<&str> = gclient.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, GCLIENT_GN_ARGS, "DEPS's gclient_gn_args, in its order");
    for (name, value) in &gclient {
        let expected = match name.as_str() {
            "android_ndk_version" => "\"2@30.0.16248370\"",
            "build_with_chromium" | "generate_location_tags" => "true",
            "cros_boards" | "cros_boards_with_qemu_images" => "\"\"",
            _ => "false",
        };
        assert_eq!(value, expected, "{name}");
    }
}
