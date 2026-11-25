//! A project's optional modules (the JS bridge, the web view), read as the FrogEngine C# host reads them
//! (`LilyModules.LoadProject`, FrogEngine-Csharp `Docs/lilyframe-iframes.md`): the first `froglet.fletproj` at or above
//! a folder, its `dependency <name> <range>` lines, and each listed package that `frog install` (or `frog add`) put in
//! `.frog/packages/<name>/`, whose own manifest's `native <lib> <rid> <path>` lines name this platform's library. Only
//! what the project lists and has installed is turned on; a host without a project keeps its own choice.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// A Froglet project's manifest, at its root and at each package's.
pub const MANIFEST: &str = "froglet.fletproj";
/// The JS bridge's package, as `frog add` names it (package names take no hyphen).
pub const JSBRIDGE: &str = "lilyframe_jsbridge";
/// The web view's package.
pub const WEBVIEW: &str = "lilyframe_webview";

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

/// The folder of the first `froglet.fletproj` at or above `folder`.
pub fn find_root(folder: &Path) -> Option<PathBuf> {
    let start = std::path::absolute(folder).ok()?;
    start.ancestors().find(|d| d.join(MANIFEST).is_file()).map(Path::to_path_buf)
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
        let relative = Path::new(w[3]);
        let plain = !w[3].contains(':')
            && !w[3].starts_with(['/', '\\'])
            && relative.components().all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir));
        if !plain {
            return None;
        }
        let resolved = std::fs::canonicalize(package.join(relative)).ok()?;
        if !resolved.starts_with(std::fs::canonicalize(package).ok()?) || !resolved.is_file() {
            return None;
        }
        std::path::absolute(package.join(relative)).ok()?.parent().map(Path::to_path_buf)
    })
}

/// A module a project turned on.
#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    /// Its package (`lilyframe_jsbridge`, `lilyframe_webview`).
    pub package: String,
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
    /// The project's folder (where `froglet.fletproj` is), None when none was found: the host then keeps its own choice.
    pub project: Option<PathBuf>,
    /// The modules turned on.
    pub installed: Vec<Module>,
    /// What is listed but cannot be used (not installed, not built into this application), as the C# host words it.
    pub warnings: Vec<String>,
}

impl ProjectModules {
    /// The module of `package`, when the project turned it on.
    pub fn get(&self, package: &str) -> Option<&Module> {
        self.installed.iter().find(|m| m.package == package)
    }
}

/// The modules among `available` (the packages this application can use) that the project at or above `folder` lists
/// and has installed, each with its package's native folder for this platform; the others are off.
pub fn load_project(folder: &Path, available: &[&str]) -> ProjectModules {
    let Some(root) = find_root(folder) else {
        return ProjectModules::default();
    };
    let listed = std::fs::read_to_string(root.join(MANIFEST)).map(|t| dependencies(&t)).unwrap_or_default();
    let platform = platform();
    let mut out = ProjectModules { project: Some(root.clone()), ..ProjectModules::default() };
    for &package in available {
        if !listed.contains(package) {
            continue;
        }
        let folder = root.join(".frog").join("packages").join(package);
        let Ok(text) = std::fs::read_to_string(folder.join(MANIFEST)) else {
            out.warnings.push(format!("{package} is in {MANIFEST} but not installed: run frog install"));
            continue;
        };
        let native = native_folder(&folder, &text, &platform);
        if native.is_none() {
            out.warnings.push(format!("{package} has no native library for {platform}: the application's own copy is used"));
        }
        out.installed.push(Module { package: package.to_string(), native });
    }
    for name in &listed {
        if name.starts_with("lilyframe_") && !available.contains(&name.as_str()) {
            out.warnings.push(format!("{name} is in {MANIFEST} but this application is not built with it"));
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
        assert_eq!(loaded.installed, [Module { package: WEBVIEW.to_string(), native: None }]);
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

    #[test]
    fn the_platform_is_named_as_dotnet_names_it() {
        let p = platform();
        assert!(["win-", "osx-", "linux-"].iter().any(|os| p.starts_with(os)), "{p}");
        if cfg!(all(windows, target_arch = "x86_64")) {
            assert_eq!(p, "win-x64");
            assert_eq!(library_file("lilyframe_webview"), "lilyframe_webview.dll");
        }
    }
}
