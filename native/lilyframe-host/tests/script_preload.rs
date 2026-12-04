//! An Electron window's preload is JS: a world that runs a host's script gets it before the page's scripts, a world
//! that runs none (a Froglet page's: its `send` reaches the main process itself) is not given it, rather than reporting
//! "this JS world cannot run a host's script" at every start of scalpel v3.

use std::path::PathBuf;

use lilyframe_host::grants::Grants;
use lilyframe_host::scripts::{JsWorld, Scripts};
use lilyframe_host::view::ViewOptions;

/// A world that records what it was asked, in order.
struct Records {
    runs_host_scripts: bool,
    asked: Vec<String>,
}

impl JsWorld for Records {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        self.asked.push(name.to_string());
        Ok(if name == "__lily_mutations" { "[]".into() } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        false
    }
    fn eval(&mut self, _: &str, filename: &str) -> Result<(), String> {
        self.asked.push(format!("eval {filename}"));
        Ok(())
    }
    fn runs_host_scripts(&self) -> bool {
        self.runs_host_scripts
    }
}

struct Site(PathBuf);

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a world was asked when the page's scripts started with a preload.
fn started(name: &str, runs_host_scripts: bool) -> Vec<String> {
    let base = std::env::temp_dir().join(format!("lilyframe-host-script-preload-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("index.html"), "<!doctype html><html><body><p>page</p><script>1</script></body></html>").unwrap();
    let _site = Site(base.clone());
    let mut opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let dom = opened.dom.take().unwrap();
    let mut world = Records { runs_host_scripts, asked: Vec::new() };
    let _scripts = Scripts::start_with_preload(
        &mut world,
        &mut opened.view,
        &dom,
        &[],
        (400.0, 300.0),
        opened.live.take(),
        "",
        Grants::default(),
        Some(("unbound-electron-preload.js", "globalThis.preloaded = true;")),
    );
    world.asked
}

#[test]
fn a_world_that_runs_host_scripts_gets_the_preload_between_the_load_and_the_run() {
    let asked = started("js", true);
    let at = |what: &str| asked.iter().position(|a| a == what).unwrap_or_else(|| panic!("{what}: {asked:?}"));
    assert!(at("__lily_load") < at("eval unbound-electron-preload.js"), "{asked:?}");
    assert!(at("eval unbound-electron-preload.js") < at("__lily_run"), "{asked:?}");
}

#[test]
fn a_world_that_runs_no_host_script_is_not_given_the_preload() {
    let asked = started("froglet", false);
    assert!(!asked.iter().any(|a| a.starts_with("eval")), "no preload: {asked:?}");
    assert!(asked.iter().any(|a| a == "__lily_run"), "the page's own start all the same: {asked:?}");
}
