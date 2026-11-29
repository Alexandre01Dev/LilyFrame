//! FrogLight's page zoom against what Chromium does, through the built froglight (a hidden window, scripted input):
//! Ctrl (Cmd on a Mac) and = zoom the page whatever has the focus, a textarea being edited too (VS Code's editor is one);
//! a trackpad pinch reaches the page first as Chromium sends it (a wheel with Ctrl held, deltaY -100 ln(scale) in
//! pixels, the legacy wheelDeltaY a notch), and magnifies the page only when the page let it through and
//! `--pinch-zoom` is on. Needs the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE; without them it says so and
//! passes.
use std::process::Command;

/// A page with its textarea focused that logs its size and the wheels it hears; `?take` keeps the wheels for itself.
const PAGE: &str = "<!DOCTYPE html><html><body><textarea id=\"t\"></textarea><script>
document.getElementById('t').focus();
addEventListener('resize', function () { console.log('PROBE resize ' + innerWidth); });
addEventListener('wheel', function (e) {
  console.log('PROBE wheel ctrl=' + e.ctrlKey + ' deltaY=' + e.deltaY.toFixed(2) + ' notch=' + (e.wheelDeltaY > 0) + ' mode=' + e.deltaMode);
  if (location.search.indexOf('take') >= 0) e.preventDefault();
}, { passive: false });
</script></body></html>";

/// froglight's output on the page with these arguments, or None when the bridge and the engine are not both named.
fn run(name: &str, page: &str, args: &[&str]) -> Option<String> {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    };
    let site = std::env::temp_dir().join(format!("froglight-page-zoom-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("index.html"), PAGE).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&site)
        .args(["--page", page, "--size", "600x400", "--hidden", "--exit-after", "8", "--wait", "300"])
        .args(args)
        .args(["--wait", "300"])
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&site);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{:?}: {text}", out.status);
    Some(text)
}

#[test]
fn ctrl_and_equal_zoom_the_page_while_a_textarea_is_being_edited() {
    let chord = if cfg!(target_os = "macos") { "meta+equal" } else { "ctrl+equal" };
    let Some(text) = run("keys", "index.html", &["--chord", chord]) else { return };
    assert!(text.contains("zoom 110 %"), "the page is not zoomed: {text}");
    assert!(text.contains("PROBE resize 545"), "the page did not hear its new width: {text}");
}

#[cfg(target_os = "macos")]
#[test]
fn a_pinch_reaches_the_page_as_chromium_sends_it_and_magnifies_only_what_the_page_lets_through() {
    // 1.5 in four steps: Chromium's wheel, -100 ln(1.5) = -40.55 px, Ctrl held, a notch up, in pixels.
    let wheel = "PROBE wheel ctrl=true deltaY=-40.55 notch=true mode=0";
    let Some(kept) = run("pinch", "index.html", &["--pinch", "1.5,4"]) else { return };
    assert!(kept.contains(wheel), "{kept}");
    assert!(kept.contains("pinch 1.50"), "the page let the pinch through: magnified {kept}");
    let Some(taken) = run("taken", "index.html?take", &["--pinch", "1.5,4"]) else { return };
    assert!(taken.contains(wheel), "{taken}");
    assert!(taken.contains("pinch 1.00"), "the page took the pinch (preventDefault): not magnified {taken}");
    let Some(off) = run("off", "index.html", &["--pinch-zoom", "off", "--pinch", "1.5,4"]) else { return };
    assert!(off.contains(wheel), "the page still hears the pinch: {off}");
    assert!(off.contains("pinch 1.00"), "--pinch-zoom off: not magnified {off}");
}
