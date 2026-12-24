//! The page of the bindings shown, used and resized, by a view the application runs and by a threaded one.

mod common;

use common::{LONG, click, color, event, message, on_a_deep_stack, options, page};
use lilyframe_embed::{
    ColorScheme, Driver, Event, Format, Grants, KeyAction, Mods, Picture, Status, View, ViewOptions, WheelUnit,
};

const BUTTON: [u8; 4] = [0x2f, 0x6f, 0xde, 0xff];

fn used<D: Driver>(view: &View<D>) {
    view.load_folder(page(), "index.html").unwrap();
    view.post(r#"{"host": "a Rust test"}"#).unwrap();
    view.wait_idle(LONG).unwrap();
    assert_eq!(event(view, |e| if let Event::Loaded { title, .. } = e { Some(title) } else { None }), "LilyFrame anywhere");
    message(view, r#"{"kind":"ready"}"#);

    let mut picture = Picture::new();
    assert!(view.refresh(&mut picture).unwrap());
    assert!(!view.refresh(&mut picture).unwrap(), "the same picture twice");
    assert_eq!((picture.frame().width, picture.frame().height, picture.frame().dirty.len()), (480, 400, 1));
    // (In the button, left of its text.)
    assert_eq!(color(&picture, 58.0, 130.0), BUTTON);
    let first = picture.frame().number;

    click(view, 100.0, 130.0);
    message(view, r#"{"kind":"count","count":1}"#);
    view.wait_idle(LONG).unwrap();
    assert!(view.refresh(&mut picture).unwrap());
    assert!(picture.frame().number > first && !picture.frame().dirty.is_empty());
    assert_ne!(color(&picture, 58.0, 130.0), BUTTON, "the pointer is on the button");

    click(view, 200.0, 180.0);
    let caret = event(view, |e| if let Event::Caret(caret) = e { caret } else { None });
    assert!(caret.height > 0.0 && caret.x > 100.0 && caret.y > 150.0, "{caret:?}");
    view.key(KeyAction::Down, "KeyZ", Mods::SHIFT, Some("Z")).unwrap();
    view.key(KeyAction::Up, "KeyZ", Mods::SHIFT, None).unwrap();
    view.text("oé").unwrap();
    message(view, r#"{"kind":"name","name":"Zoé"}"#);
    view.compose("あい", 3..6).unwrap();
    view.text("愛").unwrap();
    message(view, r#"{"kind":"name","name":"Zoé愛"}"#);

    let command = if cfg!(target_os = "macos") { Mods::SUPER } else { Mods::CONTROL };
    view.key(KeyAction::Down, "KeyA", command, Some("a")).unwrap();
    view.key(KeyAction::Down, "KeyC", command, Some("c")).unwrap();
    assert_eq!(event(view, |e| if let Event::Clipboard(text) = e { Some(text) } else { None }), "Zoé愛");
    view.clipboard("Grace").unwrap();
    view.key(KeyAction::Down, "KeyV", command, Some("v")).unwrap();
    message(view, r#"{"kind":"name","name":"Grace"}"#);

    view.pointer_leave().unwrap();
    view.resize(500, 420, 2.0).unwrap();
    view.wait_idle(LONG).unwrap();
    assert!(view.refresh(&mut picture).unwrap());
    let frame = picture.frame();
    assert_eq!((frame.width, frame.height, frame.scale, frame.format), (1000, 840, 2.0, Format::Bgra));
    assert_eq!((frame.dirty.len(), frame.dirty[0].width, frame.dirty[0].height), (1, 1000, 840));
    assert_eq!(color(&picture, 58.0, 130.0), BUTTON);
    // (A smaller one again: the longer buffer stays, the picture is its own size.)
    view.resize(300, 200, 1.0).unwrap();
    view.wait_idle(LONG).unwrap();
    assert!(view.refresh(&mut picture).unwrap());
    assert_eq!(picture.pixels().len(), 300 * 200 * 4);

    view.load_folder("/no/such/folder", "index.html").unwrap();
    assert_eq!(view.wait_loaded(LONG).unwrap_err().status(), Status::LoadFailed);
    assert!(!event(view, |e| if let Event::LoadFailed { why } = e { Some(why) } else { None }).is_empty());

    view.close().unwrap();
    view.close().unwrap();
    let error = view.resize(10, 10, 1.0).unwrap_err();
    assert_eq!(error.status(), Status::InvalidView);
    assert!(error.to_string().contains("no view has the number"), "{error}");
    assert_eq!(view.poll().unwrap_err().status(), Status::InvalidView);
    assert_eq!(view.refresh(&mut picture).unwrap_err().status(), Status::InvalidView);
}

#[test]
fn a_page_the_application_runs() {
    on_a_deep_stack(|| used(&View::new(options()).unwrap()));
}

#[test]
fn a_page_on_a_thread_of_its_own() {
    used(&View::threaded(options()).unwrap());
}

#[test]
fn the_wheel_turns_towards_the_end() {
    let view = View::threaded(options()).unwrap();
    let html =
        "<div style='height:5000px'></div><script>addEventListener('scroll', () => lilyframe.postMessage(scrollY > 0))</script>";
    view.load_html(html).unwrap();
    view.wait_idle(LONG).unwrap();
    view.wheel(100.0, 100.0, 0.0, 2.0, WheelUnit::Notches, Mods::NONE).unwrap();
    message(&view, "true");
    view.wheel(100.0, 100.0, 0.0, -5000.0, WheelUnit::Pixels, Mods::NONE).unwrap();
    message(&view, "false");
}

#[test]
fn a_page_over_a_scene() {
    let options = ViewOptions { transparent: true, format: Format::Rgba, color_scheme: ColorScheme::Dark, ..options() };
    let view = View::threaded(options).unwrap();
    let html = "<style>body{margin:0}div{width:100px;height:50px}@media (prefers-color-scheme:dark){div{background:#ff8000}}</style><div></div>";
    view.load_html(html).unwrap();
    view.wait_idle(LONG).unwrap();
    let held = view.acquire(0).unwrap().unwrap();
    assert_eq!(held.pixels()[..4], [0xff, 0x80, 0x00, 0xff]);
    assert_eq!((view.alpha_at(50.0, 25.0).unwrap(), view.alpha_at(200.0, 200.0).unwrap()), (255, 0));
}

#[test]
fn a_text_longer_than_the_buffer_comes_whole() {
    let view = View::threaded(options()).unwrap();
    view.load_html("<script>lilyframe.postMessage('é'.repeat(50000))</script>").unwrap();
    let text = event(&view, |e| if let Event::Message(json) = e { Some(json) } else { None });
    assert_eq!(text, format!("\"{}\"", "é".repeat(50000)));
}

#[test]
fn a_page_without_scripts_takes_no_message() {
    let view = View::threaded(ViewOptions { scripts: false, grants: Grants::NETWORK | Grants::STORAGE, ..options() }).unwrap();
    assert_eq!(view.post("1").unwrap_err().status(), Status::Unsupported);
}
