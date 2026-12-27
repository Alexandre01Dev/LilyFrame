//! A page's timers run between two frames of the screen, not one frame each: a page given many messages at once drew one
//! picture a timer, and spent its time waiting for the screen to take them, what the user typed waiting too. What an
//! animation frame changes is still drawn in that very frame. Needs the bridge in FROG_JSBRIDGE and the engine in
//! FROG_ENGINE. Set REQUIRE_FROGLIGHT=1 in release checks to fail on a missing runtime.
use std::process::Command;

/// A page whose `script` counts its turns in `n`, a second long: how many it had, and how many frames were presented in
/// the process's life (froglight's exit line).
fn turns_and_frames(name: &str, script: &str) -> Option<(u64, u64)> {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        assert!(std::env::var("REQUIRE_FROGLIGHT").as_deref() != Ok("1"),
            "FROG_JSBRIDGE and FROG_ENGINE are required for timer checks");
        eprintln!("SKIP: FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    };
    let dir = std::env::temp_dir().join(format!("froglight-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = format!(
        "<!DOCTYPE html><html><body style=\"margin:0\"><div id=\"b\" style=\"width:20px;height:20px;background:#7a4\"></div><script>
let n = 0, on = true;
const move = () => {{ n++; document.getElementById('b').style.marginLeft = (n % 150) + 'px'; }};
{script}
setTimeout(() => {{ on = false; console.log('PROBE turns ' + n); }}, 1000);
</script></body></html>"
    );
    std::fs::write(dir.join("index.html"), page).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&dir)
        .args(["--size", "200x120", "--exit-after", "4"])
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .env("FROG_WINDOW_HIDDEN_ON_CREATE", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{:?}: {text}", out.status);
    let before = |after: &str| -> u64 {
        let words: Vec<&str> = text.split_whitespace().collect();
        let at = words.windows(2).position(|w| w == [after, "presented"] || w == [after, "presented,"]).unwrap_or_else(|| panic!("no frame count: {text}"));
        words[at - 1].trim_end_matches(',').parse().unwrap_or_else(|_| panic!("{text}"))
    };
    let turns = text.split("PROBE turns ").nth(1).and_then(|t| t.split_whitespace().next()).unwrap_or_else(|| panic!("the page's timers did not run: {text}"));
    Some((turns.parse().unwrap(), before("frames")))
}

#[test]
fn a_chain_of_timers_runs_between_the_frames() {
    let Some((turns, frames)) = turns_and_frames("timers", "const next = () => { move(); if (on) setTimeout(next, 0); }; next();") else { return };
    assert!(turns >= 2 * frames, "{turns} timers for {frames} frames presented: one waits for each frame");
    assert!(frames >= 20, "only {frames} frames presented in a second of changes");
}

#[test]
fn an_animation_frame_is_drawn_in_its_own_frame() {
    let Some((turns, frames)) = turns_and_frames("frames", "const next = () => { move(); if (on) requestAnimationFrame(next); }; requestAnimationFrame(next);") else { return };
    // (A few more: the page's first frames, and its last.)
    assert!(frames + 5 >= turns && frames <= turns + 12, "{turns} animation frames, {frames} frames presented");
}
