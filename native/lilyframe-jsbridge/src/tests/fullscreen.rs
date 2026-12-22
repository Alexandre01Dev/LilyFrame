//! Full screen (dom/js/0898-fullscreen.js) over a host that says yes: who may ask, what is in it, the events and promises
//! in Chromium's order, every way out.

use super::media_elements::Page;

const PAGE: &str = "<!doctype html><title>t</title><body><div id=player><video id=v></video></div><div id=host></div><p id=p></p></body>";

fn page() -> Page {
    let mut page = Page::new(true, true, PAGE);
    page.eval(
        "var log = [], $ = (id) => document.getElementById(id), tag = (e) => e === null ? 'none' : e === document ? 'document' : e.id || e.localName;\
         for (const t of ['fullscreenchange', 'fullscreenerror']) document.addEventListener(t, (e) => log.push(t + '@' + tag(e.target) + ':' + tag(document.fullscreenElement)));\
         function ask(e) { e.requestFullscreen().then(() => log.push('in'), (x) => log.push(x.name)); }\
         function leave() { document.exitFullscreen().then(() => log.push('out'), (x) => log.push(x.name)); } ''",
    );
    page
}

impl Page {
    fn press(&mut self) {
        self.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"f"}}"#);
    }
    /// The main process's word.
    fn window(&mut self, on: bool) {
        self.call("__lily_plugin", &format!(r#"[["electron",[{{"t":"fullscreen","on":{on}}}]]]"#));
        self.frames();
    }
    fn frames(&mut self) {
        for _ in 0..8 {
            self.pass(20.0);
        }
    }
    fn asked(&mut self) -> String {
        let asked = self.ops("window.fullscreen").into_iter().filter(|a| a != "?").collect::<Vec<_>>().join("");
        self.forget();
        asked
    }
}

#[test]
fn an_element_fills_the_window_and_gives_it_back() {
    let mut p = page();
    assert_eq!(p.eval("[document.fullscreenEnabled, document.fullscreenElement, document.webkitIsFullScreen, 'webkitRequestFullscreen' in $('v')].join()"), "true,,false,true");
    // Without a gesture, nothing.
    p.eval("ask($('player'))");
    p.frames();
    assert_eq!((p.asked(), p.log()), (String::new(), "TypeError fullscreenerror@player:none".into()));
    p.press();
    p.eval("ask($('player')); log.push('asked')");
    p.frames();
    // Not before the window is.
    assert_eq!((p.asked(), p.log()), ("1".into(), "asked".into()));
    p.window(true);
    assert_eq!(p.log(), "fullscreenchange@player:player in");
    assert_eq!(p.eval("[$('player').matches(':fullscreen'), $('player').matches(':-webkit-full-screen'), document.querySelectorAll(':fullscreen').length, $('v').matches(':fullscreen'), document.webkitFullscreenElement === $('player')].join()"), "true,true,1,false,true");
    // Another element over it, without a gesture nor the window; then back to the first.
    p.eval("ask($('v'))");
    p.frames();
    assert_eq!((p.asked(), p.log()), (String::new(), "fullscreenchange@v:v in".into()));
    p.eval("leave()");
    p.frames();
    assert_eq!((p.asked(), p.log()), (String::new(), "fullscreenchange@v:player out".into()));
    p.eval("leave(); log.push('asked')");
    p.frames();
    assert_eq!((p.asked(), p.log()), ("0".into(), "asked".into()));
    p.window(false);
    assert_eq!(p.log(), "fullscreenchange@player:none out");
    assert_eq!(p.eval("document.querySelectorAll(':fullscreen').length"), "0");
    p.eval("leave()");
    assert_eq!(p.log(), "TypeError");
}

#[test]
fn full_screen_ends_with_escape_the_window_or_its_element() {
    let enter = |p: &mut Page, id: &str| {
        p.press();
        p.log();
        p.eval(&format!("ask($('{id}'))"));
        p.window(true);
        assert_eq!((p.asked(), p.log()), ("1".into(), format!("fullscreenchange@{id}:{id} in")));
    };
    let mut p = page();
    p.eval("document.addEventListener('keydown', (e) => log.push(e.key))");
    // Escape is not the page's.
    enter(&mut p, "player");
    p.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"Escape"}}"#);
    assert_eq!((p.asked(), p.log()), ("0".into(), String::new()));
    p.window(false);
    assert_eq!(p.log(), "fullscreenchange@player:none");
    p.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"Escape"}}"#);
    assert_eq!((p.asked(), p.log()), (String::new(), "Escape".into()));
    // The window's own button.
    enter(&mut p, "v");
    p.window(false);
    assert_eq!((p.asked(), p.log()), (String::new(), "fullscreenchange@v:none".into()));
    // Its element taken out, with what holds it.
    enter(&mut p, "v");
    p.eval("$('player').remove()");
    p.frames();
    assert_eq!((p.asked(), p.log()), ("0".into(), "fullscreenchange@document:none".into()));
    p.window(false);
    assert_eq!(p.log(), "");
}

#[test]
fn what_cannot_be_full_screen_says_so() {
    let mut p = page();
    p.press();
    p.eval("ask(document.createElement('div'))");
    p.frames();
    assert_eq!((p.asked(), p.log()), (String::new(), "TypeError fullscreenerror@document:none".into()));
    // The window (or the app) says no.
    p.eval("ask($('v'))");
    p.window(false);
    assert_eq!((p.asked(), p.log()), ("1".into(), "TypeError fullscreenerror@v:none".into()));
    // Taken out before the window came: given back.
    p.press();
    p.eval("ask($('v')); $('v').remove()");
    p.window(true);
    assert_eq!((p.asked(), p.eval("document.fullscreenElement")), ("10".into(), "null".into()));
    p.log();
    p.window(false);
    // In a shadow tree: its host is what the document sees.
    p.press();
    p.eval("var r = $('host').attachShadow({ mode: 'open' }); r.innerHTML = '<b id=in></b>'; ask(r.firstChild)");
    p.window(true);
    assert_eq!(p.eval("[document.fullscreenElement.id, r.fullscreenElement.id].join()"), "host,in");
    // A host without it, an iframe's page.
    let mut p = Page::new(false, true, PAGE);
    assert_eq!(p.eval("document.fullscreenEnabled"), "false");
}
