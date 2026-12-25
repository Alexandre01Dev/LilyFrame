//! Messages between a page and an iframe's page in a world of the host's (FrogLight runs each iframe's page in a JS
//! world of its own): `iframe.contentWindow.postMessage` goes out as `frame.post`, `parent.postMessage` in the iframe's
//! world as `frame.up`, and the host's `__lily_message` / `__lily_frame_message` come in as the windows' message events.
//! A message is a structured clone with its transfer list, MessagePorts included: the worlds share their ports' hub
//! (`lfjs_new_in_port_hub`), as a page and its workers do. The host carries the text, and says which origin it came from.

use super::*;

/// A page with an iframe (host id 4), as a top page loads it.
const TOP: &str = r##"{"href":"file:///site/top.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[
  {"i":4,"t":"iframe","a":{"id":"f","srcdoc":"<p>in the frame</p>"},"c":[]}]}]}]}}"##;

/// An iframe's page, as the host loads it in the iframe's own world (`frame`).
const FRAME: &str = r##"{"href":"about:srcdoc","frame":true,"viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[]}]}]}}"##;

fn asked(w: &World, op: &str) -> Vec<String> {
    w.host.asked.iter().filter(|(o, _)| o == op).map(|(_, a)| a.clone()).collect()
}

/// What the host was last asked to carry with `op`: its target origin and the message's text (after the iframe's id
/// for `frame.post`).
fn last_carried(w: &World, op: &str) -> (String, String) {
    let all = asked(w, op);
    let arg = all.last().unwrap_or_else(|| panic!("no {op}"));
    let arg = if op == "frame.post" { arg.split_once('\n').unwrap().1 } else { arg.as_str() };
    let (target, text) = arg.split_once('\n').unwrap();
    (target.to_string(), text.to_string())
}

/// A page's world and its iframe's, the iframe's sharing the page's ports' hub as the host has it.
fn page_and_frame() -> (World, World) {
    let top = World::new();
    let hub = unsafe { lfjs_port_hub(top.js) };
    assert_ne!(hub, 0);
    let frame = World::in_port_hub(hub).expect("a world in the page's hub");
    top.call("__lily_load", TOP);
    top.call("__lily_run", "");
    frame.call("__lily_load", FRAME);
    frame.call("__lily_run", "");
    (top, frame)
}

#[test]
fn an_iframes_world_posts_to_the_page_around_it_and_hears_it() {
    let w = World::new();
    w.call("__lily_load", FRAME);
    w.call("__lily_run", "");
    assert_eq!(w.eval("String(parent !== window && top === parent && parent.parent === parent)"), "true");
    w.eval("parent.postMessage({ hello: 'from the frame', n: [1, 2] }, '*')");
    let (target, text) = last_carried(&w, "frame.up");
    assert_eq!(target, "*");
    assert!(text.starts_with(r#"{"transfer":[],"tainted":false,"modules":[]}"#), "{text}");
    // What JSON could not carry, a structured clone does (undefined, a Map, a Date, a cycle).
    w.eval("var o = { m: new Map([[1, 'one']]), d: new Date(5), u: undefined }; o.self = o; parent.postMessage(o, '*')");
    assert_eq!(asked(&w, "frame.up").len(), 2);
    // What cannot be cloned throws, as in a browser, and nothing is sent.
    assert_eq!(w.eval("try { parent.postMessage(() => 1, '*'); 'sent' } catch (e) { e.name }"), "DataCloneError");
    assert_eq!(asked(&w, "frame.up").len(), 2);
    // A message from the page around, as another world's bridge wrote it: its origin is the host's word.
    let page = World::new();
    page.call("__lily_load", TOP);
    page.call("__lily_run", "");
    page.eval("document.getElementById('f').contentWindow.postMessage({ reply: 42, at: new Date(7) }, '*')");
    let (_, reply) = last_carried(&page, "frame.post");
    w.eval("var heard = []; addEventListener('message', (e) => heard.push(e.data.reply + ' ' + e.data.at.getTime() + ' ' + e.origin + ' ' + (e.source === parent)))");
    w.call("__lily_message", &format!("https://page.example\n{reply}"));
    assert_eq!(w.eval("heard.join('|')"), "42 7 https://page.example true");
    // A message that is not one is a messageerror, never a message.
    w.eval("var errors = 0; addEventListener('messageerror', () => errors++)");
    w.call("__lily_message", "null\n{not json");
    assert_eq!(w.eval("heard.length + ' ' + errors"), "1 1");
}

#[test]
fn a_top_pages_world_has_no_parent_but_itself_and_takes_no_frame_message() {
    let w = World::new();
    w.call("__lily_load", TOP);
    w.call("__lily_run", "");
    assert_eq!(w.eval("String(parent === window && top === window)"), "true");
    w.eval("var heard = []; addEventListener('message', (e) => heard.push(e.data))");
    w.call("__lily_message", "null\n{\"transfer\":[]}\n{\"v\":true,\"b\":[]}\n");
    assert_eq!(w.eval("String(heard.length)"), "0");
    // A page may still name its own parent (a script's assignment), as a browser's window lets it.
    assert_eq!(w.eval("parent = 5; String(parent)"), "5");
}

#[test]
fn a_page_posts_to_its_iframes_world_and_hears_it_from_its_contentwindow() {
    let w = World::new();
    w.call("__lily_load", TOP);
    w.call("__lily_run", "");
    w.eval("document.getElementById('f').contentWindow.postMessage({ to: 'the frame' }, '*')");
    let posts = asked(&w, "frame.post");
    assert_eq!(posts.len(), 1);
    assert!(posts[0].starts_with("4\n*\n{\"transfer\":[]"), "{posts:?}");
    let frame = World::new();
    frame.call("__lily_load", FRAME);
    frame.call("__lily_run", "");
    frame.eval("parent.postMessage({ from: 'the frame' }, '*')");
    let (_, text) = last_carried(&frame, "frame.up");
    w.eval("var heard = []; addEventListener('message', (e) => heard.push(JSON.stringify(e.data) + ' ' + e.origin + ' ' + (e.source === document.getElementById('f').contentWindow) + ' ' + e.ports.length))");
    w.call("__lily_frame_message", &format!("4\nnull\n{text}"));
    assert_eq!(w.eval("heard.join('|')"), r#"{"from":"the frame"} null true 0"#);
}

/// What an iframe says as it is read is heard after its element's `load`, Chromium 152's order whatever the iframe is
/// (test/fixtures/frames-load's `first`); before it only while its page has not loaded; and one word never before another.
/// (It was heard first: a widget that starts to listen in its iframe's `onload` missed it.)
#[test]
fn an_iframes_first_words_are_heard_after_its_load() {
    let frame = World::new();
    frame.call("__lily_load", FRAME);
    frame.call("__lily_run", "");
    let words: Vec<String> = ["one", "two", "three"].iter().map(|word| {
        frame.eval(&format!("parent.postMessage('{word}', '*')"));
        format!("4\nnull\n{}", last_carried(&frame, "frame.up").1)
    }).collect();
    let top = |loads: u8| {
        let mut w = World::new();
        w.host.frame_loads = Some(loads);
        w.call("__lily_load", &TOP.replacen('{', "{\"liveClock\":true,", 1));
        w.call("__lily_run", "");
        w.eval("var heard = []; addEventListener('message', (e) => heard.push(e.data)); document.getElementById('f').onload = () => heard.push('load')");
        w
    };
    // Loaded by the time its words come.
    let w = top(1);
    w.call("__lily_frame_message", &words[0]);
    w.call("__lily_frame_message", &words[1]);
    w.call("__lily_pump", "100");
    w.call("__lily_frame_message", &words[2]);
    w.call("__lily_pump", "200");
    assert_eq!(w.eval("heard.join()"), "load,one,two,three");
    // Not yet: a picture of its page is still to come, say.
    let mut w = top(0);
    w.call("__lily_frame_message", &words[0]);
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("heard.join()"), "one");
    w.host.frame_loads = Some(1);
    w.call("__lily_frame_message", &words[1]);
    w.call("__lily_pump", "200");
    assert_eq!(w.eval("heard.join()"), "one,load,two");
}

/// The document of an iframe of the page's origin is the host's to ask for, a lazy one's once it is near
/// (`waits_to_be_near`): the page reaches what the iframe showed, about:blank at first, until it has come, goes on
/// meanwhile, and its window stays the same. (The page asked for each itself as it was put in, and stood still until the
/// answer: 4.0 s for a server of 4 s. Of 500 lazy ones, 500 were asked for, the farthest at 4,995 px; Chromium 152 stops
/// at 2,495.) The order is Chromium 152's (test/fixtures/frames-load's `slow`).
#[test]
fn a_page_does_not_wait_for_the_documents_of_its_iframes() {
    let page = TOP.replacen("file:///site/top.html", "http://site.test/top.html", 1).replacen('{', "{\"liveClock\":true,\"network\":true,", 1);
    let mut w = World::granted("");
    w.host.frame_loads = Some(0);
    w.host.frame_document = Some("<title>come</title><p>its page");
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.got = []; globalThis.add = (loading) => { const f = document.createElement('iframe'); f.loading = loading; f.src = '/' + loading;
           f.onload = () => got.push(loading + ' ' + f.contentDocument.title); document.body.append(f); return f; };
         globalThis.far = add('lazy'); globalThis.near = add('eager'); globalThis.w = near.contentWindow;
         globalThis.shown = (f) => new URL(f.contentDocument.URL, location).pathname + ' ' + f.contentDocument.title; 0",
    );
    let documents = |w: &World| asked(w, "frame.document").len();
    w.call("__lily_pump", "100");
    assert_eq!(documents(&w), 0);
    assert_eq!(w.eval("[shown(far), shown(near), far.contentWindow.location.href].join()"), "blank ,blank ,about:blank");
    // Come, not loaded: they are taken once, each.
    w.host.frame_loads = Some(4);
    for t in 2..5 {
        w.call("__lily_pump", &format!("{t}00"));
    }
    assert_eq!(documents(&w), 2);
    assert_eq!(w.eval("[shown(far), shown(near), got.length].join()"), "/lazy come,/eager come,0");
    w.host.frame_loads = Some(1);
    w.call("__lily_pump", "500");
    assert_eq!(w.eval("got.sort().join()"), "eager come,lazy come");
    // Sent elsewhere: it shows the last one until the next has come, and that one's `load` comes in the turn that sees both.
    w.host.frame_loads = Some(0);
    w.eval("got = []; near.src = '/next'; 0");
    w.call("__lily_pump", "600");
    assert_eq!(w.eval("[shown(near), got.length].join()"), "/eager come,0");
    w.host.frame_loads = Some(1);
    w.call("__lily_pump", "700");
    assert_eq!(w.eval("[shown(near), got.join()].join()"), "/next come,eager come");
}

/// An iframe's document sent on by its server is at the address it ended at, for the page around it as for its own, and
/// its links are read against it.
#[test]
fn an_iframes_document_is_at_the_address_its_redirects_ended_at() {
    let page = TOP.replacen("file:///site/top.html", "http://site.test/top.html", 1).replacen('{', "{\"liveClock\":true,\"network\":true,", 1);
    let mut w = World::granted("");
    w.host.frame_loads = Some(1);
    w.host.frame_document = Some("<title>come</title><a href=next>next</a>");
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    w.eval("globalThis.f = document.createElement('iframe'); f.src = '/turned'; document.body.append(f); 0");
    for t in 1..4 {
        w.call("__lily_pump", &format!("{t}00"));
    }
    assert_eq!(
        w.eval("[f.contentDocument.URL, f.contentWindow.location.pathname, f.contentDocument.title, f.contentDocument.links[0].href, f.src].join()"),
        "http://site.test/there/,/there/,come,http://site.test/there/next,http://site.test/turned"
    );
}

/// An iframe's address that no document is asked at (the host's "3") leaves it as it is, without a `load`, and the window's
/// comes without it; one of a kind an app serves is taken when it has come, as another.
#[test]
fn an_iframe_stays_when_no_document_is_asked_at_its_address() {
    let page = TOP.replacen("file:///site/top.html", "http://site.test/top.html", 1).replacen('{', "{\"liveClock\":true,\"network\":true,", 1);
    let mut w = World::granted("");
    w.host.frame_loads = Some(1);
    w.host.frame_document = Some("<title>come</title>");
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.got = []; addEventListener('load', () => got.push('window')); globalThis.add = (name, src) => { const f = document.createElement('iframe'); f.src = src;
           f.onload = () => got.push(name); document.body.append(f); return f; };
         globalThis.shown = (f) => (f.contentDocument ? new URL(f.contentDocument.URL, location).pathname + ' ' + f.contentDocument.title : 'another origin');
         globalThis.page = add('page', '/page'); 0",
    );
    w.call("__lily_pump", "100");
    w.call("__lily_pump", "200");
    assert_eq!(w.eval("[shown(page), got.join('-')].join()"), "/page come,page-window");
    w.host.frame_loads = Some(3);
    w.eval("got = []; globalThis.mail = add('mail', 'mailto:a@b.test'); page.src = 'nowhere://at/all'; 0");
    for t in 3..6 {
        w.call("__lily_pump", &format!("{t}00"));
    }
    assert_eq!(w.eval("[shown(page), shown(mail), got.length].join()"), "/page come,blank ,0");
    w.host.frame_loads = Some(1);
    w.eval("add('app', 'nowhere://an/app'); 0");
    w.call("__lily_pump", "600");
    w.call("__lily_pump", "700");
    assert_eq!(w.eval("got.join()"), "app");
}

/// The target origin as the host compares it, of either form of postMessage: '*', '/', 'null' as they are, an origin
/// of a URL serialized; a SyntaxError for one that is no URL.
#[test]
fn the_target_origin_is_given_to_the_host_serialized() {
    let w = World::new();
    w.call("__lily_load", FRAME);
    w.call("__lily_run", "");
    for (call, target) in [
        ("parent.postMessage(1, '*')", "*"),
        ("parent.postMessage(1, '/')", "/"),
        ("parent.postMessage(1, 'null')", "null"),
        ("parent.postMessage(1)", "/"),
        ("parent.postMessage(1, {})", "/"),
        ("parent.postMessage(1, { targetOrigin: 'https://a.example:443/path?q#h' })", "https://a.example"),
        ("parent.postMessage(1, 'http://b.example:8080/x', [])", "http://b.example:8080"),
    ] {
        w.eval(call);
        assert_eq!(last_carried(&w, "frame.up").0, target, "{call}");
    }
    let before = asked(&w, "frame.up").len();
    assert_eq!(w.eval("try { parent.postMessage(1, 'not an origin'); 'sent' } catch (e) { e.name }"), "SyntaxError");
    assert_eq!(asked(&w, "frame.up").len(), before);
}

/// A MessagePort transferred from an iframe's world to its page's, and one back: each end answers the other across
/// the worlds (the HTML standard's postMessage with a transfer list; VS Code's web worker extension host hands its
/// worker's port to the page this way). `event.ports` lists every port transferred, in the transfer list's order.
#[test]
fn a_frame_and_its_page_pass_message_ports_both_ways() {
    let (top, frame) = page_and_frame();
    frame.eval(
        "var got = []; var c = new MessageChannel(); c.port1.onmessage = (e) => got.push('frame heard ' + e.data);
         var spare = new MessageChannel();
         parent.postMessage({ hello: 'port', port: c.port2 }, '*', [c.port2, spare.port2])",
    );
    let (_, text) = last_carried(&frame, "frame.up");
    top.eval(
        "var heard = []; var kept = null;
         addEventListener('message', (e) => {
           const f = document.getElementById('f').contentWindow;
           heard.push([e.data.hello, e.origin, e.source === f, e.ports.length, e.data.port === e.ports[0], e.ports[1] instanceof MessagePort].join(' '));
           kept = e.ports[0];
           kept.onmessage = (m) => heard.push('page heard ' + m.data);
           kept.postMessage('ping');
         })",
    );
    top.call("__lily_frame_message", &format!("4\nnull\n{text}"));
    assert_eq!(top.eval("heard.join('|')"), "port null true 2 true true");
    frame.call("__lily_pump", "1");
    assert_eq!(frame.eval("got.join('|')"), "frame heard ping");
    frame.eval("c.port1.postMessage('pong')");
    top.call("__lily_pump", "1");
    assert_eq!(top.eval("heard[1]"), "page heard pong");

    // And one from the page to its frame.
    top.eval("var back = new MessageChannel(); back.port1.onmessage = (e) => heard.push('page heard back ' + e.data); document.getElementById('f').contentWindow.postMessage('take this', '*', [back.port2])");
    let (target, text) = last_carried(&top, "frame.post");
    assert_eq!(target, "*");
    frame.eval("addEventListener('message', (e) => { got.push(e.data + ' ' + e.origin + ' ' + (e.source === parent) + ' ' + e.ports.length); e.ports[0].postMessage('thanks') })");
    frame.call("__lily_message", &format!("null\n{text}"));
    assert_eq!(frame.eval("got[1]"), "take this null true 1");
    top.call("__lily_pump", "2");
    assert_eq!(top.eval("heard[2]"), "page heard back thanks");
}

/// A world that did not join its page's hub cannot take the page's ports: the message is a messageerror, its ports
/// closed (the other end hears nothing more), and nothing throws in either world.
#[test]
fn a_port_for_a_world_that_shares_no_hub_with_the_sender_is_a_messageerror() {
    let top = World::new();
    let frame = World::new();
    top.call("__lily_load", TOP);
    top.call("__lily_run", "");
    frame.call("__lily_load", FRAME);
    frame.call("__lily_run", "");
    top.eval("var c = new MessageChannel(); document.getElementById('f').contentWindow.postMessage({ p: c.port2 }, '*', [c.port2])");
    let (_, text) = last_carried(&top, "frame.post");
    frame.eval("var events = []; addEventListener('message', () => events.push('message')); addEventListener('messageerror', (e) => events.push('messageerror ' + (e.source === parent)))");
    frame.call("__lily_message", &format!("null\n{text}"));
    assert_eq!(frame.eval("events.join('|')"), "messageerror true");
    // The page's end posts into nothing, as to a port whose peer closed.
    assert_eq!(top.eval("c.port1.postMessage('anyone?'); 'ok'"), "ok");
}

/// A world is made in a hub that lives, never in one gone.
#[test]
fn a_world_is_made_only_in_a_hub_that_lives() {
    let top = World::new();
    let hub = unsafe { lfjs_port_hub(top.js) };
    assert_eq!(hub, unsafe { lfjs_port_hub(top.js) }, "the same hub asked twice");
    assert!(World::in_port_hub(12345).is_none(), "no such hub");
    let frame = World::in_port_hub(hub).expect("a world in the page's hub");
    let (frame_hub, top_hub) = unsafe { (lfjs_port_hub(frame.js), lfjs_port_hub(top.js)) };
    assert_eq!(frame_hub, top_hub);
    drop(top);
    // The page gone, its frame's world keeps the hub: another frame's world may still be made in it.
    let second = World::in_port_hub(hub).expect("the hub lives with the frame's world");
    drop(frame);
    drop(second);
    assert!(World::in_port_hub(hub).is_none(), "the hub went with its last world");
}

/// A Web Crypto key posted by a page to its frame waits in the store of their hub, which outlives the page while the
/// frame's world lives: the frame claims it then; the last of them gone, nothing is left there.
#[test]
fn a_key_in_transit_to_a_frame_waits_while_one_of_the_pages_worlds_lives() {
    let (top, frame) = page_and_frame();
    top.eval("globalThis.key = null; crypto.subtle.importKey('raw', new Uint8Array(16), 'AES-GCM', false, ['encrypt']).then((x) => { key = x; })");
    pump_until(&top, "key !== null");
    let transit = unsafe { lfjs_port_hub(top.js) } as usize;
    top.eval("document.getElementById('f').contentWindow.postMessage({ key }, '*')");
    assert_eq!(crate::crypto::stored_keys(transit), 1, "the key waits in the hub's store");
    let (_, text) = last_carried(&top, "frame.post");
    drop(top);
    assert_eq!(crate::crypto::stored_keys(transit), 1, "the page gone, its frame may still claim the key");
    frame.eval("var got = ''; addEventListener('message', (e) => { got = e.data.key.type + ' ' + e.data.key.algorithm.name; })");
    frame.call("__lily_message", &format!("null\n{text}"));
    assert_eq!(frame.eval("got"), "secret AES-GCM");
    drop(frame);
    assert_eq!(crate::crypto::stored_keys(transit), 0, "a key in transit outlived the page's last world");
}

/// A message the host drops (the window there is not of its target origin): what it transferred left the sender all
/// the same, its ports closed, as a browser drops it; nothing throws. Its text given to the other world anyway (a host
/// that went wrong), its ports are not to be had there.
#[test]
fn a_message_the_host_drops_closes_the_ports_it_transferred() {
    let (top, frame) = page_and_frame();
    top.eval(
        "var c = new MessageChannel(); var heard = []; c.port1.onmessage = (e) => heard.push(e.data);
         document.getElementById('f').contentWindow.postMessage({ p: c.port2 }, 'https://refused.example', [c.port2])",
    );
    let posts = asked(&top, "frame.post");
    assert_eq!(posts.len(), 1);
    let text = posts[0].splitn(3, '\n').nth(2).unwrap().to_string();
    assert_eq!(top.eval("try { document.getElementById('f').contentWindow.postMessage(0, '*', [c.port2]); 'again' } catch (e) { e.name }"), "DataCloneError", "it left the page");
    frame.eval("var events = []; addEventListener('message', () => events.push('message')); addEventListener('messageerror', () => events.push('messageerror'))");
    frame.call("__lily_message", &format!("null\n{text}"));
    assert_eq!(frame.eval("events.join()"), "messageerror");
}

/// A page with iframes of other origins (host ids 4, 5, 6: another site, a sandbox without allow-same-origin, a data:
/// page) and one of its own (7).
const TOP_CROSS: &str = r##"{"href":"https://page.example/top.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[
  {"i":4,"t":"iframe","a":{"id":"web","src":"https://other.example/frame.html"},"c":[]},
  {"i":5,"t":"iframe","a":{"id":"opaque","sandbox":"allow-scripts","srcdoc":"<p>sandboxed</p>"},"c":[]},
  {"i":6,"t":"iframe","a":{"id":"data","src":"data:text/html,<p>data</p>"},"c":[]},
  {"i":7,"t":"iframe","a":{"id":"same","srcdoc":"<p>same</p>"},"c":[]}]}]}]}}"##;

/// The iframe's page of another origin than the page around it, as the host loads it (`crossOrigin`: the host's word).
const FRAME_CROSS: &str = r##"{"href":"https://other.example/frame.html","frame":true,"crossOrigin":true,"viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[]}]}]}}"##;

/// HTML's cross-origin WindowProxy (§7.2.1.3, CrossOriginProperties; Blink's v8_cross_origin_property_support.cc): a
/// page reaches an iframe of another origin (another site, a sandbox without allow-same-origin, a data: page) only by
/// its window, self, frames, top, parent, length, closed, opener, location (set only, and replace), postMessage, close,
/// focus and blur; contentDocument is null, and its document, or any other property read, written, defined, deleted
/// or asked with `in`, is a SecurityError with Chromium's message. This world never fetches such a page. A frame of
/// the page's own origin is still reached whole. (It failed before: contentDocument was the other origin's page,
/// fetched and parsed here, and `contentWindow.document` read it.)
#[test]
fn a_page_reaches_another_origins_iframe_only_as_htmls_cross_origin_window_proxy() {
    let w = World::new();
    w.call("__lily_load", TOP_CROSS);
    w.call("__lily_run", "");
    let each = w.eval(
        r#"
        const threw = (f) => { try { f(); return 'none'; } catch (e) { return e.name; } };
        ['web', 'opaque', 'data'].map((id) => {
          const f = document.getElementById(id), x = f.contentWindow;
          return [id, f.contentDocument === null, threw(() => x.document), threw(() => 'document' in x), threw(() => { x.name = 'n'; }),
            threw(() => x.location.href), threw(() => Object.defineProperty(x, 'y', { value: 1 })), threw(() => delete x.close),
            threw(() => Object.keys(x.location).length + x.location.origin), Object.getPrototypeOf(x) === null,
            x.window === x && x.self === x && x.frames === x, x.top === top, x.parent === window, x.length, x.closed, x.opener === null,
            x.postMessage === x.postMessage, typeof x.location.replace, x.then === undefined, x[Symbol.toStringTag] === undefined,
            threw(() => x.postMessage(1, 'not an origin'))].join(' ');
        }).join('|')
        "#,
    );
    for id in ["web", "opaque", "data"] {
        let line = format!(
            "{id} true SecurityError SecurityError SecurityError SecurityError SecurityError SecurityError SecurityError true true true true 0 false true true function true true SyntaxError"
        );
        assert!(each.split('|').any(|l| l == line), "{each}");
    }
    assert_eq!(
        w.eval("try { document.getElementById('web').contentWindow.document; '' } catch (e) { e.message }"),
        r#"Failed to read a named property 'document' from 'Window': Blocked a frame with origin "https://page.example" from accessing a cross-origin frame."#
    );
    // Its own origin's frame: reached whole.
    assert_eq!(w.eval("const s = document.getElementById('same'); String(s.contentDocument.body.textContent + ' ' + (s.contentWindow.document === s.contentDocument))"), "same true");
    // Never fetched in this world.
    assert!(!w.host.asked.iter().any(|(op, arg)| op == "script.load" && arg.contains("frame.html")), "{:?}", w.host.asked);
    // Its messages go to its world through the host, with their target origin.
    w.eval("document.getElementById('web').contentWindow.postMessage({ to: 'other' }, 'https://other.example/any')");
    let posts = asked(&w, "frame.post");
    assert!(posts.last().unwrap().starts_with("4\nhttps://other.example\n"), "{posts:?}");
    // A message from it: its source is that WindowProxy, which posts back.
    let frame = World::new();
    frame.call("__lily_load", FRAME_CROSS);
    frame.call("__lily_run", "");
    frame.eval("parent.postMessage({ from: 'other' }, 'https://page.example')");
    let (target, text) = last_carried(&frame, "frame.up");
    assert_eq!(target, "https://page.example");
    w.eval("var heard = []; addEventListener('message', (e) => { heard.push(e.data.from + ' ' + e.origin + ' ' + (e.source === document.getElementById('web').contentWindow)); e.source.postMessage('back', e.origin); })");
    w.call("__lily_frame_message", &format!("4\nhttps://other.example\n{text}"));
    assert_eq!(w.eval("heard.join('|')"), "other https://other.example true");
    assert!(asked(&w, "frame.post").last().unwrap().starts_with("4\nhttps://other.example\n"));
    // Its navigation, the one thing of its Location the page may do: its src set.
    w.eval("const x = document.getElementById('web').contentWindow; x.location.href = 'https://other.example/next.html'");
    assert_eq!(w.eval("document.getElementById('web').getAttribute('src')"), "https://other.example/next.html");
    w.eval("document.getElementById('web').contentWindow.location.replace('https://other.example/third.html')");
    assert_eq!(w.eval("document.getElementById('web').getAttribute('src')"), "https://other.example/third.html");
    // Gone with its iframe.
    assert_eq!(w.eval("const g = document.getElementById('opaque').contentWindow; document.getElementById('opaque').remove(); String(g.closed)"), "true");
}

/// The other side (HTML's cross-origin WindowProxy, the page around seen from an iframe of another origin, the host
/// saying so in `__lily_load`): its document, or any property off the list, is a SecurityError; its location may only
/// be set, and this world cannot navigate the page around it (blocked with a console error worded after Chromium's, as it
/// blocks a cross-origin frame's navigation of its top without a gesture); its messages carry their source, a window
/// posted back to. A frame of the page's own origin keeps the plain window it had. (It failed before: `parent.document`
/// read undefined, as of a plain object.)
#[test]
fn an_iframe_of_another_origin_reaches_the_page_around_only_as_htmls_cross_origin_window_proxy() {
    let w = World::new();
    w.call("__lily_load", FRAME_CROSS);
    w.call("__lily_run", "");
    assert_eq!(
        w.eval(
            r#"
            const threw = (f) => { try { f(); return 'none'; } catch (e) { return e.name; } };
            [threw(() => parent.document), threw(() => top.document.cookie), threw(() => parent.location.href), threw(() => 'localStorage' in parent),
             threw(() => { parent.x = 1; }), parent !== window, parent === top, parent.parent === parent, parent.self === parent,
             Object.getPrototypeOf(parent) === null, typeof parent.location.replace, parent.closed, parent.length].join(' ')
            "#
        ),
        "SecurityError SecurityError SecurityError SecurityError SecurityError true true true true true function false 1"
    );
    assert_eq!(w.eval("threw(() => parent.frameElement)"), "SecurityError");
    w.eval("parent.location.href = 'https://evil.example/'; parent.location.replace('https://evil.example/2'); parent.location = 'https://evil.example/3'");
    assert!(w.host.navigated.is_empty(), "{:?}", w.host.navigated);
    let blocked = w.host.asked.iter().filter(|(op, arg)| op == "console" && arg.contains("Unsafe attempt to initiate navigation")).count();
    assert_eq!(blocked, 3, "{:?}", w.host.console);
    w.eval("parent.postMessage({ up: 1 }, 'https://page.example')");
    assert_eq!(last_carried(&w, "frame.up").0, "https://page.example");
    // A message from the page around: its source is that WindowProxy.
    let page = World::new();
    page.call("__lily_load", TOP_CROSS);
    page.call("__lily_run", "");
    page.eval("document.getElementById('web').contentWindow.postMessage({ down: 2 }, '*')");
    let (_, text) = last_carried(&page, "frame.post");
    w.eval("var heard = []; addEventListener('message', (e) => { heard.push(e.data.down + ' ' + e.origin + ' ' + (e.source === parent)); e.source.postMessage('ack', e.origin); })");
    let before = asked(&w, "frame.up").len();
    w.call("__lily_message", &format!("https://page.example\n{text}"));
    assert_eq!(w.eval("heard.join('|')"), "2 https://page.example true");
    assert_eq!(asked(&w, "frame.up").len(), before + 1);
    // The witness: a frame of the page's origin keeps its plain window.
    let same = World::new();
    same.call("__lily_load", FRAME);
    same.call("__lily_run", "");
    assert_eq!(same.eval("String(parent.document)"), "undefined");
}

/// Every postMessage takes its message as a required argument (window.idl, message_port.idl, broadcast_channel.idl,
/// worker.idl, dedicated_worker_global_scope.idl: `postMessage(any message, …)`), and Blink's generated bindings throw
/// before anything is posted when it is missing, with this message. (Seen in a live run of a challenge frame: a
/// postMessage without a message reached the frame's own handler, which read `event.data.source` on null.) A
/// message that is `undefined`, given, is still posted, and arrives as `undefined` (Blink makes the event from the
/// message's SerializedScriptValue), never as the null MessageEvent's constructor defaults to. (It failed before: each
/// of these posted `undefined`, which arrived as null.)
#[test]
fn every_post_message_called_with_no_message_throws_blinks_type_error_and_posts_nothing() {
    let missing = |iface: &str| format!("TypeError Failed to execute 'postMessage' on '{iface}': 1 argument required, but only 0 present.");
    let probe = r#"globalThis.threw = (f) => { try { f(); return 'none'; } catch (e) { return e.name + ' ' + e.message; } };"#;
    let w = World::granted("");
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(probe);
    w.eval("globalThis.got = []; addEventListener('message', (e) => got.push(String(e.data)))");
    assert_eq!(w.eval("threw(() => postMessage())"), missing("Window"));
    assert_eq!(w.eval("threw(() => window.postMessage.call(window))"), missing("Window"));
    assert_eq!(w.eval("threw(() => new MessageChannel().port1.postMessage())"), missing("MessagePort"));
    assert_eq!(w.eval("threw(() => new BroadcastChannel('b').postMessage())"), missing("BroadcastChannel"));
    w.eval("postMessage(undefined, '*')");
    pump_until(&w, "got.length === 1");
    assert_eq!(w.eval("got.join()"), "undefined");
    w.eval("const c = new MessageChannel(); c.port1.onmessage = (e) => got.push(String(e.data)); c.port2.postMessage(undefined)");
    pump_until(&w, "got.length === 2");
    assert_eq!(w.eval("got.join()"), "undefined,undefined");
    // The constructor's own default is still null.
    assert_eq!(w.eval("String(new MessageEvent('message', { data: undefined }).data)"), "null");
    // A worker, and a worker's own scope.
    w.eval(
        r#"globalThis.fromWorker = [];
        globalThis.wk = new Worker(URL.createObjectURL(new Blob([`
          let said; try { postMessage(); said = 'none'; } catch (e) { said = e.name + ' ' + e.message; }
          postMessage(said);`])));
        wk.onmessage = (e) => fromWorker.push(e.data);"#,
    );
    assert_eq!(w.eval("threw(() => wk.postMessage())"), missing("Worker"));
    pump_until(&w, "fromWorker.length === 1");
    assert_eq!(w.eval("fromWorker[0]"), missing("DedicatedWorkerGlobalScope"));
    w.eval("wk.terminate()");
    // A page's iframes, of its origin or another's, and the page around seen from an iframe of either.
    let page = World::new();
    page.call("__lily_load", TOP_CROSS);
    page.call("__lily_run", "");
    page.eval(probe);
    for id in ["web", "same"] {
        assert_eq!(page.eval(&format!("threw(() => document.getElementById('{id}').contentWindow.postMessage())")), missing("Window"), "{id}");
    }
    assert!(asked(&page, "frame.post").is_empty());
    for frame_page in [FRAME, FRAME_CROSS] {
        let frame = World::new();
        frame.call("__lily_load", frame_page);
        frame.call("__lily_run", "");
        frame.eval(probe);
        assert_eq!(frame.eval("threw(() => parent.postMessage())"), missing("Window"));
        assert!(asked(&frame, "frame.up").is_empty());
    }
}

/// Two iframes of a page, as one's world has the other: the host finds it (`frame.find`), carries its messages
/// (`frame.side`) and gives it theirs, whose source is its window.
#[test]
fn an_iframes_world_reaches_another_iframe_of_the_page() {
    let w = World::new();
    w.call("__lily_load", FRAME);
    w.call("__lily_run", "");
    // (A host that has no such operation: no such frame, one frame.)
    assert_eq!(w.eval("String(parent.frames['c-1']) + ' ' + parent.length + ' ' + ('c-1' in parent)"), "undefined 1 false");
    let page = World::new();
    page.call("__lily_load", TOP);
    page.call("__lily_run", "");
    page.eval("document.getElementById('f').contentWindow.postMessage({ n: 7 }, '*')");
    let (_, message) = last_carried(&page, "frame.post");
    w.eval("var heard = []; addEventListener('message', (e) => { heard.push(e.data.n + ' ' + e.origin + ' ' + (e.source !== parent)); e.source.postMessage('back', '*'); })");
    w.call("__lily_side_message", &format!("5\nhttps://widget.example\n{message}"));
    assert_eq!(w.eval("heard.join('|')"), "7 https://widget.example true");
    let sent = asked(&w, "frame.side");
    assert!(sent.len() == 1 && sent[0].starts_with("5\n*\n"), "{sent:?}");
}

/// The page of an iframe's iframe: `top` is the page two out, not the one around, and is posted to by the way to it
/// (`frame.far`); what comes from there has it as its source. The page two out answers by the way back, and the page between
/// them hears nothing.
#[test]
fn an_iframes_iframe_and_the_top_page_reach_each_other() {
    let w = World::new();
    w.call("__lily_load", &FRAME.replace("\"frame\":true", "\"frame\":true,\"ancestors\":[\"null\",\"https://top.example\"]"));
    w.call("__lily_run", "");
    let around = "[top !== window, top !== parent, parent.parent === top, top.parent === top, top.top === top, parent.top === top, top.window === top].join()";
    assert_eq!(w.eval(around), "true,true,true,true,true,true,true");
    // The iframes of the top page: the one this page is in is `parent`; another is a window of its own.
    assert_eq!(w.eval("[top.length, top[0] === parent, top.frames.ad === top[1], top[1] !== parent, top[1].parent === top, 'none' in parent].join()"), "2,true,true,true,true,false");
    w.eval("top.postMessage({ n: 1 }, 'https://top.example')");
    w.eval("top[1].postMessage(2, '*')");
    let sent = asked(&w, "frame.far");
    assert!(sent.len() == 2 && sent[0].starts_with("2\n\nhttps://top.example\n") && sent[1].starts_with("2\n9\n*\n"), "{sent:?}");
    assert!(asked(&w, "frame.up").is_empty());

    let page = World::new();
    page.call("__lily_load", TOP);
    page.call("__lily_run", "");
    page.eval("var heard = [], f = document.getElementById('f'); addEventListener('message', (e) => { heard.push([e.data.n, e.origin, e.source === f.contentWindow, e.source.parent === f.contentWindow, e.source.top === window].join()); source = e.source; e.source.postMessage('back', e.origin); }); var source");
    let message = sent[0].splitn(4, '\n').nth(3).unwrap();
    page.call("__lily_far_message", &format!("0\n5,6\n4\nhttps://widget.example\n{message}"));
    assert_eq!(page.eval("heard.join('|')"), "1,https://widget.example,false,true,true");
    page.call("__lily_far_message", &format!("0\n5,6\n4\nhttps://widget.example\n{message}"));
    assert_eq!(page.eval("var last = source; heard.length = 0; String(last === source)"), "true");
    let back = asked(&page, "frame.far");
    assert!(back.len() == 2 && back[0].starts_with("0\n5,6\nhttps://widget.example\n"), "{back:?}");

    w.eval("addEventListener('message', (e) => { heard = [e.data, e.origin, e.source === top].join(); }); var heard");
    w.call("__lily_far_message", &format!("2\n\n\nhttps://top.example\n{}", back[0].splitn(4, '\n').nth(3).unwrap()));
    assert_eq!(w.eval("heard"), "back,https://top.example,true");
}
