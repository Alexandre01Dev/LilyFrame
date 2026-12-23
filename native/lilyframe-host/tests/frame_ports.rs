//! postMessage between a page and its iframes, as a browser has it, through the C ABI (`lfh_view_open_site`, whose
//! frames' worlds share the page's port hub): structured clones with their transfer lists, MessagePorts crossing both
//! ways, a port made by a worker of the iframe's world handed on to the page, `event.source` the iframe's
//! `contentWindow` and `event.origin` its page's, a message whose target origin is not the page's dropped. Plain pages,
//! the JS bridge `LFH_JSBRIDGE` names (skipped without it).

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

/// The iframe's page: a worker of its own makes a channel and hands one end to it; it hands that end on to the page
/// around it (after a message for another origin, which the page must not hear), and answers what the page sends down.
const FRAME: &str = r#"<!doctype html><html><body><p>frame</p><script>
const worker = new Worker(URL.createObjectURL(new Blob([`
  const c = new MessageChannel();
  c.port1.onmessage = (e) => c.port1.postMessage('pong ' + e.data);
  postMessage({ kind: 'port', port: c.port2 }, [c.port2]);
`])));
worker.onmessage = (e) => {
  parent.postMessage({ kind: 'refused' }, 'https://other.example');
  parent.postMessage({ kind: 'port', port: e.data.port, nested: { list: [1, 2], when: new Date(5) } }, '*', [e.data.port]);
};
addEventListener('message', (e) => {
  if (!e.data || e.data.kind !== 'down') return;
  const checks = [e.source === parent, e.origin === location.origin, e.ports.length, e.data.port === e.ports[0], e.data.map.get('k')].join(' ');
  e.ports[0].postMessage('frame heard ' + checks);
});
parent.postMessage({ kind: 'ready' }, { targetOrigin: '/' });
</script></body></html>"#;

const PAGE: &str = r#"<!doctype html><html><head><title>start</title></head><body>
<iframe id=f src="frame.html" style="width:200px;height:100px"></iframe>
<script>
const f = document.getElementById('f');
const seen = [], results = {};
const report = () => {
  if (results.up && results.down) document.title = results.up + ' / ' + results.down + ' / ' + seen.join(',');
};
addEventListener('message', (e) => {
  seen.push(e.data && e.data.kind);
  if (e.data.kind === 'ready') {
    const c = new MessageChannel();
    c.port1.onmessage = (m) => { results.down = m.data; report(); };
    f.contentWindow.postMessage({ kind: 'down', port: c.port2, map: new Map([['k', 'v']]) }, '*', [c.port2]);
  } else if (e.data.kind === 'port') {
    const checks = [e.source === f.contentWindow, e.origin === location.origin, e.ports.length, e.data.port === e.ports[0],
      e.data.port instanceof MessagePort, e.data.nested.list.join('+'), e.data.nested.when instanceof Date && e.data.nested.when.getTime()].join(' ');
    e.ports[0].onmessage = (m) => { results.up = m.data + ' ' + checks; report(); };
    e.ports[0].postMessage('ping');
  }
});
</script></body></html>"#;

#[test]
fn a_page_and_its_iframe_pass_ports_both_ways_one_from_the_iframes_worker() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site("frame-ports", &[("index.html", PAGE), ("frame.html", FRAME)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "pong ping true true 1 true true 1+2 5 / frame heard true true 1 true v / ready,port";
    assert_eq!(until_title(view, &host, want, 600), want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A sandboxed iframe (an opaque origin): only '*' reaches it or its page, and its messages say "null".
const SANDBOXED: &str = r#"<!doctype html><html><head><title>start</title></head><body>
<iframe id=f sandbox="allow-scripts" srcdoc="<script>
addEventListener('message', (e) => parent.postMessage('frame got ' + e.data + ' from ' + e.origin + ' ' + (e.source === parent), '*'));
parent.postMessage('mine only', '/');
parent.postMessage('ready', '*');
</script>" style="width:200px;height:100px"></iframe>
<script>
const f = document.getElementById('f');
const seen = [];
addEventListener('message', (e) => {
  seen.push(e.data + ' (' + e.origin + ' ' + (e.source === f.contentWindow) + ')');
  if (e.data === 'ready') {
    f.contentWindow.postMessage('by origin', location.origin);
    f.contentWindow.postMessage('to all', '*');
  } else document.title = seen.join(', ');
});
</script></body></html>"#;

#[test]
fn an_opaque_iframe_is_reached_by_star_only_and_says_null() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site("frame-ports-sandboxed", &[("index.html", SANDBOXED)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "ready (null true), frame got to all from null true (null true)";
    assert_eq!(until_title(view, &host, want, 600), want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// HTML's cross-origin WindowProxy both ways, in a plain page (no Electron app: LilyFrame's own): a sandboxed iframe
/// without allow-same-origin is of an opaque origin, its page in a world of its own, so the page reaches it only by
/// the windows' cross-origin list (contentDocument null, its document a SecurityError) and it reaches the page around
/// it the same way; their messages still go both ways, each `event.source` a window the other posts back to. (It
/// failed before: the page read the frame's document, a copy parsed in its own world, and the frame read
/// `parent.document` as undefined.)
const CROSS_ORIGIN: &str = r#"<!doctype html><html><head><title>start</title></head><body>
<iframe id=f sandbox="allow-scripts" srcdoc="<script>
const t = (g) => { try { g(); return 'none'; } catch (e) { return e.name; } };
addEventListener('message', (e) => e.source.postMessage('echo ' + e.data, '*'));
parent.postMessage('frame: ' + [t(() => parent.document), t(() => top.location.href), t(() => parent.foo), String(parent === top)].join(' '), '*');
</script>" style="width:200px;height:100px"></iframe>
<script>
const f = document.getElementById('f');
const t = (g) => { try { g(); return 'none'; } catch (e) { return e.name; } };
const seen = ['page: ' + [String(f.contentDocument), t(() => f.contentWindow.document), t(() => f.contentWindow.foo), String(f.contentWindow.closed)].join(' ')];
addEventListener('message', (e) => {
  seen.push(e.data + ' (' + e.origin + ' ' + (e.source === f.contentWindow) + ')');
  if (e.data.startsWith('frame:')) e.source.postMessage('hi', '*');
  else document.title = seen.join(', ');
});
</script></body></html>"#;

#[test]
fn an_opaque_iframe_and_its_page_reach_each_other_only_as_cross_origin_windows() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site("frame-cross-origin", &[("index.html", CROSS_ORIGIN)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "page: null SecurityError SecurityError false, frame: SecurityError SecurityError SecurityError true (null true), echo hi (null true)";
    assert_eq!(until_title(view, &host, want, 600), want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Messages waiting for an iframe's world, or from it for the page, while the page's nodes move (an element added
/// before the iframe, changed in place: `View::rebase`): each still reaches its window, `event.source` the iframe's.
/// (They were kept by the iframe's old node: the page's message never reached the frame and the frame's hello never
/// reached the page, as when claude.ai adds Turnstile's api.js while its challenge frame starts.)
const MOVED: &str = r#"<!doctype html><html><head><title>start</title></head><body>
<iframe id=f sandbox="allow-scripts" srcdoc="<script>
addEventListener('message', (e) => parent.postMessage('frame got ' + e.data, '*'));
parent.postMessage('hello', '*');
</script>" style="width:200px;height:100px"></iframe>
<script>
const f = document.getElementById('f');
const seen = [];
f.contentWindow.postMessage('early', '*');
for (let i = 0; i < 3; i++) document.body.insertBefore(Object.assign(document.createElement('p'), { textContent: 'p' + i }), f);
addEventListener('message', (e) => {
  seen.push(e.data + ' ' + (e.source === f.contentWindow));
  if (seen.length === 2) document.title = seen.sort().join(', ');
});
</script></body></html>"#;

#[test]
fn messages_waiting_for_an_iframe_or_from_it_follow_it_when_the_page_changes() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site("frame-ports-moved", &[("index.html", MOVED)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "frame got early true, hello true";
    assert_eq!(until_title(view, &host, want, 600), want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A widget made of two iframes (a captcha's box and its pictures): each finds the other as `parent.frames[name]`, from
/// its first script, and hands it an end of a channel; the page around hears nothing of it. The first is of the page's
/// origin, the second of an opaque one, so that each `event.source`, target origin and document is as HTML has it.
const SIBLINGS: &str = r#"<!doctype html><html><head><title>start</title></head><body>
<iframe name="a-1" srcdoc="<script>
const t = (g) => { try { return String(g()); } catch (e) { return e.name; } };
const other = parent.frames['c-1'], c = new MessageChannel();
const seen = [parent.length, parent.frames['a-1'] === window, parent[1] === other, 'c-1' in parent, String(parent.frames.nobody), t(() => other.document)];
c.port1.onmessage = (e) => parent.postMessage(seen.join(' ') + ' / ' + e.data, '*');
other.postMessage('by origin', location.origin);
const send = () => other.postMessage({ port: c.port2 }, '*', [c.port2]);
addEventListener('message', (e) => { if (e.data === 'up') { seen.push(e.origin, e.source === other); send(); } });
</script>" style="width:200px;height:50px"></iframe>
<iframe name="c-1" sandbox="allow-scripts" srcdoc="<script>
const t = (g) => { try { return String(g()); } catch (e) { return e.name; } };
const other = parent.frames['a-1'];
addEventListener('message', (e) => e.data.port ? e.data.port.postMessage([parent.length, t(() => other.document), e.source === other, e.origin !== 'null'].join(' ')) : e.source.postMessage('heard ' + e.data, '*'));
other.postMessage('up', '*');
</script>" style="width:200px;height:50px"></iframe>
<script>
const heard = [];
addEventListener('message', (e) => { heard.push(e.data); document.title = heard.join(','); });
</script></body></html>"#;

#[test]
fn two_iframes_of_a_page_find_each_other_by_name_and_pass_a_port() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site("frame-siblings", &[("index.html", SIBLINGS)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "2 true true true undefined SecurityError null true / 2 SecurityError true false";
    assert_eq!(until_title(view, &host, want, 600), want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The page of an iframe's iframe and the top page, the page between them of no script: each hears the other (`top`, then
/// `event.source` back), a port crosses with the message, and one for another origin is heard by nobody.
#[test]
fn an_iframes_iframe_posts_to_the_top_page_through_a_page_without_script() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    const TOP: &str = r#"<!doctype html><html><head><title>start</title></head><body>
<iframe id=f src="between.html" style="width:200px;height:100px"></iframe>
<script>
const f = document.getElementById('f'), seen = [];
addEventListener('message', (e) => {
  seen.push([e.data.n, e.origin === location.origin, e.source !== f.contentWindow, e.source.parent === f.contentWindow, e.source.top === window].join(' '));
  if (e.ports[0]) { e.ports[0].onmessage = (m) => { document.title = seen.join('|') + '|' + m.data; }; e.source.postMessage('down', '*'); }
});
</script></body></html>"#;
    const INNER: &str = r#"<!doctype html><html><body><script>
const c = new MessageChannel();
addEventListener('message', (e) => c.port1.postMessage([e.data, e.source === top, e.origin === location.origin, top !== parent, parent.parent === top, top.length, top[0] === parent].join(' ')));
top.postMessage({ n: 0 }, 'https://other.example');
top.postMessage({ n: 1 }, '*', [c.port2]);
</script></body></html>"#;
    let between = r#"<!doctype html><html><body><iframe src="inner.html" style="width:100px;height:50px"></iframe></body></html>"#;
    let dir = site("frame-far", &[("index.html", TOP), ("between.html", between), ("inner.html", INNER)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "1 true true true true|down true true true true 1 true";
    assert_eq!(until_title(view, &host, want, 600), want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}
