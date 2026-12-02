//! A window resized live is drawn once a size: the frame drawn from the resize callback (the page's scripts given the
//! size, laid out, drawn, presented) leaves its picture on screen, and the main loop's frame the resize wakes right after
//! it lays the page out again but presents nothing when that comes out as the same picture. Before, that frame drew and
//! presented every size a second time (scalpel's window resized through 506 sizes: 506 live frames and 920 presents),
//! and three more frames "settled" each size. Needs the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE; without
//! them it says so and passes.
use std::process::Command;

/// A page whose resize listener changes it (its width written into it, as scalpel lays its panes out), in a hidden window
/// of 320x240 given these sizes 250 ms apart (`--resize-window`; its own size again changes nothing): (frames drawn from
/// the resize callback, frames presented by the main loop, frames laid out as the picture on screen and not drawn
/// again), from froglight's exit lines.
fn resized(name: &str, sizes: &[(i32, i32)]) -> Option<(u64, u64, u64)> {
    let (Some(bridge), Some(engine)) = (std::env::var_os("FROG_JSBRIDGE"), std::env::var_os("FROG_ENGINE")) else {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    };
    let dir = std::env::temp_dir().join(format!("froglight-live-resize-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = "<!DOCTYPE html><html><body style=\"margin:0;background:#f4f4f4\"><div id=\"w\" style=\"height:40px;background:#3060c0\"></div><p>Some text to lay out again at each width, some text to lay out again at each width.</p><script>\naddEventListener('resize', function () { document.getElementById('w').style.width = Math.round(innerWidth / 2) + 'px'; console.log('PROBE resize ' + innerWidth); });\n</script></body></html>";
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut args: Vec<String> = ["--size", "320x240", "--wait", "500"].iter().map(|s| s.to_string()).collect();
    for (w, h) in sizes {
        args.extend(["--resize-window".to_string(), format!("{w}x{h}"), "--wait".into(), "250".into()]);
    }
    args.extend(["--exit-after".to_string(), format!("{}", 2 + sizes.len() / 3)]);
    let out = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&dir)
        .args(&args)
        .env("FROG_JSBRIDGE", bridge)
        .env("FROG_ENGINE", engine)
        .env("FROG_WINDOW_HIDDEN_ON_CREATE", "1")
        // (No start-up snapshot: drawn at every frame while shown, it would hide what is counted.)
        .env("FROGLIGHT_STARTUP_SNAPSHOT", "0")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{:?}: {text}", out.status);
    let number = |line_has: &str, before: &str| -> u64 {
        let line = text.lines().find(|l| l.contains(line_has)).unwrap_or_else(|| panic!("no '{line_has}' line: {text}"));
        let words: Vec<&str> = line.split_whitespace().collect();
        let at = words.iter().position(|w| *w == before).unwrap_or_else(|| panic!("{line}"));
        words[at - 1].trim_end_matches([',', ';']).parse().unwrap_or_else(|_| panic!("{line}"))
    };
    let live = number("frames drawn while the window was resized", "frames");
    let presented = number("frames presented", "frames");
    let unchanged = number("frames presented", "laid");
    Some((live, presented, unchanged))
}

fn growing(n: i32) -> Vec<(i32, i32)> {
    (1..=n).map(|i| (320 + 17 * i, 240 + 9 * i)).collect()
}

#[test]
fn a_size_drawn_by_the_resize_callback_is_not_presented_again() {
    let sizes = growing(8);
    let Some((live, presented, unchanged)) = resized("presented", &sizes) else { return };
    // (Each size reached the window through the resize callback, and its page heard it: otherwise this says nothing.)
    assert!(live >= 7, "only {live} frames drawn from the resize callback for 8 sizes");
    // The start's frame, not one more a size (before: 9 for 8 sizes).
    assert!(presented <= 3, "{presented} frames presented by the main loop for 8 sizes drawn live ({live}); {unchanged} not drawn again");
    // The frame each resize wakes still lays the page out (its timers, what the page changed), and finds it on screen.
    assert!(unchanged >= 7, "only {unchanged} frames found the picture on screen for 8 live sizes");
}

#[test]
fn a_size_drawn_by_the_resize_callback_wakes_one_frame_not_four() {
    // The same steps, the window's own size given again (no resize) or 8 new sizes: the frames the main loop laid out
    // apart from those the steps and the heartbeat ask for. Before: 25 more for 8 sizes (the woken frame and three
    // settling it, a few shared with the steps' own); one a size now.
    let Some((_, still_presented, still_unchanged)) = resized("still", &vec![(320, 240); 8]) else { return };
    let Some((live, presented, unchanged)) = resized("grown", &growing(8)) else { return };
    assert!(live >= 7, "only {live} frames drawn from the resize callback for 8 sizes");
    let more = (presented + unchanged) as i64 - (still_presented + still_unchanged) as i64;
    assert!(more <= 12, "{more} more frames laid out for 8 sizes drawn live ({presented} + {unchanged} against {still_presented} + {still_unchanged})");
}
