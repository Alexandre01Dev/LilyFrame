//! `lfnet/fetch-sources.sh`, checked without the network: the plan it prints is the list the user approved (the 15
//! items and additions A and B: Chromium's own hosts, the pins of Chrome stable's tag, the archives' sizes),
//! docs/cronet.md names the same pins, and the script refuses every place it must not write to before writing anything.
//! `--more` (addition C) runs against a local repository standing in for Chromium's server. Nothing here reaches the
//! network.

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

/// Addition A's crates: //base's base64 and log, //net's structured headers (sfv, ref-cast, ref-cast-impl), and anyhow,
/// subtle and syn v2, to save a round trip.
const ADDITION_A_CRATES: [&str; 8] =
    ["anyhow-v1", "base64-v0_23", "log-v0_4", "ref-cast-impl-v1", "ref-cast-v1", "sfv-v0_15", "subtle-v2", "syn-v2"];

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
    assert!(steps.iter().all(|s| s.len() == if s[0] == "sparse" { 2 } else { 4 }), "{plan}");
    // Each git step with the sparse patterns that follow it (none: the whole tree at that commit).
    let mut git: Vec<(&Vec<&str>, Vec<&str>)> = Vec::new();
    for step in &steps {
        match step[0] {
            "git" => git.push((step, Vec::new())),
            "sparse" => git.last_mut().expect("a sparse pattern belongs to a git step").1.push(step[1]),
            _ => {}
        }
    }
    let files: Vec<&Vec<&str>> = steps.iter().filter(|s| s[0] == "file").collect();
    assert_eq!((git.len(), files.len()), (13, 4), "the 15 approved items, and additions B and D:\n{plan}");
    assert_eq!(steps.iter().filter(|s| s[0] != "sparse").count(), git.len() + files.len(), "no other kind of step");

    // Item 1 and addition A: chromium/src at the tag, with the directories lfnet's BUILD.gn builds from.
    let sparse = &git[0].1;
    assert_eq!(git[0].0[1..], ["/nowhere/lfnet-159/src", "https://chromium.googlesource.com/chromium/src.git", TAG]);
    for dir in ["/base/", "/net/", "/url/", "/build/", "/chrome/VERSION", "/testing/test.gni"] {
        assert!(sparse.contains(&dir), "{dir} is fetched");
    }
    for p in sparse {
        assert!(p.starts_with('/') && !p.contains("..") && !p.contains(['*', '?', '[', '!', '\\']), "a plain path: {p}");
    }
    let vendor = "/third_party/rust/chromium_crates_io/vendor/";
    let mut crates: Vec<&str> =
        sparse.iter().filter_map(|p| p.strip_prefix(vendor)).map(|c| c.trim_end_matches('/')).collect();
    crates.sort_unstable();
    let mut approved: Vec<&str> = CRATES.iter().chain(&ADDITION_A_CRATES).copied().collect();
    approved.sort_unstable();
    assert_eq!(crates, approved, "the crates of serde_json_lenient and cxx, and addition A's, no more");
    // Each crate built has its BUILD.gn directory (A2): vendor/proc-macro2-v1 is built by third_party/rust/proc_macro2/v1.
    for c in &crates {
        let (name, version) = c.rsplit_once("-v").unwrap();
        let build = format!("/third_party/rust/{}/v{version}/", name.replace('-', "_"));
        assert!(sparse.contains(&build.as_str()), "{c}: {build}");
    }
    // The wrapper directory of each DEPS repository fetched whole inside it (A1), for its BUILD.gn. One fetched for a
    // header alone (addition D) is built by nobody.
    for (step, patterns) in &git[1..] {
        let dir = step[1].strip_prefix("/nowhere/lfnet-159/src").unwrap();
        if let (Some(wrapper), true) = (dir.strip_suffix("/src"), patterns.is_empty()) {
            assert!(sparse.iter().any(|p| format!("{wrapper}/").starts_with(p)), "{wrapper}/ holds {dir}'s BUILD.gn");
        }
    }

    // Addition B: ICU's config.gni alone, at its DEPS pin.
    let icu = git.iter().find(|(s, _)| s[1].ends_with("/src/third_party/icu")).expect("addition B");
    assert_eq!((icu.0[2], icu.0[3], icu.1.as_slice()), (
        "https://chromium.googlesource.com/chromium/deps/icu.git",
        "d3c612f4414600bd06a68db89944df130b5bc248",
        ["/config.gni"].as_slice(),
    ));
    // Addition D: googletest's gtest_prod.h alone, at its DEPS pin.
    let gtest = git.iter().find(|(s, _)| s[1].ends_with("/src/third_party/googletest/src")).expect("addition D");
    assert_eq!((gtest.0[2], gtest.0[3], gtest.1.as_slice()), (
        "https://chromium.googlesource.com/external/github.com/google/googletest.git",
        "6450691fd7d07ef932582206fbafb1a513927e08",
        ["/googletest/include/gtest/gtest_prod.h"].as_slice(),
    ));

    // Items 2 to 11: the DEPS repositories, by full commit, from Chromium's own git hosts, inside src/.
    let hosts = ["https://chromium.googlesource.com/", "https://boringssl.googlesource.com/", "https://quiche.googlesource.com/"];
    let docs = read("../../docs/cronet.md");
    for (step, _) in &git[1..] {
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

/// Addition E: on Linux x64 and Windows x64 the plan fetches the same sources, and the same toolchain revisions from
/// the same places for that host, at their exact sizes; Linux adds Chromium's sysroot, pinned by its SHA-256.
#[test]
fn each_platform_fetches_the_same_sources_and_its_own_toolchain() {
    let plan = |platform: &str| {
        let (ok, plan, err) =
            fetch_sources(&[Path::new("--platform"), Path::new(platform), Path::new("--plan"), Path::new("/nowhere/lfnet-159")]);
        assert!(ok, "{platform}: {err}");
        plan
    };
    let sources = |plan: &str| plan.lines().filter(|l| !l.starts_with("file ")).map(str::to_string).collect::<Vec<_>>();
    let files = |plan: &str| plan.lines().filter(|l| l.starts_with("file ")).map(str::to_string).collect::<Vec<_>>();
    let mac = plan("mac-arm64");
    let (_, default, _) = fetch_sources(&[Path::new("--plan"), Path::new("/nowhere/lfnet-159")]);
    assert_eq!(mac, default, "mac-arm64 is the default");

    let docs = read("../../docs/cronet.md");
    let bucket = "https://commondatastorage.googleapis.com/chromium-browser-clang/";
    let sysroot = "f851add76bdae472fb6c94b4f920bc4a132d85ac607951391297f636af7e934e";
    for (platform, folder, cipd, clang, rust) in [
        ("linux-x64", "Linux_x64", "linux-amd64", "58862184", "287943124"),
        ("win-x64", "Win", "windows-amd64", "53275320", "427769668"),
    ] {
        let plan = plan(platform);
        assert_eq!(sources(&plan), sources(&mac), "{platform}: the same sources");
        let mut expected = vec![
            format!("file /nowhere/lfnet-159/src/third_party/llvm-build/Release+Asserts {bucket}{folder}/clang-llvmorg-24-init-17044-gc3223914-1.tar.xz {clang}"),
            format!("file /nowhere/lfnet-159/src/third_party/rust-toolchain {bucket}{folder}/rust-toolchain-96a18bf5ffa2b24f9cf3d1c731a9eb121c1acad9-4-llvmorg-24-init-17044-gc3223914.tar.xz {rust}"),
            format!("file /nowhere/lfnet-159/gn https://chrome-infra-packages.appspot.com/dl/gn/gn/{cipd}/+/git_revision:4df39f484f1f49f5c7f6264adc88d27811cb7b00 -"),
            format!("file /nowhere/lfnet-159/ninja https://chrome-infra-packages.appspot.com/dl/infra/3pp/tools/ninja/{cipd}/+/version:3@1.12.1.chromium.4 -"),
        ];
        if platform == "linux-x64" {
            expected.push(format!("file /nowhere/lfnet-159/src/build/linux/debian_bullseye_amd64-sysroot https://commondatastorage.googleapis.com/chrome-linux-sysroot/{sysroot} 19314716"));
        }
        assert_eq!(files(&plan), expected, "{platform}");
        assert!(docs.contains(&format!("chromium-browser-clang/{folder}/")), "docs/cronet.md names the {folder} folder");
    }
    assert!(docs.contains(sysroot), "docs/cronet.md names the sysroot's SHA-256");
    let script = read("lfnet/fetch-sources.sh");
    assert!(script.contains("19314716 $SYSROOT_AMD64\""), "the sysroot is checked against its SHA-256");

    let (ok, _, err) = fetch_sources(&[Path::new("--platform"), Path::new("freebsd-x64"), Path::new("--plan"), Path::new("/x")]);
    assert!(!ok && err.contains("no such platform"), "{err}");
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("/usr/bin/git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "core.hooksPath=/dev/null", "-c", "user.name=test", "-c", "user.email=test@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn more(root: &Path, paths: &[&str]) -> (bool, String, String) {
    let mut args = vec![Path::new("--more"), root];
    args.extend(paths.iter().map(Path::new));
    fetch_sources(&args)
}

/// Addition C: `--more` fetches what gn names from the repository and commit PROVENANCE.txt records, as sparse paths,
/// within 20 MB in all, and refuses the rest before fetching anything. A local repository stands in for Chromium's
/// server (the script lists a `file://` origin with git, Chromium's hosts through Gitiles).
#[test]
fn more_fetches_what_gn_names_within_its_allowance() {
    let tmp = std::env::temp_dir().join(format!("lfnet-more-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let server = tmp.join("server");
    for (file, text) in [("keep/a.txt", "a\n"), ("more/b.gni", "b = 1\n"), ("more/dir/c.h", "// c\n"), ("more/dir/d.h", "// dd\n"), ("keep2/e.txt", "e\n")] {
        std::fs::create_dir_all(server.join(file).parent().unwrap()).unwrap();
        std::fs::write(server.join(file), text).unwrap();
    }
    git(&server, &["init", "-q"]);
    git(&server, &["config", "uploadpack.allowFilter", "true"]);
    git(&server, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    git(&server, &["add", "."]);
    // A file over the allowance (21 MB of zeros, a few KB in git) and another repository's directory (a gitlink).
    let mut hash = Command::new("/usr/bin/git").arg("-C").arg(&server).args(["hash-object", "-w", "--stdin"])
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    std::io::Write::write_all(&mut hash.stdin.take().unwrap(), &vec![0u8; 21_000_000]).unwrap();
    let huge = String::from_utf8(hash.wait_with_output().unwrap().stdout).unwrap().trim().to_string();
    git(&server, &["update-index", "--add", "--cacheinfo", &format!("100644,{huge},big/huge.bin")]);
    git(&server, &["update-index", "--add", "--cacheinfo", &format!("160000,{},more/dir/sub", "1".repeat(40))]);
    git(&server, &["commit", "-q", "-m", "the pinned commit"]);
    let commit = git(&server, &["rev-parse", "HEAD"]);

    // The root as fetch-sources.sh leaves it: src/ a sparse, shallow, partial checkout, and its PROVENANCE.txt line.
    let root = tmp.join("root");
    let src = root.join("src");
    std::fs::create_dir_all(&src).unwrap();
    let url = format!("file://{}", server.display());
    git(&src, &["init", "-q"]);
    git(&src, &["remote", "add", "origin", &url]);
    git(&src, &["sparse-checkout", "set", "--no-cone", "/keep/"]);
    git(&src, &["fetch", "-q", "--depth=1", "--filter=blob:none", "origin", &commit]);
    git(&src, &["-c", "advice.detachedHead=false", "checkout", "-q", "FETCH_HEAD"]);
    let provenance = root.join("PROVENANCE.txt");
    std::fs::write(&provenance, format!("git {url} {commit} -> src at {commit}\n")).unwrap();
    assert!(!src.join("more").exists());

    let (ok, out, err) = more(&root, &["//more/b.gni", "more/dir/"]);
    assert!(ok, "{err}");
    assert_eq!(std::fs::read_to_string(src.join("more/b.gni")).unwrap(), "b = 1\n");
    assert!(src.join("more/dir/c.h").is_file() && src.join("more/dir/d.h").is_file());
    assert!(!src.join("keep2").exists() && !src.join("big").exists(), "only what was named");
    assert!(out.contains("not fetched, another repository (ask first): more/dir/sub"), "{out}");
    let recorded = std::fs::read_to_string(&provenance).unwrap();
    assert!(recorded.ends_with(&format!("more {url} {commit} more/b.gni 6\nmore {url} {commit} more/dir 11\n")), "{recorded}");
    // The huge blob was never fetched (asked without letting git fetch it lazily).
    let present = Command::new("/usr/bin/git").arg("-C").arg(&src).args(["cat-file", "-e", &huge])
        .env("GIT_NO_LAZY_FETCH", "1").status().unwrap();
    assert!(!present.success());

    // Refused before anything is fetched or recorded.
    let refused = |paths: &[&str], why: &str| {
        let (ok, _, err) = more(&root, paths);
        assert!(!ok && err.contains(why), "{paths:?}: {err}");
        assert_eq!(std::fs::read_to_string(&provenance).unwrap(), recorded, "{paths:?}: nothing recorded");
    };
    refused(&["//big/huge.bin"], "over its 20 MB");
    refused(&["../etc"], "not a plain path");
    refused(&["//keep/*.txt"], "not a plain path");
    refused(&["//no/such.gni"], "no such file");
    refused(&["//more/dir/sub"], "no such file");
    refused(&["//third_party/zstd/src/lib/zstd.h"], "fetched whole at its pin");
    refused(&["//third_party/icu/icu.gni"], "not a fetched repository");
    // One refused path refuses the whole call: e.txt, accepted on its own, is not fetched either.
    refused(&["//keep2/e.txt", "//no/such.gni"], "no such file");
    assert!(!src.join("big").exists() && !src.join("keep2").exists());

    // The allowance counts every run, from what PROVENANCE.txt records: 1 byte is left, e.txt has 2.
    std::fs::write(&provenance, format!("{recorded}more {url} {commit} elsewhere 19999982\n")).unwrap();
    let (ok, _, err) = more(&root, &["//keep2/e.txt"]);
    assert!(!ok && err.contains("over its 20 MB") && !src.join("keep2").exists(), "{err}");

    // The repository moved off the commit PROVENANCE.txt records.
    std::fs::write(&provenance, format!("git {url} {} -> src at {}\n", "2".repeat(40), "2".repeat(40))).unwrap();
    let (ok, _, err) = more(&root, &["//keep2/e.txt"]);
    assert!(!ok && err.contains("not at the URL and commit PROVENANCE.txt records"), "{err}");

    let (ok, _, err) = more(&tmp.join("server"), &["//keep2/e.txt"]);
    assert!(!ok && err.contains("no PROVENANCE.txt"), "{err}");
    let (ok, _, err) = more(Path::new("root"), &["//keep2/e.txt"]);
    assert!(!ok && err.contains("absolute path"), "{err}");
    std::fs::remove_dir_all(&tmp).unwrap();
}

/// `lfnet/more.txt`, what `--more` adds at the tag on macOS, is fetched in one call (README.md): each line a plain path
/// of chromium/src, or of a repository fetched sparse, never one fetched whole at its pin, and none twice.
#[test]
fn more_txt_is_what_more_accepts() {
    let (ok, plan, err) = fetch_sources(&[Path::new("--plan"), Path::new("/r")]);
    assert!(ok, "{err}");
    // The DEPS repositories fetched whole: a git step no sparse pattern follows.
    let lines: Vec<&str> = plan.lines().collect();
    let whole: Vec<&str> = lines
        .iter()
        .enumerate()
        .filter(|(i, l)| l.starts_with("git /r/src/") && !lines.get(i + 1).is_some_and(|n| n.starts_with("sparse ")))
        .map(|(_, l)| l.split(' ').nth(1).unwrap().strip_prefix("/r/src/").unwrap())
        .collect();
    assert!(whole.contains(&"third_party/boringssl/src"), "{plan}");

    let list = read("lfnet/more.txt");
    let paths: Vec<&str> = list.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    assert!(!paths.is_empty());
    let mut seen = std::collections::HashSet::new();
    for path in &paths {
        let p = path.strip_prefix("//").unwrap_or_else(|| panic!("gn's form, //path: {path}"));
        let p = p.strip_suffix('/').unwrap_or(p);
        assert!(
            p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
                && p.chars().all(|c| c.is_ascii_alphanumeric() || "_./+-".contains(c)),
            "a plain path: {path}"
        );
        assert!(!whole.iter().any(|w| p.starts_with(&format!("{w}/"))), "{path}: in a repository fetched whole");
        assert!(seen.insert(p), "{path}: listed twice");
    }
    assert!(read("lfnet/README.md").contains("fetch-sources.sh --more ~/RiderProjects/lfnet-159 $(grep -v '^#' lilyframe/net/more.txt)"));
}

/// `--deps` adds to an existing root the DEPS repositories PROVENANCE.txt does not record yet (addition D, listed after
/// the first fetch). Checked without the network: a root recording every one fetches nothing, and one recorded at
/// another commit is refused.
#[test]
fn deps_adds_only_what_provenance_lacks() {
    let (ok, plan, err) = fetch_sources(&[Path::new("--plan"), Path::new("/r")]);
    assert!(ok, "{err}");
    let recorded: Vec<String> = plan
        .lines()
        .filter(|l| l.starts_with("git /r/src/"))
        .map(|l| {
            let f: Vec<&str> = l.split(' ').collect();
            format!("git {} {} -> {} at {}\n", f[2], f[3], f[1].strip_prefix("/r/").unwrap(), f[3])
        })
        .collect();
    let tmp = std::env::temp_dir().join(format!("lfnet-deps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let provenance = tmp.join("PROVENANCE.txt");
    let deps = |root: &Path| fetch_sources(&[Path::new("--deps"), root]);

    std::fs::write(&provenance, recorded.concat()).unwrap();
    let (ok, out, err) = deps(&tmp);
    assert!(ok && out.contains("0 repositories added"), "{out}{err}");

    let moved = recorded.concat().replace("6450691fd7d07ef932582206fbafb1a513927e08 ->", &format!("{} ->", "3".repeat(40)));
    std::fs::write(&provenance, &moved).unwrap();
    let (ok, _, err) = deps(&tmp);
    assert!(!ok && err.contains("src/third_party/googletest/src is recorded as"), "{err}");
    assert!(!tmp.join("src").exists(), "nothing fetched");

    let (ok, _, err) = deps(&tmp.join("nothing"));
    assert!(!ok && err.contains("no PROVENANCE.txt"), "{err}");
    let (ok, _, err) = deps(Path::new("root"));
    assert!(!ok && err.contains("absolute path"), "{err}");
    std::fs::remove_dir_all(&tmp).unwrap();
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
        "git apply lilyframe/net/patches/*.patch",
        "git log -1 --format=%ct > build/util/LASTCHANGE.committime",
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
