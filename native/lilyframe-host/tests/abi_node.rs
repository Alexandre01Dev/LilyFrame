//! `lilyframe.node` at the C ABI, with the JS bridge's Node runtime (LFH_JSBRIDGE): a page's programs are its own. Each
//! view hears its own programs only and reaches its own only (writing to, or killing, another view's program does
//! nothing), and a view's programs end when it is destroyed, as a renderer's work ends with its tab. Each program
//! writes a heartbeat file every 20 ms: a heartbeat that stops changing is a program that ended.

#[path = "support/lfh.rs"]
mod lfh;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lfh::*;
use lilyframe_host::ffi::*;

/// A program that says hello with its name and beats into a file (both given as its arguments).
const BEAT: &str = "const fs = require('fs');
const [name, file] = process.argv.slice(2);
console.log('hello from ' + name);
setInterval(() => fs.writeFileSync(file, String(process.hrtime.bigint())), 20);
";

/// A page that starts `beat.js` as `name`, then tries to write to and kill every other program id (none is its own:
/// none may be reached), and shows in its title how many it reached and what its own program wrote.
fn page(name: &str, beat: &Path) -> String {
    format!(
        r#"<!doctype html><html><body><p>p</p><script>
        const node = globalThis.lilyframe.node;
        const {{ id }} = node.start({{ main: 'beat.js', args: [{name:?}, {beat:?}] }});
        let reached = 0;
        for (let i = 1; i < 256; i++) {{
          if (i === id) continue;
          if (node.write(i, 'x') || node.send(i, {{}}) || node.end(i)) reached++;
          node.kill(i);
        }}
        const out = [];
        const show = () => {{ document.title = 'reached ' + reached + ' out ' + out.join('|'); }};
        node.listen(id, {{ onStdout: (t) => {{ out.push(t.trim()); show(); }} }});
        show();
        </script></body></html>"#,
        beat = beat.to_string_lossy()
    )
}

/// Frames of `view` until its title satisfies `done` (5 s at most): the title then.
fn until(view: *mut LfhView, host: &LfhHost, done: impl Fn(&str) -> bool) -> String {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        frames(view, host, 1);
        let t = title(view);
        if done(&t) || Instant::now() > deadline {
            return t;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Whether the program beating into `file` still beats (its file changes within 300 ms).
fn beats(file: &Path) -> bool {
    let before = std::fs::read_to_string(file).unwrap_or_default();
    std::thread::sleep(Duration::from_millis(300));
    let after = std::fs::read_to_string(file).unwrap_or_default();
    !after.is_empty() && after != before
}

fn site_for(name: &str, beat: &Path) -> PathBuf {
    site(&format!("node-{name}"), &[("beat.js", BEAT), ("index.html", &page(name, beat))])
}

#[test]
fn a_pages_programs_are_its_own_and_end_with_its_view() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let host = LfhHost::new();
    let beats_dir = site("node-beats", &[]);
    let (beat_a, beat_b) = (beats_dir.join("a.beat"), beats_dir.join("b.beat"));
    let (site_a, site_b) = (site_for("a", &beat_a), site_for("b", &beat_b));

    let a = open(&site_a, "index.html", Some(&bridge), "capability node\n");
    assert_eq!(info(a).granted, LFH_GRANT_NODE);
    let t = until(a, &host, |t| t.contains("hello"));
    if t.contains("reached") && !t.contains("hello") && !beats(&beat_a) {
        // A bridge without the Node runtime (QuickJS, Windows) has no lilyframe.node to start one with.
        eprintln!("no Node runtime in this bridge: skipped ({t})");
        destroy(a);
        return;
    }
    assert_eq!(t, "reached 0 out hello from a", "a hears its program");
    assert!(beats(&beat_a), "a's program runs");

    // b starts its own while a's runs: it reaches none of a's, kills none, and hears its own only.
    let b = open(&site_b, "index.html", Some(&bridge), "capability node\n");
    let t = until(b, &host, |t| t.contains("hello"));
    assert_eq!(t, "reached 0 out hello from b", "b reached no program of a's and heard its own only");
    frames(a, &host, 3);
    assert_eq!(title(a), "reached 0 out hello from a", "a heard nothing of b's program");
    assert!(beats(&beat_a), "b's kill of every other id left a's program running");
    assert!(beats(&beat_b));

    // a's view destroyed: its program ends with it; b's runs on.
    destroy(a);
    std::thread::sleep(Duration::from_millis(100));
    assert!(!beats(&beat_a), "a's program ended with its view");
    assert!(beats(&beat_b), "b's program is b's");
    frames(b, &host, 3);
    assert_eq!(title(b), "reached 0 out hello from b", "nothing of a's end reached b");

    destroy(b);
    std::thread::sleep(Duration::from_millis(100));
    assert!(!beats(&beat_b), "b's program ended with its view");
    for dir in [site_a, site_b, beats_dir] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn a_view_not_granted_node_starts_nothing() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let host = LfhHost::new();
    let beats_dir = site("node-refused-beats", &[]);
    let beat = beats_dir.join("c.beat");
    let dir = site_for("c", &beat);
    let view = open(&dir, "index.html", Some(&bridge), "capability pty\n");
    assert_eq!(info(view).granted, LFH_GRANT_PTY);
    for _ in 0..20 {
        frames(view, &host, 1);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!title(view).contains("hello"), "{}", title(view));
    assert!(!beat.exists(), "no program ran");
    destroy(view);
    for dir in [dir, beats_dir] {
        let _ = std::fs::remove_dir_all(dir);
    }
}
