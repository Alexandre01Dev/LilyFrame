//! A script that goes to a fragment (`location.hash`, `location.replace`, `link.click()`) scrolls its page at once, in a
//! window and in an iframe, from the page around it too; a real click on such a link scrolls once, and not at all when the
//! page cancelled it. What each test awaits is what Edge 159 answered for the same pages. Through the C ABI
//! (`lfh_view_open_site`), the JS bridge `LFH_JSBRIDGE` names (skipped without it).

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

/// Opens the page `html` of a folder with `files`, has `then` do what a user does once its title is `ready`, and awaits
/// `want` as its title.
fn shows(name: &str, html: &str, files: &[(&str, &str)], ready: &str, then: impl Fn(*mut LfhView, &LfhHost), want: &str) {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let mut all = vec![("index.html", html)];
    all.extend_from_slice(files);
    let dir = site(name, &all);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    if !ready.is_empty() {
        assert_eq!(until_title(view, &host, ready, 600), ready);
        frames(view, &host, 3);
        then(view, &host);
    }
    assert_eq!(until_title(view, &host, want, 300), want, "{name}");
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// #low at 1,000 px, `<a name=old>` with nothing in it at 2,020, #in 500 px into a box 200 px high at 3,040.
const LONG: &str = r##"<div style="height:1000px"><a id=link href="#low">x</a></div><p id=low style="margin:0;height:20px">low</p>
<div style="height:1000px"></div><a name=old></a><div style="height:1020px"></div>
<div id=box style="height:200px;overflow:auto"><div style="height:500px"></div><p id=in style="margin:0;height:20px">in</p><div style="height:900px"></div></div>
<div style="height:2000px"></div>"##;

const WAYS: &str = r##"
const say = (w, f) => { try { f(); } catch (e) { return e.name; } return Math.round(w.scrollY); };
const ways = (w, d) => { const l = w.location, out = [], again = () => { w.history.replaceState(null, '', l.pathname); w.scrollTo(0, 0); };
  const go = (f) => { out.push(say(w, f)); again(); };
  go(() => { l.hash = 'low'; }); go(() => l.replace(l.pathname + '#low')); go(() => { l.href = l.pathname + '#low'; }); go(() => d.getElementById('link').click());
  go(() => { l.hash = 'old'; }); go(() => { l.hash = 'in'; }); out.push(d.getElementById('box').scrollTop);
  go(() => { w.scrollTo(0, 700); l.hash = 'none'; }); go(() => { w.scrollTo(0, 700); l.hash = 'top'; }); go(() => { w.scrollTo(0, 700); l.href = l.pathname + '#'; });
  return out.join(' '); };"##;

const WANT: &str = "1000 1000 1000 1000 2020 3040 500 700 0 0";

fn page(body: &str, script: &str) -> String {
    format!("<!doctype html><html><head><title>start</title></head><body style=\"margin:0\">{body}<script>{WAYS}\n{script}</script></body></html>")
}

#[test]
fn a_script_that_goes_to_a_fragment_scrolls_the_window_at_once() {
    let html = page(LONG, "addEventListener('load', () => setTimeout(() => { document.title = ways(window, document); }, 50));");
    shows("fragments-window", &html, &[], "", |_, _| {}, WANT);
}

/// In an iframe, by its own script and by the page around it, which stays where it is.
#[test]
fn a_script_that_goes_to_a_fragment_scrolls_its_iframe() {
    let child = page(LONG, "");
    let frame = "<iframe id=f src=child.html style='width:300px;height:200px;border:0;display:block'></iframe><div style='height:3000px'></div>";
    let html = page(
        frame,
        "document.getElementById('f').onload = (e) => setTimeout(() => { const w = e.target.contentWindow; w.mark = 1;
           document.title = [w.eval('ways(window, document)'), ways(w, w.document), scrollY, w.mark].join(' | '); }, 50);",
    );
    shows("fragments-iframe", &html, &[("child.html", &child)], "", |_, _| {}, &format!("{WANT} | {WANT} | 0 | 1"));
}

/// `scroll-margin` and `scroll-padding`: `scrollIntoView()` keeps the same room.
#[test]
fn a_fragment_keeps_the_room_its_style_asks() {
    let html = page(
        &format!("<style>html {{ scroll-padding-top: 10% }} #low {{ scroll-margin-top: 70px }} #box {{ scroll-padding: 15px }}</style>{LONG}"),
        "addEventListener('load', () => setTimeout(() => { const out = [], $ = (id) => document.getElementById(id);
           const go = (f) => { scrollTo(0, 0); $('box').scrollTop = 0; f(); out.push(scrollY, $('box').scrollTop); };
           go(() => { location.hash = 'low'; }); go(() => $('low').scrollIntoView()); go(() => { location.hash = 'in'; }); go(() => $('in').scrollIntoView());
           document.title = out.join(' '); }, 50));",
    );
    // (A tenth of the window's 300 px; #in shows 15 px into the box, whose top is the window's to bring.)
    shows("fragments-room", &html, &[], "", |_, _| {}, "900 0 900 0 3025 485 3025 485");
}

/// A click of the user's on a link of a bar that stays in place: the page goes where its DOM has it (`scroll-margin`
/// counted), once; it goes nowhere when the page cancelled the click.
#[test]
fn a_real_click_scrolls_once_and_a_cancelled_one_does_not() {
    let bar = |cancel: &str| {
        page(
            &format!("<style>#low {{ scroll-margin-top: 70px }}</style><a href='#low' id=go style='position:fixed;left:0;top:0;width:200px;height:50px;background:#ccc'>go</a>{LONG}"),
            &format!(
                "let n = 0; const seen = []; document.addEventListener('scroll', () => seen.push(Math.round(scrollY))); {cancel}
                 document.getElementById('go').addEventListener('click', () => setTimeout(() => {{ document.title = [scrollY, location.hash, seen.join()].join(' '); }}, 200));
                 addEventListener('load', () => {{ document.title = 'ready'; }});"
            ),
        )
    };
    shows("fragments-click", &bar(""), &[], "ready", |view, host| click(view, host, 60.0, 25.0), "930 #low 930");
    let cancel = "document.getElementById('go').addEventListener('click', (e) => e.preventDefault());";
    shows("fragments-cancelled", &bar(cancel), &[], "ready", |view, host| click(view, host, 60.0, 25.0), "0");
}

/// Back is where the window was when it left, once `popstate` is heard; so is forward.
#[test]
fn back_from_a_fragment_is_where_the_window_was() {
    let html = page(
        LONG,
        "const wait = (ms) => new Promise((r) => setTimeout(r, ms)), at = () => Math.round(scrollY) + location.hash;
         addEventListener('load', async () => { await wait(50); const out = []; scrollTo(0, 300); location.hash = 'low'; await wait(50); scrollBy(0, 40); await wait(50);
           for (const step of [-1, 1]) { await new Promise((r) => { onhashchange = r; history.go(step); }); out.push(at()); } document.title = out.join(' '); });",
    );
    shows("fragments-back", &html, &[], "", |_, _| {}, "300 1040#low");
}

/// Asked before what it leads to is read, or before the page is laid out: gone to once it is.
#[test]
fn a_fragment_asked_as_the_page_is_read_is_gone_to() {
    let body = r#"<div style="height:1000px"></div><p id=low style="margin:0;height:20px">low</p><div style="height:2000px"></div>"#;
    let first = format!("<!doctype html><script>location.hash = 'low'</script><body style=\"margin:0\">{body}");
    let last = format!("<!doctype html><body style=\"margin:0\">{body}<script>location.hash = 'low'</script>");
    let html = page(
        "<iframe id=a src=first.html></iframe><iframe id=b src=last.html></iframe><iframe id=c src=first.html#low></iframe>",
        "addEventListener('load', () => setTimeout(() => { document.title = ['a', 'b', 'c'].map((id) => Math.round(document.getElementById(id).contentWindow.scrollY)).join(' '); }, 200));",
    );
    shows("fragments-read", &html, &[("first.html", &first), ("last.html", &last)], "", |_, _| {}, "1000 1000 1000");
}
