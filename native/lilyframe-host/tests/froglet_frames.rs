//! A page whose logic is Froglet and the Froglet page of its iframe talk as on the web (froglet-page.js): the page's
//! `send` on a channel routed `frame:<id>` reaches the logic of its iframe of that id (`message`, as the web's
//! `contentWindow.postMessage({froglet:"message",channel,payload})`), and the iframe's `send` on a channel routed
//! `post` comes back to the page's `message` (as the web's `parent.postMessage({froglet:"send",channel,payload})`).
//! The embed of Tadpole in a host natively: the host's `show-flow` in, the page's `flow-ready` out, nothing on the
//! standard output. A message that is no Froglet one (a JS page's own) is not the logic's.
//!
//! The two libraries: built here with `FROG_CLI` (`frog build --lib … --cc $FROG_CC`, else gcc); skipped without it.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::froglet::{self, FrogletWorld};
use lilyframe_host::scripts::Scripts;
use lilyframe_host::view::{View, ViewOptions};
use std::path::Path;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// The page contract's prelude, as examples/FrogletPageLogic's logic.flet has it (the effects as one text).
const PRELUDE: &str = r#"
var outbox = "";
fun field(text: String): String {
    return text.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n");
}
fun effect(line: String) {
    outbox = outbox + line + "\n";
}
fun drain(): String {
    String out = outbox;
    outbox = "";
    return out;
}
export fun handle(kind: String, action: String, target: String): String {
    return drain();
}
export fun timer(id: Int): String {
    return drain();
}
"#;

/// The host: sends the flow to its iframe at its start, shows what comes back.
const HOST: &str = r#"
export fun start(): String {
    effect("send\t" + field("tadpole") + "\t" + field("{\"pond\":1,\"type\":\"show-flow\"}"));
    return drain();
}
export fun message(channel: String, payload: String): String {
    effect("text\tout\t" + field("host heard " + channel + " " + payload));
    return drain();
}
"#;

/// The embedded page: shows what the host sent, answers on its own channel.
const EMBEDDED: &str = r#"
export fun start(): String {
    return drain();
}
export fun message(channel: String, payload: String): String {
    effect("text\tgot\t" + field("page heard " + channel + " " + payload));
    effect("send\t" + field("pond") + "\t" + field("{\"pond\":1,\"type\":\"flow-ready\",\"nodes\":2,\"edges\":1}"));
    return drain();
}
"#;

const PAGE: &str = r#"<!doctype html><html><body style="margin: 0">
<p id="out">host waiting</p>
<iframe id="vue" src="embedded.html" style="display: block; width: 300px; height: 100px; border: 0"></iframe>
<script type="application/froglet" src="host.flet" data-route-tadpole="frame:vue"></script>
</body></html>"#;

const EMBEDDED_PAGE: &str = r#"<!doctype html><html><body>
<p id="got">page waiting</p>
<script type="application/froglet" src="embedded.flet" data-route-pond="post"></script>
</body></html>"#;

fn build(frog: &std::ffi::OsStr, source: &Path, out: &Path) {
    let status = std::process::Command::new(frog)
        .arg("build")
        .arg("--lib")
        .arg(source)
        .arg("-o")
        .arg(out)
        .args(["--cc", &std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into())])
        .status()
        .expect("frog runs");
    assert!(status.success(), "frog build --lib {} failed", source.display());
}

fn draw(view: &mut View) {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
}

fn reads(view: &View, text: &str) -> bool {
    view.page.nodes.iter().any(|n| n.text.as_deref() == Some(text))
}

#[test]
fn a_froglet_page_and_the_froglet_page_of_its_iframe_talk_as_on_the_web() {
    let Some(frog) = std::env::var_os("FROG_CLI") else {
        eprintln!("FROG_CLI not set: skipped");
        return;
    };
    let dir = std::env::temp_dir().join(format!("lfh-froglet-frames-{}", std::process::id()));
    let libs = dir.join(froglet::LIBRARY_DIR);
    std::fs::create_dir_all(&libs).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    std::fs::write(dir.join("embedded.html"), EMBEDDED_PAGE).unwrap();
    let sources = dir.join("src");
    std::fs::create_dir_all(&sources).unwrap();
    for (name, logic) in [("host", HOST), ("embedded", EMBEDDED)] {
        let file = sources.join(format!("{name}.flet"));
        std::fs::write(&file, format!("{PRELUDE}{logic}")).unwrap();
        build(&frog, &file, &libs);
    }
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default())).unwrap();
    let dom = opened.dom.take().expect("the page has a script: its DOM is kept");
    let script = froglet::script_of(&dom.document).unwrap().expect("the page names its Froglet logic");
    let lib = froglet::locate(&dir, &script).expect("its library is in the site's .lily/froglet");
    let mut world = FrogletWorld::open(&lib, &script.prefix).expect("the library loads");
    let page = lilyframe_host::froglet_fetch::page_channels(&dom.document);
    let (channels, notes) = lilyframe_host::froglet_fetch::Channels::resolve(&page, None, None);
    assert!(notes.is_empty(), "{notes:?}");
    world.set_channels(channels);
    let view = &mut opened.view;
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: folder.clone(), directory: folder.clone() });
    view.froglet_worlds = Some(froglet::frame_worlds());
    let mut scripts = Scripts::start_with(&mut world, view, &dom, &[], (800.0, 600.0), opened.live.take());
    for _ in 0..6 {
        draw(view);
        scripts.frame(&mut world, view);
    }
    let frame = view.page.nodes.iter().position(|n| n.iframe.is_some()).expect("the page's iframe");
    let embedded = view.iframe_view(frame).expect("the iframe's page is up");
    let flow = r#"tadpole {"pond":1,"type":"show-flow"}"#;
    assert!(reads(embedded, &format!("page heard {flow}")), "the iframe's logic heard the host's send");
    let ready = r#"pond {"pond":1,"type":"flow-ready","nodes":2,"edges":1}"#;
    assert!(reads(view, &format!("host heard {ready}")), "the host's logic heard the iframe's send");
    assert_eq!(world.sent(), [("tadpole".to_string(), r#"{"pond":1,"type":"show-flow"}"#.to_string())]);

    // A message of a JS page's own (a structured clone that is no `{froglet:"send",…}`) is not the logic's.
    let foreign = "1\nnull\n{\"transfer\":[],\"tainted\":false,\"modules\":[]}\n{\"v\":\"hi\",\"b\":[]}\n";
    scripts.call_function(&mut world, view, "__lily_frame_message", foreign);
    assert!(reads(view, &format!("host heard {ready}")), "nothing changed");
    drop(scripts);
    drop(world);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_frame_message_reads_back_as_written() {
    let text = froglet::frame_message("send", "pond", "{\"a\":\"\\n\"}\n");
    assert_eq!(froglet::read_frame_message("send", &text), Some(("pond".into(), "{\"a\":\"\\n\"}\n".into())));
    assert_eq!(froglet::read_frame_message("message", &text), None, "another kind");
    assert_eq!(froglet::read_frame_message("send", "{}\n{\"v\":\"x\",\"b\":[]}\n"), None, "no object");
}

/// A page of an opaque origin (a `sandbox` without allow-same-origin, a data: URL's document) is what a site shows apart
/// from itself: one that names a library of the site does not have it run, native code, on a document it wrote.
#[test]
fn a_page_of_an_opaque_origin_does_not_run_the_sites_native_logic() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let of = |id: &str| format!("<p id={id}></p><script type=application/froglet src=logic.flet></script>");
    let page = format!(
        "<!doctype html><html><body><iframe srcdoc=\"{}\"></iframe><iframe sandbox=allow-scripts srcdoc=\"{}\"></iframe>\
         <iframe src=\"data:text/html,{}\"></iframe></body></html>",
        of("own"),
        of("apart"),
        of("data")
    );
    let dir = std::env::temp_dir().join(format!("lfh-froglet-apart-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, None).unwrap();
    let asked: Rc<RefCell<Vec<&str>>> = Rc::default();
    let told = asked.clone();
    let view = &mut opened.view;
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: folder.clone(), directory: folder });
    view.froglet_worlds = Some(Rc::new(move |dom: &lilyframe_host::scripts::Dom, _: &str| {
        told.borrow_mut().extend(["own", "apart", "data"].into_iter().filter(|id| dom.document.contains(&format!("\"{id}\""))));
        None
    }));
    for _ in 0..4 {
        draw(view);
    }
    assert_eq!(*asked.borrow(), ["own"]);
    let _ = std::fs::remove_dir_all(&dir);
}
