//! The embedded document's inspector session: its endpoint served with the window closed and open, the window greeted
//! and let go, the overlay, pick mode, its files.

use super::*;
use crate::inspect::NodeRef;
use crate::inspect::document::key_of;
use crate::inspect::document::tests::{Doc, FakeHost, sample};
use crate::inspect_agent::AgentClient;
use std::sync::mpsc::{Receiver, channel};

const BOUNDS: Rect = Rect::new(100.0, 50.0, 800.0, 600.0);

fn input() -> FrameIn {
    FrameIn { bounds: BOUNDS, zoom: 2.0, scale: 2.0, frame_ms: 4.0 }
}

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lf-inspect-embed-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn start(tag: &str) -> (EmbeddedInspector, PathBuf) {
    let dir = folder(tag);
    let options = EmbedOptions {
        info: InfoFolder::At(dir.clone()),
        host: "Test embedder".into(),
        title: "Settings".into(),
        motion: false,
        ..EmbedOptions::default()
    };
    (EmbeddedInspector::start(options).unwrap(), dir)
}

/// A connection to the endpoint (`name` it gives), and what it receives.
struct Client {
    client: AgentClient,
    got: Receiver<Option<String>>,
    seen: Vec<String>,
}

impl Client {
    /// Connects on a thread of its own (its handshake waits for the endpoint, which answers only in a frame), the
    /// frames run meanwhile.
    fn connect(e: &mut EmbeddedInspector, doc: Option<&Doc>, name: &str) -> Client {
        let (tx, got) = channel();
        let url = format!("{}&name={name}", e.url());
        let joined = std::thread::spawn(move || {
            AgentClient::connect(&url, move |m| {
                let _ = tx.send(m);
            })
        });
        let until = Instant::now() + Duration::from_secs(5);
        while !joined.is_finished() {
            assert!(Instant::now() < until, "connected");
            e.frame(doc.map(Doc::document), input(), &mut FakeHost);
            std::thread::sleep(Duration::from_millis(2));
        }
        let client = joined.join().unwrap().expect("connected");
        Client { client, got, seen: Vec::new() }
    }

    /// Frames until a message containing `wanted` came (2 s at most), and that message.
    fn wait(&mut self, e: &mut EmbeddedInspector, doc: Option<&Doc>, wanted: &str) -> String {
        for _ in 0..400 {
            e.frame(doc.map(Doc::document), input(), &mut FakeHost);
            while let Ok(m) = self.got.try_recv() {
                if let Some(m) = m {
                    self.seen.push(m);
                }
            }
            if let Some(m) = self.seen.iter().find(|m| m.contains(wanted)) {
                return m.clone();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("no message with {wanted} in {:?}", self.seen);
    }

    fn ask(&mut self, e: &mut EmbeddedInspector, doc: Option<&Doc>, id: u32, request: &str) -> Json {
        let text = request.replacen('{', &format!("{{\"id\":{id},"), 1);
        self.client.send(&format!("[{text}]")).unwrap();
        let answer = self.wait(e, doc, &format!("\"id\":{id},"));
        let all = json::parse(&answer).unwrap();
        all.array().iter().find(|a| a.get("id").and_then(Json::num) == Some(f64::from(id))).cloned().unwrap()
    }
}

/// Frames until `ok` holds (2 s at most).
fn frames_until(e: &mut EmbeddedInspector, doc: &Doc, mut ok: impl FnMut(&FrameOut) -> bool) -> FrameOut {
    for _ in 0..400 {
        let out = e.frame(Some(doc.document()), input(), &mut FakeHost);
        if ok(&out) {
            return out;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("never");
}

#[test]
fn agents_are_answered_with_the_window_closed_and_agent_json_is_written() {
    let doc = sample();
    let (mut e, dir) = start("agents");
    let info = e.info_file().unwrap().to_path_buf();
    let text = std::fs::read_to_string(&info).unwrap();
    assert!(text.contains(&e.url()), "{text}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&info).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let mut agent = Client::connect(&mut e, Some(&doc), "bridge");
    let hello = agent.ask(&mut e, Some(&doc), 1, r#"{"op":"hello"}"#);
    let hello = hello.get("result").unwrap();
    assert_eq!(hello.get("document").and_then(Json::boolean), Some(true));
    assert_eq!(hello.get("host").and_then(Json::str), Some("Test embedder"));
    assert_eq!(hello.get("agents").and_then(Json::num), Some(1.0));
    let out = e.frame(Some(doc.document()), input(), &mut FakeHost);
    assert_eq!((out.agents, out.window), (1, false));
    // Its highlight shows in the application's overlay, without any window.
    let button = NodeRef::Core(key_of(doc.ids[2])).name();
    agent.ask(&mut e, Some(&doc), 2, &format!(r#"{{"op":"overlay.highlight","node":"{button}"}}"#));
    e.frame(Some(doc.document()), input(), &mut FakeHost);
    assert!(e.overlay().items.iter().any(|i| i.rect == Rect::new(134.0, 84.0, 160.0, 48.0)), "{:?}", e.overlay().items);
    // An agent's selection is told to everyone (`select … by`).
    agent.ask(&mut e, Some(&doc), 3, &format!(r#"{{"op":"node.select","node":"{button}"}}"#));
    let told = agent.wait(&mut e, Some(&doc), "\"event\":\"select\"");
    assert!(told.contains("\"by\":\"bridge\"") && told.contains(&button), "{told}");
    // Gone, the file goes with it.
    drop(agent);
    drop(e);
    assert!(!info.exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_window_is_greeted_and_closing_it_ends_what_it_showed() {
    let doc = sample();
    let (mut e, dir) = start("window");
    let mut window = Client::connect(&mut e, Some(&doc), "window");
    window.wait(&mut e, Some(&doc), "\"event\":\"docked\"");
    assert!(window.seen.iter().any(|m| m.contains("\"side\":\"window\"")));
    let out = e.frame(Some(doc.document()), input(), &mut FakeHost);
    assert!(out.window && !out.window_starting);
    assert_eq!(out.agents, 0, "the window is no agent");
    window.ask(&mut e, Some(&doc), 1, r#"{"op":"overlay.pick","on":true}"#);
    assert!(e.frame(Some(doc.document()), input(), &mut FakeHost).picking);
    // The UI's own selection is not echoed back to it.
    let button = NodeRef::Core(key_of(doc.ids[2])).name();
    window.ask(&mut e, Some(&doc), 2, &format!(r#"{{"op":"node.select","node":"{button}"}}"#));
    e.frame(Some(doc.document()), input(), &mut FakeHost);
    assert!(!window.seen.iter().any(|m| m.contains("\"event\":\"select\"")));
    // Its window closed: pick mode and the highlight end.
    window.client.close();
    drop(window);
    let out = frames_until(&mut e, &doc, |o| !o.window);
    assert!(!out.picking);
    assert!(e.overlay().items.is_empty(), "{:?}", e.overlay().items);
    // A second window may connect.
    let mut again = Client::connect(&mut e, Some(&doc), "window");
    again.wait(&mut e, Some(&doc), "\"event\":\"docked\"");
    drop(e);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn close_from_the_ui_lets_the_window_go_and_agents_stay() {
    let doc = sample();
    let (mut e, dir) = start("close");
    let mut window = Client::connect(&mut e, Some(&doc), "window");
    let mut agent = Client::connect(&mut e, Some(&doc), "script");
    window.wait(&mut e, Some(&doc), "\"event\":\"docked\"");
    agent.ask(&mut e, Some(&doc), 1, r#"{"op":"overlay.pick","on":true}"#);
    window.ask(&mut e, Some(&doc), 2, r#"{"op":"close"}"#);
    let out = frames_until(&mut e, &doc, |o| !o.window);
    assert!(!out.picking);
    assert_eq!(out.agents, 1);
    // The agent is still answered.
    let stats = agent.ask(&mut e, Some(&doc), 3, r#"{"op":"stats"}"#);
    assert_eq!(stats.get("result").unwrap().get("pageNodes").and_then(Json::num), Some(8.0));
    // The frames the host ran, counted since the start (were always 0).
    let frames = stats.get("result").unwrap().get("frames").and_then(Json::num).unwrap();
    assert!(frames >= 3.0, "{}", crate::json::stringify(&stats));
    drop(e);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn without_a_document_every_request_is_refused() {
    let (mut e, dir) = start("nodoc");
    let mut agent = Client::connect(&mut e, None, "bridge");
    agent.client.send(r#"[{"id":1,"op":"hello"},{"id":2,"op":"tree.root"}]"#).unwrap();
    let answer = agent.wait(&mut e, None, "\"id\":2");
    let all = json::parse(&answer).unwrap();
    assert_eq!(all.array().len(), 2);
    assert!(all.array().iter().all(|a| a.get("error").and_then(Json::str) == Some("no document is shown")), "{answer}");
    drop(e);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn pick_mode_takes_the_pointer_and_tells_the_connections() {
    let doc = sample();
    let (mut e, dir) = start("pick");
    let mut agent = Client::connect(&mut e, Some(&doc), "bridge");
    agent.ask(&mut e, Some(&doc), 1, r#"{"op":"hello"}"#);
    assert!(!e.pointer(doc.document(), 214.0, 108.0, true), "not the inspector's while not picking");
    e.set_pick(true);
    let out = e.frame(Some(doc.document()), input(), &mut FakeHost);
    assert!(out.picking);
    assert!(e.pointer(doc.document(), 214.0, 108.0, false));
    assert!(e.pointer(doc.document(), 214.0, 108.0, true));
    let button = NodeRef::Core(key_of(doc.ids[2])).name();
    let picked = agent.wait(&mut e, Some(&doc), "\"event\":\"picked\"");
    assert!(picked.contains(&button), "{picked}");
    assert!(!e.frame(Some(doc.document()), input(), &mut FakeHost).picking);
    assert_eq!(e.inspector().selected, Some(NodeRef::Core(key_of(doc.ids[2]))));
    drop(e);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_window_that_cannot_start_is_said_and_settings_are_kept() {
    let doc = sample();
    let dir = folder("open");
    let options = EmbedOptions {
        info: InfoFolder::At(dir.clone()),
        froglight: Some(dir.join("no-such-froglight")),
        motion: false,
        ..EmbedOptions::default()
    };
    let mut e = EmbeddedInspector::start(options.clone()).unwrap();
    let mut agent = Client::connect(&mut e, Some(&doc), "bridge");
    agent.client.send(r#"[{"id":1,"op":"open"}]"#).unwrap();
    let out = frames_until(&mut e, &doc, |o| o.open_failed);
    assert!(!out.window && !out.window_starting);
    // The UI's settings, saved beside agent.json and given back to the next session.
    agent.ask(&mut e, Some(&doc), 2, r#"{"op":"prefs.set","key":"tab","value":"paint"}"#);
    e.frame(Some(doc.document()), input(), &mut FakeHost);
    assert!(std::fs::read_to_string(dir.join("prefs.json")).unwrap().contains("paint"));
    drop(agent);
    drop(e);
    let mut e = EmbeddedInspector::start(options).unwrap();
    let mut agent = Client::connect(&mut e, Some(&doc), "bridge");
    let hello = agent.ask(&mut e, Some(&doc), 1, r#"{"op":"hello"}"#);
    assert_eq!(hello.get("result").unwrap().get("prefs").and_then(|p| p.get("tab")).and_then(Json::str), Some("paint"));
    drop(e);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn nothing_is_written_when_told_so_and_bad_numbers_are_harmless() {
    let doc = sample();
    let options = EmbedOptions { info: InfoFolder::Nowhere, ..EmbedOptions::default() };
    let mut e = EmbeddedInspector::start(options).unwrap();
    assert!(e.info_file().is_none());
    assert!(e.url().starts_with("ws://127.0.0.1:") && e.url().contains("token="));
    assert!(e.window_url().ends_with("&name=window"));
    let bad =
        FrameIn { bounds: Rect::new(f32::NAN, f32::INFINITY, -5.0, f32::NAN), zoom: f32::NAN, scale: -1.0, frame_ms: f64::NAN };
    e.inspector().highlight = Some(NodeRef::Core(key_of(doc.ids[1])));
    let out = e.frame(Some(doc.document()), bad, &mut FakeHost);
    assert!(!out.window);
    assert!(e.overlay().items.iter().all(|i| i.rect.x.is_finite() && i.rect.w.is_finite()));
    e.set_pick(true);
    assert!(!e.pointer(doc.document(), f32::NAN, 0.0, true));
    assert!(e.pointer(doc.document(), 0.0, 0.0, false));
    // A host without glyphs draws the overlay without its tag.
    e.frame(Some(doc.document()), input(), &mut NoGlyphs);
    assert!(e.overlay().items.iter().all(|i| i.texture != 7));
}

/// Regression: the host's own pick mode, before any request was made, read no tree, so the hover drew nothing.
#[test]
fn the_hosts_pick_mode_draws_the_hover_before_any_request() {
    let doc = sample();
    let (mut e, dir) = start("hover");
    e.set_pick(true);
    e.frame(Some(doc.document()), input(), &mut FakeHost);
    assert!(e.pointer(doc.document(), 214.0, 108.0, false));
    e.frame(Some(doc.document()), input(), &mut FakeHost);
    assert!(e.overlay().items.iter().any(|i| i.rect == Rect::new(134.0, 84.0, 160.0, 48.0)), "{:?}", e.overlay().items);
    drop(e);
    let _ = std::fs::remove_dir_all(dir);
}
