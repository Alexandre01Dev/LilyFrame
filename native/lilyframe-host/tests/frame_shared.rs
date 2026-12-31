//! A page and its iframes of the same origin reach each other's objects, through the C ABI (`lfh_view_open_site`): the
//! iframe's page lives in its page's world, each shown by its own view (`family.rs`, the bridge's 0869-pages.js). What each
//! test awaits is what Edge 159 answered for the same pages. The JS bridge is the one `LFH_JSBRIDGE` names (skipped without it).

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

fn shows(name: &str, files: &[(&str, &str)], want: &str) {
    shows_granted(name, files, "", want);
}

/// `shows`, the page granted `capabilities`.
fn shows_granted(name: &str, files: &[(&str, &str)], capabilities: &str, want: &str) {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site(name, files);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), capabilities);
    assert_eq!(until_title(view, &host, want, 600), want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

fn page(body: &str, script: &str) -> String {
    format!("<!doctype html><html><head><title>start</title></head><body>{body}<script>{script}</script></body></html>")
}

/// `parent.a`, `parent.f()`, `contentWindow.x`, `frameElement`, the interfaces of each its own, both ways.
#[test]
fn a_page_and_its_iframe_reach_each_others_objects() {
    let top = page(
        "<iframe id=f src=child.html style='width:200px;height:100px'></iframe>",
        "window.a = { n: 1 }; window.say = (t) => 'said ' + t;
         document.getElementById('f').onload = (e) => { const f = e.target, w = f.contentWindow;
           document.title = w.seen.join(' ') + ' | ' + [w.mine.v, w.parent === window, w.frameElement === f, w.document === f.contentDocument, f.contentDocument.title, left.by].join(' '); };",
    );
    let child = "<!doctype html><title>enfant</title><body><script>window.mine = { v: 7 }; parent.left = { by: 'child' };
        window.seen = [parent.a.n, parent.say('x'), top === parent, parent.frames[0] === window, frameElement.id, frameElement instanceof HTMLElement, parent.document.title];</script></body>";
    shows("frame-shared", &[("index.html", &top), ("child.html", child)], "1 said x true true f false start | 7 true true true enfant child");
}

/// A script of the iframe's changes the page around it and asks where that puts its boxes, within its own turn; the page
/// changes the iframe's document, whose box is the iframe's view's to say.
#[test]
fn each_page_is_laid_out_by_its_own_view_whoever_changes_it() {
    let top = page(
        "<div id=d style='width:50px'>x</div><iframe id=f src=child.html style='width:300px;height:100px;border:0'></iframe>",
        "window.grow = (px) => { const d = document.getElementById('d'); d.style.width = px + 'px'; const n = document.createElement('p'); n.id = 'n'; n.style.cssText = 'width:71px;height:9px'; document.body.append(n); return d.offsetWidth + ' ' + n.offsetWidth; };
         document.getElementById('f').onload = (e) => { const w = e.target.contentWindow, p = w.document.createElement('p'); p.style.cssText = 'width:33px;height:9px';
           w.document.body.append(p); document.title = [w.grown, p.offsetWidth, getComputedStyle(p).width, w.innerWidth, document.getElementById('n').getBoundingClientRect().width].join(' '); };",
    );
    let child = "<!doctype html><body style='margin:0'><p id=q style='margin:0'>x</p><script>window.grown = parent.grow(123) + ' ' + parent.document.getElementById('d').offsetWidth + ' ' + document.getElementById('q').offsetWidth;</script></body>";
    shows("frame-shared-layout", &[("index.html", &top), ("child.html", child)], "123 71 123 300 33 33px 300 71");
}

/// A srcdoc's page is of its page's origin; a sandbox without allow-same-origin and a data: page are not.
#[test]
fn a_srcdoc_shares_and_an_opaque_origin_does_not() {
    let top = page(
        "<iframe id=s></iframe><iframe id=o sandbox=allow-scripts></iframe><iframe id=b sandbox='allow-scripts allow-same-origin'></iframe><iframe id=d></iframe>",
        "window.a = { n: 1 }; const said = {}; const all = () => { if (Object.keys(said).length === 4) document.title = ['s', 'o', 'b', 'd'].map((k) => k + ':' + said[k]).join(' '); };
         const code = (k) => `<script>let r; try { r = typeof parent.a; } catch (e) { r = e.name; } parent.postMessage(['${k}', r], '*')</scr` + `ipt>`;
         const far = (k) => { const f = document.getElementById(k); let w; try { w = typeof f.contentWindow.Array; } catch (e) { w = e.name; } return (f.contentDocument ? 'doc' : 'none') + '/' + w; };
         addEventListener('message', (e) => { said[e.data[0]] = e.data[1] + '/' + far(e.data[0]); all(); });
         for (const k of ['s', 'o', 'b']) document.getElementById(k).srcdoc = code(k);
         document.getElementById('d').src = 'data:text/html,' + encodeURIComponent(code('d'));",
    );
    shows("frame-shared-opaque", &[("index.html", &top)], "s:object/doc/function o:SecurityError/none/SecurityError b:object/doc/function d:SecurityError/none/SecurityError");
}

/// An iframe in a srcdoc's page, of the page's site: the page around the two reaches it, with a script or without, in a srcdoc
/// with a script or without, and it reaches them; a data: page there, or any in an opaque srcdoc, is nobody's.
#[test]
fn an_iframe_in_a_srcdocs_page_is_reached() {
    let top = page(
        "<iframe id=c></iframe><iframe id=v></iframe><iframe id=o sandbox=allow-scripts></iframe>",
        "window.a = { n: 1 }; const said = {}, id = (k) => document.getElementById(k), t = (g) => { try { return String(g()); } catch (e) { return e.name; } };
         const inner = '<p>s</p><iframe id=q src=quiet.html style=\"width:200px;height:100px\"></iframe><iframe id=l src=lively.html></iframe><iframe id=d src=\"data:text/html,<p>d\"></iframe>';
         const look = `<script>addEventListener('load', () => { const t = (g) => { try { return String(g()); } catch (e) { return e.name; } }, q = document.getElementById('q'); parent.postMessage([frameElement ? 'v' : 'o', t(() => q.contentDocument && q.contentDocument.title), t(() => q.contentWindow.document.title)], '*'); })</scr` + `ipt>`;
         addEventListener('error', (e) => { document.title = 'error ' + e.message; });
         const done = () => { if (!said.v || !said.o || !said.c) { document.title = 'heard of ' + Object.keys(said); return; }
           const d = id('c').contentDocument, q = d.getElementById('q'), l = d.getElementById('l').contentWindow, p = q.contentDocument.getElementById('q'); p.style.width = '44px';
           document.title = [q.contentDocument.title, p.offsetWidth, q.contentWindow.parent.parent === window, l.seen, l.frameElement.id, t(() => d.getElementById('d').contentDocument), t(() => d.getElementById('d').contentWindow.document), said.v, said.o].join(' '); };
         addEventListener('message', (e) => { said[e.data[0]] = e.data.slice(1).join('/'); done(); });
         id('c').onload = () => { said.c = 1; done(); };
         id('c').srcdoc = inner; id('v').srcdoc = inner + look; id('o').srcdoc = inner + look;",
    );
    let lively = "<!doctype html><script>window.seen = [top.a.n, parent.document.querySelector('p').textContent, parent.parent === top, parent !== top].join()</script>";
    shows(
        "frame-shared-inner",
        &[("index.html", &top), ("quiet.html", "<!doctype html><title>calme</title><body><p id=q>texte</p></body>"), ("lively.html", lively)],
        "calme 44 true 1,s,true,true l null SecurityError calme/calme null/SecurityError",
    );
}

/// A page without a script is reached all the same, and what is written in it is its own view's.
#[test]
fn a_page_without_scripts_is_reached() {
    let top = page(
        "<iframe id=f src=quiet.html style='width:200px;height:100px'></iframe>",
        "document.getElementById('f').onload = (e) => { const d = e.target.contentDocument, q = d.getElementById('q'); q.style.width = '44px';
           document.title = [d.title, q.textContent, q.offsetWidth, d.defaultView === e.target.contentWindow, e.target.contentWindow.location.pathname.split('/').pop()].join(' '); };",
    );
    shows("frame-shared-quiet", &[("index.html", &top), ("quiet.html", "<!doctype html><title>calme</title><body><p id=q>texte</p></body>")], "calme texte 44 true quiet.html");
}

/// The iframe sent elsewhere keeps its window; its own script takes its iframe out of the page around it, whose window is
/// then closed, its timers stopped, its objects still there for who holds them.
#[test]
fn an_iframe_goes_on_and_takes_itself_out() {
    let top = page(
        "<iframe id=f src=one.html></iframe>",
        "const f = document.getElementById('f'), w = f.contentWindow, seen = []; window.gone = (o) => { window.kept = o; };
         f.onload = () => { seen.push(w === f.contentWindow, typeof w.one, typeof w.two); if (seen.length === 3) f.src = 'two.html'; };
         const t = setInterval(() => { if (!window.kept) return; clearInterval(t); setTimeout(() => { document.title = [...seen, f.contentWindow, f.contentDocument, w.closed, w.parent, kept.still(), window.late].map(String).join(' '); }, 80); }, 5);",
    );
    let two = "<!doctype html><script>window.two = 2; setTimeout(() => { const p = parent; setTimeout(() => { p.late = 1; }, 20); frameElement.remove(); p.gone({ still: () => 'still ' + two }); }, 30);</script>";
    shows(
        "frame-shared-goes",
        &[("index.html", &top), ("one.html", "<!doctype html><script>window.one = 1</script>"), ("two.html", two)],
        "true number undefined true undefined number null null true null still 2 undefined",
    );
}

/// An iframe without an address that its page writes in is shown, laid out in its own size, its scripts run: an editor's.
#[test]
fn an_empty_iframe_written_in_is_shown() {
    let top = page(
        "<iframe id=f style='width:240px;height:90px;border:0'></iframe>",
        "window.a = { n: 1 }; const f = document.getElementById('f'), d = f.contentDocument, w = f.contentWindow, seen = [d.compatMode, d.readyState];
         f.addEventListener('load', () => seen.push('load')); d.open(); seen.push(d.readyState);
         d.write('<!doctype html><title>t</title><style>#p { width: 40px }</style><div id=a>un<b>deux'); seen.push(d.getElementById('a').textContent, d.compatMode);
         d.write('</b></div><script>window.y = parent.a.n + 1; document.write(\"<i id=z>z</i>\")</scr' + 'ipt><p id=p>q</p>'); seen.push(w.y, d.body.lastChild.id, !!d.getElementById('z')); d.close(); seen.push(d.readyState);
         const t = setInterval(() => { const p = d.getElementById('p'); if (!p.offsetWidth) return; clearInterval(t); document.title = [...seen, p.offsetWidth, w.innerWidth, w.getComputedStyle(p).width, w.document === d, d.title].join(' '); }, 10);",
    );
    shows("frame-written", &[("index.html", &top)], "BackCompat complete loading undeux CSS1Compat 2 p true complete load 40 240 40px true t");
}

/// The same without document.write: what is put in its body, and an editor's design mode; its timers go on once it is shown.
#[test]
fn an_empty_iframe_filled_by_its_page_is_shown() {
    let top = page(
        "",
        "const f = document.createElement('iframe'); f.style.cssText = 'width:200px;height:80px;border:0'; document.body.append(f);
         const d = f.contentDocument, w = f.contentWindow; d.designMode = 'on'; d.body.innerHTML = '<u id=u style=\"display:block;width:36px\">direct</u>'; let ticks = 0; w.setInterval(() => ticks++, 5);
         const t = setInterval(() => { const u = d.getElementById('u'); if (!u.offsetWidth || ticks < 20) return; clearInterval(t); w.document.body.append(document.createElement('hr'));
           document.title = [u.offsetWidth, w.innerWidth, d.designMode, d.body.isContentEditable, d.body.lastChild.offsetWidth > 100, f.contentDocument === d].join(' '); }, 10);",
    );
    shows("frame-filled", &[("index.html", &top)], "36 200 on true true true");
}

/// So does a mail reader: an iframe whose sandbox gives no scripts, with a letter in it. It is shown, and nothing of it runs.
#[test]
fn a_letter_in_an_iframe_without_scripts_is_shown_and_runs_nothing() {
    let top = page(
        "",
        "window.ran = []; const f = document.createElement('iframe'); f.sandbox = 'allow-same-origin'; f.style.cssText = 'width:200px;height:80px;border:0'; document.body.append(f);
         const d = f.contentDocument; d.body.innerHTML = '<u id=u style=\"display:block;width:36px\" onclick=\"parent.ran.push(1)\">letter</u><img src=none.png onerror=\"parent.ran.push(2)\">';
         f.contentWindow.setTimeout('parent.ran.push(3)', 0); f.contentWindow.setTimeout(() => ran.push(4), 0); let heard = 0; d.addEventListener('click', () => heard++); let turns = 0;
         const t = setInterval(() => { const u = d.getElementById('u'); if (!u.offsetWidth || turns++ < 20) return; clearInterval(t); u.click();
           document.title = [u.offsetWidth, f.contentWindow.innerWidth, 'ran ' + ran.length, 'heard ' + heard].join(' '); }, 10);",
    );
    shows("frame-letter", &[("index.html", &top)], "36 200 ran 0 heard 1");
}

/// What is written in an empty iframe is laid out as soon as a script asks where it is, in the task that made the iframe.
#[test]
fn what_is_written_in_an_iframe_is_measured_at_once() {
    let top = page(
        "",
        "const f = document.createElement('iframe'); f.style.cssText = 'width:210px;height:70px;border:0'; document.body.append(f);
         const d = f.contentDocument; d.open(); d.write('<!doctype html><body style=\"margin:0\"><b id=z style=\"display:block;height:7px\">gras</b>'); d.close();
         document.title = [d.getElementById('z').offsetWidth, d.getElementById('z').getBoundingClientRect().height, f.contentWindow.innerWidth, getComputedStyle(d.body).marginTop].join(' ');",
    );
    shows("frame-measured", &[("index.html", &top)], "210 7 210 0px");
}

/// A page with a power beyond a web page's keeps its iframes out of its world: one of its origin would reach it by `parent`.
#[test]
fn a_page_with_a_power_shares_nothing() {
    let top = page(
        "<iframe id=f src=child.html></iframe>",
        "window.a = 1; addEventListener('message', (e) => { document.title = 'a ' + e.data; });",
    );
    let child = "<!doctype html><body><script>parent.postMessage(typeof parent.a, '*');</script></body>";
    let files = [("index.html", top.as_str()), ("child.html", child)];
    shows_granted("frame-shared-none", &files, "", "a number");
    for power in ["clipboard-read", "node"] {
        shows_granted(&format!("frame-shared-{power}"), &files, &format!("capability {power}\n"), "a undefined");
    }
}
