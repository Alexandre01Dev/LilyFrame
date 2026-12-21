//! N2 of the host-live audit's check (2026-11-26): a page that recurses without end must get an error of its own
//! (RangeError), never the end of the host's thread. The bridge was asked no stack size, so QuickJS counted its megabyte
//! from each entry: on a thread of 1 MiB or less `function f() { return f() + 1 } f()` ran off the thread's stack and
//! the process ended (0xC00000FD), by a plain call, eval, forEach, JSON.parse, an accessor or dispatchEvent alike. A
//! world's scripts now get half of what the thread has left when it is made (`jsbridge::script_stack`).
//!
//! The page runs in a child process (this test run again with `LFH_STACK_CHILD`), on a thread of 512 KiB and one of
//! 1 MiB: a process that ends there is this test's failure, not the end of the whole run. Needs `LFH_JSBRIDGE`.

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

const PAGE: &str = r#"<!doctype html><html><head><title>no script ran</title></head><body><p id=p>p</p><script>
const tries = {
  call: () => { function f() { return f() + 1; } f(); },
  evaluated: () => { const g = () => eval('g()'); g(); },
  each: () => { const h = () => [1].forEach(h); h(); },
  parsed: () => { JSON.parse('['.repeat(2000000)); },
  accessor: () => { const o = { get x() { return this.x; } }; return o.x; },
  dispatched: () => { const p = document.getElementById('p'); p.addEventListener('deep', () => p.dispatchEvent(new Event('deep'))); p.dispatchEvent(new Event('deep')); },
};
const out = [];
for (const [name, run] of Object.entries(tries)) {
  try { run(); out.push(name + ':returned'); } catch (e) { out.push(name + ':' + (e && e.constructor ? e.constructor.name : typeof e)); }
}
// The scripts go on after each: the world is whole.
document.title = out.join(' ') + ' alive:' + [1, 2, 3].map((v) => v * 2).join('');
</script></body></html>"#;

const TRIES: [&str; 6] = ["call", "evaluated", "each", "parsed", "accessor", "dispatched"];

/// The page opened and run on a thread of `stack` bytes; its title printed for the parent.
fn child(stack: usize, bridge: String) {
    let run = move || {
        let dir = site(&format!("thread-stack-{stack}"), &[("index.html", PAGE)]);
        let host = LfhHost::new();
        let view = open(&dir, "index.html", Some(&bridge), "");
        let mut t = String::new();
        for _ in 0..200 {
            frames(view, &host, 1);
            t = title(view);
            if t.contains("alive:") {
                break;
            }
        }
        // A frame after it, and the page still answers.
        frames(view, &host, 2);
        println!("TITLE {t}");
        println!("NODES {}", info(view).node_count);
        destroy(view);
        let _ = std::fs::remove_dir_all(&dir);
    };
    std::thread::Builder::new().stack_size(stack).spawn(run).expect("a thread").join().expect("the thread's work");
}

#[test]
fn a_page_that_recurses_without_end_gets_an_error_on_a_small_thread() {
    let Some(bridge) = bridge() else { return };
    if !fonts() {
        return;
    }
    if let Ok(stack) = std::env::var("LFH_STACK_CHILD") {
        child(stack.parse().expect("a size"), bridge);
        return;
    }
    // (The least the header asks, half of it, and a .NET main thread's.)
    for stack in [512usize << 10, 1 << 20, 3 << 19] {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_page_that_recurses_without_end_gets_an_error_on_a_small_thread", "--nocapture", "--test-threads=1"])
            .env("LFH_STACK_CHILD", stack.to_string())
            .output()
            .expect("the test run again");
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "on a thread of {} KiB the process ended ({:?}): a script ran off the thread's stack\n{text}\n{}",
            stack >> 10,
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        let title = text.lines().find_map(|l| l.split_once("TITLE ").map(|p| p.1)).unwrap_or_else(|| panic!("no title on a thread of {} KiB:\n{text}", stack >> 10));
        // Each recursion ended in an error the page caught (QuickJS says RangeError, or InternalError for its parser's
        // depth; a SyntaxError for the JSON is one too), none returned, and the scripts went on.
        for name in TRIES {
            let got = title.split(' ').find_map(|w| w.strip_prefix(&format!("{name}:"))).unwrap_or_else(|| panic!("{name} missing on {} KiB: {title}", stack >> 10));
            // (An error in an event's listener is reported, not thrown to who dispatched it: that one may return.)
            let fine = matches!(got, "RangeError" | "InternalError" | "SyntaxError") || (name == "dispatched" && got == "returned");
            assert!(fine, "{name} on a thread of {} KiB: {got} ({title})", stack >> 10);
        }
        assert!(title.ends_with("alive:246"), "{title}");
        assert!(text.lines().any(|l| l.split_once("NODES ").is_some_and(|n| n.1.trim().parse::<u32>().is_ok_and(|n| n > 3))), "{text}");
    }
}

#[test]
fn scripts_get_half_of_what_the_thread_has_left_32_mib_at_most() {
    use lilyframe_host::jsbridge::script_stack;
    let on = |stack: usize| std::thread::Builder::new().stack_size(stack).spawn(script_stack).unwrap().join().unwrap();
    if on(64 << 20) == Some(0) {
        // (A system that does not say what its threads' stacks are: the bridge's own size, as before.)
        return;
    }
    // A larger thread than FrogLight's: 32 MiB, as deep as Chromium lets a page recurse (QuickJS's megabyte before:
    // Twitch's chat overflowed it).
    assert_eq!(on(128 << 20), Some(32 << 20));
    // Small ones, FrogLight's main thread (64 MiB) among them: half of what is left (a little under half of the thread:
    // the thread's start took some).
    // (macOS gives a thread 12 KiB more than it is asked for, and says so: measured from 128 KiB to 128 MiB.)
    let more = if cfg!(target_os = "macos") { 12 << 10 } else { 0 };
    for stack in [512usize << 10, 1 << 20, 3 << 19, 8 << 20, 64 << 20] {
        let given = on(stack).unwrap_or_else(|| panic!("no script on a thread of {} KiB", stack >> 10));
        assert!(given <= (stack + more) / 2 && given >= stack / 2 - (64 << 10), "{} KiB of a thread of {} KiB", given >> 10, stack >> 10);
    }
    // Too little left to run any script: none (the page then runs without).
    assert_eq!(on(128 << 10), None);
}

/// The depth a page may recurse to on a thread as FrogLight's main one (64 MiB), printed for the parent.
fn deep_child(bridge: String) {
    let run = move || {
        // 3 000 calls of a function with locals (React's commit on Twitch's chat went 1 200 deep: QuickJS's megabyte
        // held 330), then the depth where QuickJS says RangeError.
        let page = r#"<!doctype html><html><head><title>no script ran</title></head><body><script>
function g(a, b, c) { var x = a + 1, y = b + 2, z = c + 3, w = [x, y, z]; return a === 0 ? 0 : 1 + g(a - 1, y, z) + w.length * 0; }
let deep;
try { deep = g(3000, 1, 2); } catch (e) { deep = e && e.constructor ? e.constructor.name : typeof e; }
let n = 0;
function f() { n++; return f() + 1; }
try { f(); } catch (e) {}
document.title = 'deep:' + deep + ' limit:' + n;
</script></body></html>"#;
        let dir = site("thread-stack-deep", &[("index.html", page)]);
        let host = LfhHost::new();
        let view = open(&dir, "index.html", Some(&bridge), "");
        let mut t = String::new();
        for _ in 0..200 {
            frames(view, &host, 1);
            t = title(view);
            if t.starts_with("deep:") {
                break;
            }
        }
        println!("TITLE {t}");
        destroy(view);
        let _ = std::fs::remove_dir_all(&dir);
    };
    std::thread::Builder::new().stack_size(64 << 20).spawn(run).expect("a thread").join().expect("the thread's work");
}

#[test]
fn a_page_recurses_thousands_deep_on_froglights_main_thread() {
    let Some(bridge) = bridge() else { return };
    if !fonts() {
        return;
    }
    if std::env::var("LFH_STACK_DEEP_CHILD").is_ok() {
        deep_child(bridge);
        return;
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_page_recurses_thousands_deep_on_froglights_main_thread", "--nocapture", "--test-threads=1"])
        .env("LFH_STACK_DEEP_CHILD", "1")
        .output()
        .expect("the test run again");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "the process ended ({:?}):\n{text}\n{}", out.status, String::from_utf8_lossy(&out.stderr));
    let title = text.lines().find_map(|l| l.split_once("TITLE ").map(|p| p.1)).unwrap_or_else(|| panic!("no title:\n{text}"));
    assert!(title.starts_with("deep:3000 "), "3 000 calls did not fit: {title}");
    let limit: u32 = title.split("limit:").nth(1).and_then(|n| n.trim().parse().ok()).unwrap_or_else(|| panic!("{title}"));
    assert!(limit >= 5000, "a page recursed only {limit} deep before RangeError: {title}");
}
