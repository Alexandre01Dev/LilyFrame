//! `lilyframe.node` through the built froglight (a hidden window, scripted input), on the NodeBackend example
//! (examples/NodeBackend): its page starts its back-end (a Node program on an isolate of froglight's process), which
//! answers by messages, stdout and its exit; a page not granted `node` has no `lilyframe.node`. Needs the bridge in
//! FROG_JSBRIDGE and the engine in FROG_ENGINE; without them it says so and passes.
use std::path::PathBuf;
use std::process::Command;

fn site() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/NodeBackend/site")
}

/// froglight's output on the example (`?demo`: it hashes its text and writes a line to the back-end's stdin once
/// loaded), granted `grant` when there is one, with `steps` after it loaded; None when the bridge and the engine are not
/// both named.
fn run(name: &str, grant: Option<&str>, steps: &[&str]) -> Option<String> {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    };
    // (A folder of its own to run in: the engine writes its log where it runs, never in the example's site.)
    let cwd = std::env::temp_dir().join(format!("froglight-node-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&cwd).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_froglight"));
    command
        .current_dir(&cwd)
        .arg("--site")
        .arg(site())
        .args(["--page", "index.html?demo", "--size", "900x620", "--app", "--hidden", "--exit-after", "8"]);
    if let Some(grant) = grant {
        command.args(["--grant", grant]);
    }
    let out = command.args(steps).env("FROG_JSBRIDGE", bridge).env("FROG_ENGINE", engine).output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&cwd);
    assert!(out.status.success(), "{:?}: {text}", out.status);
    Some(text)
}

#[test]
fn the_back_end_answers_its_page_and_ends_when_asked() {
    // Once loaded, the page asks; then Quit is pressed (its back-end disconnects and ends with 0).
    let Some(text) = run("granted", Some("node"), &["--wait", "1000", "--click", "619,295", "--wait", "800"]) else { return };
    assert!(text.contains("BACKEND stdout back-end started: Node v"), "its stdout: {text}");
    assert!(text.contains("BACKEND hello v") && text.contains("files=backend.js,index.html"), "its first message, run in the site's folder: {text}");
    // SHA-256 of "Hello from the page", as `shasum -a 256` gives it: the page's message reached the program and its
    // answer came back.
    assert!(text.contains("BACKEND hash af092ca1e4beb899139f7c24f01ddc4714b7bb87e3f1bd46ca87bc3dce215391"), "{text}");
    assert!(text.contains("BACKEND stdout stdin: A LINE FOR STDIN"), "what the page wrote to its stdin: {text}");
    assert!(text.contains("BACKEND stdout quitting: the page asked"), "{text}");
    assert!(text.contains("BACKEND exit 0"), "disconnected and its stdin paused, nothing keeps it alive: {text}");
}

#[test]
fn a_page_not_granted_node_has_no_lilyframe_node() {
    let Some(text) = run("refused", None, &["--wait", "600"]) else { return };
    assert!(text.contains("BACKEND unavailable"), "{text}");
    assert!(!text.contains("BACKEND stdout"), "nothing started: {text}");
}
