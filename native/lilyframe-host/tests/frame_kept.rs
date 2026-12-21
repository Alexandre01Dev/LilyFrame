//! An iframe's page is loaded once for as long as its element stays in the document, whatever the page around it
//! changes of it or around it (its size, its attributes other than its src, its container's class or style, siblings
//! put in or taken out): Chromium navigates a frame only when its src changes or its element is inserted again. Through
//! the C ABI (`lfh_view_open_site`), the JS bridge `LFH_JSBRIDGE` names (skipped without it).

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

/// The iframe's page: says it started, each time it does.
const FRAME: &str = r#"<!doctype html><html><body><p>frame</p><script>
parent.postMessage('up', '*');
addEventListener('message', (e) => { if (e.data === 'ping') parent.postMessage('pong', '*'); });
// (Its new size is what its resize event reads.)
addEventListener('resize', () => parent.postMessage('size ' + innerWidth + 'x' + innerHeight + ' ' + matchMedia('(min-width: 250px)').matches, '*'));
</script></body></html>"#;

/// The page: once the frame is up, one change after another (each given time to be drawn), the frame's starts counted
/// after each.
const PAGE: &str = r#"<!doctype html><html><head><title>start</title>
<style>.a { display: block } .b { display: flex; gap: 4px } .c { display: grid } .hover:hover { outline: 1px solid red }</style>
</head><body>
<div id=box class=a><p id=before>before</p><iframe id=f src="frame.html" style="width:200px;height:100px"></iframe></div>
<script>
const f = document.getElementById('f'), box = document.getElementById('box');
let loads = 0;
const out = [], sizes = [];
addEventListener('message', (e) => {
  if (e.data === 'up') loads++;
  if (String(e.data).startsWith('size ')) sizes.push(e.data.slice(5));
  if (e.data === 'pong') document.title = out.join(' ') + ' / still running / ' + sizes[0];
});
const steps = [
  ['resize', () => { f.style.height = '150px'; f.style.width = '300px'; }],
  ['attributes', () => { f.setAttribute('title', 'challenge'); f.tabIndex = 0; f.setAttribute('aria-hidden', 'false'); }],
  ['class', () => { box.className = 'b'; }],
  ['grid', () => { box.className = 'c hover'; }],
  ['sibling', () => { box.insertBefore(document.createElement('span'), f); }],
  ['removed', () => { document.getElementById('before').remove(); }],
  ['position', () => { box.style.position = 'absolute'; box.style.top = '40px'; }],
  ['opacity', () => { box.style.opacity = '0.5'; box.style.transform = 'translateX(3px)'; }],
  ['hidden', () => { box.style.visibility = 'hidden'; }],
  ['visible', () => { box.style.visibility = 'visible'; }],
  ['frame-style', () => { f.style.border = '0'; f.style.display = 'block'; }],
  ['scrolling', () => { f.setAttribute('scrolling', 'no'); }],
  ['name', () => { f.name = 'renamed'; }],
  ['sandbox', () => { f.setAttribute('sandbox', 'allow-scripts allow-same-origin'); }],
  // (What does navigate it: its src set to another address. Its new page says it started.)
  ['navigated', () => { f.src = 'frame.html?again'; }],
];
let i = 0;
const step = () => {
  if (i > 0) out.push(steps[i - 1][0] + ':' + loads);
  // (Last, the frame's page asked whether it still runs, its page compiled again for its scrolling.)
  if (i === steps.length) { f.contentWindow.postMessage('ping', '*'); return; }
  steps[i++][1]();
  setTimeout(step, 120);
};
const wait = () => loads ? setTimeout(step, 120) : setTimeout(wait, 20);
wait();
</script></body></html>"#;

#[test]
fn an_iframes_page_is_loaded_once_whatever_the_page_changes_of_it_or_around_it() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site("frame-kept", &[("index.html", PAGE), ("frame.html", FRAME)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "resize:1 attributes:1 class:1 grid:1 sibling:1 removed:1 position:1 opacity:1 hidden:1 visible:1 frame-style:1 \
                scrolling:1 name:1 sandbox:1 navigated:2 / still running / 300x150 true";
    let mut got = String::new();
    for _ in 0..1500 {
        frames(view, &host, 1);
        got = title(view);
        if got != "start" && !got.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(got, want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}
