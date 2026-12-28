//! The Network, Application and Sources panels' host side (inspect_panels.rs): the log, the document's resources and the
//! site's files, on a site written to a folder of its own; the page-world helpers under Node, when Node is there.

use super::*;
use crate::view::ViewOptions;

/// A site: a page with a stylesheet (a font and an image in it), a script, an image, one missing image, a data image,
/// an image of another origin, and an inline script and style; a `node_modules` and a `.git` the Sources panel skips.
fn site(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("lf-inspect-panels-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    for sub in ["css", "img", "fonts", "node_modules/x", ".git"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><html><head><link rel=stylesheet href=css/site.css><link rel=icon href=/img/icon.png>\
         <style>body { background: url('img/back%20ground.png') }</style>\
         <script src=app.js></script><script>console.log(1)</script></head>\
         <body><img src=img/logo.png><img src=img/missing.png><img src=\"data:image/png;base64,iVBORw0KGgo=\">\
         <img src=https://example.com/a.png><img src=../outside.png></body></html>",
    )
    .unwrap();
    std::fs::write(dir.join("css/site.css"), "@import 'more.css';\n@font-face { src: url(../fonts/f.woff2) }\n.a { background: url(\"../img/logo.png?v=2\") }\n").unwrap();
    std::fs::write(dir.join("css/more.css"), ".b {}").unwrap();
    std::fs::write(dir.join("app.js"), "fetch('data.json')\n").unwrap();
    std::fs::write(dir.join("img/logo.png"), [0x89, b'P', b'N', b'G', 0, 1, 2, 3]).unwrap();
    std::fs::write(dir.join("img/icon.png"), [0x89, b'P', b'N', b'G']).unwrap();
    std::fs::write(dir.join("img/back ground.png"), [1, 2, 3]).unwrap();
    std::fs::write(dir.join("fonts/f.woff2"), [0u8; 10]).unwrap();
    std::fs::write(dir.join("node_modules/x/index.js"), "x").unwrap();
    std::fs::write(dir.join(".git/HEAD"), "ref").unwrap();
    dir
}

struct Page {
    dir: std::path::PathBuf,
    opened: crate::Opened,
    inspector: Inspector,
}

impl Drop for Page {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn open(tag: &str) -> Page {
    let dir = site(tag);
    let opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    Page { dir, opened, inspector: Inspector::new() }
}

impl Page {
    fn ask(&mut self, request: &str) -> Json {
        let url = self.dir.join("index.html").to_string_lossy().into_owned();
        let mut t = Target {
            view: &mut self.opened.view,
            scripts: None,
            live: self.opened.live.as_mut(),
            list: None,
            info: HostInfo { host: "test".into(), url, ..HostInfo::default() },
        };
        self.inspector.handle(&json::parse(request).expect("a request"), &mut t)
    }

    #[track_caller]
    fn result(&mut self, request: &str) -> Json {
        let answer = self.ask(request);
        if let Some(e) = answer.get("error") {
            panic!("{request} failed: {e:?}");
        }
        answer.get("result").cloned().expect("a result")
    }

    #[track_caller]
    fn error(&mut self, request: &str) -> String {
        self.ask(request).get("error").and_then(Json::str).expect("an error").to_string()
    }
}

fn record(id: &str, state: &str) -> Json {
    obj(vec![("id", s(id)), ("state", s(state))])
}

fn field<'a>(r: &'a Json, key: &str) -> &'a str {
    r.get(key).and_then(Json::str).unwrap_or("")
}

#[test]
fn the_log_keeps_each_request_once_with_the_seq_of_its_last_change() {
    let mut log = NetLog::default();
    log.merge(record("r1", "pending"));
    log.merge(record("r2", "pending"));
    log.merge(record("r1", "done"));
    assert_eq!(log.len(), 2);
    assert_eq!(field(log.get("r1").unwrap(), "state"), "done");
    // Since the second change, only r1 changed again.
    let (full, changed) = log.changed_since(Some(0), 2);
    assert!(!full);
    assert_eq!(changed.iter().map(|r| field(r, "id")).collect::<Vec<_>>(), ["r1"]);
    // A record with no id is no request.
    log.merge(obj(vec![("state", s("x"))]));
    assert_eq!(log.len(), 2);
}

#[test]
fn a_cleared_or_trimmed_log_is_read_again_from_the_start() {
    let mut log = NetLog::default();
    log.merge(record("r1", "done"));
    log.clear();
    assert!(log.is_empty());
    log.merge(record("r2", "done"));
    // The UI's epoch is the old one: everything, marked full.
    let (full, changed) = log.changed_since(Some(0), 5);
    assert!(full);
    assert_eq!(changed.len(), 1);
    // Past the thousand, the oldest tenth goes and the epoch moves.
    let mut log = NetLog::default();
    for i in 0..1000 {
        log.merge(record(&format!("r{i}"), "done"));
    }
    log.merge(record("last", "done"));
    assert_eq!(log.len(), 901);
    assert!(log.get("r99").is_none() && log.get("r100").is_some() && log.get("last").is_some());
    assert!(log.changed_since(Some(0), 1001).0, "a trimmed log is read again");
    assert_eq!(field(log.get("r500").unwrap(), "id"), "r500", "the index follows the trim");
}

#[test]
fn addresses_resolve_to_the_site_or_not() {
    let dir = site("resolve");
    let root = dir.to_string_lossy().into_owned();
    let css = dir.join("css").to_string_lossy().into_owned();
    let file = |p: &str| lilyframe_compiler::site::os_path(&crate::files::inside_site(&root, &format!("{root}/{p}")).unwrap()).into_owned();
    assert_eq!(resolve("img/logo.png", &root, &root).1, Place::File(file("img/logo.png")));
    assert_eq!(resolve("../img/logo.png?v=2#x", &css, &root).1, Place::File(file("img/logo.png")));
    assert_eq!(resolve("/img/icon.png", &css, &root).1, Place::File(file("img/icon.png")));
    assert_eq!(resolve("img/back%20ground.png", &root, &root).1, Place::File(file("img/back ground.png")));
    assert_eq!(resolve("../outside.png", &root, &root).1, Place::Outside);
    assert_eq!(resolve("https://example.com/a.png", &root, &root), ("https://example.com/a.png".to_string(), Place::Remote));
    assert_eq!(resolve("//cdn.example/a.js", &root, &root), ("https://cdn.example/a.js".to_string(), Place::Remote));
    match resolve("data:image/png;base64,iVBORw0KGgo=", &root, &root).1 {
        Place::Data { bytes, mime } => assert_eq!((bytes, mime.as_str()), (8, "image/png")),
        other => panic!("{other:?}"),
    }
    let url = resolve("img/logo.png", &root, &root).0;
    assert!(url.starts_with("file:///") && url.ends_with("/img/logo.png"), "{url}");
    std::fs::remove_dir_all(&dir).ok();
}

/// A page from the web: what it was answered, not what is beside it (its files are kept in another folder: each was said 404).
#[test]
fn a_page_from_the_web_lists_what_it_was_answered() {
    let dir = site("asked");
    let root = lilyframe_compiler::site::full_path(&dir.to_string_lossy());
    lilyframe_compiler::site::set_scheme_site(&root, "https://panel-asked.test");
    let (id, linked, file) = resource_record("script", "/_nuxt/a.js?v=1#x", "", &root, &root);
    assert_eq!((id.as_str(), field(&linked, "url"), file), ("d:https://panel-asked.test/_nuxt/a.js?v=1", "https://panel-asked.test/_nuxt/a.js?v=1", None));
    assert_eq!((field(&linked, "state"), field(&linked, "statusText")), ("done", "(not asked for)"));
    let logo = lilyframe_compiler::site::os_path(&format!("{root}\\img\\logo.png")).into_owned();
    let of = |answer: Option<Option<String>>| asked_record("image", "https://panel-asked.test/logo.png".into(), "", move |_| answer.clone());
    let (_, given, file) = of(Some(Some(logo.clone())));
    assert_eq!((given.get("status").and_then(Json::num), given.get("size").and_then(Json::num), file), (Some(200.0), Some(8.0), Some(logo)));
    assert_eq!(field(&of(Some(None)).1, "state"), "failed");
}

#[test]
fn a_stylesheet_names_its_fonts_images_and_imports() {
    let refs = css_references("@import 'a.css'; @import url(b.css);\n@font-face{src:url(\"f.woff2\") format('woff2')}\n.x{background:URL( img/x.png )}\n.y{mask:url(#m)}");
    assert_eq!(
        refs,
        vec![("stylesheet", "b.css".to_string()), ("font", "f.woff2".to_string()), ("image", "img/x.png".to_string()), ("stylesheet", "a.css".to_string())]
    );
}

#[test]
fn the_documents_resources_are_listed_with_their_sizes_and_failures() {
    let mut p = open("resources");
    let list = p.result(r#"{"id":1,"op":"network.list","since":0}"#);
    assert_eq!(list.get("full").and_then(Json::boolean), Some(true));
    assert_eq!(list.get("scripts").and_then(Json::boolean), Some(false));
    let records = list.get("records").unwrap().array().to_vec();
    let find = |end: &str| records.iter().find(|r| field(r, "url").ends_with(end)).unwrap_or_else(|| panic!("no {end} in {records:?}"));
    // The page first, then what it loads, in document order.
    assert_eq!(field(&records[0], "kind"), "document");
    assert!(field(&records[0], "url").ends_with("/index.html"));
    assert_eq!(field(find("css/site.css"), "kind"), "stylesheet");
    assert_eq!(field(find("/app.js"), "kind"), "script");
    assert_eq!(field(find("img/icon.png"), "kind"), "image");
    let logo = find("img/logo.png");
    assert_eq!((logo.get("status").and_then(Json::num), logo.get("size").and_then(Json::num)), (Some(200.0), Some(8.0)));
    assert_eq!(field(logo, "mime"), "image/png");
    let missing = find("img/missing.png");
    assert_eq!((field(missing, "state"), missing.get("status").and_then(Json::num)), ("failed", Some(404.0)));
    assert_eq!(field(find("outside.png"), "state"), "failed");
    assert_eq!(field(find("example.com/a.png"), "statusText"), "(another origin)");
    assert!(records.iter().any(|r| field(r, "url").starts_with("data:image/png") && field(r, "statusText") == "data"));
    // What the stylesheets load, by their names; the inline style's image, its name decoded.
    let font = find("fonts/f.woff2");
    assert_eq!((field(font, "kind"), field(font, "initiator")), ("font", "site.css"));
    assert_eq!(field(find("css/more.css"), "kind"), "stylesheet");
    assert_eq!(find("img/back%20ground.png").get("size").and_then(Json::num), Some(3.0));
    // An address twice (the logo, from the page and from the sheet) is one resource.
    assert_eq!(records.iter().filter(|r| field(r, "url").ends_with("img/logo.png")).count(), 1);
    // Nothing new since: an empty change.
    let seq = list.get("seq").and_then(Json::num).unwrap();
    let epoch = list.get("epoch").and_then(Json::num).unwrap();
    let again = p.result(&format!(r#"{{"id":2,"op":"network.list","since":{seq},"epoch":{epoch}}}"#));
    assert_eq!(again.get("records").unwrap().array().len(), 0);
    assert_eq!(again.get("full").and_then(Json::boolean), Some(false));
}

#[test]
fn a_cleared_log_does_not_list_the_documents_resources_again() {
    let mut p = open("clear");
    let first = p.result(r#"{"id":1,"op":"network.list","since":0}"#);
    assert!(first.get("records").unwrap().array().len() > 5);
    let cleared = p.result(r#"{"id":2,"op":"network.clear"}"#);
    let epoch = cleared.get("epoch").and_then(Json::num).unwrap();
    let after = p.result(&format!(r#"{{"id":3,"op":"network.list","since":0,"epoch":{epoch}}}"#));
    assert_eq!(after.get("records").unwrap().array().len(), 0, "the resources were not loaded again");
}

#[test]
fn a_resources_body_is_read_from_the_site() {
    let mut p = open("body");
    let list = p.result(r#"{"id":1,"op":"network.list","since":0}"#);
    let records = list.get("records").unwrap().array().to_vec();
    let id = |end: &str| field(records.iter().find(|r| field(r, "url").ends_with(end)).unwrap(), "id").to_string();
    let css = p.result(&format!(r#"{{"id":2,"op":"network.body","request":"{}"}}"#, id("css/site.css")));
    assert!(field(&css, "text").starts_with("@import 'more.css';"), "{css:?}");
    assert_eq!(field(&css, "mime"), "text/css");
    let logo = p.result(&format!(r#"{{"op":"network.body","request":"{}"}}"#, id("img/logo.png")));
    assert_eq!(field(&logo, "base64"), crate::files::base64_encode(&[0x89, b'P', b'N', b'G', 0, 1, 2, 3]));
    // An escaped address (a space in the name) reads the file it names.
    let spaced = p.result(&format!(r#"{{"op":"network.body","request":"{}"}}"#, id("img/back%20ground.png")));
    assert_eq!(field(&spaced, "base64"), crate::files::base64_encode(&[1, 2, 3]));
    // A request of the page's scripts needs them; an address outside the site is not read.
    assert!(p.error(r#"{"op":"network.body","request":"r1"}"#).contains("runs no scripts"));
    assert!(p.error(r#"{"op":"network.body","request":"d:file:///etc/passwd"}"#).contains("not a file of the site"));
}

#[test]
fn without_scripts_there_is_no_storage_and_hello_says_so() {
    let mut p = open("storage");
    assert!(p.error(r#"{"op":"storage.list","kind":"local"}"#).contains("runs no scripts"));
    assert!(p.error(r#"{"op":"idb.start","action":"list"}"#).contains("runs no scripts"));
    let hello = p.result(r#"{"op":"hello"}"#);
    let features: Vec<&str> = hello.get("features").unwrap().array().iter().filter_map(Json::str).collect();
    for f in ["network", "sources", "performance"] {
        assert!(features.contains(&f), "{f} in {features:?}");
    }
    assert!(!features.contains(&"storage"), "{features:?}");
}

#[test]
fn the_sources_are_the_sites_files_and_its_inline_scripts() {
    let mut p = open("sources");
    let list = p.result(r#"{"op":"sources.list"}"#);
    let files: Vec<String> = list.get("files").unwrap().array().iter().map(|f| field(f, "path").to_string()).collect();
    // Folders first, in name order; node_modules and the hidden folder skipped.
    assert_eq!(files, ["css/more.css", "css/site.css", "fonts/f.woff2", "img/back ground.png", "img/icon.png", "img/logo.png", "app.js", "index.html"]);
    assert_eq!(field(&list, "page"), "index.html");
    let inline = list.get("inline").unwrap().array().to_vec();
    assert_eq!(inline.iter().map(|i| field(i, "label")).collect::<Vec<_>>(), ["(inline style 1)", "(inline script 1)"]);
    let script = p.result(&format!(r#"{{"op":"sources.read","node":"{}"}}"#, field(&inline[1], "node")));
    assert_eq!(field(&script, "text"), "console.log(1)");
    let app = p.result(r#"{"op":"sources.read","path":"app.js"}"#);
    assert_eq!((field(&app, "text"), field(&app, "mime")), ("fetch('data.json')\n", "text/javascript"));
    let font = p.result(r#"{"op":"sources.read","path":"fonts/f.woff2"}"#);
    assert_eq!(font.get("binary").and_then(Json::boolean), Some(true));
    // Nothing outside the site, nothing that is not a file.
    assert!(p.error(r#"{"op":"sources.read","path":"../../etc/passwd"}"#).contains("not a file of the site"));
    assert!(p.error(r#"{"op":"sources.read","path":"css"}"#).contains("not a file"));
    assert!(p.error(r#"{"op":"sources.read","node":"e0"}"#).contains("not an inline script"));
}

/// A site given by a roundabout path (through `..`, and on macOS through /var for /private/var) still holds its page:
/// the Sources panel opens it (it did not, the paths compared as written).
#[test]
fn the_page_is_found_in_a_site_given_by_a_roundabout_path() {
    let dir = site("roundabout");
    let name = dir.file_name().unwrap().to_owned();
    let roundabout = dir.join("..").join(&name);
    let opened = crate::open_site(&roundabout.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let mut p = Page { dir: dir.clone(), opened, inspector: Inspector::new() };
    let list = p.result(r#"{"op":"sources.list"}"#);
    assert_eq!(field(&list, "page"), "index.html");
    assert_eq!(field(&list, "directory"), "");
    assert_eq!(field(&list, "root"), name.to_string_lossy());
}

/// Runs one of the inspector's Node tests (a file under `inspector/`), which prints `marker` when everything held.
/// Skipped where Node is missing.
fn node_test(file: &str, marker: &str) {
    let test = format!("{}/inspector/{file}", env!("CARGO_MANIFEST_DIR"));
    let out = match std::process::Command::new("node").arg(&test).output() {
        Ok(out) => out,
        Err(_) => {
            eprintln!("node is not installed: {file} is skipped");
            return;
        }
    };
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    assert!(text.contains(marker), "{text}");
}

/// The page-world helpers (panels.js) under Node, with a page's APIs made up around them: what fetch, XMLHttpRequest
/// and WebSocket asked and answered is recorded, a body read back, the storage listed and changed, a store's entries
/// read with their trees (inspector/page-world/panels.test.js).
#[test]
fn the_page_world_helpers_record_requests_and_change_storage_under_node() {
    node_test("page-world/panels.test.js", "panels.js: all passed");
}

/// What the panels share (panels-kit.js) under Node: sizes, times, languages, and code coloured with nothing of its
/// text lost, a page's <style> and <script> in their own language (inspector/panels-kit.test.js).
#[test]
fn the_panels_kit_writes_sizes_and_colours_code_under_node() {
    node_test("panels-kit.test.js", "panels-kit.js: all passed");
}

/// The Performance panel under Node, on made-up figures (inspector/performance.test.js): the memory and the frames as it says
/// them, what it finds to look at, the browser's pages, a host that measures little.
#[test]
fn the_performance_panel_says_what_slows_a_page_under_node() {
    node_test("performance.test.js", "performance.js: all passed");
}

/// The inspector's UI under Node, its requests answered as a page, a bundle and an application's document answer them
/// (inspector/inspector.test.js): a document keeps no style sheets though its nodes carry a tag (its role), and the
/// Paint pane asks for a pixel of the document, not of the page.
#[test]
fn the_ui_says_what_a_document_keeps_under_node() {
    node_test("inspector.test.js", "inspector.js: all passed");
}
