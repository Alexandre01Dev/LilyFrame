//! A frame that comes out as the picture already on screen is not drawn again, whatever woke it: a page whose timer
//! fires fifty times a second and changes nothing is presented a few times in two seconds (VS Code's window at rest,
//! woken four times a second, kept its Metal drawables that way); a page whose timer changes its colour is presented at
//! each change. Needs the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE; without them it says so and passes.
use std::process::Command;

/// A page with a timer every 20 ms, `body` its work: how many frames were presented and how many were laid out as the
/// picture on screen, over two seconds (froglight's exit line).
fn frames_with(body: &str) -> Option<(u64, u64)> {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    };
    let dir = std::env::temp_dir().join(format!("froglight-unchanged-{}-{}", std::process::id(), body.len()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = format!(
        "<!DOCTYPE html><html><body style=\"margin:0;background:#00ff00\"><script>\nlet n = 0;\nsetInterval(function () {{ n++; if (n === 25) console.log('PROBE ticking'); {body} }}, 20);\n</script></body></html>"
    );
    std::fs::write(dir.join("index.html"), page).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&dir)
        .args(["--size", "200x120", "--exit-after", "2"])
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .env("FROG_WINDOW_HIDDEN_ON_CREATE", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{:?}: {text}", out.status);
    // (Without its scripts the page has nothing to wake it: the counts would say nothing.)
    assert!(text.contains("PROBE ticking"), "the page's timer did not run: {text}");
    let line = text.lines().find(|l| l.contains("frames presented")).unwrap_or_else(|| panic!("no frame count: {text}"));
    let words: Vec<&str> = line.split_whitespace().collect();
    let number = |after: &str| -> u64 {
        let at = words.iter().position(|w| *w == after).unwrap_or_else(|| panic!("{line}"));
        words[at - 1].trim_end_matches(',').parse().unwrap_or_else(|_| panic!("{line}"))
    };
    Some((number("frames"), number("laid")))
}

#[test]
fn a_timer_that_changes_nothing_presents_no_frame() {
    // (The same value written again and again: the page is touched, its picture is not.)
    let Some((presented, unchanged)) = frames_with("document.body.dataset.n = 'same'; document.title = 'still';") else { return };
    assert!(presented <= 8, "{presented} frames presented for a picture that never changed ({unchanged} not drawn again)");
    assert!(unchanged >= 10, "only {unchanged} frames laid out and not drawn again: did the timer wake the window? ({presented} presented)");
}

#[test]
fn a_timer_that_changes_the_picture_presents_each_change() {
    // (A colour every five ticks, a tenth of a second: about twenty changes in the two seconds.)
    let Some((presented, _)) = frames_with("if (n % 5 === 0) document.body.style.background = (n / 5) % 2 ? '#0000ff' : '#00ff00';") else { return };
    assert!(presented >= 10, "only {presented} frames presented for a colour that changed every 100 ms");
}
