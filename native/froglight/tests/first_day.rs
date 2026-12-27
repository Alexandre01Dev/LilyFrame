//! What a project meets the first day, through the built froglight (a hidden window, scripted input): each test a small site
//! and what its page says on the console. Needs the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE; without them it
//! says so and passes.
use std::path::{Path, PathBuf};
use std::process::Command;

/// A site's files in a temporary folder of its own, removed with it.
struct Site(PathBuf);

impl Site {
    fn new(name: &str, files: &[(&str, &str)]) -> Site {
        let folder = std::env::temp_dir().join(format!("froglight-first-day-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        for (path, text) in files {
            let file = folder.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        Site(std::fs::canonicalize(folder).unwrap())
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// froglight with these arguments and this environment, in a hidden window of 600 by 400; None when the bridge and the
/// engine are not both named.
fn froglight(arguments: &[&str], environment: &[(&str, &str)]) -> Option<Command> {
    if std::env::var_os("FROG_JSBRIDGE").is_none() || std::env::var_os("FROG_ENGINE").is_none() {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_froglight"));
    command.args(arguments).args(["--size", "600x400", "--hidden"]).envs(environment.iter().copied());
    Some(command)
}

/// What it said until it ended, well.
fn said(mut command: Command) -> String {
    let out = command.output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{:?}: {text}", out.status);
    text
}

/// What a site's page said, given these steps.
fn page_says(site: &Site, steps: &[&str]) -> Option<String> {
    let folder = site.path().to_string_lossy();
    froglight(&[&["--site", &folder, "--exit-after", "6", "--wait", "300"], steps].concat(), &[]).map(said)
}

/// A project built by Vite with its default settings: every address from the root, in its page, between its modules, asked
/// for by its scripts. The page's module starts, and each module runs once, whichever way it is named.
#[test]
fn a_build_whose_addresses_start_at_the_root_starts() {
    let site = Site::new(
        "root",
        &[
            ("index.html", "<!doctype html><link rel=modulepreload crossorigin href=\"/assets/chunk.js\"><link rel=stylesheet href=\"/assets/s.css\"><p id=out>no</p><script type=module crossorigin src=\"/assets/index.js\"></script>"),
            ("assets/s.css", "p { color: rgb(1, 2, 3) }"),
            ("assets/chunk.js", "globalThis.ran = (globalThis.ran || 0) + 1; export const name = 'chunk';"),
            ("assets/index.js", "import { name } from './chunk.js'; import { later } from '/assets/other.js';
                const lazy = await import('/assets/lazy.js'), data = await (await fetch('/data.json')).json(), missing = (await fetch('/none.json')).status;
                console.log('PROBE', name, later, lazy.name, ran, data.n, missing, getComputedStyle(document.getElementById('out')).color, new URL('./x.png', import.meta.url).href.endsWith('/assets/x.png'));"),
            ("assets/other.js", "import { name } from '/assets/chunk.js'; export const later = 'other ' + name;"),
            ("assets/lazy.js", "import { name as first } from '../assets/chunk.js'; export const name = 'lazy ' + first;"),
            ("data.json", "{\"n\":7}"),
        ],
    );
    let Some(text) = page_says(&site, &[]) else { return };
    assert!(text.contains("PROBE chunk other chunk lazy chunk 1 7 404 rgb(1, 2, 3) true"), "{text}");
}
