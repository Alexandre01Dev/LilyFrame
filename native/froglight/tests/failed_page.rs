//! A page that fails ends alone (lilyframe-host's failed.rs), through the built froglight in a hidden window: a panic at a
//! named stage of its work (LILYFRAME_FAULT, which builds with debug assertions know), and the program goes on to its own
//! end, its black box report written, the page's scripts heard no more. A capture ends there, as it did. Needs the bridge
//! in FROG_JSBRIDGE and the engine in FROG_ENGINE; without them it says so and passes.
#![cfg(debug_assertions)]

use std::process::Command;

/// Changes and tells its text thirty times a second; `?reads` has it laid out from its script too.
const PAGE: &str = "<!DOCTYPE html><html><head><title>Ticks</title></head><body><p id=p>0</p><script>
var n = 0;
setInterval(function () {
  document.getElementById('p').textContent = 'tick ' + ++n;
  if (location.search == '?reads') document.body.offsetHeight;
  console.log('PROBE tick ' + n);
}, 33);
</script></body></html>";

struct Ran {
    status: std::process::ExitStatus,
    text: String,
    reports: Vec<String>,
}

/// froglight on the page with this fault, or None when the bridge and the engine are not both named.
fn run(name: &str, page: &str, fault: &str, args: &[&str]) -> Option<Ran> {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    };
    let folder = std::env::temp_dir().join(format!("froglight-failed-page-{name}-{}", std::process::id()));
    let (site, reports) = (folder.join("site"), folder.join("reports"));
    std::fs::create_dir_all(&site).unwrap();
    std::fs::create_dir_all(&reports).unwrap();
    std::fs::write(site.join("index.html"), PAGE).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&site)
        .args(["--page", page, "--size", "400x300", "--hidden", "--exit-after", "4"])
        .args(args)
        .current_dir(&folder)
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .env("FROG_TRACE_DIR", &reports)
        .env("LILYFRAME_FAULT", fault)
        .output()
        .unwrap();
    let mut told = Vec::new();
    let mut folders = vec![reports];
    while let Some(entry) = folders.pop() {
        for one in std::fs::read_dir(entry).unwrap().flatten().map(|e| e.path()) {
            if one.is_dir() {
                folders.push(one);
            } else if one.file_name().is_some_and(|n| n == "resume.md") {
                told.push(std::fs::read_to_string(one).unwrap());
            }
        }
    }
    let _ = std::fs::remove_dir_all(&folder);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    Some(Ran { status: out.status, text, reports: told })
}

#[test]
fn a_page_that_fails_at_any_stage_ends_alone() {
    // (The fault: the stage, how many times it goes by first, how many times it fails.)
    for (name, page, fault, scripts_ran) in [
        ("opening", "index.html", "opening 0 1", false),
        ("layout", "index.html", "layout 0 1", false),
        ("frame", "index.html", "frame 0 1", false),
        ("recompile", "index.html", "recompile 5 1", true),
        ("under-a-script", "index.html?reads", "layout 8 1", true),
        ("later-frame", "index.html", "frame 8 1", true),
    ] {
        let Some(ran) = run(name, page, fault, &[]) else { return };
        let text = &ran.text;
        let stage = fault.split(' ').next().unwrap();
        assert!(ran.status.success(), "{name}: {:?}: {text}", ran.status);
        assert_eq!(text.matches(&format!("lilyframe: a panic in the page's {stage}: ")).count(), 1, "{name}: {text}");
        assert!(text.contains("exit: working set"), "{name}: the program came to its own end: {text}");
        // (Four seconds of ticks are a hundred.)
        let ticks = text.matches("PROBE tick ").count();
        assert!(if scripts_ran { (1..60).contains(&ticks) } else { ticks == 0 }, "{name}: {ticks} ticks: {text}");
        assert_eq!(ran.reports.len(), 1, "{name}: {text}");
        assert!(ran.reports[0].contains("a fault a test asked for"), "{name}: {}", ran.reports[0]);
    }
}

#[test]
fn the_page_shown_for_one_that_failed_fails_once_and_no_more() {
    let Some(ran) = run("again", "index.html", "frame 4 2", &[]) else { return };
    assert!(ran.status.success(), "{:?}: {}", ran.status, ran.text);
    assert_eq!(ran.text.matches("lilyframe: a panic in the page's frame: ").count(), 2, "{}", ran.text);
    assert!(ran.text.contains("exit: working set"), "{}", ran.text);
}

#[test]
fn a_capture_of_a_page_that_fails_ends_the_run() {
    let Some(ran) = run("capture", "index.html", "frame 1 1", &["--capture", "page.bmp"]) else { return };
    assert_eq!(ran.status.code(), Some(101), "{}", ran.text);
    assert!(!ran.text.contains("the page is shown no more"), "{}", ran.text);
    assert_eq!(ran.reports.len(), 1, "{}", ran.text);
}
