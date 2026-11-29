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
