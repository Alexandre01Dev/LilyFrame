//! A page's time goes on while its first scripts run, as in a browser: `performance.now()` sees what they took, and a timer
//! set at the end of them, or in `load`, comes after its delay. Before, the page was told that its clock goes on with its
//! first pump, once they had all run: its clock stood still until then, and a timer counted from the page's start
//! (`setTimeout(f, 400)` in `load`, after 2.8 s of scripts, came 16 ms later; Chromium 152: 402). Through the C ABI
//! (`lfh_view_open_site`), with the JS bridge `LFH_JSBRIDGE` names (skipped without it).

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::LfhHost;

const PAGE: &str = r#"<!doctype html><html><head><title>start</title></head><body><script>
const said = [];
const work = (where) => {
  const d = Date.now(), p = performance.now();
  while (Date.now() - d < 300);
  const saw = performance.now() - p, set = Date.now();
  said.push(new Promise((ok) => setTimeout(() => {
    const after = Date.now() - set;
    ok(where + (saw >= 290 && saw < 5000 ? ' saw its time' : ' saw ' + saw) + (after >= 198 ? ', its timer waited' : ', its timer came after ' + after));
  }, 200)));
};
work('a script');
</script><script>
work('another');
addEventListener('load', () => { work('load'); Promise.all(said).then((all) => { document.title = all.join('; '); }); });
</script></body></html>"#;

#[test]
fn time_goes_on_while_a_pages_first_scripts_run() {
    let Some(bridge) = bridge() else { return };
    if !fonts() {
        return;
    }
    let dir = site("first-scripts-clock", &[("index.html", PAGE)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while title(view) == "start" && std::time::Instant::now() < end {
        frames(view, &host, 1);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let said = title(view);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(said, "a script saw its time, its timer waited; another saw its time, its timer waited; load saw its time, its timer waited");
}
