//! The keys with the focus in an iframe: its page's alone, its scripts hearing them first and typing in its editing hosts
//! and its fields (an editor in a frame: TinyMCE's), and the page around it, whose own editing host had the focus, told
//! that it lost it, as in Chromium. That page went on taking the keys for its editing host. Through the C ABI, the JS
//! bridge `LFH_JSBRIDGE` names (skipped without it).

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

const PAGE: &str = r#"<!doctype html><html><head><title>start</title></head><body style="margin:0"><div id=ed contenteditable style="height:30px"></div>
<iframe id=f src="frame.html" style="position:absolute;left:50px;top:40px;width:200px;height:150px;border:0"></iframe><script>
const heard = [];
const say = (what) => { heard.push(what); document.title = heard.join(' '); };
addEventListener('message', (e) => { if (e.data === 'up') document.title = 'ready'; else say(e.data); });
for (const t of ['keydown', 'beforeinput']) addEventListener(t, (e) => say('page-' + t + '=' + (e.key || e.data)), true);
for (const t of ['focus', 'blur']) ed.addEventListener(t, () => say('ed-' + t + '=' + (document.activeElement.id || 'body')));
</script></body></html>"#;

const FRAME: &str = r#"<!doctype html><html><body style="margin:0"><div id=e contenteditable style="height:50px"></div><input id=i style="position:absolute;left:0;top:60px;width:150px;height:30px"><script>
const say = (what) => parent.postMessage(what, '*');
addEventListener('keydown', (e) => { say('key=' + e.key); if (e.key === 'q') e.preventDefault(); }, true);
addEventListener('input', (e) => say(e.target.id + '=' + (e.target.id === 'e' ? e.target.textContent : e.target.value)), true);
say('up');
</script></body></html>"#;

#[test]
fn the_keys_of_a_frame_with_the_focus_are_its_pages_alone() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site("frame-keys", &[("index.html", PAGE), ("frame.html", FRAME)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    assert_eq!(until_title(view, &host, "ready", 600), "ready");
    frames(view, &host, 5);
    let key = |key: i32, typed: char| {
        let (typed, mut taken) = (if typed == '\0' { 0 } else { typed as u32 }, 0);
        // SAFETY: a live view and table.
        unsafe {
            assert_eq!(lfh_view_key(view, &host, key, 1, 0, typed, &mut taken), LFH_OK);
            if typed != 0 {
                assert_eq!(lfh_view_text(view, &host, typed), LFH_OK);
            }
            assert_eq!(lfh_view_key(view, &host, key, 0, 0, 0, &mut taken), LFH_OK);
        }
        frames(view, &host, 3);
    };
    const BACKSPACE: i32 = 259;
    // (Digits: the same key on the test's keyboard whatever its layout, their text being given.)
    click(view, &host, 100.0, 15.0);
    frames(view, &host, 3);
    key(49, '1');
    let first = "ed-focus=ed page-keydown=1 page-beforeinput=1";
    assert_eq!(until_title(view, &host, first, 100), first);
    // In the frame's editing host, then in its field: a character, two, one taken back.
    click(view, &host, 100.0, 60.0);
    frames(view, &host, 3);
    key(320, '0');
    key(321, '1');
    key(BACKSPACE, '\0');
    click(view, &host, 100.0, 115.0);
    frames(view, &host, 3);
    key(322, '2');
    key(323, '3');
    key(BACKSPACE, '\0');
    let want = format!("{first} ed-blur=body key=0 e=0 key=1 e=01 key=Backspace e=0 key=2 i=2 key=3 i=23 key=Backspace i=2");
    assert_eq!(until_title(view, &host, &want, 200), want);
    // Back in the page: its keys are its own again.
    click(view, &host, 100.0, 15.0);
    frames(view, &host, 3);
    key(BACKSPACE, '\0');
    let want = format!("{want} ed-focus=ed page-keydown=Backspace page-beforeinput=null");
    assert_eq!(until_title(view, &host, &want, 200), want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}
