//! A project's optional modules (the JS bridge, the web view): only what the project lists and has installed is turned
//! on; a host without a project keeps its own choice. The project is the first folder at or above a given one with a
//! manifest, read in one of two layouts:
//!
//! - **`project.pad`** (Froglet's manifest block, packages named `owner.name`: `lilyframe.jsbridge`): what `frog
//!   install` resolved, never the manifest itself. The packages the project lists are `frog.lock`'s `requires`, and
//!   each one's library for this platform is its entry in `.frog/native/index.json` (owner, library, platform, path),
//!   which frog writes at each install. No host parses `project.pad`.
//! - **`froglet.fletproj`** (the line format, packages named `lilyframe_jsbridge`), kept while frog keeps those names
//!   as aliases: its `dependency <name> <range>` lines, and each listed package in `.frog/packages/<name>/`, whose own
//!   manifest's `native <lib> <rid> <path>` lines name this platform's library.
//!
//! Both in one folder: the modules are `project.pad`'s, and a warning says so. A package listed under both names (new
//! and old) is taken under the new one, with a warning. An old name the registry turned into an alias of the new one
//! stays an old name in `frog.lock`'s `requires`, but frog installs the package under the new name and links the two
//! in the lock's `aliases`: its folder and its index entry are the new name's, in either layout. The project's
//! `capability` and `blackbox` lines are read from `froglet.fletproj` only, which `project.pad` has no form for yet.

use crate::json::Json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A Froglet project's manifest in the line format, at its root and at each package's.
pub const MANIFEST: &str = "froglet.fletproj";
/// A Froglet project's manifest in the block format (the project block, `owner.name` packages).
pub const PAD: &str = "project.pad";
/// What `frog install` resolved for a `project.pad` project: the packages it requires, their versions.
pub const LOCK: &str = "frog.lock";
/// The native libraries `frog install` resolved for this platform, beside the project (`.frog/native/index.json`).
pub const NATIVE_INDEX: &str = ".frog/native/index.json";
/// The JS bridge's package.
pub const JSBRIDGE: &str = "lilyframe.jsbridge";
/// The JS bridge built on V8 instead of QuickJS: the same C API and the same library name (`lilyframe_jsbridge`), so a
/// project lists it or `lilyframe.jsbridge`, never both.
pub const JSBRIDGE_V8: &str = "lilyframe.jsbridge_v8";
/// The JS bridge built on JavaScriptCore (WebKit's Windows build, its JavaScriptCore.dll and ICU beside the bridge or
/// in its jsc folder): the same C API and library name.
pub const JSBRIDGE_JSC: &str = "lilyframe.jsbridge_jsc";
/// The JS bridge built on Static Hermes (linked in it): the same C API and library name.
pub const JSBRIDGE_HERMES: &str = "lilyframe.jsbridge_hermes";
/// The JS bridges, one build each of one module: a project lists one of them at most.
pub const JSBRIDGES: [&str; 4] = [JSBRIDGE, JSBRIDGE_V8, JSBRIDGE_JSC, JSBRIDGE_HERMES];
/// The web view's package.
pub const WEBVIEW: &str = "lilyframe.webview";

/// The packages' names before they were named `owner.name`, read while frog keeps them as aliases.
const OLD_NAMES: [(&str, &str); 2] = [(JSBRIDGE, "lilyframe_jsbridge"), (WEBVIEW, "lilyframe_webview")];

/// Packages of which a project may list one only: two builds of one module.
const EXCLUSIVE: [&[&str]; 1] = [&JSBRIDGES];

/// A package's name before `owner.name` (`lilyframe_jsbridge` for `lilyframe.jsbridge`), when it had another.
pub fn old_name(package: &str) -> Option<&'static str> {
    OLD_NAMES.iter().find(|(new, _)| *new == package).map(|(_, old)| *old)
}

/// This process's platform as packages name it, as .NET's runtime identifiers do: `win-x64`, `osx-arm64`, `linux-x64`…
pub fn platform() -> String {
    let os = if cfg!(windows) {
        "win"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "x86",
        "arm" => "arm",
        other => other,
    };
    format!("{os}-{arch}")
}

/// A native library's file name on this platform (`lilyframe_jsbridge.dll`, `liblilyframe_jsbridge.dylib`, `.so`).
pub fn library_file(library: &str) -> String {
    if cfg!(windows) {
        format!("{library}.dll")
    } else if cfg!(target_os = "macos") {
        format!("lib{library}.dylib")
    } else {
        format!("lib{library}.so")
    }
}

/// The first folder at or above `folder` with a `project.pad` or a `froglet.fletproj`.
pub fn find_root(folder: &Path) -> Option<PathBuf> {
    let start = std::path::absolute(folder).ok()?;
    start.ancestors().find(|d| d.join(PAD).is_file() || d.join(MANIFEST).is_file()).map(Path::to_path_buf)
}

/// The manifest that names a project's modules: `project.pad` when the folder has one, else `froglet.fletproj`.
pub fn manifest_of(root: &Path) -> PathBuf {
    if root.join(PAD).is_file() { root.join(PAD) } else { root.join(MANIFEST) }
}

/// A manifest's directives: one per line, `#` comments, a trailing `;` allowed, words split by spaces and tabs.
fn directives(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.split('\n').filter_map(|raw| {
        let line = raw.split('#').next().unwrap_or("").trim().trim_end_matches(';').trim();
        (!line.is_empty()).then(|| line.split([' ', '\t']).filter(|w| !w.is_empty()).collect())
    })
}

/// The packages of a manifest's `dependency <name> <range>` lines.
pub fn dependencies(text: &str) -> BTreeSet<String> {
    directives(text).filter(|w| w.len() >= 2 && w[0] == "dependency").map(|w| w[1].to_string()).collect()
}

/// The folder of `platform`'s native library in an installed package (its `native <lib> <rid> <path>` lines, the
/// file there), None when it has none for it. The path is the package's own (C4, audit 2026-11-25): relative, without
/// `..`, a drive, a root, a share or a device path, and still inside the package once links and junctions are
/// resolved; a manifest naming a library elsewhere names none.
pub fn native_folder(package: &Path, text: &str, platform: &str) -> Option<PathBuf> {
    directives(text).find_map(|w| {
        if w.len() != 4 || w[0] != "native" || w[2] != platform {
            return None;
        }
        own_file_folder(package, w[3])
    })
}

/// The folder of the file at `path` in `package`, when it is the package's own (C4): relative, without `..`, a drive,
/// a root, a share or a device path, a file, and still inside the package once links and junctions are resolved.
fn own_file_folder(package: &Path, path: &str) -> Option<PathBuf> {
    let relative = Path::new(path);
    let plain = !path.is_empty()
        && !path.contains(':')
        && !path.starts_with(['/', '\\'])
        && relative.components().all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir));
    if !plain {
        return None;
    }
    let resolved = std::fs::canonicalize(package.join(relative)).ok()?;
    if !resolved.starts_with(std::fs::canonicalize(package).ok()?) || !resolved.is_file() {
        return None;
    }
    std::path::absolute(package.join(relative)).ok()?.parent().map(Path::to_path_buf)
}

/// The packages a `project.pad` project requires, as `frog install` resolved them (`frog.lock`'s `requires`); None
/// without a lock it can read.
pub fn locked_requires(lock: &str) -> Option<BTreeSet<String>> {
    match crate::json::parse_limited(lock, 16)?.get("requires")? {
        Json::Object(names) => Some(names.keys().cloned().collect()),
        _ => None,
    }
}

/// The old names a lock resolved through the registry's aliases, each with the `owner.name` package it stands for and
/// is installed under (`frog.lock`'s `aliases`); none when the lock has no such field or cannot be read.
pub fn locked_aliases(lock: &str) -> BTreeMap<String, String> {
    let Some(Json::Object(pairs)) = crate::json::parse_limited(lock, 16).and_then(|l| l.get("aliases").cloned()) else {
        return BTreeMap::new();
    };
    pairs.iter().filter_map(|(old, new)| Some((old.clone(), new.str()?.to_string()))).collect()
}

/// The folder of `owner`'s native library for `platform` in a project's `.frog/native/index.json` (what `frog
/// install` resolved), None when it names none for this platform. The path, relative to the project, must lead into
/// the package's own folder, `.frog/packages/<owner>/`, under the same rule as a manifest's `native` line (C4).
pub fn indexed_native_folder(root: &Path, index: &str, owner: &str, platform: &str) -> Option<PathBuf> {
    let index = crate::json::parse_limited(index, 16)?;
    if index.get("platform")?.str()? != platform {
        return None;
    }
    let package = root.join(".frog").join("packages").join(owner);
    index.get("libraries")?.array().iter().find_map(|entry| {
        if entry.get("owner")?.str()? != owner {
            return None;
        }
        let path = entry.get("path")?.str()?.replace('\\', "/");
        let inside = path.strip_prefix(&format!(".frog/packages/{owner}/"))?;
        own_file_folder(&package, inside)
    })
}

/// What a project's `blackbox on|off [hitch <ms>]` line asks of the engine's black box (FrogEngine-CPP
/// `frog_trace_configure`): on by default without one; `off` turns it off for the process; `hitch` is the slow frame's
/// threshold in milliseconds (50 by default). FROG_TRACE and FROG_TRACE_HITCH_MS win over it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blackbox {
    pub enabled: bool,
    pub hitch_ms: Option<f64>,
}

/// The slow frame's threshold a project may give, in milliseconds.
pub const BLACKBOX_HITCH_MS: std::ops::RangeInclusive<f64> = 1.0..=600_000.0;

/// A manifest's `blackbox` line (the last one counts), None without one, and what it could not read: a line it cannot
/// read changes nothing (the black box stays as it was) and says why.
pub fn blackbox(text: &str) -> (Option<Blackbox>, Vec<String>) {
    let mut found = None;
    let mut warnings = Vec::new();
    for w in directives(text).filter(|w| w[0] == "blackbox") {
        let enabled = match w.get(1).copied() {
            Some("on") => true,
            Some("off") => false,
            _ => {
                warnings.push(format!("{MANIFEST}: `{}` is not read: write `blackbox on` or `blackbox off`, then `hitch <ms>` if you wish", w.join(" ")));
                continue;
            }
        };
        let hitch_ms = match &w[2..] {
            [] => None,
            ["hitch", ms] => match ms.trim_end_matches("ms").parse::<f64>() {
                Ok(v) if BLACKBOX_HITCH_MS.contains(&v) => Some(v),
                _ => {
                    warnings.push(format!("{MANIFEST}: `{}` is not read: the hitch is a number of milliseconds from 1 to 600000", w.join(" ")));
                    continue;
                }
            },
            _ => {
                warnings.push(format!("{MANIFEST}: `{}` is not read: write `blackbox on|off [hitch <ms>]`", w.join(" ")));
                continue;
            }
        };
        found = Some(Blackbox { enabled, hitch_ms });
    }
    (found, warnings)
}

/// A module a project turned on.
#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    /// Its package (`lilyframe.jsbridge`, `lilyframe.webview`), whatever name the project lists it under.
    pub package: String,
    /// The name the project lists it under: the package's, or its old name (`lilyframe_jsbridge`).
    pub listed_as: String,
    /// The installed package's folder holding this platform's native library; None: the application's own copy.
    pub native: Option<PathBuf>,
}

impl Module {
    /// Its library's path in its package (`library` without prefix or extension), when the package has one here.
    pub fn library(&self, library: &str) -> Option<PathBuf> {
        self.native.as_ref().map(|d| d.join(library_file(library)))
    }
}

/// What a project's manifest turned on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectModules {
    /// The project's folder (where `project.pad` or `froglet.fletproj` is), None when none was found: the host then
    /// keeps its own choice.
    pub project: Option<PathBuf>,
    /// The modules turned on.
    pub installed: Vec<Module>,
    /// What is listed but cannot be used (not installed, not built into this application), and what was chosen
    /// between two layouts or two names.
    pub warnings: Vec<String>,
    /// The project's `blackbox` line, when it has one ([`blackbox`]).
    pub blackbox: Option<Blackbox>,
    /// What the project asks that cannot be done as it stands (two builds of one module listed): neither is turned on,
    /// and a host stops rather than choose for it.
    pub errors: Vec<String>,
}

impl ProjectModules {
    /// The module of `package` (its `owner.name`), when the project turned it on, under that name or its old one.
    pub fn get(&self, package: &str) -> Option<&Module> {
        self.installed.iter().find(|m| m.package == package)
    }

    /// The JS bridge the project turned on: one of `JSBRIDGES` (QuickJS, V8, JavaScriptCore or Hermes; one at most).
    pub fn bridge(&self) -> Option<&Module> {
        JSBRIDGES.iter().find_map(|p| self.get(p))
    }
}

/// The modules among `available` (the packages this application can use, by their `owner.name`) that the project at
/// or above `folder` lists and has installed, each with its package's native folder for this platform; the others
/// are off.
pub fn load_project(folder: &Path, available: &[&str]) -> ProjectModules {
    let Some(root) = find_root(folder) else {
        return ProjectModules::default();
    };
    let pad = root.join(PAD).is_file();
    // The line format's project lines (capability, blackbox) are read wherever it is, project.pad or not.
    let text = std::fs::read_to_string(root.join(MANIFEST)).unwrap_or_default();
    let (blackbox, warnings) = blackbox(&text);
    let mut out = ProjectModules { project: Some(root.clone()), warnings, blackbox, ..ProjectModules::default() };
    let lock_text = std::fs::read_to_string(root.join(LOCK)).ok();
    // An old name resolved through an alias is installed under the name it stands for, in either layout.
    let aliases = lock_text.as_deref().map(locked_aliases).unwrap_or_default();
    let (listed, source) = if pad {
        if root.join(MANIFEST).is_file() {
            out.warnings.push(format!(
                "{} has both {PAD} and {MANIFEST}: the modules are {PAD}'s (as frog install resolved them); \
                 {MANIFEST} gives its capability and blackbox lines only",
                root.display()
            ));
        }
        let lock = lock_text.as_deref().and_then(locked_requires);
        if lock.is_none() {
            out.warnings.push(format!("{PAD} has no {LOCK} that can be read beside it: run frog install"));
        }
        (lock.unwrap_or_default(), LOCK)
    } else {
        (dependencies(&text), MANIFEST)
    };
    let index = std::fs::read_to_string(root.join(NATIVE_INDEX)).ok();
    let platform = platform();
    for &package in available {
        let names: Vec<&str> =
            std::iter::once(package).chain(old_name(package)).filter(|n| listed.contains(*n)).collect();
        let Some(&name) = names.first() else {
            continue;
        };
        if let [new, old] = &names[..] {
            out.warnings.push(format!("{new} and {old} are both in {source}: {new} is used"));
        }
        let installed_as = aliases.get(name).map_or(name, String::as_str);
        let folder = root.join(".frog").join("packages").join(installed_as);
        if !folder.is_dir() {
            out.warnings.push(format!("{name} is in {source} but not installed: run frog install"));
            continue;
        }
        // What frog install resolved for this platform first; a package of the line format names it in its own
        // manifest.
        let native = index
            .as_deref()
            .and_then(|i| indexed_native_folder(&root, i, installed_as, &platform))
            .or_else(|| {
                let own = std::fs::read_to_string(folder.join(MANIFEST)).ok()?;
                native_folder(&folder, &own, &platform)
            });
        if native.is_none() {
            out.warnings.push(format!("{name} has no native library for {platform}: the application's own copy is used"));
        }
        out.installed.push(Module { package: package.to_string(), listed_as: name.to_string(), native });
    }
    // Two builds of one module: an error that names both, and neither on.
    for group in EXCLUSIVE {
        let both: Vec<&str> = group
            .iter()
            .copied()
            .filter(|p| listed.contains(*p) || old_name(p).is_some_and(|old| listed.contains(old)))
            .collect();
        if both.len() > 1 {
            out.errors.push(format!(
                "{} are both in {source}: a project uses one of them only; remove one (frog remove <name>)",
                both.join(" and ")
            ));
            out.installed.retain(|m| !both.contains(&m.package.as_str()));
        }
    }
    for name in &listed {
        let known = available.iter().any(|p| *p == name.as_str() || old_name(p) == Some(name.as_str()));
        if (name.starts_with("lilyframe_") || name.starts_with("lilyframe.")) && !known {
            out.warnings.push(format!("{name} is in {source} but this application is not built with it"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lilyframe-host-project-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_project_turns_on_what_it_lists_and_has_installed_from_its_packages_native_folder() {
        let root = temp("listed");
        std::fs::write(
            root.join(MANIFEST),
            "# a sample app\nname sample_app\nversion 0.1.0\ndependency lilyframe_jsbridge ^0.1.0;\r\n\
             dependency\tlilyframe_webview ^0.1.0\ndependency lilyframe_other ^1.0.0\n",
        )
        .unwrap();
        let platform = platform();
        let package = root.join(".frog/packages/lilyframe_jsbridge");
        std::fs::create_dir_all(package.join("native").join(&platform)).unwrap();
        std::fs::write(package.join("native").join(&platform).join(library_file("lilyframe_jsbridge")), b"").unwrap();
        std::fs::write(
            package.join(MANIFEST),
            format!(
                "name lilyframe_jsbridge\nnative lilyframe_jsbridge other-arch native/other-arch/x.dll\n\
                 native lilyframe_jsbridge {platform} native/{platform}/{}  # here\n",
                library_file("lilyframe_jsbridge")
            ),
        )
        .unwrap();
        // From a folder inside the project: its root is found above.
        let site = root.join("site/pages");
        std::fs::create_dir_all(&site).unwrap();
        let loaded = load_project(&site, &[JSBRIDGE, WEBVIEW]);
        assert_eq!(loaded.project.as_deref(), Some(std::path::absolute(&root).unwrap().as_path()));
        let bridge = loaded.get(JSBRIDGE).expect("the bridge is on");
        let native = std::path::absolute(package.join("native").join(&platform)).unwrap();
        assert_eq!(bridge.native.as_deref(), Some(native.as_path()));
        assert!(bridge.library("lilyframe_jsbridge").unwrap().is_file());
        assert!(loaded.get(WEBVIEW).is_none());
        assert_eq!(
            loaded.warnings,
            [
                "lilyframe_webview is in froglet.fletproj but not installed: run frog install",
                "lilyframe_other is in froglet.fletproj but this application is not built with it",
            ]
        );
        // Not listed: off, even installed.
        assert!(load_project(&site, &[WEBVIEW]).get(JSBRIDGE).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_package_without_this_platforms_library_uses_the_applications_and_no_project_changes_nothing() {
        let root = temp("noplatform");
        std::fs::write(root.join(MANIFEST), "dependency lilyframe_webview ^0.1.0\n").unwrap();
        let package = root.join(".frog/packages/lilyframe_webview");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join(MANIFEST), "name lilyframe_webview\nnative lilyframe_webview nowhere-x64 a.dll\n").unwrap();
        let loaded = load_project(&root, &[JSBRIDGE, WEBVIEW]);
        assert_eq!(
            loaded.installed,
            [Module { package: WEBVIEW.to_string(), listed_as: "lilyframe_webview".to_string(), native: None }]
        );
        assert_eq!(
            loaded.warnings,
            [format!("lilyframe_webview has no native library for {}: the application's own copy is used", platform())]
        );
        let _ = std::fs::remove_dir_all(&root);
        // A folder with no manifest at or above it (the temp folder's root has none).
        let bare = temp("bare");
        assert_eq!(find_root(&bare).filter(|r| r.starts_with(&bare)), None);
        let _ = std::fs::remove_dir_all(&bare);
    }

    /// C4 (audit 2026-11-25): a package's manifest names a library of its own folder only: an absolute path, `..`, a
    /// drive, a share or a device path, or a junction leading out, name none (the application's own copy is used).
    #[test]
    fn a_packages_library_is_never_taken_from_outside_its_folder() {
        let root = temp("c4");
        let platform = platform();
        let package = root.join("package");
        std::fs::create_dir_all(package.join("native")).unwrap();
        std::fs::create_dir_all(root.join("elsewhere")).unwrap();
        let dll = library_file("lilyframe_jsbridge");
        std::fs::write(package.join("native").join(&dll), b"").unwrap();
        std::fs::write(root.join("elsewhere").join(&dll), b"").unwrap();
        let line = |path: &str| format!("native lilyframe_jsbridge {platform} {path}\n");
        assert!(native_folder(&package, &line(&format!("native/{dll}")), &platform).is_some(), "its own");
        let elsewhere = root.join("elsewhere").join(&dll);
        for path in [
            elsewhere.to_string_lossy().into_owned(),
            elsewhere.to_string_lossy().replace('\\', "/"),
            format!("../elsewhere/{dll}"),
            format!("native/../../elsewhere/{dll}"),
            format!(r"\\attacker.example\share\{dll}"),
            format!("//attacker.example/share/{dll}"),
            format!(r"\\?\{}", elsewhere.display()),
            format!("/{dll}"),
            format!("C:{dll}"),
        ] {
            assert_eq!(native_folder(&package, &line(&path), &platform), None, "{path}");
        }
        #[cfg(windows)]
        {
            let junction = package.join("linked");
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J", &junction.to_string_lossy(), &root.join("elsewhere").to_string_lossy()])
                .output()
                .is_ok_and(|o| o.status.success());
            if made {
                assert_eq!(native_folder(&package, &line(&format!("linked/{dll}")), &platform), None, "through a junction");
                let _ = std::fs::remove_dir(&junction);
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A `project.pad` project as `frog install` leaves it: `frog.lock`'s `requires`, each package in
    /// `.frog/packages/<owner.name>/` (with its own `project.pad`, which no host reads), and `.frog/native/index.json`.
    fn pad_project(name: &str, requires: &[&str], natives: &[(&str, &str, &str)]) -> PathBuf {
        let root = temp(name);
        std::fs::write(root.join(PAD), "project demo.app {\n    version = \"0.1.0\"\n}\n").unwrap();
        let requires: Vec<String> = requires.iter().map(|r| format!("{}: \"^0.1.0\"", crate::json::quote(r))).collect();
        std::fs::write(root.join(LOCK), format!("{{\n  \"formatVersion\": 1,\n  \"requires\": {{ {} }},\n  \"packages\": {{}}\n}}\n", requires.join(", ")))
            .unwrap();
        let libraries: Vec<String> = natives
            .iter()
            .map(|(owner, library, path)| {
                format!(
                    "{{ \"owner\": {}, \"library\": {}, \"origin\": \"shipped\", \"path\": {} }}",
                    crate::json::quote(owner),
                    crate::json::quote(library),
                    crate::json::quote(path)
                )
            })
            .collect();
        std::fs::create_dir_all(root.join(".frog/native")).unwrap();
        std::fs::write(
            root.join(NATIVE_INDEX),
            format!(
                "{{ \"formatVersion\": 1, \"platform\": {}, \"fromSource\": false, \"libraries\": [{}] }}",
                crate::json::quote(&platform()),
                libraries.join(", ")
            ),
        )
        .unwrap();
        root
    }

    /// The package's library where frog puts it: `.frog/packages/<package>/native/<platform>/<file>`, its path as the
    /// index gives it (relative to the project).
    fn shipped(root: &Path, package: &str, library: &str) -> String {
        let relative = format!(".frog/packages/{package}/native/{}/{}", platform(), library_file(library));
        std::fs::create_dir_all(root.join(&relative).parent().unwrap()).unwrap();
        std::fs::write(root.join(&relative), b"").unwrap();
        std::fs::write(root.join(".frog/packages").join(package).join(PAD), format!("project {package} {{\n}}\n")).unwrap();
        relative
    }

    #[test]
    fn a_pad_project_turns_on_what_frog_install_resolved() {
        let bridge = format!(".frog/packages/{JSBRIDGE}/native/{}/{}", platform(), library_file("lilyframe_jsbridge"));
        let root = pad_project(
            "pad",
            &[JSBRIDGE, WEBVIEW, "lilyframe.other", "someone.else"],
            &[(JSBRIDGE, "lilyframe_jsbridge", &bridge)],
        );
        assert_eq!(shipped(&root, JSBRIDGE, "lilyframe_jsbridge"), bridge);
        let site = root.join("site/pages");
        std::fs::create_dir_all(&site).unwrap();
        let loaded = load_project(&site, &[JSBRIDGE, WEBVIEW]);
        assert_eq!(loaded.project.as_deref(), Some(std::path::absolute(&root).unwrap().as_path()));
        let module = loaded.get(JSBRIDGE).expect("the bridge is on");
        assert_eq!(module.listed_as, JSBRIDGE);
        let native = std::path::absolute(root.join(".frog/packages").join(JSBRIDGE).join("native").join(platform())).unwrap();
        assert_eq!(module.native.as_deref(), Some(native.as_path()));
        assert!(module.library("lilyframe_jsbridge").unwrap().is_file());
        assert!(loaded.get(WEBVIEW).is_none());
        assert_eq!(
            loaded.warnings,
            [
                "lilyframe.webview is in frog.lock but not installed: run frog install",
                "lilyframe.other is in frog.lock but this application is not built with it",
            ]
        );
        // Not listed: off, even installed.
        assert!(load_project(&site, &[WEBVIEW]).get(JSBRIDGE).is_none());
        // Installed with no library for this platform: on, with the application's own copy.
        let other = pad_project("pad-noplatform", &[WEBVIEW], &[]);
        std::fs::create_dir_all(other.join(".frog/packages").join(WEBVIEW)).unwrap();
        let loaded = load_project(&other, &[JSBRIDGE, WEBVIEW]);
        assert_eq!(loaded.get(WEBVIEW).map(|m| m.native.clone()), Some(None));
        assert_eq!(loaded.warnings, [format!("lilyframe.webview has no native library for {}: the application's own copy is used", platform())]);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn a_pad_project_without_its_lock_turns_nothing_on_and_says_to_install() {
        let root = temp("pad-nolock");
        std::fs::write(root.join(PAD), "project demo.app {\n}\n").unwrap();
        let loaded = load_project(&root, &[JSBRIDGE]);
        assert!(loaded.installed.is_empty());
        assert_eq!(loaded.warnings, ["project.pad has no frog.lock that can be read beside it: run frog install"]);
        std::fs::write(root.join(LOCK), "not json").unwrap();
        assert_eq!(load_project(&root, &[JSBRIDGE]).warnings, ["project.pad has no frog.lock that can be read beside it: run frog install"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn with_both_manifests_the_modules_are_project_pads_and_a_warning_says_so() {
        let root = pad_project("both", &[WEBVIEW], &[]);
        std::fs::create_dir_all(root.join(".frog/packages").join(WEBVIEW)).unwrap();
        // The line format lists the old bridge, installed the old way, and asks for a black box: only the black box
        // is read from it.
        std::fs::write(root.join(MANIFEST), "dependency lilyframe_jsbridge ^0.1.0\nblackbox off\n").unwrap();
        let old = root.join(".frog/packages/lilyframe_jsbridge");
        std::fs::create_dir_all(old.join("native")).unwrap();
        std::fs::write(old.join("native").join(library_file("lilyframe_jsbridge")), b"").unwrap();
        std::fs::write(old.join(MANIFEST), format!("native lilyframe_jsbridge {} native/{}\n", platform(), library_file("lilyframe_jsbridge")))
            .unwrap();
        assert_eq!(find_root(&root).as_deref(), Some(std::path::absolute(&root).unwrap().as_path()));
        assert_eq!(manifest_of(&root), root.join(PAD));
        let loaded = load_project(&root, &[JSBRIDGE, WEBVIEW]);
        assert!(loaded.get(JSBRIDGE).is_none(), "the line format's bridge is not read");
        assert!(loaded.get(WEBVIEW).is_some());
        assert_eq!(loaded.blackbox, Some(Blackbox { enabled: false, hitch_ms: None }));
        assert!(
            loaded.warnings[0].ends_with(
                "has both project.pad and froglet.fletproj: the modules are project.pad's (as frog install resolved them); \
                 froglet.fletproj gives its capability and blackbox lines only"
            ),
            "{:?}",
            loaded.warnings
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_package_listed_under_its_new_and_old_names_is_taken_under_the_new_one() {
        // The line format, both names listed and installed: the new one, with a warning.
        let root = temp("both-names");
        std::fs::write(root.join(MANIFEST), "dependency lilyframe_jsbridge ^0.1.0\ndependency lilyframe.jsbridge ^0.1.0\n").unwrap();
        for name in ["lilyframe_jsbridge", JSBRIDGE] {
            std::fs::create_dir_all(root.join(".frog/packages").join(name)).unwrap();
        }
        let loaded = load_project(&root, &[JSBRIDGE]);
        assert_eq!(loaded.get(JSBRIDGE).map(|m| m.listed_as.as_str()), Some(JSBRIDGE));
        assert!(loaded.warnings.contains(&"lilyframe.jsbridge and lilyframe_jsbridge are both in froglet.fletproj: lilyframe.jsbridge is used".to_string()), "{:?}", loaded.warnings);
        // The old name alone, in a project.pad's lock (an alias frog still resolves): taken, under its package.
        let pad = pad_project("old-name-pad", &["lilyframe_jsbridge"], &[]);
        std::fs::create_dir_all(pad.join(".frog/packages/lilyframe_jsbridge")).unwrap();
        let loaded = load_project(&pad, &[JSBRIDGE]);
        assert_eq!(loaded.get(JSBRIDGE).map(|m| m.listed_as.as_str()), Some("lilyframe_jsbridge"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&pad);
    }

    /// An old name the registry made an alias (`frogpkg admin alias lilyframe_jsbridge lilyframe.jsbridge`): frog keeps
    /// it in `requires`, installs the package under the new name and links the two in `aliases`.
    #[test]
    fn an_aliased_old_name_is_found_where_frog_installed_it_under_the_new_name() {
        let bridge = format!(".frog/packages/{JSBRIDGE}/native/{}/{}", platform(), library_file("lilyframe_jsbridge"));
        let root = pad_project("aliased", &[], &[(JSBRIDGE, "lilyframe_jsbridge", &bridge)]);
        std::fs::write(
            root.join(LOCK),
            format!(
                "{{ \"formatVersion\": 1, \"requires\": {{ \"lilyframe_jsbridge\": \"^0.1.0\" }}, \
                 \"packages\": {{}}, \"aliases\": {{ \"lilyframe_jsbridge\": \"{JSBRIDGE}\" }} }}"
            ),
        )
        .unwrap();
        shipped(&root, JSBRIDGE, "lilyframe_jsbridge");
        let native = std::path::absolute(root.join(".frog/packages").join(JSBRIDGE).join("native").join(platform())).unwrap();
        let loaded = load_project(&root, &[JSBRIDGE, WEBVIEW]);
        let module = loaded.get(JSBRIDGE).expect("the bridge is on");
        assert_eq!(module.listed_as, "lilyframe_jsbridge");
        assert_eq!(module.native.as_deref(), Some(native.as_path()));
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        // The line format with a lock beside it: the same.
        std::fs::remove_file(root.join(PAD)).unwrap();
        std::fs::write(root.join(MANIFEST), "dependency lilyframe_jsbridge ^0.1.0\n").unwrap();
        let loaded = load_project(&root, &[JSBRIDGE]);
        assert_eq!(loaded.get(JSBRIDGE).and_then(|m| m.native.clone()), Some(native));
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_locks_aliases_are_its_old_names_with_the_packages_they_stand_for() {
        let lock = r#"{ "requires": {}, "aliases": { "lilyframe_jsbridge": "lilyframe.jsbridge", "odd": 3 } }"#;
        assert_eq!(locked_aliases(lock), BTreeMap::from([("lilyframe_jsbridge".to_string(), JSBRIDGE.to_string())]));
        assert!(locked_aliases(r#"{ "requires": {} }"#).is_empty());
        assert!(locked_aliases(r#"{ "aliases": [] }"#).is_empty());
        assert!(locked_aliases("not json").is_empty());
    }

    /// Only a `native <lib> <platform> <path>` line names a library: not another platform's, nor a line of another word
    /// or length that happens to have the platform third.
    #[test]
    fn only_this_platforms_native_lines_name_a_library() {
        let root = temp("native-lines");
        let platform = platform();
        let dll = library_file("lilyframe_jsbridge");
        std::fs::create_dir_all(root.join("native")).unwrap();
        std::fs::write(root.join("native").join(&dll), b"").unwrap();
        let path = format!("native/{dll}");
        for text in [
            format!("native lilyframe_jsbridge nowhere-x64 {path}\n"),
            format!("upstream lilyframe_jsbridge {platform} {path}\n"),
            format!("native lilyframe_jsbridge {platform} {path} extra\n"),
            "native lilyframe_jsbridge\n".to_string(),
        ] {
            assert_eq!(native_folder(&root, &text, &platform), None, "{text}");
        }
        let line = format!("native lilyframe_jsbridge nowhere-x64 {path}\nnative lilyframe_jsbridge {platform} {path}\n");
        assert_eq!(native_folder(&root, &line, &platform), Some(std::path::absolute(root.join("native")).unwrap()));
        // `..` is refused even when it leads back into the package.
        let back = root.file_name().unwrap().to_string_lossy().into_owned();
        assert!(root.join("..").join(&back).join(&path).is_file());
        assert_eq!(native_folder(&root, &format!("native lilyframe_jsbridge {platform} ../{back}/{path}\n"), &platform), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// C4 for the index: a library the index places outside the package's own folder is not taken, nor one indexed for
    /// another platform or another package.
    #[test]
    fn an_indexed_library_is_never_taken_from_outside_its_package() {
        let root = pad_project("index-c4", &[], &[]);
        let own = shipped(&root, JSBRIDGE, "lilyframe_jsbridge");
        std::fs::create_dir_all(root.join("elsewhere")).unwrap();
        let file = library_file("lilyframe_jsbridge");
        std::fs::write(root.join("elsewhere").join(&file), b"").unwrap();
        let platform = platform();
        let index = |path: &str, owner: &str, platform: &str| {
            format!(
                "{{ \"platform\": {}, \"libraries\": [{{ \"owner\": {}, \"library\": \"lilyframe_jsbridge\", \"path\": {} }}] }}",
                crate::json::quote(platform),
                crate::json::quote(owner),
                crate::json::quote(path)
            )
        };
        assert!(indexed_native_folder(&root, &index(&own, JSBRIDGE, &platform), JSBRIDGE, &platform).is_some(), "its own");
        assert!(indexed_native_folder(&root, &index(&own.replace('/', "\\"), JSBRIDGE, &platform), JSBRIDGE, &platform).is_some(), "backslashes");
        assert_eq!(indexed_native_folder(&root, &index(&own, JSBRIDGE, "nowhere-x64"), JSBRIDGE, &platform), None, "another platform");
        assert_eq!(indexed_native_folder(&root, &index(&own, WEBVIEW, &platform), JSBRIDGE, &platform), None, "another package");
        let elsewhere = root.join("elsewhere").join(&file);
        for path in [
            format!("elsewhere/{file}"),
            elsewhere.to_string_lossy().into_owned(),
            format!(".frog/packages/{JSBRIDGE}/../../../elsewhere/{file}"),
            format!(".frog/packages/{WEBVIEW}/../{JSBRIDGE}/native/{platform}/{file}"),
            format!(".frog/packages/{JSBRIDGE}/C:{file}"),
            format!(".frog/packages/{JSBRIDGE}/native"),
            String::new(),
        ] {
            assert_eq!(indexed_native_folder(&root, &index(&path, JSBRIDGE, &platform), JSBRIDGE, &platform), None, "{path}");
        }
        assert_eq!(indexed_native_folder(&root, "not json", JSBRIDGE, &platform), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_v8_bridge_is_the_projects_bridge_when_it_is_the_one_listed() {
        // The V8 build ships the same library name, lilyframe_jsbridge, in its own package.
        let library = format!(".frog/packages/{JSBRIDGE_V8}/native/{}/{}", platform(), library_file("lilyframe_jsbridge"));
        let root = pad_project("v8", &[JSBRIDGE_V8], &[(JSBRIDGE_V8, "lilyframe_jsbridge", &library)]);
        shipped(&root, JSBRIDGE_V8, "lilyframe_jsbridge");
        let loaded = load_project(&root, &[JSBRIDGE, JSBRIDGE_V8, WEBVIEW]);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        assert!(loaded.get(JSBRIDGE).is_none());
        let bridge = loaded.bridge().expect("the V8 bridge is on");
        assert_eq!(bridge.package, JSBRIDGE_V8);
        assert!(bridge.library("lilyframe_jsbridge").unwrap().is_file());
        // An application not built with it says so, and turns no bridge on.
        let loaded = load_project(&root, &[JSBRIDGE, WEBVIEW]);
        assert!(loaded.bridge().is_none());
        assert_eq!(loaded.warnings, ["lilyframe.jsbridge_v8 is in frog.lock but this application is not built with it"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_javascriptcore_and_hermes_bridges_are_chosen_as_v8_is_and_never_with_another() {
        for (name, package) in [("jsc", JSBRIDGE_JSC), ("hermes", JSBRIDGE_HERMES)] {
            let library = format!(".frog/packages/{package}/native/{}/{}", platform(), library_file("lilyframe_jsbridge"));
            let root = pad_project(name, &[package], &[(package, "lilyframe_jsbridge", &library)]);
            shipped(&root, package, "lilyframe_jsbridge");
            let loaded = load_project(&root, &[JSBRIDGES.as_slice(), &[WEBVIEW]].concat());
            assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
            assert_eq!(loaded.bridge().map(|m| m.package.as_str()), Some(package));
            assert!(loaded.bridge().unwrap().library("lilyframe_jsbridge").unwrap().is_file());
            let _ = std::fs::remove_dir_all(&root);
        }
        let jsc = format!(".frog/packages/{JSBRIDGE_JSC}/native/{}/{}", platform(), library_file("lilyframe_jsbridge"));
        let hermes = format!(".frog/packages/{JSBRIDGE_HERMES}/native/{}/{}", platform(), library_file("lilyframe_jsbridge"));
        let root = pad_project(
            "jsc-and-hermes",
            &[JSBRIDGE_JSC, JSBRIDGE_HERMES],
            &[(JSBRIDGE_JSC, "lilyframe_jsbridge", &jsc), (JSBRIDGE_HERMES, "lilyframe_jsbridge", &hermes)],
        );
        shipped(&root, JSBRIDGE_JSC, "lilyframe_jsbridge");
        shipped(&root, JSBRIDGE_HERMES, "lilyframe_jsbridge");
        let loaded = load_project(&root, &JSBRIDGES);
        assert_eq!(
            loaded.errors,
            ["lilyframe.jsbridge_jsc and lilyframe.jsbridge_hermes are both in frog.lock: a project uses one of them only; \
              remove one (frog remove <name>)"]
        );
        assert!(loaded.bridge().is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn both_js_bridges_in_one_project_are_an_error_that_names_them_and_neither_is_on() {
        let quickjs = format!(".frog/packages/{JSBRIDGE}/native/{}/{}", platform(), library_file("lilyframe_jsbridge"));
        let v8 = format!(".frog/packages/{JSBRIDGE_V8}/native/{}/{}", platform(), library_file("lilyframe_jsbridge"));
        let root = pad_project(
            "both-bridges",
            &[JSBRIDGE, JSBRIDGE_V8, WEBVIEW],
            &[(JSBRIDGE, "lilyframe_jsbridge", &quickjs), (JSBRIDGE_V8, "lilyframe_jsbridge", &v8)],
        );
        shipped(&root, JSBRIDGE, "lilyframe_jsbridge");
        shipped(&root, JSBRIDGE_V8, "lilyframe_jsbridge");
        std::fs::create_dir_all(root.join(".frog/packages").join(WEBVIEW)).unwrap();
        let loaded = load_project(&root, &[JSBRIDGE, JSBRIDGE_V8, WEBVIEW]);
        assert_eq!(
            loaded.errors,
            ["lilyframe.jsbridge and lilyframe.jsbridge_v8 are both in frog.lock: a project uses one of them only; \
              remove one (frog remove <name>)"]
        );
        assert!(loaded.bridge().is_none() && loaded.get(JSBRIDGE).is_none() && loaded.get(JSBRIDGE_V8).is_none());
        assert!(loaded.get(WEBVIEW).is_some(), "the other modules are not concerned");
        // The same under the line format, the QuickJS bridge listed by its old name; and in an application not built
        // with V8: still an error, not a silent choice of the bridge it has.
        let old = temp("both-bridges-old");
        std::fs::write(old.join(MANIFEST), "dependency lilyframe_jsbridge ^0.1.0\ndependency lilyframe.jsbridge_v8 ^0.1.0\n").unwrap();
        for name in ["lilyframe_jsbridge", JSBRIDGE_V8] {
            std::fs::create_dir_all(old.join(".frog/packages").join(name)).unwrap();
        }
        let loaded = load_project(&old, &[JSBRIDGE]);
        assert_eq!(
            loaded.errors,
            ["lilyframe.jsbridge and lilyframe.jsbridge_v8 are both in froglet.fletproj: a project uses one of them only; \
              remove one (frog remove <name>)"]
        );
        assert!(loaded.bridge().is_none());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&old);
    }

    #[test]
    fn the_platform_is_named_as_dotnet_names_it() {
        let p = platform();
        assert!(["win-", "osx-", "linux-"].iter().any(|os| p.starts_with(os)), "{p}");
        if cfg!(all(windows, target_arch = "x86_64")) {
            assert_eq!(p, "win-x64");
            assert_eq!(library_file("lilyframe_webview"), "lilyframe_webview.dll");
        }
    }

    #[test]
    fn the_blackbox_line_turns_it_off_or_sets_the_hitch_and_the_last_one_counts() {
        let on = |hitch| Some(Blackbox { enabled: true, hitch_ms: hitch });
        assert_eq!(blackbox("dependency x 1.0"), (None, vec![]));
        assert_eq!(blackbox("blackbox on"), (on(None), vec![]));
        assert_eq!(blackbox("blackbox off;  # quiet"), (Some(Blackbox { enabled: false, hitch_ms: None }), vec![]));
        assert_eq!(blackbox("blackbox on hitch 80"), (on(Some(80.0)), vec![]));
        assert_eq!(blackbox("blackbox\ton\thitch 12.5ms"), (on(Some(12.5)), vec![]));
        assert_eq!(blackbox("blackbox off\nblackbox on hitch 1"), (on(Some(1.0)), vec![]));
        // What it cannot read changes nothing and says why; a good line before it still counts.
        for bad in ["blackbox", "blackbox yes", "blackbox on hitch", "blackbox on hitch 0", "blackbox on hitch -5",
            "blackbox on hitch NaN", "blackbox on hitch inf", "blackbox on hitch 600001", "blackbox on 80", "blackbox on hitch 80 more"]
        {
            let (found, warnings) = blackbox(bad);
            assert_eq!(found, None, "{bad}");
            assert_eq!(warnings.len(), 1, "{bad}");
            assert!(warnings[0].contains(MANIFEST), "{bad}: {}", warnings[0]);
            assert_eq!(blackbox(&format!("blackbox off\n{bad}")).0, Some(Blackbox { enabled: false, hitch_ms: None }), "{bad}");
        }
        assert_eq!(BLACKBOX_HITCH_MS, 1.0..=600_000.0);
    }

    #[test]
    fn a_projects_blackbox_line_is_read_with_its_modules() {
        let root = temp("blackbox");
        std::fs::write(root.join(MANIFEST), "dependency lilyframe_jsbridge 1.0\nblackbox on hitch 120\nblackbox maybe\n").unwrap();
        let p = load_project(&root, &[JSBRIDGE]);
        assert_eq!(p.blackbox, Some(Blackbox { enabled: true, hitch_ms: Some(120.0) }));
        assert!(p.warnings.iter().any(|w| w.contains("blackbox maybe")), "{:?}", p.warnings);
        assert_eq!(load_project(&temp("blackbox-none"), &[JSBRIDGE]).blackbox, None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
