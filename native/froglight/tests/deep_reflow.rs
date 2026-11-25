//! FrogLight opened on a page whose script recurses to the end of its stack and there asks for a box: the reflow runs on
//! the main thread under the script's frames (the audit's counter-check of 2026-11-25, C-1: FrogLight gives the bridge a
//! stack size of 0, which N4 took as all of its 64 MiB but 256 KiB, and a 6 KB page of 500 nested divs ended it, "thread
//! 'main' has overflowed its stack"). Runs the built froglight with the bridge in FROG_JSBRIDGE and the engine in
//! FROG_ENGINE (a window, hidden); without them it says so and passes, the bridge's own test covering the stack it leaves
//! (lilyframe-jsbridge, a_host_called_at_the_scripts_deepest_keeps_its_reserve_under_them).
use std::process::Command;

/// The audit's page: 500 nested divs, a script that recurses until the stack ends and at the deepest level it can
/// changes a style and reads a box (a forced reflow), then says how deep it was.
fn page() -> String {
    let mut html = String::from(
        "<!DOCTYPE html><html><head><style>div { padding-left: 1px; border-left: 1px solid red; margin: calc(1px + 0.1%); }</style></head><body>",
    );
    html.push_str(&"<div>".repeat(500));
    html.push_str("<p id=\"leaf\">leaf</p>");
    html.push_str(&"</div>".repeat(500));
    html.push_str(
        "<script>
const leaf = document.getElementById('leaf');
let depth = 0;
function f(n) { try { return f(n + 1); } catch (e) { leaf.style.width = (n % 50) + 10 + 'px'; depth = n; return leaf.offsetWidth; } }
const w = f(0);
console.log('PROBE reflow at depth ' + depth + ', width ' + w);
</script></body></html>",
    );
    html
}

#[test]
fn a_reflow_asked_at_the_scripts_deepest_on_a_page_500_levels_deep_leaves_froglight_running() {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return;
    };
    let site = std::env::temp_dir().join(format!("froglight-deep-reflow-{}", std::process::id()));
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("index.html"), page()).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&site)
        .args(["--hidden", "--exit-after", "3"])
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&site);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!text.contains("overflowed its stack"), "{text}");
    assert!(out.status.success(), "{:?}: {text}", out.status);
    assert!(text.contains("PROBE reflow at depth"), "the script did not reach its reflow: {text}");
}
