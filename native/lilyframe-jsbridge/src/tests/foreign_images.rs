//! An `<img>` of another origin when the host fetches the web for its page (an Electron app's main process): one request for
//! the image, the one its page is built with, of which the script has the size, `load` or `error`, and no more. Chromium
//! 152's facts are those of unbound-electron's test/fixtures/image-requests, where a page asks real servers.

use super::*;
use std::collections::HashSet;

const PLAIN: &str = "https://other.test/a.png\nno-cors";
const CORS: &str = "https://other.test/a.png\ncors";
const COOKIES: &str = "https://other.test/a.png\ncors+";

/// A page of https://site.test whose host answers `sizes` (what is asked, `image.size`), all come but `coming`.
fn page(sizes: &[(&str, &str)], coming: &[&str]) -> World {
    let mut w = World::new();
    w.host.coming = Some(coming.iter().map(|a| a.to_string()).collect::<HashSet<_>>());
    w.host.web_sizes = sizes.iter().map(|(a, size)| (a.to_string(), size.to_string())).collect();
    w.host.kept_images.insert("https://other.test/a.png".into(), crate::image::base64(&crate::image::png::encode(&[9u8, 8, 7, 255].repeat(6), 3, 2)));
    w.call("__lily_load", &PAGE.replace("file:///site/page.html", "https://site.test/page.html"));
    w.call("__lily_run", "");
    w.eval(
        "globalThis.said = [];
         globalThis.img = (name, src, crossOrigin) => {
           const i = new Image(); i.name = name; if (crossOrigin !== undefined) i.crossOrigin = crossOrigin;
           for (const k of ['load', 'error']) i.addEventListener(k, () => said.push(name + ' ' + k + ' ' + i.naturalWidth + 'x' + i.naturalHeight));
           i.src = src; return globalThis[name] = i;
         };
         globalThis.read = (i) => { const c = document.createElement('canvas'); c.width = 3; c.height = 2; const x = c.getContext('2d'); x.drawImage(i, 0, 0);
           try { return [...x.getImageData(0, 0, 1, 1).data].join(); } catch (e) { return e.name; } };",
    );
    w
}

fn pump(w: &World, times: std::ops::Range<u32>) {
    for t in times {
        w.call("__lily_pump", &t.to_string());
    }
}

/// What the host was asked for by the operations that ask for an image, once for each time in a row.
fn asked(w: &World) -> Vec<String> {
    let asks = ["image.coming", "image.forget", "fetch", "fetch.later"];
    let mut asked: Vec<String> = w.host.asked.iter().filter(|(op, _)| asks.contains(&op.as_str())).map(|(op, a)| format!("{} {}", op.trim_start_matches("image."), a.replace("https://other.test/", "").replace('\n', " "))).collect();
    asked.dedup();
    asked
}

#[test]
fn it_waits_for_the_one_request_and_has_its_size_alone() {
    let mut w = page(&[(PLAIN, "[3,2,0,0,0]")], &[PLAIN]);
    w.eval("img('a', 'https://other.test/a.png'); img('b', 'https://other.test/a.png')");
    pump(&w, 1..20);
    assert_eq!((w.eval("said.join()"), w.eval("a.complete + ' ' + a.naturalWidth")), (String::new(), "false 0".into()), "nothing before it has come");
    w.host.coming = Some(HashSet::new());
    w.call("__lily_pictures_come", &format!("{PLAIN}\t"));
    pump(&w, 20..30);
    assert_eq!(w.eval("said.join()"), "a load 3x2,b load 3x2");
    assert_eq!(asked(&w), ["coming a.png no-cors"], "no request of the script's own");
    // Drawn, and never read: whatever a page does to the record on its way.
    assert_eq!(w.eval("read(a)"), "SecurityError");
    assert_eq!(w.eval("a.decode().then(() => said.push('decoded')); 1"), "1");
    pump(&w, 30..33);
    assert!(w.eval("said.join()").ends_with("decoded"));
}

#[test]
fn what_cors_let_through_is_never_the_answer_of_a_request_without_it() {
    let mut w = page(&[(PLAIN, "[3,2,0,0,0]"), (CORS, "[3,2,0,1,0]"), (COOKIES, "0")], &[]);
    w.eval("img('a', 'https://other.test/a.png')");
    pump(&w, 1..4);
    w.eval("img('b', 'https://other.test/a.png', ''); img('c', 'https://other.test/a.png', 'use-credentials')");
    pump(&w, 4..8);
    w.eval("img('d', 'https://other.test/a.png'); img('e', 'https://other.test/a.png', 'anonymous')");
    pump(&w, 8..12);
    assert_eq!(w.eval("said.join()"), "a load 3x2,b load 3x2,c error 0x0,d load 3x2,e load 3x2");
    assert_eq!(asked(&w), ["coming a.png no-cors", "coming a.png cors", "coming a.png cors+"], "each once");
    assert_eq!(w.eval("[a, b, d, e].map(read).join(' ')"), "SecurityError 9,8,7,255 SecurityError 9,8,7,255");
    // An attribute given later asks in its way, and says `load` again; one that says the same changes nothing.
    w.host.asked.clear();
    w.eval("said.length = 0; b.setAttribute('crossorigin', 'other'); a.crossOrigin = ''");
    pump(&w, 12..16);
    assert_eq!((w.eval("said.join()"), w.eval("read(a)")), ("a load 3x2".into(), "9,8,7,255".into()));
}

#[test]
fn an_address_given_since_leaves_nothing_of_the_one_before() {
    const NEXT: &str = "https://other.test/next.png\nno-cors";
    let mut w = page(&[(PLAIN, "[3,2,0,0,0]"), (NEXT, "[6,4,0,0,0]")], &[PLAIN, NEXT]);
    w.eval("img('a', 'https://other.test/a.png')");
    pump(&w, 1..4);
    w.eval("a.src = 'https://other.test/next.png'");
    pump(&w, 4..8);
    w.host.coming = Some([NEXT.to_string()].into());
    w.call("__lily_pictures_come", &format!("{PLAIN}\t"));
    pump(&w, 8..12);
    assert_eq!((w.eval("said.join()"), w.eval("a.naturalWidth + ' ' + a.complete")), (String::new(), "0 false".into()));
    w.host.coming = Some(HashSet::new());
    w.call("__lily_pictures_come", &format!("{NEXT}\t"));
    pump(&w, 12..16);
    assert_eq!(w.eval("said.join()"), "a load 6x4");
}

/// A size alone says nothing of who may read it: one of another origin is then shown, and no more.
#[test]
fn a_host_that_does_not_say_leaves_it_unread() {
    let mut w = page(&[(PLAIN, "[3,2]"), (CORS, "[3,2]")], &[]);
    w.eval("img('a', 'https://other.test/a.png'); img('b', 'https://other.test/a.png', '')");
    pump(&w, 1..6);
    assert_eq!(w.eval("said.join() + ' ' + read(a) + ' ' + read(b)"), "a load 3x2,b load 3x2 SecurityError SecurityError");
}

/// Shared while an img has it, given its address again too; asked for again once none does.
#[test]
fn what_its_server_says_not_to_store_goes_with_the_last_img_that_has_it() {
    let mut w = page(&[(PLAIN, "[3,2,0,0,1]"), ("https://other.test/next.png\nno-cors", "[6,4,0,0,0]")], &[]);
    w.eval("img('a', 'https://other.test/a.png')");
    pump(&w, 1..4);
    w.eval("img('b', 'https://other.test/a.png')");
    pump(&w, 4..8);
    w.eval("a.src = a.src");
    pump(&w, 8..12);
    w.eval("b.src = 'https://other.test/next.png'; img('c', 'https://other.test/a.png')");
    pump(&w, 12..16);
    assert_eq!(w.eval("said.join()"), "a load 3x2,b load 3x2,a load 3x2,b load 6x4,c load 3x2");
    assert_eq!(asked(&w), ["coming a.png no-cors", "coming next.png no-cors"]);
    w.host.asked.clear();
    w.eval("a.src = c.src = 'https://other.test/next.png'");
    pump(&w, 16..20);
    w.eval("img('d', 'https://other.test/a.png')");
    pump(&w, 20..24);
    assert_eq!(asked(&w), ["forget a.png no-cors", "coming a.png no-cors"]);
    assert!(w.eval("said.join()").ends_with("d load 3x2"));
}

/// One an img was given and that comes once the img is of another address is had by none: the next img asks for it, those
/// that waited with that one do not.
#[test]
fn what_is_not_stored_and_comes_too_late_is_kept_for_those_that_waited_alone() {
    let mut w = page(&[(PLAIN, "[3,2,0,0,1]"), ("https://other.test/next.png\nno-cors", "[6,4,0,0,0]")], &[PLAIN]);
    w.eval("img('a', 'https://other.test/a.png'); img('b', 'https://other.test/a.png')");
    pump(&w, 1..4);
    w.eval("a.src = 'https://other.test/next.png'");
    pump(&w, 4..8);
    w.host.coming = Some(HashSet::new());
    w.call("__lily_pictures_come", &format!("{PLAIN}\t"));
    pump(&w, 8..12);
    assert_eq!(w.eval("said.join()"), "a load 6x4,b load 3x2");
    assert!(!asked(&w).iter().any(|a| a.starts_with("forget")));
    w.host.coming = Some([PLAIN.to_string()].into());
    w.eval("b.removeAttribute('src')");
    pump(&w, 12..16);
    w.eval("img('c', 'https://other.test/a.png')");
    pump(&w, 16..20);
    w.eval("c.src = 'https://other.test/next.png'");
    pump(&w, 20..24);
    w.host.coming = Some(HashSet::new());
    w.host.asked.clear();
    w.call("__lily_pictures_come", &format!("{PLAIN}\t"));
    pump(&w, 24..28);
    assert_eq!(asked(&w), ["coming a.png no-cors", "forget a.png no-cors"]);
}

/// Twenty thousand imgs of one such picture, let go of one by one: it is once, by the last.
#[test]
fn many_imgs_of_what_is_not_stored_let_go_of_it_once() {
    let mut w = page(&[(PLAIN, "[3,2,0,0,1]")], &[]);
    w.eval("globalThis.all = []");
    for t in 1..101 {
        w.eval("for (let n = 0; n < 200; n++) { const i = new Image(); i.src = 'https://other.test/a.png'; all.push(i); }");
        pump(&w, t..t + 1);
    }
    pump(&w, 101..108);
    assert_eq!(w.eval("all.every((i) => i.complete && i.naturalWidth === 3)"), "true");
    w.host.asked.clear();
    for t in 108..207 {
        w.eval("for (let n = 0; n < 200; n++) all.pop().removeAttribute('src')");
        pump(&w, t..t + 1);
    }
    assert_eq!(asked(&w), Vec::<String>::new());
    w.eval("for (const i of all) i.removeAttribute('src')");
    pump(&w, 207..210);
    assert_eq!(asked(&w), ["forget a.png no-cors"]);
}

/// Its own origin's, under CORS, of a host that does not fetch the web for its page: the site's file, as without.
#[test]
fn a_page_s_own_image_under_cors_is_the_site_s_file() {
    let mut w = page(&[], &[]);
    w.host.coming = None;
    w.host.files.insert("a.png".into(), crate::image::png::encode(&[9u8, 8, 7, 255].repeat(6), 3, 2));
    w.eval("img('a', '/site/a.png', ''); img('b', '/site/none.png', '')");
    pump(&w, 1..8);
    assert_eq!(w.eval("said.join()"), "a load 3x2,b error 0x0");
}

/// A host that does not fetch the web for the page: asked as before, the image's own request answered later.
#[test]
fn a_host_that_does_not_fetch_it_leaves_it_to_the_bridge() {
    let mut w = page(&[], &[]);
    w.host.coming = None;
    w.host.web_pictures.insert("https://other.test/a.png".into(), crate::image::png::encode(&[9u8, 8, 7, 255].repeat(6), 3, 2));
    w.eval("img('a', 'https://other.test/a.png')");
    pump(&w, 1..40);
    assert_eq!(w.eval("said.join()"), "a load 3x2");
    assert_eq!(w.host.later_asked.len(), 1);
}
